//! Optionale Google-Anbindung (I1): Desktop-OAuth (PKCE, Loopback), Gmail, Google Kalender.
//! - Zugangsdaten (Client-ID/-Secret des Nutzers) und Tokens nur im Betriebssystem-Schlüsselspeicher
//!   (Windows Credential Manager über `keyring`), nie in der Datenbank oder im Frontend.
//! - Netzwerk ausschließlich zu fest hinterlegten Google-Endpunkten (Allowlist), keine Weiterleitungen.
//! - Test-/Entwicklungsmodus: `CAREER_OS_GOOGLE_MOCK=127.0.0.1:PORT` (nur Loopback) ersetzt alle Endpunkte.

pub mod calendar;
pub mod gmail;
pub mod oauth;

use crate::error::{validation, AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/gmail.readonly",
    "https://www.googleapis.com/auth/gmail.send",
    "https://www.googleapis.com/auth/calendar.events",
];
const SERVICE: &str = "career-os";
const CLIENT_KEY: &str = "google-client";
const MAX_RESPONSE: u64 = 12 * 1024 * 1024;

// ----------------------------------------------------------------------------- Schlüsselspeicher

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> AppResult<Option<String>>;
    fn set(&self, key: &str, value: &str) -> AppResult<()>;
    fn delete(&self, key: &str) -> AppResult<()>;
}

/// Betriebssystem-Schlüsselspeicher (Windows Credential Manager, macOS Keychain, Linux keyutils).
pub struct KeyringStore;

fn kr_err(e: keyring::Error) -> AppError {
    AppError::Internal(format!("Schlüsselspeicher nicht verfügbar: {e}"))
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> AppResult<Option<String>> {
        match keyring::Entry::new(SERVICE, key).map_err(kr_err)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(kr_err(e)),
        }
    }
    fn set(&self, key: &str, value: &str) -> AppResult<()> {
        keyring::Entry::new(SERVICE, key).map_err(kr_err)?.set_password(value).map_err(kr_err)
    }
    fn delete(&self, key: &str) -> AppResult<()> {
        match keyring::Entry::new(SERVICE, key).map_err(kr_err)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(kr_err(e)),
        }
    }
}

/// Flüchtiger Speicher für Tests.
#[derive(Default)]
pub struct MemStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemStore {
    fn get(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> AppResult<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> AppResult<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

// ----------------------------------------------------------------------------- Endpunkte

#[derive(Clone, Debug)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    pub gmail: String,
    pub calendar: String,
    pub mock: bool,
}

impl Endpoints {
    pub fn google() -> Self {
        Endpoints {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            gmail: "https://gmail.googleapis.com/gmail/v1/users/me".into(),
            calendar: "https://www.googleapis.com/calendar/v3".into(),
            mock: false,
        }
    }
    pub fn mock(base: &str) -> Self {
        let b = base.trim_end_matches('/');
        Endpoints { auth: format!("{b}/auth"), token: format!("{b}/token"), revoke: format!("{b}/revoke"), gmail: format!("{b}/gmail/v1/users/me"), calendar: format!("{b}/calendar/v3"), mock: true }
    }
    /// Echte Endpunkte; nur mit gesetzter Loopback-Adresse in `CAREER_OS_GOOGLE_MOCK` ein lokaler Mock.
    pub fn from_env() -> Self {
        match std::env::var("CAREER_OS_GOOGLE_MOCK").ok().and_then(|v| v.parse::<SocketAddr>().ok()) {
            Some(a) if a.ip().is_loopback() => Self::mock(&format!("http://{a}")),
            _ => Self::google(),
        }
    }
    pub fn allowed(&self, url: &str) -> bool {
        [&self.auth, &self.token, &self.revoke, &self.gmail, &self.calendar].iter().any(|p| url == p.as_str() || url.starts_with(&format!("{p}/")) || url.starts_with(&format!("{p}?")))
    }
}

// ----------------------------------------------------------------------------- Zustand

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClientCreds {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    /// Unix-Sekunden
    pub expires_at: i64,
    #[serde(default)]
    pub scope: String,
}

pub struct Google {
    pub ep: Endpoints,
    store: Arc<dyn SecretStore>,
    agent: ureq::Agent,
    refresh_lock: Mutex<()>,
    pub cancel_connect: AtomicBool,
    pub connecting: AtomicBool,
    /// verhindert parallele Synchronisationen (RAM, API-Kontingent)
    pub sync_lock: Mutex<()>,
}

impl Default for Google {
    /// Produktiv: Schlüsselspeicher des Betriebssystems. Nur im Testmodus (`CAREER_OS_GOOGLE_MOCK`,
    /// Loopback) ein flüchtiger Speicher, damit E2E-Tests ohne Systemschlüsselbund laufen.
    fn default() -> Self {
        let ep = Endpoints::from_env();
        let store: Arc<dyn SecretStore> = if ep.mock { Arc::new(MemStore::default()) } else { Arc::new(KeyringStore) };
        Self::new(ep, store)
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Fehlerantwort einer Google-API in eine verständliche Meldung übersetzen (ohne Tokens).
fn api_error(status: u16, body: &str) -> AppError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let detail = v["error"]["message"].as_str().or(v["error_description"].as_str()).or(v["error"].as_str()).unwrap_or("").chars().take(300).collect::<String>();
    let msg = match status {
        400 if v["error"] == "invalid_grant" => "Google-Zugriff abgelaufen oder widerrufen – bitte in den Einstellungen neu verbinden".to_string(),
        401 => "Google-Anmeldung ungültig – bitte neu verbinden".to_string(),
        403 => format!("Google verweigert den Zugriff (API im Cloud-Projekt aktiviert? Berechtigung erteilt?) {detail}"),
        404 => "Bei Google nicht gefunden".to_string(),
        429 => "Google-Kontingent erschöpft – später erneut versuchen".to_string(),
        s => format!("Google-Fehler {s}: {detail}"),
    };
    AppError::Internal(msg.trim().to_string())
}

impl Google {
    pub fn new(ep: Endpoints, store: Arc<dyn SecretStore>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(40))
            .redirects(0)
            .user_agent("CAREER-OS/0.1")
            .build();
        Google { ep, store, agent, refresh_lock: Mutex::new(()), cancel_connect: AtomicBool::new(false), connecting: AtomicBool::new(false), sync_lock: Mutex::new(()) }
    }

    pub fn client(&self) -> AppResult<Option<ClientCreds>> {
        Ok(self.store.get(CLIENT_KEY)?.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn set_client(&self, client_id: &str, client_secret: &str) -> AppResult<()> {
        let (id, secret) = (client_id.trim(), client_secret.trim());
        if !id.ends_with(".apps.googleusercontent.com") || id.len() > 200 || id.contains(char::is_whitespace) {
            return validation("Client-ID hat nicht das erwartete Format (…apps.googleusercontent.com)");
        }
        if secret.is_empty() || secret.len() > 200 || secret.contains(char::is_whitespace) {
            return validation("Client-Secret fehlt oder ist ungültig");
        }
        self.store.set(CLIENT_KEY, &serde_json::to_string(&ClientCreds { client_id: id.into(), client_secret: secret.into() })?)
    }

    pub fn clear_client(&self) -> AppResult<()> {
        self.store.delete(CLIENT_KEY)
    }

    fn token_key(email: &str) -> String {
        format!("google:{}", email.to_ascii_lowercase())
    }

    pub fn tokens(&self, email: &str) -> AppResult<Option<Tokens>> {
        Ok(self.store.get(&Self::token_key(email))?.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn save_tokens(&self, email: &str, t: &Tokens) -> AppResult<()> {
        self.store.set(&Self::token_key(email), &serde_json::to_string(t)?)
    }

    fn read_body(resp: ureq::Response) -> AppResult<String> {
        let mut s = String::new();
        resp.into_reader().take(MAX_RESPONSE).read_to_string(&mut s).map_err(|e| AppError::Internal(format!("Antwort von Google unlesbar: {e}")))?;
        Ok(s)
    }

    fn net_err(e: ureq::Error) -> AppError {
        match e {
            ureq::Error::Status(code, resp) => {
                let body = Self::read_body(resp).unwrap_or_default();
                api_error(code, &body)
            }
            ureq::Error::Transport(t) => AppError::Internal(format!("Google nicht erreichbar: {}", t.kind())),
        }
    }

    /// POST an den Token-Endpunkt (Formular).
    pub(crate) fn token_request(&self, form: &[(&str, &str)]) -> AppResult<Value> {
        crate::demo::guard()?;
        let resp = self.agent.post(&self.ep.token).send_form(form).map_err(Self::net_err)?;
        Ok(serde_json::from_str(&Self::read_body(resp)?)?)
    }

    pub(crate) fn tokens_from(v: &Value, previous_refresh: &str) -> AppResult<Tokens> {
        let access = v["access_token"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| AppError::Internal("Google lieferte kein Zugriffstoken".into()))?;
        Ok(Tokens {
            access_token: access.into(),
            refresh_token: v["refresh_token"].as_str().unwrap_or(previous_refresh).into(),
            expires_at: now() + v["expires_in"].as_i64().unwrap_or(3600),
            scope: v["scope"].as_str().unwrap_or("").into(),
        })
    }

    fn refresh(&self, email: &str) -> AppResult<Tokens> {
        let _g = self.refresh_lock.lock().unwrap();
        let t = self.tokens(email)?.ok_or_else(|| AppError::Validation("Kein Google-Konto verbunden".into()))?;
        if t.expires_at - 60 > now() && !t.access_token.is_empty() {
            return Ok(t); // ein anderer Aufruf war schneller
        }
        if t.refresh_token.is_empty() {
            return validation("Google-Zugriff abgelaufen – bitte neu verbinden");
        }
        let c = self.client()?.ok_or_else(|| AppError::Validation("Google-Client-Zugangsdaten fehlen".into()))?;
        let v = self.token_request(&[("client_id", &c.client_id), ("client_secret", &c.client_secret), ("refresh_token", &t.refresh_token), ("grant_type", "refresh_token")])?;
        let nt = Self::tokens_from(&v, &t.refresh_token)?;
        self.save_tokens(email, &nt)?;
        Ok(nt)
    }

    fn access(&self, email: &str, force: bool) -> AppResult<String> {
        let t = self.tokens(email)?.ok_or_else(|| AppError::Validation("Kein Google-Konto verbunden".into()))?;
        if !force && t.expires_at - 60 > now() {
            return Ok(t.access_token);
        }
        if force {
            // erzwungen: als abgelaufen markieren
            self.save_tokens(email, &Tokens { expires_at: 0, ..t })?;
        }
        Ok(self.refresh(email)?.access_token)
    }

    /// Authentifizierte JSON-Anfrage an eine Google-API (nur Allowlist). Bei 401 einmal erneuern.
    pub fn api(&self, email: &str, method: &str, url: &str, body: Option<&Value>) -> AppResult<Value> {
        crate::demo::guard()?;
        if !self.ep.allowed(url) {
            return Err(AppError::Internal("Ziel-URL nicht erlaubt".into()));
        }
        let mut force = false;
        loop {
            let token = self.access(email, force)?;
            let req = self.agent.request(method, url).set("Authorization", &format!("Bearer {token}")).set("Accept", "application/json");
            let res = match body {
                Some(b) => req.set("Content-Type", "application/json; charset=utf-8").send_string(&b.to_string()),
                None => req.call(),
            };
            match res {
                Ok(resp) => {
                    let s = Self::read_body(resp)?;
                    return Ok(if s.trim().is_empty() { Value::Null } else { serde_json::from_str(&s)? });
                }
                Err(ureq::Error::Status(401, _)) if !force => force = true,
                Err(e) => return Err(Self::net_err(e)),
            }
        }
    }

    /// Widerruft den Zugriff bei Google (bestmöglich) und löscht die Tokens lokal.
    pub fn revoke(&self, email: &str) -> AppResult<()> {
        if let Some(t) = self.tokens(email)? {
            let tok = if t.refresh_token.is_empty() { t.access_token } else { t.refresh_token };
            let _ = self.agent.post(&self.ep.revoke).send_form(&[("token", &tok)]);
        }
        self.store.delete(&Self::token_key(email))
    }

    pub fn is_connecting(&self) -> bool {
        self.connecting.load(Ordering::SeqCst)
    }
}

// ----------------------------------------------------------------------------- Test-Mock

#[cfg(test)]
pub mod mock {
    //! Minimaler HTTP/1.1-Server für Tests der Google-Anbindung (eine Verbindung pro Anfrage).
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    pub type Log = Arc<Mutex<Vec<(String, String, String)>>>;

    pub fn serve<F>(handler: F) -> (String, Log)
    where
        F: Fn(&str, &str, &str) -> (u16, String) + Send + 'static,
    {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let log: Log = Arc::default();
        let log2 = log.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                if r.read_line(&mut line).is_err() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
                let mut len = 0usize;
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).is_err() || h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0; len];
                let _ = r.read_exact(&mut body);
                let body = String::from_utf8_lossy(&body).into_owned();
                log2.lock().unwrap().push((method.clone(), path.clone(), body.clone()));
                let (code, resp) = handler(&method, &path, &body);
                let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}", resp.len());
            }
        });
        (base, log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;

    pub fn google_with(base: &str) -> Google {
        let g = Google::new(Endpoints::mock(base), Arc::new(MemStore::default()));
        g.set_client("123-abc.apps.googleusercontent.com", "geheim").unwrap();
        g
    }

    #[test]
    fn allowlist_and_env() {
        let ep = Endpoints::google();
        assert!(ep.allowed("https://gmail.googleapis.com/gmail/v1/users/me/messages?q=x"));
        assert!(!ep.allowed("https://gmail.googleapis.com.evil.de/gmail/v1/users/me"));
        assert!(!ep.allowed("https://example.org/"));
        assert!(!ep.allowed("https://gmail.googleapis.com/gmail/v1/users/me2"));
        let g = Google::new(ep, Arc::new(MemStore::default()));
        assert!(g.set_client("falsch", "x").is_err());
        assert!(g.set_client("1-a.apps.googleusercontent.com", "").is_err());
    }

    #[test]
    fn refresh_once_on_401() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c2 = calls.clone();
        let (base, log) = mock::serve(move |m, p, body| match (m, p) {
            ("POST", "/token") => {
                assert!(body.contains("grant_type=refresh_token") && body.contains("refresh_token=r1"));
                (200, json!({"access_token": "neu", "expires_in": 3600}).to_string())
            }
            ("GET", "/gmail/v1/users/me/profile") => {
                if c2.fetch_add(1, Ordering::SeqCst) == 0 {
                    (401, json!({"error": {"message": "expired"}}).to_string())
                } else {
                    (200, json!({"emailAddress": "ich@gmail.com"}).to_string())
                }
            }
            _ => (404, "{}".into()),
        });
        let g = google_with(&base);
        g.save_tokens("ich@gmail.com", &Tokens { access_token: "alt".into(), refresh_token: "r1".into(), expires_at: now() + 3000, scope: String::new() }).unwrap();
        let v = g.api("ich@gmail.com", "GET", &format!("{}/profile", g.ep.gmail), None).unwrap();
        assert_eq!(v["emailAddress"], "ich@gmail.com");
        assert_eq!(g.tokens("ich@gmail.com").unwrap().unwrap().access_token, "neu");
        assert_eq!(g.tokens("ich@gmail.com").unwrap().unwrap().refresh_token, "r1", "Refresh-Token bleibt erhalten");
        assert_eq!(log.lock().unwrap().len(), 3);
        // Nicht erlaubte Ziele werden abgelehnt, bevor ein Token verwendet wird
        assert!(g.api("ich@gmail.com", "GET", "http://127.0.0.1:9/evil", None).is_err());
    }

    /// Echter Betriebssystem-Schlüsselspeicher (unter Windows: Credential Manager). Zuschaltbar.
    #[test]
    #[ignore]
    fn keyring_roundtrip_real() {
        let k = KeyringStore;
        let key = format!("test-{}", oauth::random_token(6));
        k.set(&key, "wert").unwrap();
        assert_eq!(k.get(&key).unwrap().as_deref(), Some("wert"));
        k.delete(&key).unwrap();
        assert_eq!(k.get(&key).unwrap(), None);
    }

    #[test]
    fn invalid_grant_is_explained() {
        let (base, _) = mock::serve(|_, _, _| (400, json!({"error": "invalid_grant"}).to_string()));
        let g = google_with(&base);
        g.save_tokens("a@b.de", &Tokens { access_token: "x".into(), refresh_token: "r".into(), expires_at: 0, scope: String::new() }).unwrap();
        let e = g.api("a@b.de", "GET", &format!("{}/profile", g.ep.gmail), None).unwrap_err().to_string();
        assert!(e.contains("neu verbinden"), "{e}");
        g.revoke("a@b.de").unwrap();
        assert!(g.tokens("a@b.de").unwrap().is_none());
    }
}

//! OAuth 2.0 für Desktop-Apps (RFC 8252): Systembrowser, Loopback-Redirect auf 127.0.0.1 mit
//! zufälligem Port, PKCE S256 (RFC 7636) und `state` gegen CSRF.

use super::{Google, Tokens, SCOPES};
use crate::error::{validation, AppError, AppResult};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub const TIMEOUT: Duration = Duration::from_secs(300);

pub fn random_token(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::getrandom(&mut b).expect("Zufallsquelle nicht verfügbar");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

pub fn challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub fn auth_url(auth_endpoint: &str, client_id: &str, redirect: &str, challenge: &str, state: &str) -> String {
    let mut u = url::Url::parse(auth_endpoint).expect("feste Adresse");
    u.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect)
        .append_pair("response_type", "code")
        .append_pair("scope", &SCOPES.join(" "))
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    u.to_string()
}

const PAGE_OK: &str = "<!doctype html><meta charset=utf-8><title>CAREER OS</title><body style=\"font-family:system-ui;padding:3rem;background:#0f1115;color:#e6e6e6\"><h2>Verbindung hergestellt</h2><p>Du kannst dieses Fenster schließen und zu CAREER OS zurückkehren.</p></body>";
const PAGE_ERR: &str = "<!doctype html><meta charset=utf-8><title>CAREER OS</title><body style=\"font-family:system-ui;padding:3rem;background:#0f1115;color:#e6e6e6\"><h2>Verbindung nicht hergestellt</h2><p>Bitte schließe dieses Fenster und versuche es in CAREER OS erneut.</p></body>";

fn respond(s: &mut TcpStream, code: u16, body: &str) {
    let _ = write!(s, "HTTP/1.1 {code} OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
}

/// Wertet eine Redirect-Anfrage aus. `Ok(None)` = nicht die erwartete Anfrage (z. B. favicon).
pub fn parse_redirect(request_line: &str, expected_state: &str) -> AppResult<Option<String>> {
    let mut it = request_line.split_whitespace();
    let (Some("GET"), Some(target)) = (it.next(), it.next()) else { return Ok(None) };
    let u = url::Url::parse(&format!("http://127.0.0.1{target}")).map_err(|_| AppError::Validation("Ungültige Rückleitung".into()))?;
    if u.path() != "/" {
        return Ok(None);
    }
    let q: std::collections::HashMap<String, String> = u.query_pairs().into_owned().collect();
    if let Some(e) = q.get("error") {
        return validation(if e == "access_denied" { "Anmeldung bei Google abgebrochen oder Zugriff verweigert".to_string() } else { format!("Google meldet: {}", e.chars().take(80).collect::<String>()) });
    }
    if q.get("state").map(String::as_str) != Some(expected_state) {
        return validation("Sicherheitsprüfung fehlgeschlagen (state stimmt nicht) – bitte erneut verbinden");
    }
    q.get("code").filter(|c| !c.is_empty()).cloned().map(Some).ok_or_else(|| AppError::Validation("Keine Autorisierung erhalten".into()))
}

/// Wartet auf die Rückleitung des Browsers (Zeitlimit, abbrechbar).
pub fn wait_for_code(g: &Google, listener: &TcpListener, state: &str, timeout: Duration) -> AppResult<String> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    loop {
        if g.cancel_connect.load(Ordering::SeqCst) {
            return validation("Verbindung abgebrochen");
        }
        if Instant::now() > deadline {
            return validation("Zeitüberschreitung – keine Rückmeldung von Google innerhalb von 5 Minuten");
        }
        match listener.accept() {
            Ok((mut s, peer)) => {
                if !peer.ip().is_loopback() {
                    continue;
                }
                let _ = s.set_nonblocking(false);
                let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let line = req.lines().next().unwrap_or("");
                match parse_redirect(line, state) {
                    Ok(Some(code)) => {
                        respond(&mut s, 200, PAGE_OK);
                        return Ok(code);
                    }
                    Ok(None) => respond(&mut s, 404, ""),
                    Err(e) => {
                        respond(&mut s, 400, PAGE_ERR);
                        return Err(e);
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.into()),
        }
    }
}

/// Vollständiger Ablauf: Browser öffnen, Code empfangen, Tokens tauschen, Konto ermitteln.
/// Gibt die E-Mail-Adresse des verbundenen Kontos zurück; Tokens liegen danach im Schlüsselspeicher.
pub fn connect(g: &Google, open_browser: &dyn Fn(&str) -> AppResult<()>, timeout: Duration) -> AppResult<(String, Tokens)> {
    let c = g.client()?.ok_or_else(|| AppError::Validation("Bitte zuerst Client-ID und Client-Secret hinterlegen".into()))?;
    if g.connecting.swap(true, Ordering::SeqCst) {
        return validation("Eine Anmeldung läuft bereits");
    }
    g.cancel_connect.store(false, Ordering::SeqCst);
    let res = (|| {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let redirect = format!("http://127.0.0.1:{}/", listener.local_addr()?.port());
        let verifier = random_token(48);
        let state = random_token(24);
        open_browser(&auth_url(&g.ep.auth, &c.client_id, &redirect, &challenge(&verifier), &state))?;
        let code = wait_for_code(g, &listener, &state, timeout)?;
        let v = g.token_request(&[
            ("code", &code),
            ("client_id", &c.client_id),
            ("client_secret", &c.client_secret),
            ("redirect_uri", &redirect),
            ("grant_type", "authorization_code"),
            ("code_verifier", &verifier),
        ])?;
        let t = Google::tokens_from(&v, "")?;
        if t.refresh_token.is_empty() {
            return validation("Google lieferte kein Refresh-Token – bitte den Zugriff unter myaccount.google.com entfernen und erneut verbinden");
        }
        // Kontoadresse über Gmail-Profil (kein zusätzlicher Scope nötig)
        let tmp = "pending@connect";
        g.save_tokens(tmp, &t)?;
        let profile = g.api(tmp, "GET", &format!("{}/profile", g.ep.gmail), None);
        let t = g.tokens(tmp)?.unwrap_or(t);
        let _ = g.store.delete(&Google::token_key(tmp));
        let email = profile?["emailAddress"].as_str().unwrap_or("").to_ascii_lowercase();
        if !email.contains('@') {
            return validation("Konto konnte nicht ermittelt werden");
        }
        g.save_tokens(&email, &t)?;
        Ok((email, t))
    })();
    g.connecting.store(false, Ordering::SeqCst);
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::{mock, Endpoints, MemStore};
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn pkce_rfc7636_vector() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let a = random_token(48);
        assert_eq!(a.len(), 64);
        assert_ne!(a, random_token(48));
    }

    #[test]
    fn redirect_parsing() {
        assert_eq!(parse_redirect("GET /?state=s1&code=4%2Fabc HTTP/1.1", "s1").unwrap(), Some("4/abc".into()));
        assert!(parse_redirect("GET /?state=falsch&code=x HTTP/1.1", "s1").is_err());
        assert!(parse_redirect("GET /?error=access_denied&state=s1 HTTP/1.1", "s1").unwrap_err().to_string().contains("abgebrochen"));
        assert_eq!(parse_redirect("GET /favicon.ico HTTP/1.1", "s1").unwrap(), None);
        let u = auth_url("https://accounts.google.com/o/oauth2/v2/auth", "id", "http://127.0.0.1:5/", "ch", "st");
        assert!(u.contains("code_challenge_method=S256") && u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5%2F") && u.contains("access_type=offline"));
    }

    #[test]
    fn full_flow_against_mock() {
        let (base, log) = mock::serve(|m, p, body| match (m, p) {
            ("POST", "/token") => {
                assert!(body.contains("grant_type=authorization_code") && body.contains("code=c0de") && body.contains("code_verifier="));
                (200, json!({"access_token": "at", "refresh_token": "rt", "expires_in": 3599, "scope": "x"}).to_string())
            }
            ("GET", "/gmail/v1/users/me/profile") => (200, json!({"emailAddress": "Ich@Gmail.com"}).to_string()),
            _ => (404, "{}".into()),
        });
        let g = Google::new(Endpoints::mock(&base), Arc::new(MemStore::default()));
        assert!(connect(&g, &|_| Ok(()), Duration::from_secs(1)).is_err(), "ohne Client-Daten");
        g.set_client("1-x.apps.googleusercontent.com", "s").unwrap();
        // „Browser“: folgt der Weiterleitung wie Google es täte
        let browser = |url: &str| -> AppResult<()> {
            let u = url::Url::parse(url).unwrap();
            let q: std::collections::HashMap<String, String> = u.query_pairs().into_owned().collect();
            assert!(u.as_str().starts_with(&format!("{}/auth?", g.ep.auth.trim_end_matches("/auth"))));
            let target = format!("{}?state={}&code=c0de", q["redirect_uri"], q["state"]);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                // zuerst ein favicon-Abruf, dann die echte Rückleitung
                let fav = target.split('?').next().unwrap().to_string() + "favicon.ico";
                let _ = ureq::get(&fav).call();
                let r = ureq::get(&target).call().unwrap();
                assert!(r.into_string().unwrap().contains("Verbindung hergestellt"));
            });
            Ok(())
        };
        let (email, t) = connect(&g, &browser, Duration::from_secs(10)).unwrap();
        assert_eq!(email, "ich@gmail.com");
        assert_eq!(t.refresh_token, "rt");
        assert!(g.tokens("ich@gmail.com").unwrap().is_some());
        assert!(g.tokens("pending@connect").unwrap().is_none());
        assert_eq!(log.lock().unwrap().len(), 2);
        assert!(!g.is_connecting());
    }

    #[test]
    fn cancel_and_timeout() {
        let g = Google::new(Endpoints::mock("http://127.0.0.1:9"), Arc::new(MemStore::default()));
        g.set_client("1-x.apps.googleusercontent.com", "s").unwrap();
        let e = connect(&g, &|_| Ok(()), Duration::from_millis(300)).unwrap_err().to_string();
        assert!(e.contains("Zeitüberschreitung"), "{e}");
        let g = Arc::new(g);
        let g2 = g.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            g2.cancel_connect.store(true, Ordering::SeqCst);
        });
        assert!(connect(&g, &|_| Ok(()), Duration::from_secs(10)).unwrap_err().to_string().contains("abgebrochen"));
    }
}

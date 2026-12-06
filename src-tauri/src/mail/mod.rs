//! E-Mail-Konten über IMAP/SMTP (Nutzerwunsch 2026-12-05: Hauptkonto bei GMX). GMX/WEB.DE bieten für
//! Fremdprogramme kein OAuth an; Zugang über IMAP (lesend) und SMTP (nur freigegebene Entwürfe) mit dem
//! Kontopasswort bzw. Anwendungspasswort. Feste Anbieter-Vorgaben (keine freien Hosts), TLS Pflicht,
//! Passwort nur im OS-Schlüsselspeicher. Gleiche Regeln wie bei Gmail: eingeschränkte Suche, keine Job-Alerts.

pub mod conn;
pub mod imap;
pub mod smtp;

use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::google::{KeyringStore, MemStore, SecretStore};
use crate::inbox::{self, classify, mime, Incoming, MailSync};
use chrono::{DateTime, Utc};
use conn::Endpoint;
use imap::{atom, string, Arg};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

pub const MAX_PER_SYNC: usize = 200;
const FETCH_BATCH: usize = 20;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Preset {
    pub key: &'static str,
    pub name: &'static str,
    pub imap: (&'static str, u16),
    pub smtp: (&'static str, u16),
    pub domains: &'static [&'static str],
    pub help: &'static str,
}

/// Feste Vorgaben (Hosts laut Anbieter-Hilfeseiten; nicht live geprüft – im Entwicklungscontainer kein Zugriff).
pub const PRESETS: &[Preset] = &[
    Preset {
        key: "gmx",
        name: "GMX",
        imap: ("imap.gmx.net", 993),
        smtp: ("mail.gmx.net", 587),
        domains: &["gmx.de", "gmx.net", "gmx.at", "gmx.ch", "gmx.eu", "gmx.info", "gmx.biz", "gmx.org"],
        help: "GMX Postfach → Einstellungen → POP3/IMAP Abruf → „Zugriff auf dieses Postfach über externe Programme erlauben“. Bei Zwei-Faktor-Anmeldung ein Anwendungspasswort erstellen.",
    },
    Preset {
        key: "gmx_com",
        name: "GMX (gmx.com)",
        imap: ("imap.gmx.com", 993),
        smtp: ("mail.gmx.com", 587),
        domains: &["gmx.com", "gmx.us", "gmx.co.uk", "gmx.fr", "gmx.es"],
        help: "GMX Settings → POP3 & IMAP → enable access. With two-factor authentication use an application-specific password.",
    },
    Preset {
        key: "webde",
        name: "WEB.DE",
        imap: ("imap.web.de", 993),
        smtp: ("smtp.web.de", 587),
        domains: &["web.de"],
        help: "WEB.DE Postfach → Einstellungen → POP3/IMAP Abruf → externen Zugriff erlauben. Bei Zwei-Faktor-Anmeldung ein Anwendungspasswort erstellen.",
    },
];

pub fn preset_for(email: &str) -> Option<&'static Preset> {
    let domain = email.rsplit_once('@')?.1.trim().to_ascii_lowercase();
    PRESETS.iter().find(|p| p.domains.contains(&domain.as_str()))
}

pub fn preset(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.key == key)
}

fn secret_key(email: &str) -> String {
    format!("imap:{}", email.to_ascii_lowercase())
}

fn loopback_env(var: &str) -> Option<SocketAddr> {
    std::env::var(var).ok()?.trim().parse::<SocketAddr>().ok().filter(|a| a.ip().is_loopback())
}

pub struct Mail {
    pub store: Arc<dyn SecretStore>,
    /// Testattrappe (nur Loopback, Klartext): `CAREER_OS_IMAP_MOCK` / `CAREER_OS_SMTP_MOCK`
    pub imap_mock: Option<SocketAddr>,
    pub smtp_mock: Option<SocketAddr>,
    sync_lock: Mutex<()>,
}

impl Default for Mail {
    fn default() -> Self {
        let (imap_mock, smtp_mock) = (loopback_env("CAREER_OS_IMAP_MOCK"), loopback_env("CAREER_OS_SMTP_MOCK"));
        let store: Arc<dyn SecretStore> = if imap_mock.is_some() { Arc::new(MemStore::default()) } else { Arc::new(KeyringStore) };
        Self::new(store, imap_mock, smtp_mock)
    }
}

impl Mail {
    pub fn new(store: Arc<dyn SecretStore>, imap_mock: Option<SocketAddr>, smtp_mock: Option<SocketAddr>) -> Self {
        Self { store, imap_mock, smtp_mock, sync_lock: Mutex::new(()) }
    }

    pub fn is_mock(&self) -> bool {
        self.imap_mock.is_some()
    }

    fn imap_ep(&self, p: &Preset) -> Endpoint {
        self.imap_mock.map(Endpoint::Plain).unwrap_or(Endpoint::Tls { host: p.imap.0, port: p.imap.1 })
    }

    fn smtp_ep(&self, p: &Preset) -> Endpoint {
        self.smtp_mock.map(Endpoint::Plain).unwrap_or(Endpoint::StartTls { host: p.smtp.0, port: p.smtp.1 })
    }

    fn session(&self, p: &Preset, email: &str, pass: &str) -> AppResult<imap::Imap> {
        let mut c = imap::Imap::connect(&self.imap_ep(p))?;
        c.login(email, pass)?;
        Ok(c)
    }

    /// Verbindung prüfen (Anmeldung + Posteingang schreibgeschützt öffnen), dann Passwort sicher ablegen.
    pub fn connect(&self, db: &Db, email: &str, password: &str) -> AppResult<Value> {
        let email = email.trim().to_ascii_lowercase();
        if email.len() > 200 || email.contains(char::is_whitespace) || email.matches('@').count() != 1 {
            return Err(AppError::Validation("Ungültige E-Mail-Adresse".into()));
        }
        let p = preset_for(&email).ok_or_else(|| AppError::Validation("Unterstützt werden GMX- und WEB.DE-Adressen (feste Servervorgaben). Gmail bitte über „Mit Google verbinden“.".into()))?;
        if password.is_empty() || password.len() > 500 {
            return Err(AppError::Validation("Passwort fehlt".into()));
        }
        let mut s = self.session(p, &email, password)?;
        let mb = s.examine_inbox()?;
        s.logout();
        self.store.set(&secret_key(&email), password)?;
        let c = db.conn();
        c.execute(
            "INSERT INTO mail_accounts (provider, email, preset, status) VALUES ('imap', ?1, ?2, 'connected')
             ON CONFLICT(email) DO UPDATE SET preset = excluded.preset, status = 'connected', last_error = ''",
            params![email, p.key],
        )?;
        let id: i64 = c.query_row("SELECT id FROM mail_accounts WHERE email = ?1", [&email], |r| r.get(0))?;
        Ok(json!({"id": id, "email": email, "provider": p.name, "messages": mb.exists}))
    }

    /// Passwort löschen, Konto entfernen. Abgerufene E-Mails bleiben lokal erhalten.
    pub fn disconnect(&self, db: &Db, id: i64) -> AppResult<()> {
        let email: String = db
            .conn()
            .query_row("SELECT email FROM mail_accounts WHERE id = ?1 AND provider = 'imap'", [id], |r| r.get(0))
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Konto #{id}")))?;
        self.store.delete(&secret_key(&email))?;
        db.conn().execute("DELETE FROM mail_accounts WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn accounts(db: &Db) -> AppResult<Vec<Value>> {
        let conn = db.conn();
        let mut st = conn.prepare("SELECT id, email, preset, status, last_error, last_sync_at, created_at FROM mail_accounts WHERE provider = 'imap' ORDER BY id")?;
        let v = st
            .query_map([], |r| {
                let key: String = r.get(2)?;
                Ok(json!({"id": r.get::<_, i64>(0)?, "email": r.get::<_, String>(1)?, "preset": key, "provider": preset(&key).map(|p| p.name).unwrap_or("IMAP"),
                    "status": r.get::<_, String>(3)?, "last_error": r.get::<_, String>(4)?, "last_sync_at": r.get::<_, Option<String>>(5)?, "created_at": r.get::<_, String>(6)?}))
            })?
            .collect::<Result<_, _>>()?;
        Ok(v)
    }

    /// Eingeschränkte Suche: Bewerbungsbegriffe im Betreff, Firmen (Betreff/Absender), Domains (Absender).
    fn criteria(conn: &rusqlite::Connection, since: chrono::NaiveDate, min_uid: u32) -> AppResult<Vec<Arg>> {
        let (companies, domains) = inbox::query_terms(conn)?;
        let mut keys: Vec<Vec<Arg>> = crate::google::gmail::KEYWORDS.iter().map(|k| vec![atom("SUBJECT"), string(k.trim_matches('"'))]).collect();
        for c in companies.iter().filter(|c| c.chars().count() >= 3).take(20) {
            keys.push(vec![atom("SUBJECT"), string(c)]);
            keys.push(vec![atom("FROM"), string(c)]);
        }
        for d in domains.iter().filter(|d| d.contains('.') && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).take(20) {
            keys.push(vec![atom("FROM"), string(d)]);
        }
        let mut v = vec![atom("UID"), atom(&format!("{}:*", min_uid.max(1))), atom("SINCE"), atom(&imap::imap_date(since))];
        v.extend(imap::or_keys(&keys));
        Ok(v)
    }

    fn sync_account(&self, db: &Db, id: i64, email: &str, preset_key: &str, trigger: &str) -> AppResult<MailSync> {
        let run = inbox::run_start(&db.conn(), Some(id), "mail", trigger)?;
        let auto = crate::discovery::runner::setting(db, inbox::SETTING_AUTO_STATUS) == "1";
        let res = (|| -> AppResult<MailSync> {
            let p = preset(preset_key).ok_or_else(|| AppError::Internal("Unbekannte Anbieter-Vorgabe".into()))?;
            let pass = self.store.get(&secret_key(email))?.ok_or_else(|| AppError::Validation("Passwort nicht gespeichert – Konto bitte neu verbinden".into()))?;
            let (validity, last_uid, last_sync): (Option<u32>, u32, Option<String>) =
                db.conn().query_row("SELECT imap_uidvalidity, imap_last_uid, last_sync_at FROM mail_accounts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let mut s = self.session(p, email, &pass)?;
            let mb = s.examine_inbox()?;
            // UIDVALIDITY geändert ⇒ UIDs ungültig; Dubletten verhindert die Message-ID-Prüfung in `store`
            let min_uid = if validity == Some(mb.uidvalidity) { last_uid + 1 } else { 1 };
            let since = last_sync
                .and_then(|l| DateTime::parse_from_rfc3339(&l).ok())
                .map(|d| d.with_timezone(&Utc) - chrono::Duration::days(1))
                .unwrap_or_else(|| Utc::now() - chrono::Duration::days(30))
                .date_naive();
            let crit = Self::criteria(&db.conn(), since, min_uid)?;
            let mut uids: Vec<u32> = s.uid_search(&crit)?.into_iter().filter(|u| *u >= min_uid).collect();
            if uids.len() > MAX_PER_SYNC {
                uids = uids.split_off(uids.len() - MAX_PER_SYNC); // neueste
            }
            let mut out = MailSync { fetched: uids.len(), run_id: run, ..Default::default() };
            let mut max_uid = last_uid.max(min_uid.saturating_sub(1));
            for chunk in uids.chunks(FETCH_BATCH) {
                for f in s.uid_fetch(chunk)? {
                    max_uid = max_uid.max(f.uid);
                    if f.raw.is_empty() {
                        continue;
                    }
                    let parsed = mime::parse_eml(&f.raw);
                    // Job-Alerts werden nicht übernommen (Nutzerentscheidung)
                    if classify::classify(&parsed.from_addr, &parsed.subject, &parsed.text).category == "job_alert" {
                        continue;
                    }
                    let received = f.internal_date.or(parsed.date).unwrap_or_else(Utc::now);
                    let inc = Incoming { source: "imap", account_id: Some(id), external_id: format!("{}:{}", mb.uidvalidity, f.uid), thread_id: String::new(), parsed, received_at: received };
                    if let Some(st) = inbox::store(&mut db.conn(), inc, auto)? {
                        out.new += 1;
                        if st.auto_status.is_some() {
                            out.auto_status += 1;
                        }
                    }
                }
            }
            s.logout();
            db.conn().execute("UPDATE mail_accounts SET imap_uidvalidity = ?2, imap_last_uid = ?3 WHERE id = ?1", params![id, mb.uidvalidity, max_uid])?;
            Ok(out)
        })();
        let c = db.conn();
        match &res {
            Ok(s) => {
                c.execute("UPDATE mail_accounts SET last_sync_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), status = 'connected', last_error = '' WHERE id = ?1", [id])?;
                inbox::run_finish(&c, run, true, s.fetched, s.new, &if s.auto_status > 0 { format!("{} Status automatisch gesetzt", s.auto_status) } else { String::new() })?;
            }
            Err(e) => {
                c.execute("UPDATE mail_accounts SET status = 'error', last_error = ?2 WHERE id = ?1", params![id, e.to_string()])?;
                inbox::run_finish(&c, run, false, 0, 0, &e.to_string())?;
            }
        }
        res
    }

    /// Alle IMAP-Konten nacheinander abgleichen. `None`, wenn keines verbunden ist.
    pub fn sync_all(&self, db: &Db, trigger: &str) -> AppResult<Option<MailSync>> {
        let _lock = self.sync_lock.try_lock().map_err(|_| AppError::Validation("Ein Abgleich läuft bereits".into()))?;
        let accounts: Vec<(i64, String, String)> = {
            let conn = db.conn();
            let mut st = conn.prepare("SELECT id, email, preset FROM mail_accounts WHERE provider = 'imap' ORDER BY id")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
            v
        };
        if accounts.is_empty() {
            return Ok(None);
        }
        let mut total = MailSync::default();
        for (id, email, preset) in accounts {
            match self.sync_account(db, id, &email, &preset, trigger) {
                Ok(s) => {
                    total.fetched += s.fetched;
                    total.new += s.new;
                    total.auto_status += s.auto_status;
                    total.run_id = s.run_id;
                }
                Err(e) => total.errors.push(format!("{email}: {e}")),
            }
        }
        Ok(Some(total))
    }

    /// Versand einer fertigen Nachricht über SMTP des Kontos (Aufruf nur aus `inbox::send_draft`).
    pub fn send(&self, db: &Db, account_id: i64, to: &str, subject: &str, body: &str, in_reply_to: &str) -> AppResult<()> {
        let (email, preset_key): (String, String) = db
            .conn()
            .query_row("SELECT email, preset FROM mail_accounts WHERE id = ?1 AND provider = 'imap'", [account_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Konto #{account_id}")))?;
        let p = preset(&preset_key).ok_or_else(|| AppError::Internal("Unbekannte Anbieter-Vorgabe".into()))?;
        let pass = self.store.get(&secret_key(&email))?.ok_or_else(|| AppError::Validation("Passwort nicht gespeichert – Konto bitte neu verbinden".into()))?;
        let mime = crate::google::gmail::build_mime(&crate::google::gmail::Outgoing { from: &email, to, subject, body, in_reply_to })?;
        let domain = email.rsplit('@').next().unwrap_or("localhost");
        let mut rnd = [0u8; 12];
        getrandom::getrandom(&mut rnd).map_err(|e| AppError::Internal(e.to_string()))?;
        let mid: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
        let message = format!("Date: {}\r\nMessage-ID: <{mid}.careeros@{domain}>\r\n{mime}", chrono::Local::now().to_rfc2822());
        smtp::send(&self.smtp_ep(p), &email, &pass, &email, to.trim(), &message)
    }
}

#[cfg(test)]
pub mod mock {
    //! Testattrappe für IMAP und SMTP (Klartext, Loopback): feste Nachrichten, protokolliert Befehle.
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{SocketAddr, TcpListener};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    pub struct Log {
        pub imap: Vec<String>,
        pub smtp_data: Vec<String>,
        pub smtp_cmds: Vec<String>,
    }

    pub fn messages() -> Vec<(u32, String)> {
        vec![
            (11, "From: Frau Personal <hr@muster.de>\r\nSubject: Einladung zum Vorstellungsgespr\u{e4}ch\r\nDate: Tue, 01 Dec 2026 09:15:00 +0100\r\nMessage-ID: <imap1@muster.de>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nGuten Tag,\r\nwir laden Sie am 10.12.2026 um 14:00 Uhr ein.\r\n".into()),
            (12, "From: Indeed <alert@indeed.com>\r\nSubject: 12 neue Jobs f\u{fc}r Data Analyst\r\nDate: Tue, 01 Dec 2026 08:00:00 +0100\r\nMessage-ID: <alert1@indeed.com>\r\n\r\nNeue Jobs: https://de.indeed.com/viewjob?jk=abc\r\n".into()),
            (13, "From: Beispiel AG <jobs@beispiel-ag.de>\r\nSubject: Ihre Bewerbung als Controller\r\nDate: Wed, 02 Dec 2026 11:00:00 +0100\r\nMessage-ID: <imap3@beispiel-ag.de>\r\n\r\nLeider m\u{fc}ssen wir Ihnen absagen.\r\n".into()),
        ]
    }

    pub fn serve(password: &'static str) -> (SocketAddr, SocketAddr, Arc<Mutex<Log>>) {
        let log = Arc::new(Mutex::new(Log::default()));
        let il = TcpListener::bind("127.0.0.1:0").unwrap();
        let sl = TcpListener::bind("127.0.0.1:0").unwrap();
        let (ia, sa) = (il.local_addr().unwrap(), sl.local_addr().unwrap());
        let l1 = log.clone();
        std::thread::spawn(move || {
            for s in il.incoming().flatten() {
                let log = l1.clone();
                std::thread::spawn(move || {
                    let mut w = s.try_clone().unwrap();
                    let mut r = BufReader::new(s);
                    w.write_all(b"* OK Testattrappe bereit\r\n").unwrap();
                    let mut auth_tag: Option<String> = None;
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        if let Some(tag) = auth_tag.take() {
                            use base64::Engine;
                            let dec = base64::engine::general_purpose::STANDARD.decode(line.trim()).unwrap_or_default();
                            let ok = dec.ends_with(password.as_bytes());
                            let _ = w.write_all(if ok { format!("{tag} OK Angemeldet\r\n") } else { format!("{tag} NO [AUTHENTICATIONFAILED] Ungültige Zugangsdaten\r\n") }.as_bytes());
                            continue;
                        }
                        // Literale einlesen
                        let mut full = line.clone();
                        while let Some(n) = full.trim_end().strip_suffix('}').and_then(|x| x.rsplit_once('{')).and_then(|(_, n)| n.parse::<usize>().ok()) {
                            w.write_all(b"+ weiter\r\n").unwrap();
                            let mut buf = vec![0u8; n];
                            r.read_exact(&mut buf).unwrap();
                            let mut rest = String::new();
                            r.read_line(&mut rest).unwrap();
                            full = format!("{}\"{}\"{}", full.trim_end().rsplit_once('{').unwrap().0, String::from_utf8_lossy(&buf), rest);
                        }
                        let full = full.trim_end().to_string();
                        log.lock().unwrap().imap.push(full.clone());
                        let (tag, cmd) = full.split_once(' ').unwrap_or((&full, ""));
                        let up = cmd.to_uppercase();
                        if up.starts_with("AUTHENTICATE PLAIN") {
                            auth_tag = Some(tag.to_string());
                            w.write_all(b"+ \r\n").unwrap();
                        } else if up.starts_with("EXAMINE") {
                            w.write_all(format!("* 3 EXISTS\r\n* OK [UIDVALIDITY 777] ok\r\n* OK [UIDNEXT 14] ok\r\n{tag} OK [READ-ONLY] EXAMINE fertig\r\n").as_bytes()).unwrap();
                        } else if up.starts_with("UID SEARCH") {
                            w.write_all(format!("* SEARCH 11 12 13\r\n{tag} OK SEARCH fertig\r\n").as_bytes()).unwrap();
                        } else if up.starts_with("UID FETCH") {
                            let set = cmd.split_whitespace().nth(2).unwrap_or("");
                            for (i, (uid, m)) in messages().into_iter().enumerate() {
                                if set.split(',').any(|u| u == uid.to_string()) {
                                    w.write_all(format!("* {} FETCH (UID {uid} INTERNALDATE \"01-Dec-2026 09:15:00 +0100\" BODY[]<0> {{{}}}\r\n", i + 1, m.len()).as_bytes()).unwrap();
                                    w.write_all(m.as_bytes()).unwrap();
                                    w.write_all(b")\r\n").unwrap();
                                }
                            }
                            w.write_all(format!("{tag} OK FETCH fertig\r\n").as_bytes()).unwrap();
                        } else if up.starts_with("LOGOUT") {
                            let _ = w.write_all(format!("* BYE\r\n{tag} OK tschuess\r\n").as_bytes());
                            return;
                        } else {
                            w.write_all(format!("{tag} BAD unbekannt\r\n").as_bytes()).unwrap();
                        }
                    }
                });
            }
        });
        let l2 = log.clone();
        std::thread::spawn(move || {
            for s in sl.incoming().flatten() {
                let log = l2.clone();
                std::thread::spawn(move || {
                    let mut w = s.try_clone().unwrap();
                    let mut r = BufReader::new(s);
                    w.write_all(b"220 attrappe ESMTP\r\n").unwrap();
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        let l = line.trim_end().to_string();
                        log.lock().unwrap().smtp_cmds.push(if l.starts_with("AUTH") { "AUTH PLAIN ***".into() } else { l.clone() });
                        let up = l.to_uppercase();
                        if up.starts_with("EHLO") {
                            w.write_all(b"250-attrappe\r\n250 AUTH PLAIN\r\n").unwrap();
                        } else if up.starts_with("AUTH") {
                            w.write_all(b"235 ok\r\n").unwrap();
                        } else if up.starts_with("MAIL") || up.starts_with("RCPT") {
                            w.write_all(b"250 ok\r\n").unwrap();
                        } else if up == "DATA" {
                            w.write_all(b"354 los\r\n").unwrap();
                            let mut data = String::new();
                            loop {
                                let mut dl = String::new();
                                r.read_line(&mut dl).unwrap();
                                if dl == ".\r\n" {
                                    break;
                                }
                                data.push_str(&dl);
                            }
                            log.lock().unwrap().smtp_data.push(data);
                            w.write_all(b"250 angenommen\r\n").unwrap();
                        } else if up == "QUIT" {
                            let _ = w.write_all(b"221 tschuess\r\n");
                            return;
                        } else {
                            w.write_all(b"500 ?\r\n").unwrap();
                        }
                    }
                });
            }
        });
        (ia, sa, log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(db: &Db) {
        db.conn()
            .execute_batch(
                "INSERT INTO companies (name, website) VALUES ('Muster GmbH', 'https://www.muster.de');
                 INSERT INTO companies (name) VALUES ('Beispiel AG');
                 INSERT INTO applications (company_id, position, status, contact_email) VALUES (1, 'Data Analyst', 'applied', 'hr@muster.de');
                 INSERT INTO applications (company_id, position, status) VALUES (2, 'Controller', 'applied');",
            )
            .unwrap();
    }

    #[test]
    fn presets_by_domain() {
        assert_eq!(preset_for("Erika@GMX.de").unwrap().imap, ("imap.gmx.net", 993));
        assert_eq!(preset_for("x@gmx.com").unwrap().key, "gmx_com");
        assert_eq!(preset_for("x@web.de").unwrap().smtp, ("smtp.web.de", 587));
        assert!(preset_for("x@gmail.com").is_none() && preset_for("x@gmx.de.evil.com").is_none());
    }

    #[test]
    fn connect_sync_send_against_mock() {
        let (ia, sa, log) = mock::serve("geheim\"\\äö");
        let mail = Mail::new(Arc::new(MemStore::default()), Some(ia), Some(sa));
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        // falsches Passwort → verständlicher Fehler, nichts gespeichert
        let err = mail.connect(&db, "erika@gmx.de", "falsch").unwrap_err().to_string();
        assert!(err.contains("POP3/IMAP"), "{err}");
        assert!(Mail::accounts(&db).unwrap().is_empty());
        assert!(mail.connect(&db, "erika@gmail.com", "x").is_err(), "nur feste Vorgaben");
        // Sonderzeichen im Passwort (SASL PLAIN)
        let acc = mail.connect(&db, "Erika@GMX.de", "geheim\"\\äö").unwrap();
        assert_eq!(acc["email"], "erika@gmx.de");
        assert_eq!(mail.store.get("imap:erika@gmx.de").unwrap().as_deref(), Some("geheim\"\\äö"));
        let id = acc["id"].as_i64().unwrap();

        let r = mail.sync_all(&db, "manual").unwrap().unwrap();
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!((r.fetched, r.new), (3, 2), "Job-Alert wird nicht übernommen");
        let cmds = log.lock().unwrap().imap.clone();
        assert!(cmds.iter().any(|c| c.contains("EXAMINE INBOX")), "nur schreibgeschützt");
        assert!(!cmds.iter().any(|c| c.contains(" SELECT ") || c.contains("STORE") || c.contains("EXPUNGE")));
        let search = cmds.iter().find(|c| c.contains("UID SEARCH")).unwrap();
        assert!(search.contains("CHARSET UTF-8") && search.contains("SINCE") && search.contains("\"muster.de\"") && search.contains("\"Beispiel AG\""), "{search}");
        assert!(cmds.iter().any(|c| c.contains("BODY.PEEK[]")));
        let (cat, app): (String, Option<i64>) = db.conn().query_row("SELECT category, application_id FROM emails WHERE message_id = '<imap1@muster.de>'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((cat.as_str(), app), ("invitation", Some(1)));
        let (validity, last): (i64, i64) = db.conn().query_row("SELECT imap_uidvalidity, imap_last_uid FROM mail_accounts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((validity, last), (777, 13));
        // zweiter Abruf: nur UIDs > 13 → nichts Neues
        let r2 = mail.sync_all(&db, "auto").unwrap().unwrap();
        assert_eq!(r2.new, 0);
        assert!(log.lock().unwrap().imap.iter().filter(|c| c.contains("UID SEARCH")).nth(1).unwrap().contains("UID 14:*"));

        // Versand über SMTP
        mail.send(&db, id, "hr@muster.de", "Re: Einladung", "Guten Tag,\n.\nbis bald", "<imap1@muster.de>").unwrap();
        let l = log.lock().unwrap();
        assert!(l.smtp_cmds.contains(&"MAIL FROM:<erika@gmx.de>".to_string()) && l.smtp_cmds.contains(&"RCPT TO:<hr@muster.de>".to_string()));
        let data = &l.smtp_data[0];
        assert!(data.contains("From: erika@gmx.de") && data.contains("In-Reply-To: <imap1@muster.de>") && data.contains("Message-ID: <") && data.contains("Date: "));
        drop(l);

        mail.disconnect(&db, id).unwrap();
        assert!(mail.store.get("imap:erika@gmx.de").unwrap().is_none());
        let n: i64 = db.conn().query_row("SELECT COUNT(*) FROM emails", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "lokale E-Mails bleiben");
    }
}

//! Schlanker IMAP4rev1-Client – nur das, was CAREER OS braucht, und nur lesend:
//! AUTHENTICATE PLAIN, EXAMINE INBOX (schreibgeschützt), UID SEARCH, UID FETCH BODY.PEEK[] (setzt kein
//! „gelesen“), LOGOUT. Zeichenketten mit Sonderzeichen werden als Literal gesendet (keine Befehlsinjektion).

use super::conn::{self, Endpoint, Stream};
use crate::error::{AppError, AppResult};
use base64::Engine;
use std::io::BufReader;

/// Obergrenze je Antwort (Literal) – größere Nachrichten werden per Teilabruf gekürzt.
const MAX_LITERAL: usize = 3 * 1024 * 1024;
/// Teilabruf je Nachricht (Text + Anhang-Kopfzeilen genügen; Anhänge werden nicht gespeichert)
pub const PARTIAL: usize = 1_500_000;

#[derive(Clone, Debug)]
pub enum Arg {
    Atom(String),
    Str(String),
}

pub fn atom(s: &str) -> Arg {
    Arg::Atom(s.to_string())
}

pub fn string(s: &str) -> Arg {
    Arg::Str(s.to_string())
}

/// Eine Antwortzeile samt eingebetteter Literale.
#[derive(Debug, Default)]
pub struct Item {
    pub text: String,
    pub literals: Vec<Vec<u8>>,
}

pub struct Imap {
    r: BufReader<Box<dyn Stream>>,
    tag: u32,
}

#[derive(Debug, Default, Clone)]
pub struct Mailbox {
    pub uidvalidity: u32,
    pub uidnext: u32,
    pub exists: u32,
}

#[derive(Debug, Default)]
pub struct Fetched {
    pub uid: u32,
    pub internal_date: Option<chrono::DateTime<chrono::Utc>>,
    pub raw: Vec<u8>,
}

fn quoted_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 200 && s.bytes().all(|b| (0x20..0x7f).contains(&b) && b != b'"' && b != b'\\')
}

impl Imap {
    pub fn connect(ep: &Endpoint) -> AppResult<Self> {
        let mut c = Self { r: BufReader::new(conn::open(ep)?), tag: 0 };
        let greet = c.read_item()?;
        if !(greet.text.starts_with("* OK") || greet.text.starts_with("* PREAUTH")) {
            return Err(AppError::Internal(format!("IMAP-Server antwortet unerwartet: {}", greet.text.chars().take(120).collect::<String>())));
        }
        Ok(c)
    }

    /// Liest eine vollständige Antwort inkl. Literale `{n}`.
    fn read_item(&mut self) -> AppResult<Item> {
        let lit = regex::Regex::new(r"\{(\d+)\}\r?\n$").unwrap();
        let mut item = Item::default();
        let mut total = 0usize;
        loop {
            let line = conn::read_line(&mut self.r)?;
            let s = String::from_utf8_lossy(&line).to_string();
            match lit.captures(&s) {
                Some(c) => {
                    let n: usize = c[1].parse().map_err(|_| AppError::Internal("Ungültiges Literal".into()))?;
                    total += n;
                    if total > MAX_LITERAL {
                        return Err(AppError::Internal("IMAP-Antwort zu groß".into()));
                    }
                    item.text.push_str(&s[..c.get(0).unwrap().start()]);
                    item.text.push_str("{}");
                    item.literals.push(conn::read_exact(&mut self.r, n)?);
                }
                None => {
                    item.text.push_str(s.trim_end_matches(['\r', '\n']));
                    return Ok(item);
                }
            }
        }
    }

    fn next_tag(&mut self) -> String {
        self.tag += 1;
        format!("c{}", self.tag)
    }

    /// Sendet einen Befehl (Literale mit Fortsetzungsanforderung) und sammelt die ungetaggten Antworten.
    pub fn command(&mut self, args: &[Arg]) -> AppResult<Vec<Item>> {
        let tag = self.next_tag();
        let mut pending = tag.clone();
        for a in args {
            match a {
                Arg::Atom(s) => {
                    if s.is_empty() || s.bytes().any(|b| b < 0x20 || b == 0x7f) {
                        return Err(AppError::Internal("Ungültiges IMAP-Atom".into()));
                    }
                    pending.push(' ');
                    pending.push_str(s);
                }
                Arg::Str(s) if quoted_ok(s) => {
                    pending.push_str(&format!(" \"{s}\""));
                }
                Arg::Str(s) => {
                    pending.push_str(&format!(" {{{}}}\r\n", s.len()));
                    conn::write_all(&mut self.r, pending.as_bytes())?;
                    let cont = self.read_item()?;
                    if !cont.text.starts_with('+') {
                        return Err(AppError::Internal(format!("IMAP: {}", cont.text.chars().take(160).collect::<String>())));
                    }
                    pending = String::new();
                    conn::write_all(&mut self.r, s.as_bytes())?;
                }
            }
        }
        pending.push_str("\r\n");
        conn::write_all(&mut self.r, pending.as_bytes())?;
        self.collect(&tag)
    }

    fn collect(&mut self, tag: &str) -> AppResult<Vec<Item>> {
        let mut out = Vec::new();
        loop {
            let it = self.read_item()?;
            if let Some(rest) = it.text.strip_prefix(&format!("{tag} ")) {
                if rest.starts_with("OK") {
                    return Ok(out);
                }
                return Err(AppError::Internal(format!("IMAP: {}", rest.chars().take(200).collect::<String>())));
            }
            out.push(it);
        }
    }

    /// Anmeldung per SASL PLAIN (UTF-8-fähig; Passwort verlässt die Verbindung nur TLS-verschlüsselt).
    pub fn login(&mut self, user: &str, pass: &str) -> AppResult<()> {
        let tag = self.next_tag();
        conn::write_all(&mut self.r, format!("{tag} AUTHENTICATE PLAIN\r\n").as_bytes())?;
        let cont = self.read_item()?;
        if !cont.text.starts_with('+') {
            return Err(AppError::Validation(format!("Anmeldung nicht möglich: {}", cont.text.chars().take(160).collect::<String>())));
        }
        let token = base64::engine::general_purpose::STANDARD.encode(format!("\0{user}\0{pass}"));
        conn::write_all(&mut self.r, format!("{token}\r\n").as_bytes())?;
        self.collect(&tag).map(|_| ()).map_err(|e| {
            AppError::Validation(format!(
                "Anmeldung fehlgeschlagen – Passwort prüfen und in den GMX-/WEB.DE-Einstellungen „POP3/IMAP Abruf“ erlauben (bei Zwei-Faktor-Anmeldung ein Anwendungspasswort nutzen). Server: {}",
                e.to_string().trim_start_matches("IMAP: ")
            ))
        })
    }

    /// Posteingang schreibgeschützt öffnen.
    pub fn examine_inbox(&mut self) -> AppResult<Mailbox> {
        let items = self.command(&[atom("EXAMINE"), atom("INBOX")])?;
        let mut m = Mailbox::default();
        let exists_re = regex::Regex::new(r"^\* (\d+) EXISTS").unwrap();
        let num = |t: &str, key: &str| regex::Regex::new(&format!(r"\[{key} (\d+)\]")).unwrap().captures(t).and_then(|c| c[1].parse().ok());
        for it in &items {
            if let Some(v) = num(&it.text, "UIDVALIDITY") {
                m.uidvalidity = v;
            }
            if let Some(v) = num(&it.text, "UIDNEXT") {
                m.uidnext = v;
            }
            if let Some(c) = exists_re.captures(&it.text) {
                m.exists = c[1].parse().unwrap_or(0);
            }
        }
        Ok(m)
    }

    pub fn uid_search(&mut self, criteria: &[Arg]) -> AppResult<Vec<u32>> {
        let utf8 = criteria.iter().any(|a| matches!(a, Arg::Str(s) if !s.is_ascii()));
        let mut args = vec![atom("UID"), atom("SEARCH")];
        if utf8 {
            args.extend([atom("CHARSET"), atom("UTF-8")]);
        }
        args.extend_from_slice(criteria);
        let items = self.command(&args)?;
        let mut out = Vec::new();
        for it in items {
            if let Some(rest) = it.text.strip_prefix("* SEARCH") {
                out.extend(rest.split_whitespace().filter_map(|n| n.parse::<u32>().ok()));
            }
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// Nachrichten ohne „gelesen“-Markierung abrufen (BODY.PEEK, gekürzt auf [`PARTIAL`] Bytes).
    pub fn uid_fetch(&mut self, uids: &[u32]) -> AppResult<Vec<Fetched>> {
        if uids.is_empty() {
            return Ok(vec![]);
        }
        let set = uids.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let items = self.command(&[atom("UID"), atom("FETCH"), atom(&set), atom(&format!("(UID INTERNALDATE BODY.PEEK[]<0.{PARTIAL}>)"))])?;
        let uid_re = regex::Regex::new(r"UID (\d+)").unwrap();
        let date_re = regex::Regex::new(r#"INTERNALDATE "([^"]+)""#).unwrap();
        let mut out = Vec::new();
        for mut it in items {
            if !it.text.contains(" FETCH ") {
                continue;
            }
            let Some(uid) = uid_re.captures(&it.text).and_then(|c| c[1].parse().ok()) else { continue };
            let internal_date = date_re.captures(&it.text).and_then(|c| chrono::DateTime::parse_from_str(c[1].trim(), "%d-%b-%Y %H:%M:%S %z").ok()).map(|d| d.with_timezone(&chrono::Utc));
            let raw = if it.literals.is_empty() { Vec::new() } else { it.literals.swap_remove(0) };
            out.push(Fetched { uid, internal_date, raw });
        }
        Ok(out)
    }

    pub fn logout(mut self) {
        let _ = self.command(&[atom("LOGOUT")]);
    }
}

/// `OR a OR b OR c d` – IMAP-ODER in Präfixschreibweise (ohne Klammern).
pub fn or_keys(keys: &[Vec<Arg>]) -> Vec<Arg> {
    match keys {
        [] => vec![],
        [k] => k.clone(),
        [k, rest @ ..] => {
            let mut v = vec![atom("OR")];
            v.extend(k.iter().cloned());
            v.extend(or_keys(rest));
            v
        }
    }
}

/// IMAP-Datum (`05-Dec-2026`) – Monatsnamen englisch, unabhängig von der Systemsprache.
pub fn imap_date(d: chrono::NaiveDate) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    use chrono::Datelike;
    format!("{:02}-{}-{}", d.day(), M[d.month0() as usize], d.year())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn or_and_date() {
        let k = |s: &str| vec![atom("SUBJECT"), string(s)];
        let v = or_keys(&[k("a"), k("b"), k("c")]);
        let s: Vec<String> = v.iter().map(|a| match a { Arg::Atom(x) | Arg::Str(x) => x.clone() }).collect();
        assert_eq!(s.join(" "), "OR SUBJECT a OR SUBJECT b SUBJECT c");
        assert_eq!(imap_date(chrono::NaiveDate::from_ymd_opt(2026, 3, 5).unwrap()), "05-Mar-2026");
        assert!(quoted_ok("bewerbung") && !quoted_ok("a\"b") && !quoted_ok("gespräch") && !quoted_ok("x\r\nc2 DELETE"));
    }
}

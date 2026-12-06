//! Gmail-API: eingeschränkte Suche (Datensparsamkeit), Abruf einzelner Nachrichten, Versand.

use super::Google;
use crate::error::{validation, AppResult};
use base64::Engine;
use serde_json::{json, Value};

pub const MAX_PER_SYNC: usize = 200;

/// Stichwörter, die auf Bewerbungs-Korrespondenz hindeuten. Job-Alerts werden bewusst nicht gesucht.
pub const KEYWORDS: &[&str] = &[
    "bewerbung", "\"ihre bewerbung\"", "\"deine bewerbung\"", "vorstellungsgespräch", "bewerbungsgespräch", "einladung", "absage", "eingangsbestätigung", "kennenlernen",
    "application", "\"your application\"", "interview", "\"thank you for applying\"", "\"job offer\"", "recruiting", "talent",
];

fn quote(s: &str) -> Option<String> {
    let clean: String = s.chars().filter(|c| c.is_alphanumeric() || " .&-".contains(*c)).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    (clean.chars().count() >= 3).then(|| format!("\"{clean}\""))
}

/// Baut die Gmail-Suchabfrage: Zeitraum + (Stichwörter ODER Firmen ODER bekannte Absender-Domains).
pub fn build_query(after_unix: Option<i64>, companies: &[String], domains: &[String]) -> String {
    let mut or: Vec<String> = KEYWORDS.iter().map(|s| s.to_string()).collect();
    or.extend(companies.iter().take(40).filter_map(|c| quote(c)));
    or.extend(domains.iter().take(40).filter(|d| d.contains('.') && d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).map(|d| format!("from:{d}")));
    let time = match after_unix {
        Some(t) => format!("after:{t}"),
        None => "newer_than:30d".into(),
    };
    format!("{time} -in:sent -in:chats -in:drafts -category:promotions -category:social {{{}}}", or.join(" "))
}

pub fn list_ids(g: &Google, email: &str, query: &str, max: usize) -> AppResult<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut page: Option<String> = None;
    loop {
        let mut u = url::Url::parse(&format!("{}/messages", g.ep.gmail)).expect("feste Adresse");
        u.query_pairs_mut().append_pair("q", query).append_pair("maxResults", &max.min(100).to_string());
        if let Some(p) = &page {
            u.query_pairs_mut().append_pair("pageToken", p);
        }
        let v = g.api(email, "GET", u.as_str(), None)?;
        for m in v["messages"].as_array().into_iter().flatten() {
            if let (Some(id), Some(t)) = (m["id"].as_str(), m["threadId"].as_str()) {
                out.push((id.to_string(), t.to_string()));
            }
        }
        page = v["nextPageToken"].as_str().map(String::from);
        if page.is_none() || out.len() >= max {
            break;
        }
    }
    out.truncate(max);
    Ok(out)
}

pub fn get_message(g: &Google, email: &str, id: &str) -> AppResult<Value> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return validation("Ungültige Nachrichten-ID");
    }
    g.api(email, "GET", &format!("{}/messages/{id}?format=full", g.ep.gmail), None)
}

fn encode_header(s: &str) -> String {
    if s.is_ascii() {
        s.to_string()
    } else {
        format!("=?UTF-8?B?{}?=", base64::engine::general_purpose::STANDARD.encode(s.as_bytes()))
    }
}

pub fn valid_address(a: &str) -> bool {
    let re = regex::Regex::new(r"^[A-Za-z0-9._%+'-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}$").unwrap();
    a.len() <= 254 && re.is_match(a)
}

pub struct Outgoing<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    pub in_reply_to: &'a str,
}

/// RFC-5322-Nachricht (UTF-8, base64). Kopfzeilen-Injektion ist ausgeschlossen.
pub fn build_mime(m: &Outgoing) -> AppResult<String> {
    if !valid_address(m.to) {
        return validation("Empfängeradresse ist ungültig");
    }
    if [m.subject, m.in_reply_to, m.from].iter().any(|s| s.contains(['\r', '\n'])) {
        return validation("Ungültige Zeichen im Betreff");
    }
    if m.body.trim().is_empty() {
        return validation("Nachricht ist leer");
    }
    let body_b64 = base64::engine::general_purpose::STANDARD.encode(m.body.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    let wrapped: Vec<&str> = body_b64.as_bytes().chunks(76).map(|c| std::str::from_utf8(c).unwrap()).collect();
    let mut h = String::new();
    if !m.from.is_empty() {
        h.push_str(&format!("From: {}\r\n", m.from));
    }
    h.push_str(&format!("To: {}\r\nSubject: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n", m.to, encode_header(m.subject)));
    if !m.in_reply_to.is_empty() {
        h.push_str(&format!("In-Reply-To: {0}\r\nReferences: {0}\r\n", m.in_reply_to));
    }
    Ok(format!("{h}\r\n{}\r\n", wrapped.join("\r\n")))
}

/// Versendet eine Nachricht (nur nach Freigabe – wird von `inbox::send_draft` geprüft).
pub fn send(g: &Google, email: &str, mime: &str, thread_id: &str) -> AppResult<String> {
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mime.as_bytes());
    let mut body = json!({ "raw": raw });
    if !thread_id.is_empty() {
        body["threadId"] = json!(thread_id);
    }
    let v = g.api(email, "POST", &format!("{}/messages/send", g.ep.gmail), Some(&body))?;
    Ok(v["id"].as_str().unwrap_or("").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::{mock, Endpoints, MemStore, Tokens};
    use std::sync::Arc;

    #[test]
    fn query_is_restricted() {
        let q = build_query(Some(1_800_000_000), &["Muster GmbH".into(), "A\"B) OR x".into(), "X".into()], &["muster.de".into(), "evil) OR (".into()]);
        assert!(q.starts_with("after:1800000000 -in:sent"));
        assert!(q.contains("\"Muster GmbH\"") && q.contains("from:muster.de"));
        assert!(q.contains("\"AB OR x\""), "Sonderzeichen entfernt: {q}");
        assert!(!q.contains("evil") && !q.contains("\"X\""));
        assert!(!q.to_lowercase().contains("job alert"), "Job-Alerts werden nicht abgefragt");
        assert!(build_query(None, &[], &[]).starts_with("newer_than:30d"));
    }

    #[test]
    fn mime_and_injection() {
        let m = build_mime(&Outgoing { from: "", to: "hr@muster.de", subject: "Re: Einladung – Gespräch", body: "Hallo,\nja gern.", in_reply_to: "<abc@muster>" }).unwrap();
        assert!(m.contains("Subject: =?UTF-8?B?"));
        assert!(m.contains("In-Reply-To: <abc@muster>"));
        let back = crate::inbox::mime::parse_eml(m.as_bytes());
        assert_eq!(back.subject, "Re: Einladung – Gespräch");
        assert_eq!(back.text, "Hallo,\nja gern.");
        assert!(build_mime(&Outgoing { from: "", to: "hr@muster.de\r\nBcc: x@y.de", subject: "x", body: "y", in_reply_to: "" }).is_err());
        assert!(build_mime(&Outgoing { from: "", to: "hr@muster.de", subject: "x\r\nBcc: a@b.de", body: "y", in_reply_to: "" }).is_err());
    }

    #[test]
    fn list_get_send_against_mock() {
        let (base, log) = mock::serve(|m, p, body| {
            if m == "GET" && p.starts_with("/gmail/v1/users/me/messages?") {
                if p.contains("pageToken=p2") {
                    (200, json!({"messages": [{"id": "m3", "threadId": "t3"}]}).to_string())
                } else {
                    (200, json!({"messages": [{"id": "m1", "threadId": "t1"}, {"id": "m2", "threadId": "t1"}], "nextPageToken": "p2"}).to_string())
                }
            } else if m == "GET" && p == "/gmail/v1/users/me/messages/m1?format=full" {
                (200, json!({"id": "m1", "threadId": "t1", "internalDate": "1800000000000", "payload": {"mimeType": "text/plain", "headers": [{"name": "Subject", "value": "Hallo"}], "body": {"data": "SGk"}}}).to_string())
            } else if m == "POST" && p == "/gmail/v1/users/me/messages/send" {
                let v: Value = serde_json::from_str(body).unwrap();
                assert_eq!(v["threadId"], "t1");
                assert!(v["raw"].as_str().unwrap().len() > 20);
                (200, json!({"id": "sent1"}).to_string())
            } else {
                (404, "{}".into())
            }
        });
        let g = Google::new(Endpoints::mock(&base), Arc::new(MemStore::default()));
        g.save_tokens("a@b.de", &Tokens { access_token: "t".into(), refresh_token: "r".into(), expires_at: chrono::Utc::now().timestamp() + 3600, scope: String::new() }).unwrap();
        let ids = list_ids(&g, "a@b.de", "after:1 {bewerbung}", 200).unwrap();
        assert_eq!(ids.len(), 3);
        assert_eq!(list_ids(&g, "a@b.de", "x", 2).unwrap().len(), 2);
        let m = get_message(&g, "a@b.de", "m1").unwrap();
        let p = crate::inbox::mime::extract(&crate::inbox::mime::from_gmail_payload(&m["payload"]));
        assert_eq!((p.subject.as_str(), p.text.as_str()), ("Hallo", "Hi"));
        assert!(get_message(&g, "a@b.de", "../x").is_err());
        let mime = build_mime(&Outgoing { from: "", to: "hr@muster.de", subject: "Re: Hallo", body: "Danke", in_reply_to: "" }).unwrap();
        assert_eq!(send(&g, "a@b.de", &mime, "t1").unwrap(), "sent1");
        assert!(log.lock().unwrap().iter().all(|(_, p, _)| p.starts_with("/gmail/")));
    }
}

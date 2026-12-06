//! Minimaler, robuster MIME-Parser (RFC 5322/2045/2047) für .eml-Import und Gmail-Payloads.
//! Ergebnis: Kopfzeilen, Klartext (HTML → Text), Anhänge nur als Metadaten (Name, Typ, Größe).
//! Inhalte gelten als nicht vertrauenswürdig: Keine Ausführung, keine Anzeige als HTML.

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::Serialize;

pub const MAX_RAW: usize = 15 * 1024 * 1024;
const MAX_DEPTH: usize = 8;
const MAX_TEXT: usize = 200_000;

#[derive(Debug, Default, Clone)]
pub struct Part {
    pub headers: Vec<(String, String)>,
    /// dekodierter Inhalt (Transfer-Encoding bereits entfernt)
    pub body: Vec<u8>,
    pub children: Vec<Part>,
}

impl Part {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    fn content_type(&self) -> (String, Vec<(String, String)>) {
        let raw = self.header("content-type").unwrap_or("text/plain");
        let (mime, params) = split_params(raw);
        (if mime.is_empty() { "text/plain".into() } else { mime.to_ascii_lowercase() }, params)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Attachment {
    pub name: String,
    pub mime: String,
    pub size: usize,
}

#[derive(Debug, Default, Clone)]
pub struct Parsed {
    pub from_addr: String,
    pub from_name: String,
    pub to_addr: String,
    pub subject: String,
    pub date: Option<DateTime<Utc>>,
    pub message_id: String,
    pub in_reply_to: String,
    pub text: String,
    /// Roh-HTML (nur zur Linkerkennung bei Job-Alerts, nie zur Anzeige)
    pub html: String,
    pub attachments: Vec<Attachment>,
}

// ----------------------------------------------------------------------------- Kopfzeilen

fn split_params(v: &str) -> (String, Vec<(String, String)>) {
    let mut it = v.split(';');
    let main = it.next().unwrap_or("").trim().to_string();
    let mut params = Vec::new();
    for p in it {
        if let Some((k, val)) = p.split_once('=') {
            let k = k.trim().to_ascii_lowercase();
            let val = val.trim().trim_matches('"').to_string();
            // RFC 2231 (name*=utf-8''…) vereinfacht
            if let Some(base) = k.strip_suffix('*') {
                let dec = val.split_once("''").map(|(_, r)| percent_decode(r)).unwrap_or(val);
                params.push((base.to_string(), dec));
            } else {
                params.push((k, val));
            }
        }
    }
    (main, params)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn param<'a>(p: &'a [(String, String)], k: &str) -> Option<&'a str> {
    p.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
}

/// Zeichensatz → String (UTF-8, ISO-8859-1/15, Windows-1252, ASCII; sonst verlustbehaftet UTF-8).
pub fn decode_charset(bytes: &[u8], charset: &str) -> String {
    let cs = charset.trim().to_ascii_lowercase();
    match cs.as_str() {
        "iso-8859-1" | "latin1" | "iso-8859-15" | "latin-1" | "l1" => bytes.iter().map(|&b| b as char).collect(),
        "windows-1252" | "cp1252" => bytes.iter().map(|&b| cp1252(b)).collect(),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            // häufig falsch deklariert: Latin-1-Fallback, wenn kein gültiges UTF-8
            Err(_) if cs.is_empty() || cs == "us-ascii" => bytes.iter().map(|&b| cp1252(b)).collect(),
            Err(_) => String::from_utf8_lossy(bytes).into_owned(),
        },
    }
}

fn cp1252(b: u8) -> char {
    const T: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    if (0x80..0xa0).contains(&b) {
        T[(b - 0x80) as usize]
    } else {
        b as char
    }
}

/// RFC 2047 Encoded Words (=?charset?B|Q?…?=); Leerraum zwischen zwei Encoded Words entfällt.
pub fn decode_words(s: &str) -> String {
    let re = regex::Regex::new(r"=\?([^?\s]+)\?([bBqQ])\?([^?\s]*)\?=").unwrap();
    let mut out = String::new();
    let mut last = 0;
    let mut prev_was_word = false;
    for c in re.captures_iter(s) {
        let m = c.get(0).unwrap();
        let between = &s[last..m.start()];
        if !(prev_was_word && between.trim().is_empty()) {
            out.push_str(between);
        }
        let charset = c[1].split('*').next().unwrap_or("utf-8");
        let bytes = if c[2].eq_ignore_ascii_case("b") {
            base64::engine::general_purpose::STANDARD.decode(c[3].trim_end_matches('=')).or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(c[3].trim_end_matches('='))).unwrap_or_default()
        } else {
            qp_bytes(&c[3].replace('_', " "))
        };
        out.push_str(&decode_charset(&bytes, charset));
        last = m.end();
        prev_was_word = true;
    }
    out.push_str(&s[last..]);
    out
}

fn qp_bytes(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' {
            if i + 2 < b.len() {
                if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            // weicher Zeilenumbruch
            if b.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            if b.get(i + 1) == Some(&b'\r') && b.get(i + 2) == Some(&b'\n') {
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// „Name <a@b.de>“ / „a@b.de“ → (Name, adresse in Kleinbuchstaben)
pub fn parse_address(v: &str) -> (String, String) {
    let v = decode_words(v);
    // erste Adresse einer Liste
    let first = split_addresses(&v).into_iter().next().unwrap_or_default();
    if let (Some(a), Some(b)) = (first.rfind('<'), first.rfind('>')) {
        if a < b {
            let name = first[..a].trim().trim_matches('"').trim().to_string();
            return (name, first[a + 1..b].trim().to_ascii_lowercase());
        }
    }
    let addr = first.trim().trim_matches(['"', '\'']).to_string();
    if addr.contains('@') {
        (String::new(), addr.to_ascii_lowercase())
    } else {
        (addr, String::new())
    }
}

fn split_addresses(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut q, mut angle) = (String::new(), false, false);
    for ch in v.chars() {
        match ch {
            '"' => q = !q,
            '<' => angle = true,
            '>' => angle = false,
            ',' if !q && !angle => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

pub fn parse_date(v: &str) -> Option<DateTime<Utc>> {
    let v = v.trim();
    // Kommentare wie „(CET)“ entfernen
    let clean = regex::Regex::new(r"\s*\([^)]*\)\s*$").unwrap().replace(v, "");
    DateTime::parse_from_rfc2822(&clean).ok().map(|d| d.with_timezone(&Utc)).or_else(|| DateTime::parse_from_rfc3339(&clean).ok().map(|d| d.with_timezone(&Utc)))
}

// ----------------------------------------------------------------------------- Rohnachricht

fn split_head_body(raw: &[u8]) -> (&[u8], &[u8]) {
    let find = |pat: &[u8]| raw.windows(pat.len()).position(|w| w == pat);
    match (find(b"\r\n\r\n"), find(b"\n\n")) {
        (Some(a), Some(b)) if b < a => (&raw[..b], &raw[b + 2..]),
        (Some(a), _) => (&raw[..a], &raw[a + 4..]),
        (None, Some(b)) => (&raw[..b], &raw[b + 2..]),
        _ => (raw, &[]),
    }
}

fn parse_headers(head: &[u8]) -> Vec<(String, String)> {
    // Kopfzeilen sind ASCII; 8-Bit-Bytes werden tolerant als UTF-8/Latin-1 gelesen
    let text = decode_charset(head, "");
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.starts_with([' ', '\t']) {
            if let Some(last) = out.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else if let Some((k, v)) = line.split_once(':') {
            if !k.is_empty() && !k.contains(' ') {
                out.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

fn decode_transfer(body: &[u8], enc: &str) -> Vec<u8> {
    match enc.trim().to_ascii_lowercase().as_str() {
        "base64" => {
            let clean: Vec<u8> = body.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
            let clean = std::str::from_utf8(&clean).unwrap_or("");
            let clean = clean.split("--").next().unwrap_or("");
            base64::engine::general_purpose::STANDARD.decode(clean).or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(clean.trim_end_matches('='))).unwrap_or_default()
        }
        "quoted-printable" => qp_bytes(&String::from_utf8_lossy(body)),
        _ => body.to_vec(),
    }
}

pub fn parse_raw(raw: &[u8]) -> Part {
    parse_part(raw, 0)
}

fn parse_part(raw: &[u8], depth: usize) -> Part {
    let (head, body) = split_head_body(raw);
    let headers = parse_headers(head);
    let mut p = Part { headers, ..Default::default() };
    let (mime, params) = p.content_type();
    if mime.starts_with("multipart/") && depth < MAX_DEPTH {
        if let Some(b) = param(&params, "boundary") {
            let delim = format!("--{b}");
            let text = body;
            let mut pieces: Vec<&[u8]> = Vec::new();
            let mut idx: Vec<usize> = Vec::new();
            let d = delim.as_bytes();
            let mut i = 0;
            while i + d.len() <= text.len() {
                if &text[i..i + d.len()] == d && (i == 0 || text[i - 1] == b'\n') {
                    idx.push(i);
                    i += d.len();
                } else {
                    i += 1;
                }
            }
            for w in idx.windows(2) {
                let start = w[0] + d.len();
                // Zeilenrest nach dem Trenner überspringen
                let s = text[start..w[1]].iter().position(|&c| c == b'\n').map(|x| start + x + 1).unwrap_or(w[1]);
                let mut e = w[1];
                while e > s && (text[e - 1] == b'\n' || text[e - 1] == b'\r') {
                    e -= 1;
                }
                pieces.push(&text[s..e]);
            }
            p.children = pieces.into_iter().map(|x| parse_part(x, depth + 1)).collect();
            return p;
        }
    }
    if mime == "message/rfc822" && depth < MAX_DEPTH {
        p.children = vec![parse_part(body, depth + 1)];
        return p;
    }
    p.body = decode_transfer(body, p.header("content-transfer-encoding").unwrap_or(""));
    p
}

// ----------------------------------------------------------------------------- Auswertung

fn walk(p: &Part, out: &mut Parsed, texts: &mut Vec<String>, htmls: &mut Vec<String>, depth: usize) {
    let (mime, params) = p.content_type();
    let disp = p.header("content-disposition").map(split_params);
    let fname = disp.as_ref().and_then(|(_, dp)| param(dp, "filename").map(str::to_string)).or_else(|| param(&params, "name").map(str::to_string));
    let is_attachment = disp.as_ref().is_some_and(|(d, _)| d.eq_ignore_ascii_case("attachment")) || (fname.is_some() && !mime.starts_with("multipart/"));
    if !p.children.is_empty() {
        if mime == "message/rfc822" {
            out.attachments.push(Attachment { name: "weitergeleitete Nachricht.eml".into(), mime, size: 0 });
            return;
        }
        // multipart/alternative: Klartext bevorzugen, sonst HTML
        for c in &p.children {
            if depth < MAX_DEPTH {
                walk(c, out, texts, htmls, depth + 1);
            }
        }
        return;
    }
    if is_attachment {
        let name = decode_words(&fname.unwrap_or_else(|| "Anhang".into())).chars().take(200).collect();
        let size = p.header("x-gmail-size").and_then(|s| s.parse().ok()).unwrap_or(p.body.len());
        out.attachments.push(Attachment { name, mime, size });
        return;
    }
    let charset = param(&params, "charset").unwrap_or("utf-8");
    if mime == "text/plain" {
        texts.push(decode_charset(&p.body, charset));
    } else if mime == "text/html" {
        htmls.push(decode_charset(&p.body, charset));
    }
}

pub fn extract(root: &Part) -> Parsed {
    let mut out = Parsed::default();
    let (name, addr) = parse_address(root.header("from").unwrap_or(""));
    out.from_name = name.chars().take(200).collect();
    out.from_addr = addr.chars().take(320).collect();
    out.to_addr = parse_address(root.header("to").unwrap_or("")).1;
    out.subject = decode_words(root.header("subject").unwrap_or("")).chars().take(500).collect();
    out.date = root.header("date").and_then(parse_date);
    out.message_id = root.header("message-id").unwrap_or("").trim().chars().take(500).collect();
    out.in_reply_to = root.header("in-reply-to").unwrap_or("").trim().chars().take(500).collect();
    let (mut texts, mut htmls) = (Vec::new(), Vec::new());
    walk(root, &mut out, &mut texts, &mut htmls, 0);
    out.html = htmls.join("\n").chars().take(MAX_TEXT * 2).collect();
    let text = if texts.iter().any(|t| !t.trim().is_empty()) { texts.join("\n\n") } else { crate::discovery::html_to_text(&out.html) };
    out.text = normalize(&text).chars().take(MAX_TEXT).collect();
    out
}

fn normalize(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for l in s.lines() {
        let l = l.trim_end();
        if l.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(l);
        out.push('\n');
    }
    out.trim().to_string()
}

pub fn parse_eml(raw: &[u8]) -> Parsed {
    extract(&parse_raw(raw))
}

/// Gmail `format=full` → Part-Baum (body.data ist base64url, bereits ohne Transfer-Encoding).
pub fn from_gmail_payload(v: &serde_json::Value) -> Part {
    from_gmail(v, 0)
}

fn from_gmail(v: &serde_json::Value, depth: usize) -> Part {
    let mut headers: Vec<(String, String)> = v["headers"]
        .as_array()
        .map(|a| a.iter().filter_map(|h| Some((h["name"].as_str()?.to_string(), h["value"].as_str()?.to_string()))).collect())
        .unwrap_or_default();
    let mime = v["mimeType"].as_str().unwrap_or("text/plain");
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
        headers.push(("Content-Type".into(), mime.into()));
    }
    let filename = v["filename"].as_str().unwrap_or("");
    if !filename.is_empty() && !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-disposition")) {
        headers.push(("Content-Disposition".into(), format!("attachment; filename=\"{}\"", filename.replace('"', ""))));
    }
    if let Some(n) = v["body"]["size"].as_u64() {
        headers.push(("X-Gmail-Size".into(), n.to_string()));
    }
    let body = v["body"]["data"].as_str().map(|d| base64::engine::general_purpose::URL_SAFE.decode(d).or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(d.trim_end_matches('='))).unwrap_or_default()).unwrap_or_default();
    let children = if depth < MAX_DEPTH { v["parts"].as_array().map(|a| a.iter().map(|c| from_gmail(c, depth + 1)).collect()).unwrap_or_default() } else { Vec::new() };
    Part { headers, body, children }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EML: &str = "From: =?UTF-8?Q?J=C3=BCrgen_M=C3=BCller?= <J.Mueller@Muster-GmbH.de>\r\n\
To: ich@example.org\r\n\
Subject: =?ISO-8859-1?Q?Einladung_zum_Vorstellungsgespr=E4ch?=\r\n =?UTF-8?B?IOKAkyBEYXRhIEFuYWx5c3Q=?=\r\n\
Date: Tue, 12 Jan 2027 09:15:00 +0100 (CET)\r\n\
Message-ID: <abc@muster>\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"XX\"\r\n\
\r\n\
preamble\r\n\
--XX\r\n\
Content-Type: multipart/alternative; boundary=YY\r\n\
\r\n\
--YY\r\n\
Content-Type: text/plain; charset=iso-8859-1\r\n\
Content-Transfer-Encoding: quoted-printable\r\n\
\r\n\
Sehr geehrte Frau Beispiel,=0D=0Awir m=F6chten Sie am 19.01.2027 um 10:00 Uhr einladen. Gr=\r\n\
=FC=DFe\r\n\
--YY\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>HTML-Version</p>\r\n\
--YY--\r\n\
--XX\r\n\
Content-Type: application/pdf; name=\"Anfahrt.pdf\"\r\n\
Content-Disposition: attachment; filename*=utf-8''Anfahrt%20M%C3%BCnchen.pdf\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
JVBERi0xLjQK\r\n\
--XX--\r\n";

    #[test]
    fn parses_multipart_with_encodings() {
        let p = parse_eml(EML.as_bytes());
        assert_eq!(p.from_name, "Jürgen Müller");
        assert_eq!(p.from_addr, "j.mueller@muster-gmbh.de");
        assert_eq!(p.subject, "Einladung zum Vorstellungsgespräch – Data Analyst");
        assert_eq!(p.date.unwrap().to_rfc3339(), "2027-01-12T08:15:00+00:00");
        assert!(p.text.contains("wir möchten Sie am 19.01.2027 um 10:00 Uhr einladen. Grüße"), "{}", p.text);
        assert!(!p.text.contains("HTML-Version"), "Klartext bevorzugt");
        assert_eq!(p.attachments, vec![Attachment { name: "Anfahrt München.pdf".into(), mime: "application/pdf".into(), size: 9 }]);
    }

    #[test]
    fn html_only_and_plain() {
        let p = parse_eml(b"From: hr@firma.de\nSubject: Hallo\nContent-Type: text/html\n\n<div>Absage</div><script>alert(1)</script>");
        assert_eq!(p.text, "Absage");
        let p = parse_eml(b"Subject: nur Text\n\nZeile 1\n\n\n\nZeile 2");
        assert_eq!(p.text, "Zeile 1\n\nZeile 2");
        assert_eq!(parse_address("\"Doe, John\" <John@X.org>, b@c.de"), ("Doe, John".into(), "john@x.org".into()));
        assert_eq!(decode_charset(&[0x80, 0x93], "windows-1252"), "€“");
    }

    #[test]
    fn gmail_payload() {
        let v = serde_json::json!({
            "mimeType": "multipart/mixed",
            "headers": [{"name": "From", "value": "Talent <jobs@firma.de>"}, {"name": "Subject", "value": "Ihre Bewerbung"}],
            "parts": [
                {"mimeType": "text/plain", "headers": [{"name": "Content-Type", "value": "text/plain; charset=UTF-8"}], "body": {"size": 11, "data": "RGFua2Ugc2Now7Zu"}},
                {"mimeType": "application/pdf", "filename": "Vertrag.pdf", "body": {"size": 52000, "attachmentId": "x"}}
            ]
        });
        let p = extract(&from_gmail_payload(&v));
        assert_eq!(p.text, "Danke schön");
        assert_eq!(p.attachments[0].name, "Vertrag.pdf");
        assert_eq!(p.attachments[0].size, 52000);
    }
}

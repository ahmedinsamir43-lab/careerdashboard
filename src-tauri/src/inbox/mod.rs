//! Posteingang (I2): Speicherung (dedupliziert), Zuordnung zu Bewerbungen, Klassifikation,
//! Statusvorschläge, Terminübernahme, Antwortentwürfe mit Freigabe, Sync-Historie.
//! Regel: Statuswechsel nur über `applications::move_to`; automatisch nur mit aktivierter Regel.

pub mod classify;
pub mod mime;

use crate::db::{applications, Db};
use crate::error::{validation, AppError, AppResult};
use crate::google::{gmail, Google};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const SETTING_AUTO_STATUS: &str = "inbox.auto_status";
pub const AUTO_STATUS_MIN_CONFIDENCE: f64 = 0.8;

// ----------------------------------------------------------------------------- Zuordnung

/// Allgemeine Mail-Anbieter und Bewerbermanagement-Systeme: Absender-Domain sagt nichts über die Firma.
const GENERIC_DOMAINS: &[&str] = &[
    "gmail.com", "googlemail.com", "gmx.de", "gmx.net", "web.de", "outlook.com", "outlook.de", "hotmail.com", "hotmail.de", "live.com", "live.de", "yahoo.com", "yahoo.de", "t-online.de", "icloud.com", "me.com",
    "posteo.de", "mailbox.org", "aol.com", "freenet.de", "greenhouse.io", "greenhouse-mail.io", "lever.co", "hire.lever.co", "smartrecruiters.com", "personio.de", "personio.com", "workday.com", "myworkday.com",
    "successfactors.com", "successfactors.eu", "sapsf.com", "sapsf.eu", "softgarden.io", "softgarden.de", "recruitee.com", "join.com", "bamboohr.com", "teamtailor.com", "teamtailor-mail.com", "onlyfy.io", "onlyfy.com",
    "rexx-systems.com", "dvinci.de", "dvinci-easy.com", "ashbyhq.com", "icims.com", "taleo.net", "jobvite.com", "workable.com", "concludis.de", "prescreen.io", "umantis.com", "haufe.com", "milchundzucker.de",
];

fn base_domain(host: &str) -> String {
    let h = host.trim().trim_start_matches("www.").to_ascii_lowercase();
    let labels: Vec<&str> = h.split('.').filter(|l| !l.is_empty()).collect();
    if labels.len() < 2 {
        return h;
    }
    let n = labels.len();
    // co.uk, com.au …
    let take = if n >= 3 && labels[n - 1].len() == 2 && ["co", "com", "org", "net", "ac", "gv"].contains(&labels[n - 2]) { 3 } else { 2 };
    labels[n - take..].join(".")
}

fn url_domain(u: &str) -> Option<String> {
    let u = u.trim();
    if u.is_empty() {
        return None;
    }
    let full = if u.contains("://") { u.to_string() } else { format!("https://{u}") };
    url::Url::parse(&full).ok().and_then(|x| x.host_str().map(base_domain))
}

fn is_generic(domain: &str) -> bool {
    GENERIC_DOMAINS.iter().any(|g| domain == *g || domain.ends_with(&format!(".{g}")))
}

/// Firmenname ohne Rechtsform, in Kleinbuchstaben.
pub fn company_key(name: &str) -> String {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b(gmbh|ag|se|kg|kgaa|ug|mbh|co\.?|& co\.?|inc\.?|ltd\.?|llc|plc|e\.\s?v\.|holding|group|gruppe|deutschland|germany)\b").unwrap()
    });
    let s = RE.replace_all(name, " ");
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").to_lowercase()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub application_id: i64,
    pub score: f64,
    pub reason: String,
}

struct AppRow {
    id: i64,
    position: String,
    company: String,
    website: String,
    job_url: String,
    contact_email: String,
    status: String,
}

fn load_apps(conn: &Connection) -> AppResult<Vec<AppRow>> {
    let mut st = conn.prepare(
        "SELECT a.id, a.position, c.name, c.website, a.job_url, a.contact_email, a.status FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.archived = 0",
    )?;
    let rows = st.query_map([], |r| Ok(AppRow { id: r.get(0)?, position: r.get(1)?, company: r.get(2)?, website: r.get(3)?, job_url: r.get(4)?, contact_email: r.get(5)?, status: r.get(6)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// `hay` ist bereits kleingeschrieben.
fn contains_phrase(hay: &str, needle: &str) -> bool {
    needle.chars().count() >= 3 && crate::matching::contains_word(hay, &needle.to_lowercase())
}

/// Ordnet eine E-Mail eindeutig einer Bewerbung zu (Schwelle 0,6; mehrdeutige Treffer bleiben offen).
pub fn assign(conn: &Connection, from_addr: &str, from_name: &str, subject: &str, body: &str) -> AppResult<Option<Assignment>> {
    let apps = load_apps(conn)?;
    let from = from_addr.to_ascii_lowercase();
    let from_dom = base_domain(from.rsplit('@').next().unwrap_or(""));
    let text: String = format!("{from_name}\n{subject}\n{}", body.chars().take(8000).collect::<String>());
    let text_l = company_key(&text);
    let text_lower = text.to_lowercase();
    let mut scored: Vec<Assignment> = Vec::new();
    for a in &apps {
        let mut best: (f64, String) = (0.0, String::new());
        fn bump(best: &mut (f64, String), s: f64, why: String) {
            if s > best.0 {
                *best = (s, why);
            }
        }
        if !a.contact_email.is_empty() && a.contact_email.trim().eq_ignore_ascii_case(&from) {
            bump(&mut best, 1.0, format!("Absender ist Ansprechpartner der Bewerbung ({from})"));
        }
        if !from_dom.is_empty() && !is_generic(&from_dom) {
            for d in [url_domain(&a.website), url_domain(&a.job_url), a.contact_email.rsplit('@').next().filter(|_| a.contact_email.contains('@')).map(base_domain)].into_iter().flatten() {
                if d == from_dom && !is_generic(&d) {
                    bump(&mut best, 0.9, format!("Absender-Domain {from_dom} gehört zu {}", a.company));
                }
            }
        }
        let key = company_key(&a.company);
        if contains_phrase(&text_l, &key) {
            let mut s = 0.7;
            let mut why = format!("Firmenname „{}“ erwähnt", a.company);
            if !a.position.trim().is_empty() && text_lower.contains(&a.position.trim().to_lowercase()) {
                s += 0.1;
                why.push_str(&format!(" und Stelle „{}“", a.position));
            }
            bump(&mut best, s, why);
        } else if best.0 > 0.0 && !a.position.trim().is_empty() && text_lower.contains(&a.position.trim().to_lowercase()) {
            let (s, why) = best.clone();
            bump(&mut best, (s + 0.05).min(1.0), format!("{why}; Stelle „{}“ erwähnt", a.position));
        }
        if best.0 > 0.0 {
            scored.push(Assignment { application_id: a.id, score: best.0, reason: best.1 });
        }
    }
    scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let Some(top) = scored.first() else { return Ok(None) };
    if top.score < 0.6 {
        return Ok(None);
    }
    if scored.get(1).is_some_and(|s| top.score - s.score < 0.05) {
        return Ok(None); // mehrdeutig (z. B. zwei Bewerbungen bei derselben Firma)
    }
    Ok(Some(top.clone()))
}

// ----------------------------------------------------------------------------- Statusvorschlag

pub fn suggest_status(category: &str, current: &str) -> Option<&'static str> {
    match (category, current) {
        ("rejection", c) if !["rejected", "withdrawn", "accepted"].contains(&c) => Some("rejected"),
        ("invitation", "draft" | "applied" | "screening") => Some("interview"),
        ("invitation", "interview") => Some("second_interview"),
        ("offer", c) if !["offer", "accepted", "withdrawn"].contains(&c) => Some("offer"),
        ("confirmation", "draft") => Some("applied"),
        _ => None,
    }
}

// ----------------------------------------------------------------------------- Speichern

pub struct Incoming {
    pub source: &'static str,
    pub account_id: Option<i64>,
    pub external_id: String,
    pub thread_id: String,
    pub parsed: mime::Parsed,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct Stored {
    pub id: i64,
    pub category: String,
    pub application_id: Option<i64>,
    pub auto_status: Option<String>,
}

fn fingerprint(p: &mime::Parsed) -> String {
    let mut h = Sha256::new();
    h.update(p.from_addr.as_bytes());
    h.update(p.subject.as_bytes());
    h.update(p.date.map(|d| d.timestamp().to_string()).unwrap_or_default().as_bytes());
    h.update(p.text.chars().take(4000).collect::<String>().as_bytes());
    let d = h.finalize();
    d.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn iso(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Speichert eine Nachricht. `Ok(None)` = bereits vorhanden.
pub fn store(conn: &mut Connection, inc: Incoming, auto_status: bool) -> AppResult<Option<Stored>> {
    let p = &inc.parsed;
    let external_id = if !inc.external_id.is_empty() {
        inc.external_id.clone()
    } else if !p.message_id.is_empty() {
        p.message_id.clone()
    } else {
        format!("fp:{}", fingerprint(p))
    };
    // Dieselbe Nachricht kann per Gmail und per Import kommen → auch über Message-ID deduplizieren
    let dup: Option<i64> = conn
        .query_row(
            "SELECT id FROM emails WHERE (source = ?1 AND external_id = ?2) OR (?3 <> '' AND message_id = ?3) LIMIT 1",
            params![inc.source, external_id, p.message_id],
            |r| r.get(0),
        )
        .optional()?;
    if dup.is_some() {
        return Ok(None);
    }
    let c = classify::classify(&p.from_addr, &p.subject, &p.text);
    let mut reasons: Vec<String> = c.reasons.clone();
    let assignment = if c.category == "job_alert" { None } else { assign(conn, &p.from_addr, &p.from_name, &p.subject, &p.text)? };
    if let Some(a) = &assignment {
        reasons.push(format!("Zuordnung: {}", a.reason));
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO emails (account_id, source, external_id, thread_id, message_id, from_addr, from_name, to_addr, subject, body, received_at, attachments,
                             category, confidence, reasons, application_id, assign_source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            inc.account_id,
            inc.source,
            external_id,
            inc.thread_id,
            p.message_id,
            p.from_addr,
            p.from_name,
            p.to_addr,
            p.subject,
            p.text,
            iso(inc.received_at),
            serde_json::to_string(&p.attachments)?,
            c.category,
            c.confidence,
            serde_json::to_string(&reasons)?,
            assignment.as_ref().map(|a| a.application_id),
            if assignment.is_some() { "rule" } else { "" },
        ],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    let mut out = Stored { id, category: c.category.clone(), application_id: assignment.as_ref().map(|a| a.application_id), auto_status: None };
    // Automatischer Statuswechsel nur mit aktivierter Regel, sicherer Klassifikation und eindeutiger Zuordnung
    if auto_status && c.confidence >= AUTO_STATUS_MIN_CONFIDENCE {
        if let Some(a) = assignment.filter(|a| a.score >= 0.8) {
            let current: String = conn.query_row("SELECT status FROM applications WHERE id = ?1", [a.application_id], |r| r.get(0))?;
            if let Some(next) = suggest_status(&c.category, &current) {
                applications::move_to(conn, a.application_id, next, &[], &format!("Automatisch aus E-Mail: {}", p.subject.chars().take(120).collect::<String>()), "rule")?;
                conn.execute("UPDATE emails SET handled = 1 WHERE id = ?1", [id])?;
                out.auto_status = Some(next.to_string());
            }
        }
    }
    Ok(Some(out))
}

pub fn import_eml(conn: &mut Connection, raw: &[u8], auto_status: bool) -> AppResult<Option<Stored>> {
    if raw.len() > mime::MAX_RAW {
        return validation("Nachricht ist zu groß (max. 15 MB)");
    }
    if raw.iter().take(200).all(|b| b.is_ascii_whitespace()) {
        return validation("Leere Nachricht");
    }
    let parsed = mime::parse_eml(raw);
    if parsed.subject.is_empty() && parsed.text.trim().is_empty() {
        return validation("Keine E-Mail erkannt (Betreff und Text fehlen)");
    }
    let received = parsed.date.unwrap_or_else(Utc::now);
    store(conn, Incoming { source: "import", account_id: None, external_id: String::new(), thread_id: String::new(), parsed, received_at: received }, auto_status)
}

// ----------------------------------------------------------------------------- Lesen

const LIST_COLS: &str = "e.id, e.source, e.from_addr, e.from_name, e.subject, substr(e.body, 1, 220), e.received_at, e.category, e.confidence, e.application_id,
    e.is_read, e.archived, e.handled, e.attachments, COALESCE(a.position, ''), COALESCE(c.name, ''), COALESCE(a.status, ''), e.category_source";

fn list_row(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let category: String = r.get(7)?;
    let app_status: String = r.get(16)?;
    let handled: bool = r.get(12)?;
    let attachments: Vec<Value> = serde_json::from_str(&r.get::<_, String>(13)?).unwrap_or_default();
    let suggestion = if handled || app_status.is_empty() { None } else { suggest_status(&category, &app_status) };
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "source": r.get::<_, String>(1)?, "from_addr": r.get::<_, String>(2)?, "from_name": r.get::<_, String>(3)?,
        "subject": r.get::<_, String>(4)?, "snippet": r.get::<_, String>(5)?.split_whitespace().collect::<Vec<_>>().join(" "), "received_at": r.get::<_, String>(6)?,
        "category": category, "confidence": r.get::<_, Option<f64>>(8)?, "application_id": r.get::<_, Option<i64>>(9)?,
        "is_read": r.get::<_, bool>(10)?, "archived": r.get::<_, bool>(11)?, "handled": handled, "attachment_count": attachments.len(),
        "application": if r.get::<_, Option<i64>>(9)?.is_some() { json!({"position": r.get::<_, String>(14)?, "company": r.get::<_, String>(15)?, "status": app_status}) } else { Value::Null },
        "suggested_status": suggestion, "category_source": r.get::<_, String>(17)?,
    }))
}

#[derive(serde::Deserialize, Default)]
pub struct ListFilter {
    pub category: Option<String>,
    pub application_id: Option<i64>,
    pub archived: Option<bool>,
    pub unassigned: Option<bool>,
    pub open_suggestions: Option<bool>,
    pub query: Option<String>,
    pub limit: Option<i64>,
}

pub fn list(conn: &Connection, f: &ListFilter) -> AppResult<Vec<Value>> {
    let mut sql = format!("SELECT {LIST_COLS} FROM emails e LEFT JOIN applications a ON a.id = e.application_id LEFT JOIN companies c ON c.id = a.company_id WHERE e.archived = ?1");
    let mut args: Vec<rusqlite::types::Value> = vec![f.archived.unwrap_or(false).into()];
    if let Some(cat) = f.category.as_deref().filter(|c| !c.is_empty()) {
        if !classify::CATEGORIES.contains(&cat) {
            return validation("Unbekannte Kategorie");
        }
        args.push(cat.to_string().into());
        sql.push_str(&format!(" AND e.category = ?{}", args.len()));
    } else {
        sql.push_str(" AND e.category <> 'job_alert'");
    }
    if let Some(a) = f.application_id {
        args.push(a.into());
        sql.push_str(&format!(" AND e.application_id = ?{}", args.len()));
    }
    if f.unassigned == Some(true) {
        sql.push_str(" AND e.application_id IS NULL");
    }
    if let Some(q) = f.query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        args.push(like.into());
        let n = args.len();
        sql.push_str(&format!(" AND (e.subject LIKE ?{n} ESCAPE '\\' OR e.from_addr LIKE ?{n} ESCAPE '\\' OR e.from_name LIKE ?{n} ESCAPE '\\' OR e.body LIKE ?{n} ESCAPE '\\')"));
    }
    args.push(f.limit.unwrap_or(300).clamp(1, 1000).into());
    sql.push_str(&format!(" ORDER BY e.received_at DESC LIMIT ?{}", args.len()));
    let mut st = conn.prepare(&sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(args), list_row)?;
    let mut out: Vec<Value> = rows.collect::<Result<_, _>>()?;
    if f.open_suggestions == Some(true) {
        out.retain(|v| !v["suggested_status"].is_null());
    }
    Ok(out)
}

pub fn get(conn: &Connection, id: i64) -> AppResult<Value> {
    let mut v = conn
        .query_row(&format!("SELECT {LIST_COLS} FROM emails e LEFT JOIN applications a ON a.id = e.application_id LEFT JOIN companies c ON c.id = a.company_id WHERE e.id = ?1"), [id], list_row)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("E-Mail #{id}")))?;
    let (body, to, attachments, reasons, thread_id, received): (String, String, String, String, String, String) = conn.query_row(
        "SELECT body, to_addr, attachments, reasons, thread_id, received_at FROM emails WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )?;
    let received_local = DateTime::parse_from_rfc3339(&received).map(|d| d.with_timezone(&chrono::Local).naive_local()).unwrap_or_else(|_| chrono::Local::now().naive_local());
    v["body"] = json!(body);
    v["to_addr"] = json!(to);
    v["thread_id"] = json!(thread_id);
    v["attachments"] = serde_json::from_str(&attachments).unwrap_or(json!([]));
    v["reasons"] = serde_json::from_str(&reasons).unwrap_or(json!([]));
    v["date_candidates"] = json!(classify::extract_dates(&format!("{}\n{}", v["subject"].as_str().unwrap_or(""), body), received_local));
    let mut st = conn.prepare("SELECT id, title, starts_at FROM appointments WHERE email_id = ?1 ORDER BY starts_at")?;
    let appts: Vec<Value> = st.query_map([id], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "starts_at": r.get::<_, String>(2)?})))?.collect::<Result<_, _>>()?;
    v["appointments"] = json!(appts);
    v["drafts"] = json!(drafts_for(conn, Some(id), None)?);
    conn.execute("UPDATE emails SET is_read = 1 WHERE id = ?1 AND is_read = 0", [id])?;
    v["is_read"] = json!(true);
    Ok(v)
}

/// Manuelle Korrekturen: Kategorie, Zuordnung, gelesen, archiviert, erledigt.
pub fn update(conn: &Connection, id: i64, patch: &serde_json::Map<String, Value>) -> AppResult<()> {
    let exists: Option<i64> = conn.query_row("SELECT id FROM emails WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!("E-Mail #{id}")));
    }
    for (k, v) in patch {
        match k.as_str() {
            "category" => {
                let c = v.as_str().filter(|c| classify::CATEGORIES.contains(c)).ok_or_else(|| AppError::Validation("Unbekannte Kategorie".into()))?;
                conn.execute("UPDATE emails SET category = ?2, category_source = 'manual', confidence = NULL, handled = 0 WHERE id = ?1", params![id, c])?;
            }
            "application_id" => {
                let app = v.as_i64();
                if let Some(a) = app {
                    let ok: Option<i64> = conn.query_row("SELECT id FROM applications WHERE id = ?1", [a], |r| r.get(0)).optional()?;
                    ok.ok_or_else(|| AppError::NotFound(format!("Bewerbung #{a}")))?;
                }
                conn.execute("UPDATE emails SET application_id = ?2, assign_source = CASE WHEN ?2 IS NULL THEN '' ELSE 'manual' END, handled = 0 WHERE id = ?1", params![id, app])?;
            }
            "is_read" | "archived" | "handled" => {
                let b = v.as_bool().ok_or_else(|| AppError::Validation(format!("{k}: Wahrheitswert erwartet")))?;
                conn.execute(&format!("UPDATE emails SET {k} = ?2 WHERE id = ?1"), params![id, b])?;
            }
            _ => return validation(format!("Feld „{k}“ ist nicht änderbar")),
        }
    }
    Ok(())
}

/// Übernimmt den Statusvorschlag (bestätigt in der UI) über `move_to`.
pub fn apply_status(conn: &mut Connection, id: i64) -> AppResult<Value> {
    let (cat, app, subject): (String, Option<i64>, String) = conn
        .query_row("SELECT category, application_id, subject FROM emails WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("E-Mail #{id}")))?;
    let app = app.ok_or_else(|| AppError::Validation("E-Mail ist keiner Bewerbung zugeordnet".into()))?;
    let current: String = conn.query_row("SELECT status FROM applications WHERE id = ?1", [app], |r| r.get(0))?;
    let next = suggest_status(&cat, &current).ok_or_else(|| AppError::Validation("Kein Statusvorschlag (mehr) vorhanden".into()))?;
    let v = applications::move_to(conn, app, next, &[], &format!("Aus E-Mail übernommen: {}", subject.chars().take(120).collect::<String>()), "manual")?;
    conn.execute("UPDATE emails SET handled = 1 WHERE id = ?1", [id])?;
    Ok(v)
}

/// Legt einen Termin aus einer E-Mail an (Zeit vom Nutzer bestätigt/angepasst).
pub fn create_appointment(conn: &Connection, email_id: i64, data: &Value) -> AppResult<i64> {
    let (app, subject): (Option<i64>, String) = conn
        .query_row("SELECT application_id, subject FROM emails WHERE id = ?1", [email_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("E-Mail #{email_id}")))?;
    let starts = data["starts_at"].as_str().and_then(crate::calendar::parse_local).ok_or_else(|| AppError::Validation("Beginn ungültig".into()))?;
    let ends = data["ends_at"].as_str().filter(|s| !s.is_empty()).map(|s| crate::calendar::parse_local(s).ok_or_else(|| AppError::Validation("Ende ungültig".into()))).transpose()?;
    if ends.is_some_and(|e| e <= starts) {
        return validation("Ende liegt vor dem Beginn");
    }
    let kind = data["kind"].as_str().unwrap_or("interview");
    if !["interview", "deadline", "preparation", "reminder", "other"].contains(&kind) {
        return validation("Unbekannte Terminart");
    }
    let title = data["title"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from).unwrap_or_else(|| subject.chars().take(200).collect());
    let prep = data["prep_minutes"].as_i64().filter(|p| (0..=1440).contains(p));
    let reminder = data["reminder_minutes"].as_i64().filter(|p| (0..=10080).contains(p));
    conn.execute(
        "INSERT INTO appointments (application_id, title, kind, starts_at, ends_at, all_day, location, notes, source, email_id, prep_minutes, reminder_minutes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'email', ?9, ?10, ?11)",
        params![
            app,
            title,
            kind,
            crate::calendar::fmt_local(starts),
            ends.map(crate::calendar::fmt_local),
            data["all_day"].as_bool().unwrap_or(false),
            data["location"].as_str().unwrap_or("").chars().take(300).collect::<String>(),
            data["notes"].as_str().unwrap_or("").chars().take(5000).collect::<String>(),
            email_id,
            prep,
            reminder
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

// ----------------------------------------------------------------------------- Entwürfe

pub const INTENTS: &[&str] = &["accept", "reschedule", "decline", "thanks", "reply", "followup"];

fn is_english(text: &str) -> bool {
    let l = format!(" {} ", text.to_lowercase());
    let en = [" the ", " and ", " you ", " your ", " we ", " thank "].iter().filter(|w| l.contains(*w)).count();
    let de = [" der ", " die ", " und ", " sie ", " ihre ", " wir ", " vielen "].iter().filter(|w| l.contains(*w)).count();
    en > de
}

fn reply_subject(s: &str) -> String {
    let t = s.trim();
    let l = t.to_lowercase();
    if l.starts_with("re:") || l.starts_with("aw:") || l.starts_with("antw:") {
        t.to_string()
    } else if t.is_empty() {
        "Ihre Nachricht".into()
    } else {
        format!("Re: {t}")
    }
}

/// Deterministische Vorlage (DE/EN). Platzhalter in eckigen Klammern sind vor der Freigabe zu ersetzen.
pub fn template(conn: &Connection, email_id: Option<i64>, application_id: Option<i64>, intent: &str) -> AppResult<Value> {
    if !INTENTS.contains(&intent) {
        return validation("Unbekanntes Ziel");
    }
    let (first, last): (String, String) = conn.query_row("SELECT first_name, last_name FROM profile WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or_default();
    let me = format!("{first} {last}").trim().to_string();
    let me = if me.is_empty() { "[Dein Name]".to_string() } else { me };
    let (mut to, mut subject, mut sender, mut en, mut app, mut date) = (String::new(), String::new(), String::new(), false, application_id, None::<String>);
    let mut position = String::new();
    if let Some(eid) = email_id {
        let (from, name, subj, body, a, recv): (String, String, String, String, Option<i64>, String) = conn
            .query_row("SELECT from_addr, from_name, subject, body, application_id, received_at FROM emails WHERE id = ?1", [eid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("E-Mail #{eid}")))?;
        to = from;
        sender = name;
        subject = reply_subject(&subj);
        en = is_english(&format!("{subj} {body}"));
        app = app.or(a);
        let recv = DateTime::parse_from_rfc3339(&recv).map(|d| d.with_timezone(&chrono::Local).naive_local()).unwrap_or_else(|_| chrono::Local::now().naive_local());
        date = classify::extract_dates(&body, recv).into_iter().find(|d| !d.all_day).and_then(|d| crate::calendar::parse_local(&d.starts_at)).map(|t| {
            if en {
                t.format("%B %-d, %Y at %H:%M").to_string()
            } else {
                t.format("%d.%m.%Y um %H:%M Uhr").to_string()
            }
        });
    }
    if let Some(a) = app {
        let (pos, company, contact_email, contact_name): (String, String, String, String) = conn
            .query_row("SELECT a.position, c.name, a.contact_email, a.contact_name FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1", [a], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Bewerbung #{a}")))?;
        position = pos.clone();
        if to.is_empty() {
            to = contact_email;
            sender = contact_name;
        }
        if subject.is_empty() {
            subject = if intent == "followup" { format!("Nachfrage zu meiner Bewerbung als {pos}") } else { format!("Bewerbung als {pos} – {company}") };
        }
    }
    let greet = if en {
        if sender.is_empty() { "Dear Hiring Team,".to_string() } else { format!("Dear {sender},") }
    } else if sender.is_empty() {
        "Sehr geehrte Damen und Herren,".to_string()
    } else {
        format!("Guten Tag {sender},")
    };
    let pos_de = if position.is_empty() { "die ausgeschriebene Stelle".to_string() } else { format!("die Stelle als {position}") };
    let pos_en = if position.is_empty() { "the position".to_string() } else { format!("the {position} position") };
    let body_main = match (intent, en) {
        ("accept", false) => format!("vielen Dank für die Einladung. {} nehme ich sehr gerne wahr und freue mich auf das Gespräch.\n\nSollten Sie vorab noch Unterlagen benötigen, lassen Sie es mich gerne wissen.", date.as_ref().map(|d| format!("Den Termin am {d}")).unwrap_or_else(|| "Den vorgeschlagenen Termin [Datum/Uhrzeit]".into())),
        ("accept", true) => format!("Thank you very much for the invitation. I am happy to confirm {} and look forward to our conversation.", date.as_ref().map(|d| format!("the appointment on {d}")).unwrap_or_else(|| "the proposed time [date/time]".into())),
        ("reschedule", false) => "vielen Dank für die Einladung, über die ich mich sehr freue. Leider bin ich zum vorgeschlagenen Zeitpunkt verhindert. Wäre alternativ einer der folgenden Termine möglich?\n\n- [Terminvorschlag 1]\n- [Terminvorschlag 2]".into(),
        ("reschedule", true) => "Thank you very much for the invitation. Unfortunately, I am not available at the proposed time. Would one of the following alternatives work for you?\n\n- [option 1]\n- [option 2]".into(),
        ("decline", false) => format!("vielen Dank für Ihre Nachricht und Ihr Interesse. Nach reiflicher Überlegung ziehe ich meine Bewerbung für {pos_de} zurück. Ich bedanke mich für Ihre Zeit und wünsche Ihnen viel Erfolg bei der Besetzung."),
        ("decline", true) => format!("Thank you for your message and your interest. After careful consideration, I would like to withdraw my application for {pos_en}. Thank you for your time, and I wish you every success in filling the role."),
        ("thanks", false) => "vielen Dank für Ihre Rückmeldung. Auch wenn ich mir eine andere Nachricht gewünscht hätte, schätze ich die Zeit, die Sie sich genommen haben. Über ein kurzes Feedback, was ich verbessern kann, würde ich mich sehr freuen.".into(),
        ("thanks", true) => "Thank you for letting me know. While I am disappointed, I appreciate the time you took. I would be grateful for any brief feedback on how I could improve.".into(),
        ("reply", false) => "vielen Dank für Ihre Nachricht.\n\n[Deine Antwort]".into(),
        ("reply", true) => "Thank you for your message.\n\n[your answer]".into(),
        ("followup", false) => format!("vor einiger Zeit habe ich mich auf {pos_de} beworben. Da ich weiterhin großes Interesse an der Position habe, möchte ich mich freundlich nach dem aktuellen Stand erkundigen.\n\nFür Rückfragen stehe ich jederzeit gerne zur Verfügung."),
        _ => format!("I applied for {pos_en} some time ago and remain very interested in the role. I would like to kindly ask about the current status of my application.\n\nPlease let me know if you need any further information."),
    };
    let closing = if en { format!("Kind regards,\n{me}") } else { format!("Mit freundlichen Grüßen\n{me}") };
    Ok(json!({"to": to, "subject": subject, "body": format!("{greet}\n\n{body_main}\n\n{closing}"), "language": if en { "en" } else { "de" }, "application_id": app}))
}

pub fn drafts_for(conn: &Connection, email_id: Option<i64>, application_id: Option<i64>) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT id, application_id, reply_to_email_id, to_addr, subject, body, status, error, approved_at, sent_at, updated_at FROM email_drafts
         WHERE (?1 IS NULL OR reply_to_email_id = ?1) AND (?2 IS NULL OR application_id = ?2) ORDER BY id DESC LIMIT 100",
    )?;
    let rows = st.query_map(params![email_id, application_id], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "application_id": r.get::<_, Option<i64>>(1)?, "reply_to_email_id": r.get::<_, Option<i64>>(2)?,
            "to_addr": r.get::<_, String>(3)?, "subject": r.get::<_, String>(4)?, "body": r.get::<_, String>(5)?, "status": r.get::<_, String>(6)?,
            "error": r.get::<_, String>(7)?, "approved_at": r.get::<_, Option<String>>(8)?, "sent_at": r.get::<_, Option<String>>(9)?, "updated_at": r.get::<_, String>(10)?,
        }))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn draft_get(conn: &Connection, id: i64) -> AppResult<Value> {
    let mut st = conn.prepare("SELECT id FROM email_drafts WHERE id = ?1")?;
    if !st.exists([id])? {
        return Err(AppError::NotFound(format!("Entwurf #{id}")));
    }
    let all = conn.query_row("SELECT reply_to_email_id, application_id FROM email_drafts WHERE id = ?1", [id], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?)))?;
    drafts_for(conn, all.0, all.1)?.into_iter().find(|d| d["id"] == id).ok_or_else(|| AppError::NotFound(format!("Entwurf #{id}")))
}

fn check_draft_fields(to: &str, subject: &str, body: &str) -> AppResult<()> {
    if !to.is_empty() && !gmail::valid_address(to) {
        return validation("Empfängeradresse ist ungültig");
    }
    if subject.contains(['\r', '\n']) || subject.chars().count() > 300 {
        return validation("Betreff ist ungültig (max. 300 Zeichen, einzeilig)");
    }
    if body.chars().count() > 20000 {
        return validation("Text ist zu lang (max. 20.000 Zeichen)");
    }
    Ok(())
}

pub fn draft_create(conn: &Connection, email_id: Option<i64>, application_id: Option<i64>, to: &str, subject: &str, body: &str) -> AppResult<Value> {
    check_draft_fields(to.trim(), subject, body)?;
    conn.execute(
        "INSERT INTO email_drafts (application_id, reply_to_email_id, to_addr, subject, body) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![application_id, email_id, to.trim(), subject.trim(), body],
    )?;
    draft_get(conn, conn.last_insert_rowid())
}

fn draft_status(conn: &Connection, id: i64) -> AppResult<String> {
    conn.query_row("SELECT status FROM email_drafts WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or_else(|| AppError::NotFound(format!("Entwurf #{id}")))
}

/// Jede inhaltliche Änderung hebt eine erteilte Freigabe wieder auf.
pub fn draft_update(conn: &Connection, id: i64, to: &str, subject: &str, body: &str) -> AppResult<Value> {
    if draft_status(conn, id)? == "sent" {
        return validation("Bereits gesendete Entwürfe können nicht geändert werden");
    }
    check_draft_fields(to.trim(), subject, body)?;
    conn.execute(
        "UPDATE email_drafts SET to_addr = ?2, subject = ?3, body = ?4, status = 'draft', approved_at = NULL, error = '', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        params![id, to.trim(), subject.trim(), body],
    )?;
    draft_get(conn, id)
}

pub fn draft_approve(conn: &Connection, id: i64, approved: bool) -> AppResult<Value> {
    let st = draft_status(conn, id)?;
    if st == "sent" {
        return validation("Entwurf wurde bereits gesendet");
    }
    if approved {
        let (to, subject, body): (String, String, String) = conn.query_row("SELECT to_addr, subject, body FROM email_drafts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if !gmail::valid_address(&to) {
            return validation("Vor der Freigabe eine gültige Empfängeradresse eintragen");
        }
        if subject.trim().is_empty() || body.trim().is_empty() {
            return validation("Betreff und Text dürfen nicht leer sein");
        }
        if let Some(m) = regex::Regex::new(r"\[[^\]\n]{2,40}\]").unwrap().find(&format!("{subject}\n{body}")) {
            return validation(format!("Platzhalter „{}“ vor der Freigabe ersetzen", m.as_str()));
        }
        conn.execute("UPDATE email_drafts SET status = 'approved', approved_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), error = '' WHERE id = ?1", [id])?;
    } else {
        conn.execute("UPDATE email_drafts SET status = 'draft', approved_at = NULL WHERE id = ?1", [id])?;
    }
    draft_get(conn, id)
}

pub fn draft_delete(conn: &Connection, id: i64) -> AppResult<()> {
    draft_status(conn, id)?;
    conn.execute("DELETE FROM email_drafts WHERE id = ?1", [id])?;
    Ok(())
}

pub fn mailto(conn: &Connection, id: i64) -> AppResult<String> {
    let (to, subject, body): (String, String, String) = conn
        .query_row("SELECT to_addr, subject, body FROM email_drafts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Entwurf #{id}")))?;
    if !gmail::valid_address(&to) {
        return validation("Empfängeradresse ist ungültig");
    }
    let enc = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20");
    let body_t: String = body.chars().take(1800).collect(); // mailto-Längenlimits mancher Programme
    Ok(format!("mailto:{to}?subject={}&body={}", enc(&subject), enc(&body_t.replace('\n', "\r\n"))))
}

/// Versand über Gmail – nur freigegebene Entwürfe, nur mit verbundenem Konto.
pub fn send_draft(g: &Google, mail: &crate::mail::Mail, db: &Db, id: i64) -> AppResult<Value> {
    let (to, subject, body, status, reply_id): (String, String, String, String, Option<i64>) = db
        .conn()
        .query_row("SELECT to_addr, subject, body, status, reply_to_email_id FROM email_drafts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Entwurf #{id}")))?;
    if status != "approved" {
        return validation("Versand erst nach ausdrücklicher Freigabe möglich");
    }
    // Konto: das, über das die beantwortete E-Mail kam; sonst das erste verbundene
    let account: Option<(i64, String, String)> = db
        .conn()
        .query_row(
            "SELECT id, provider, email FROM mail_accounts ORDER BY (id = (SELECT account_id FROM emails WHERE id = ?1)) DESC, (status = 'connected') DESC, id LIMIT 1",
            [reply_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (account_id, provider, account) = account.ok_or_else(|| AppError::Validation("Kein E-Mail-Konto verbunden – Entwurf über „Im Mailprogramm öffnen“ versenden".into()))?;
    let (in_reply_to, thread) = match reply_id {
        Some(r) => db.conn().query_row("SELECT message_id, CASE WHEN source = 'gmail' THEN thread_id ELSE '' END FROM emails WHERE id = ?1", [r], |x| Ok((x.get::<_, String>(0)?, x.get::<_, String>(1)?))).optional()?.unwrap_or_default(),
        None => Default::default(),
    };
    let sent = if provider == "imap" {
        mail.send(db, account_id, &to, &subject, &body, &in_reply_to)
    } else {
        gmail::build_mime(&gmail::Outgoing { from: "", to: &to, subject: &subject, body: &body, in_reply_to: &in_reply_to }).and_then(|mime| gmail::send(g, &account, &mime, &thread)).map(|_| ())
    };
    match sent {
        Ok(_) => {
            db.conn().execute("UPDATE email_drafts SET status = 'sent', sent_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), error = '' WHERE id = ?1", [id])?;
        }
        Err(e) => {
            db.conn().execute("UPDATE email_drafts SET status = 'failed', error = ?2 WHERE id = ?1", params![id, e.to_string()])?;
            return Err(e);
        }
    }
    draft_get(&db.conn(), id)
}

// ----------------------------------------------------------------------------- Sync-Historie

pub fn run_start(conn: &Connection, account_id: Option<i64>, kind: &str, trigger: &str) -> AppResult<i64> {
    conn.execute("INSERT INTO sync_runs (account_id, kind, trigger) VALUES (?1, ?2, ?3)", params![account_id, kind, trigger])?;
    Ok(conn.last_insert_rowid())
}

pub fn run_finish(conn: &Connection, id: i64, ok: bool, fetched: usize, new: usize, message: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE sync_runs SET status = ?2, fetched = ?3, new_count = ?4, message = ?5, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        params![id, if ok { "ok" } else { "error" }, fetched as i64, new as i64, message.chars().take(500).collect::<String>()],
    )?;
    Ok(())
}

pub fn runs(conn: &Connection, limit: i64) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT r.id, r.kind, r.trigger, r.status, r.fetched, r.new_count, r.message, r.started_at, r.finished_at, COALESCE(m.email, '') FROM sync_runs r
         LEFT JOIN mail_accounts m ON m.id = r.account_id ORDER BY r.id DESC LIMIT ?1",
    )?;
    let rows = st.query_map([limit.clamp(1, 200)], |r| {
        Ok(json!({"id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "trigger": r.get::<_, String>(2)?, "status": r.get::<_, String>(3)?,
            "fetched": r.get::<_, i64>(4)?, "new_count": r.get::<_, i64>(5)?, "message": r.get::<_, String>(6)?, "started_at": r.get::<_, String>(7)?,
            "finished_at": r.get::<_, Option<String>>(8)?, "account": r.get::<_, String>(9)?}))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ----------------------------------------------------------------------------- Gmail-Sync

#[derive(Debug, Default, serde::Serialize)]
pub struct MailSync {
    pub fetched: usize,
    pub new: usize,
    pub auto_status: usize,
    pub run_id: i64,
    /// Fehler einzelner Konten, wenn mehrere abgeglichen werden
    pub errors: Vec<String>,
}

pub(crate) fn query_terms(conn: &Connection) -> AppResult<(Vec<String>, Vec<String>)> {
    let mut companies = Vec::new();
    let mut domains = Vec::new();
    for a in load_apps(conn)? {
        if ["rejected", "withdrawn", "accepted"].contains(&a.status.as_str()) {
            continue;
        }
        companies.push(a.company.clone());
        for d in [url_domain(&a.website), a.contact_email.rsplit('@').next().filter(|_| a.contact_email.contains('@')).map(base_domain)].into_iter().flatten() {
            if !is_generic(&d) && !domains.contains(&d) {
                domains.push(d);
            }
        }
    }
    companies.sort();
    companies.dedup();
    Ok((companies, domains))
}

/// Holt neue bewerbungsrelevante Nachrichten (eingeschränkte Suche, max. 200 pro Lauf).
pub fn sync_gmail(g: &Google, db: &Db, trigger: &str) -> AppResult<MailSync> {
    let _lock = g.sync_lock.try_lock().map_err(|_| AppError::Validation("Ein Abgleich läuft bereits".into()))?;
    let (account_id, email, last): (i64, String, Option<String>) = db
        .conn()
        .query_row("SELECT id, email, last_sync_at FROM mail_accounts WHERE provider = 'google' ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(|| AppError::Validation("Kein Google-Konto verbunden".into()))?;
    let run = run_start(&db.conn(), Some(account_id), "mail", trigger)?;
    let auto = crate::discovery::runner::setting(db, SETTING_AUTO_STATUS) == "1";
    let res = (|| -> AppResult<MailSync> {
        let (companies, domains) = query_terms(&db.conn())?;
        // Überlappung von einem Tag, Duplikate werden per ID erkannt
        let after = last.and_then(|l| DateTime::parse_from_rfc3339(&l).ok()).map(|d| d.timestamp() - 86_400);
        let q = gmail::build_query(after, &companies, &domains);
        let ids = gmail::list_ids(g, &email, &q, gmail::MAX_PER_SYNC)?;
        let mut out = MailSync { fetched: ids.len(), run_id: run, ..Default::default() };
        for (id, thread) in ids {
            let known: Option<i64> = db.conn().query_row("SELECT id FROM emails WHERE source = 'gmail' AND external_id = ?1", [&id], |r| r.get(0)).optional()?;
            if known.is_some() {
                continue;
            }
            let m = gmail::get_message(g, &email, &id)?;
            let parsed = mime::extract(&mime::from_gmail_payload(&m["payload"]));
            let received = m["internalDate"].as_str().and_then(|s| s.parse::<i64>().ok()).and_then(DateTime::from_timestamp_millis).or(parsed.date).unwrap_or_else(Utc::now);
            let stored = store(&mut db.conn(), Incoming { source: "gmail", account_id: Some(account_id), external_id: id, thread_id: thread, parsed, received_at: received }, auto)?;
            if let Some(s) = stored {
                out.new += 1;
                if s.auto_status.is_some() {
                    out.auto_status += 1;
                }
            }
        }
        Ok(out)
    })();
    let c = db.conn();
    match &res {
        Ok(s) => {
            c.execute("UPDATE mail_accounts SET last_sync_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), status = 'connected', last_error = '' WHERE id = ?1", [account_id])?;
            run_finish(&c, run, true, s.fetched, s.new, &if s.auto_status > 0 { format!("{} Status automatisch gesetzt", s.auto_status) } else { String::new() })?;
        }
        Err(e) => {
            c.execute("UPDATE mail_accounts SET status = 'error', last_error = ?2 WHERE id = ?1", params![account_id, e.to_string()])?;
            run_finish(&c, run, false, 0, 0, &e.to_string())?;
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::{mock, Endpoints, MemStore, Tokens};
    use std::sync::Arc;

    fn seed(db: &Db) {
        db.conn()
            .execute_batch(
                "INSERT INTO profile (id, first_name, last_name) VALUES (1, 'Erika', 'Beispiel') ON CONFLICT(id) DO UPDATE SET first_name = 'Erika', last_name = 'Beispiel';
                 INSERT INTO companies (name, website) VALUES ('Muster GmbH', 'https://www.muster.de');
                 INSERT INTO companies (name) VALUES ('Beispiel AG');
                 INSERT INTO companies (name) VALUES ('Doppel SE');
                 INSERT INTO applications (company_id, position, status, contact_email) VALUES (1, 'Data Analyst', 'applied', '');
                 INSERT INTO applications (company_id, position, status, contact_email) VALUES (2, 'Controller', 'interview', 'anna@personal.example');
                 INSERT INTO applications (company_id, position, status) VALUES (3, 'Analyst', 'applied');
                 INSERT INTO applications (company_id, position, status) VALUES (3, 'Werkstudent', 'applied');",
            )
            .unwrap();
    }

    fn eml(from: &str, subject: &str, body: &str) -> Vec<u8> {
        format!("From: {from}\r\nSubject: {subject}\r\nDate: Tue, 12 Jan 2027 09:15:00 +0100\r\nMessage-ID: <{}@test>\r\n\r\n{body}", subject.len() + body.len()).into_bytes()
    }

    #[test]
    fn assignment_rules() {
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        let c = db.conn();
        let a = assign(&c, "jobs@karriere.muster.de", "", "Ihre Bewerbung", "Hallo").unwrap().unwrap();
        assert_eq!((a.application_id, a.score), (1, 0.9));
        assert_eq!(assign(&c, "anna@personal.example", "", "x", "y").unwrap().unwrap().score, 1.0);
        let a = assign(&c, "noreply@greenhouse.io", "", "Beispiel AG – Ihre Bewerbung als Controller", "").unwrap().unwrap();
        assert_eq!((a.application_id, (a.score * 10.0).round()), (2, 8.0));
        assert!(assign(&c, "noreply@greenhouse.io", "", "Doppel SE", "").unwrap().is_none(), "zwei Bewerbungen → mehrdeutig");
        assert!(assign(&c, "x@gmail.com", "", "Hallo", "nichts").unwrap().is_none());
        assert!(assign(&c, "x@musterbau.de", "", "Mustermann", "").unwrap().is_none(), "nur ganze Wörter");
        assert_eq!(company_key("Muster GmbH & Co. KG"), "muster");
    }

    #[test]
    fn store_dedupe_and_auto_status() {
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        let raw = eml("HR <hr@muster.de>", "Ihre Bewerbung als Data Analyst", "Leider müssen wir Ihnen mitteilen, dass wir uns für einen anderen Kandidaten entschieden haben.");
        let s = import_eml(&mut db.conn(), &raw, false).unwrap().unwrap();
        assert_eq!((s.category.as_str(), s.application_id, s.auto_status.clone()), ("rejection", Some(1), None));
        assert!(import_eml(&mut db.conn(), &raw, false).unwrap().is_none(), "Duplikat");
        let v = get(&db.conn(), s.id).unwrap();
        assert_eq!(v["suggested_status"], "rejected");
        assert!(v["reasons"].as_array().unwrap().iter().any(|r| r.as_str().unwrap().starts_with("Zuordnung")));
        // Übernahme nur über move_to → Historie
        apply_status(&mut db.conn(), s.id).unwrap();
        let (st, src): (String, String) = db.conn().query_row("SELECT a.status, h.source FROM applications a JOIN application_status_history h ON h.application_id = a.id WHERE a.id = 1 ORDER BY h.id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((st.as_str(), src.as_str()), ("rejected", "manual"));
        assert!(apply_status(&mut db.conn(), s.id).is_err(), "kein Vorschlag mehr");
        // Automatisch mit aktivierter Regel
        let raw = eml("HR <hr@muster.de>", "Einladung zum Vorstellungsgespräch", "Wir möchten Sie gerne kennenlernen und laden Sie am 19.01.2027 um 10:00 Uhr ein.");
        db.conn().execute("UPDATE applications SET status = 'applied' WHERE id = 1", []).unwrap();
        let s = import_eml(&mut db.conn(), &raw, true).unwrap().unwrap();
        assert_eq!(s.auto_status.as_deref(), Some("interview"));
        let src: String = db.conn().query_row("SELECT source FROM application_status_history WHERE application_id = 1 ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        assert_eq!(src, "rule");
        let v = get(&db.conn(), s.id).unwrap();
        assert_eq!(v["date_candidates"][0]["starts_at"], "2027-01-19T10:00");
        let aid = create_appointment(&db.conn(), s.id, &json!({"starts_at": "2027-01-19T10:00", "ends_at": "2027-01-19T11:00", "prep_minutes": 30})).unwrap();
        let (app, src, title): (Option<i64>, String, String) = db.conn().query_row("SELECT application_id, source, title FROM appointments WHERE id = ?1", [aid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((app, src.as_str(), title.as_str()), (Some(1), "email", "Einladung zum Vorstellungsgespräch"));
        assert!(create_appointment(&db.conn(), s.id, &json!({"starts_at": "2027-01-19T10:00", "ends_at": "2027-01-19T09:00"})).is_err());
        // Liste: Job-Alerts standardmäßig ausgeblendet
        import_eml(&mut db.conn(), &eml("alert@indeed.com", "Neue Jobs für Sie", "Job-Alert: 12 neue Jobs"), true).unwrap();
        assert_eq!(list(&db.conn(), &ListFilter::default()).unwrap().len(), 2);
        assert_eq!(list(&db.conn(), &ListFilter { category: Some("job_alert".into()), ..Default::default() }).unwrap().len(), 1);
        assert_eq!(list(&db.conn(), &ListFilter { query: Some("100%_".into()), ..Default::default() }).unwrap().len(), 0);
        let mut p = serde_json::Map::new();
        p.insert("category".into(), json!("other"));
        p.insert("application_id".into(), json!(null));
        update(&db.conn(), s.id, &p).unwrap();
        assert_eq!(list(&db.conn(), &ListFilter { unassigned: Some(true), ..Default::default() }).unwrap().len(), 1);
        p.insert("body".into(), json!("x"));
        assert!(update(&db.conn(), s.id, &p).is_err(), "Text ist nicht änderbar");
        assert!(import_eml(&mut db.conn(), b"   ", false).is_err());
    }

    #[test]
    fn drafts_require_approval() {
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        let s = import_eml(&mut db.conn(), &eml("Anna Schmidt <hr@muster.de>", "Einladung zum Vorstellungsgespräch", "Wir laden Sie am 19.01.2027 um 10:00 Uhr ein."), false).unwrap().unwrap();
        let t = template(&db.conn(), Some(s.id), None, "accept").unwrap();
        assert_eq!(t["to"], "hr@muster.de");
        assert_eq!(t["subject"], "Re: Einladung zum Vorstellungsgespräch");
        let body = t["body"].as_str().unwrap();
        assert!(body.starts_with("Guten Tag Anna Schmidt,") && body.contains("19.01.2027 um 10:00 Uhr") && body.ends_with("Erika Beispiel"), "{body}");
        let d = draft_create(&db.conn(), Some(s.id), Some(1), "hr@muster.de", t["subject"].as_str().unwrap(), body).unwrap();
        let id = d["id"].as_i64().unwrap();
        let g = Google::new(Endpoints::mock("http://127.0.0.1:9"), Arc::new(MemStore::default()));
        assert!(send_draft(&g, &crate::mail::Mail::new(std::sync::Arc::new(crate::google::MemStore::default()), None, None), &db, id).unwrap_err().to_string().contains("Freigabe"));
        draft_approve(&db.conn(), id, true).unwrap();
        // Änderung hebt Freigabe auf
        let d = draft_update(&db.conn(), id, "hr@muster.de", "Re: Einladung", "Gern.\n\n[Deine Antwort]").unwrap();
        assert_eq!(d["status"], "draft");
        assert!(draft_approve(&db.conn(), id, true).unwrap_err().to_string().contains("Platzhalter"));
        draft_update(&db.conn(), id, "hr@muster.de", "Re: Einladung", "Gern komme ich.").unwrap();
        assert_eq!(draft_approve(&db.conn(), id, true).unwrap()["status"], "approved");
        assert!(send_draft(&g, &crate::mail::Mail::new(std::sync::Arc::new(crate::google::MemStore::default()), None, None), &db, id).unwrap_err().to_string().contains("Kein E-Mail-Konto"));
        let m = mailto(&db.conn(), id).unwrap();
        assert!(m.starts_with("mailto:hr@muster.de?subject=Re%3A%20Einladung&body=Gern%20komme%20ich."), "{m}");
        assert!(draft_create(&db.conn(), None, None, "kaputt", "x", "y").is_err());
        let f = template(&db.conn(), None, Some(1), "followup").unwrap();
        assert_eq!(f["subject"], "Nachfrage zu meiner Bewerbung als Data Analyst");
        assert!(template(&db.conn(), None, None, "x").is_err());
    }

    #[test]
    fn gmail_sync_and_send_with_mock() {
        let msg = json!({"id": "g1", "threadId": "t1", "internalDate": "1800000000000", "payload": {"mimeType": "text/plain", "headers": [
            {"name": "From", "value": "HR <hr@muster.de>"}, {"name": "Subject", "value": "Eingangsbestätigung Ihrer Bewerbung"}, {"name": "Message-ID", "value": "<g1@muster>"}],
            "body": {"data": "V2lyIGhhYmVuIElocmUgQmV3ZXJidW5nIGVyaGFsdGVuLg"}}});
        let m2 = msg.clone();
        let (base, log) = mock::serve(move |m, p, body| {
            if m == "GET" && p.starts_with("/gmail/v1/users/me/messages?") {
                assert!(p.contains("muster.de"), "Firmendomain in der Abfrage");
                (200, json!({"messages": [{"id": "g1", "threadId": "t1"}]}).to_string())
            } else if p.starts_with("/gmail/v1/users/me/messages/g1") {
                (200, m2.to_string())
            } else if p == "/gmail/v1/users/me/messages/send" {
                let v: Value = serde_json::from_str(body).unwrap();
                assert_eq!(v["threadId"], "t1");
                (200, json!({"id": "s1"}).to_string())
            } else {
                (404, "{}".into())
            }
        });
        let g = Google::new(Endpoints::mock(&base), Arc::new(MemStore::default()));
        let db = Db::open_in_memory().unwrap();
        seed(&db);
        assert!(sync_gmail(&g, &db, "manual").is_err(), "ohne Konto");
        db.conn().execute("INSERT INTO mail_accounts (email) VALUES ('ich@gmail.com')", []).unwrap();
        g.save_tokens("ich@gmail.com", &Tokens { access_token: "t".into(), refresh_token: "r".into(), expires_at: Utc::now().timestamp() + 3600, scope: String::new() }).unwrap();
        let s = sync_gmail(&g, &db, "manual").unwrap();
        assert_eq!((s.fetched, s.new), (1, 1));
        let s = sync_gmail(&g, &db, "auto").unwrap();
        assert_eq!((s.fetched, s.new), (1, 0), "bekannte IDs werden nicht erneut geladen");
        assert_eq!(log.lock().unwrap().iter().filter(|x| x.1.starts_with("/gmail/v1/users/me/messages/g1")).count(), 1);
        let r = runs(&db.conn(), 10).unwrap();
        assert_eq!((r.len(), r[0]["trigger"].as_str(), r[1]["new_count"].as_i64()), (2, Some("auto"), Some(1)));
        let eid: i64 = db.conn().query_row("SELECT id FROM emails", [], |r| r.get(0)).unwrap();
        let d = draft_create(&db.conn(), Some(eid), Some(1), "hr@muster.de", "Re: Eingangsbestätigung", "Vielen Dank!").unwrap();
        let id = d["id"].as_i64().unwrap();
        draft_approve(&db.conn(), id, true).unwrap();
        assert_eq!(send_draft(&g, &crate::mail::Mail::new(std::sync::Arc::new(crate::google::MemStore::default()), None, None), &db, id).unwrap()["status"], "sent");
        assert!(draft_update(&db.conn(), id, "hr@muster.de", "x", "y").is_err());
    }
}

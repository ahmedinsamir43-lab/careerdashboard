//! Job Discovery: Quellen-Adapter, Normalisierung, Dublettenerkennung, Matching, Suchläufe.

pub mod adapters;
pub mod browser;
pub mod matching;
pub mod portals;
pub mod runner;
pub mod sources;

use crate::error::AppResult;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Einheitliches Stellenformat aller Adapter. Felder, die eine Quelle nicht liefert, bleiben leer –
/// es wird nichts ergänzt oder erfunden.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct JobPosting {
    pub source: String,
    pub external_id: String,
    pub url: String,
    pub title: String,
    pub company: String,
    pub location: String,
    pub remote_type: String, // '' | onsite | hybrid | remote
    pub employment_type: String,
    pub salary_min: Option<f64>,
    pub salary_max: Option<f64>,
    pub salary_text: String,
    pub published_at: Option<String>,
    pub valid_through: Option<String>,
    pub description: String,
    pub tasks: String,
    pub requirements: String,
}

impl JobPosting {
    pub fn is_partial(&self) -> bool {
        self.description.trim().is_empty() && self.tasks.trim().is_empty() && self.requirements.trim().is_empty()
    }
}

// ----------------------------------------------------------------------------- Textaufbereitung

/// Wandelt HTML in lesbaren Text (Absätze/Listen bleiben als Zeilen erhalten). Kein Rendering,
/// keine Skripte – nur Tags entfernen und Entities dekodieren.
pub fn html_to_text(html: &str) -> String {
    let re_drop = regex::Regex::new(r"(?is)<(script|style|noscript|template)[^>]*>.*?</(script|style|noscript|template)>").unwrap();
    let s = re_drop.replace_all(html, " ");
    let re_li = regex::Regex::new(r"(?i)<li[^>]*>").unwrap();
    let s = re_li.replace_all(&s, "\n- ");
    let re_br = regex::Regex::new(r"(?i)<(br|/p|/div|/h[1-6]|/li|/ul|/ol|/tr|p|h[1-6])\b[^>]*>").unwrap();
    let s = re_br.replace_all(&s, "\n");
    let re_tag = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let s = re_tag.replace_all(&s, "");
    let s = decode_entities(&s);
    let mut out = Vec::new();
    for line in s.lines() {
        let l = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() || l == "-" {
            if out.last().is_some_and(|x: &String| !x.is_empty()) {
                out.push(String::new());
            }
        } else {
            // Leerzeilen zwischen Listenpunkten entfernen
            if l.starts_with("- ") && out.len() >= 2 && out[out.len() - 1].is_empty() && out[out.len() - 2].starts_with("- ") {
                out.pop();
            }
            out.push(l);
        }
    }
    out.join("\n").trim().to_string()
}

pub fn decode_entities(s: &str) -> String {
    let re = regex::Regex::new(r"&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z]+);").unwrap();
    re.replace_all(s, |c: &regex::Captures| {
        let e = &c[1];
        let ch = if let Some(h) = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")) {
            u32::from_str_radix(h, 16).ok().and_then(char::from_u32)
        } else if let Some(d) = e.strip_prefix('#') {
            d.parse().ok().and_then(char::from_u32)
        } else {
            match e {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "auml" => Some('ä'),
                "ouml" => Some('ö'),
                "uuml" => Some('ü'),
                "Auml" => Some('Ä'),
                "Ouml" => Some('Ö'),
                "Uuml" => Some('Ü'),
                "szlig" => Some('ß'),
                "euro" => Some('€'),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "bull" => Some('•'),
                "hellip" => Some('…'),
                _ => None,
            }
        };
        ch.map(String::from).unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}

/// Teilt eine Beschreibung anhand typischer Überschriften in Aufgaben und Anforderungen.
pub fn split_sections(text: &str) -> (String, String) {
    let task_h = regex::Regex::new(r"(?i)^(ihre|deine|your)?\s*(aufgaben|tätigkeiten|tasks|responsibilities|was dich erwartet|das erwartet dich|what you('|’)ll do|deine rolle|your role)\b").unwrap();
    let req_h = regex::Regex::new(r"(?i)^(ihr|dein|your)?\s*(profil|anforderungen|qualifikation(en)?|requirements|qualifications|was du mitbringst|das bringst du mit|what you bring|what we('|’)re looking for|skills)\b").unwrap();
    let other_h = regex::Regex::new(r"(?i)^(wir bieten|was wir bieten|unser angebot|benefits|what we offer|über uns|about us|kontakt|contact|deine vorteile|ihre vorteile)\b").unwrap();
    let (mut tasks, mut reqs) = (Vec::new(), Vec::new());
    let mut mode = 0; // 0 none, 1 tasks, 2 reqs
    for line in text.lines() {
        let l = line.trim().trim_end_matches(':');
        if l.len() < 60 && task_h.is_match(l) {
            mode = 1;
            continue;
        }
        if l.len() < 60 && req_h.is_match(l) {
            mode = 2;
            continue;
        }
        if l.len() < 60 && other_h.is_match(l) {
            mode = 0;
            continue;
        }
        match mode {
            1 => tasks.push(line.trim()),
            2 => reqs.push(line.trim()),
            _ => {}
        }
    }
    (tasks.join("\n").trim().to_string(), reqs.join("\n").trim().to_string())
}

// ----------------------------------------------------------------------------- Normalisierung

/// Stellentitel ohne Genderzusätze und Füllzeichen, klein geschrieben.
pub fn normalize_title(t: &str) -> String {
    let lower = t.to_lowercase();
    let re_gender = regex::Regex::new(r"\((?:[mwfdx]\s*[/|,]\s*){1,3}[mwfdx]\)|\b[mwfd]\s*/\s*[mwfd](\s*/\s*[mwfdx])?\b|\(all genders?\)|\(gn\)|\*in\b|:in\b|/in\b|\(in\)").unwrap();
    let s = re_gender.replace_all(&lower, " ");
    let re_non = regex::Regex::new(r"[^\p{L}\p{N}+#]+").unwrap();
    re_non.replace_all(&s, " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Unternehmensname ohne Rechtsform.
pub fn normalize_company(c: &str) -> String {
    let lower = c.to_lowercase().replace('&', " und ");
    let re_non = regex::Regex::new(r"[^\p{L}\p{N}]+").unwrap();
    let s = re_non.replace_all(&lower, " ");
    const FORMS: &[&str] = &["gmbh", "ag", "se", "kg", "kgaa", "ohg", "gbr", "ug", "co", "mbh", "und", "inc", "ltd", "llc", "plc", "bv", "b", "v", "e", "eg", "group", "gruppe", "holding", "deutschland", "germany"];
    let words: Vec<&str> = s.split_whitespace().filter(|w| !FORMS.contains(w)).collect();
    if words.is_empty() { s.split_whitespace().collect::<Vec<_>>().join(" ") } else { words.join(" ") }
}

pub fn normalize_city(l: &str) -> String {
    let first = l.split([',', '/', '(', '|', ';']).next().unwrap_or("");
    let re = regex::Regex::new(r"\d{5}").unwrap();
    re.replace_all(&first.to_lowercase(), "").trim().to_string()
}

/// Fingerabdruck für quellenübergreifende Dubletten: Unternehmen + Titel + Ort (normalisiert).
pub fn fingerprint(p: &JobPosting) -> String {
    format!("{}|{}|{}", normalize_company(&p.company), normalize_title(&p.title), normalize_city(&p.location))
}

fn tokens(s: &str) -> std::collections::HashSet<String> {
    s.split_whitespace().filter(|w| w.len() > 1).map(String::from).collect()
}

/// Ähnlichkeit zweier normalisierter Titel (Jaccard über Wörter).
pub fn title_similarity(a: &str, b: &str) -> f64 {
    let (ta, tb) = (tokens(a), tokens(b));
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    ta.intersection(&tb).count() as f64 / ta.union(&tb).count() as f64
}

// ----------------------------------------------------------------------------- Speicherung

#[derive(Debug, Default, Serialize, Clone)]
pub struct UpsertStats {
    pub found: usize,
    pub new: usize,
    pub duplicates: usize,
    pub known: usize,
    pub new_ids: Vec<i64>,
}

/// Sucht eine bestehende kanonische Stelle (andere Quelle oder anderer Link) mit gleichem Inhalt.
fn find_duplicate(conn: &Connection, p: &JobPosting, fp: &str) -> AppResult<Option<i64>> {
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM jobs WHERE fingerprint = ?1 AND duplicate_of IS NULL AND NOT (source = ?2 AND external_id = ?3) ORDER BY id LIMIT 1",
            params![fp, p.source, p.external_id],
            |r| r.get(0),
        )
        .optional()?
    {
        return Ok(Some(id));
    }
    // Unscharf: gleiches Unternehmen, sehr ähnlicher Titel, gleicher oder unbekannter Ort
    let company = normalize_company(&p.company);
    if company.is_empty() {
        return Ok(None);
    }
    let title = normalize_title(&p.title);
    let city = normalize_city(&p.location);
    let mut st = conn.prepare("SELECT id, title, location, company FROM jobs WHERE duplicate_of IS NULL AND NOT (source = ?1 AND external_id = ?2)")?;
    let rows = st.query_map(params![p.source, p.external_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
    for row in rows {
        let (id, t, l, c) = row?;
        if normalize_company(&c) != company {
            continue;
        }
        let other_city = normalize_city(&l);
        if !(city.is_empty() || other_city.is_empty() || city == other_city) {
            continue;
        }
        if title_similarity(&title, &normalize_title(&t)) >= 0.8 {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Bereits beworben? Abgleich mit Bewerbungen (Unternehmen + ähnliche Position).
fn applied_application(conn: &Connection, p: &JobPosting) -> AppResult<Option<i64>> {
    let company = normalize_company(&p.company);
    if company.is_empty() {
        return Ok(None);
    }
    let title = normalize_title(&p.title);
    let mut st = conn.prepare("SELECT a.id, a.position, c.name, a.job_url FROM applications a JOIN companies c ON c.id = a.company_id")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
    for row in rows {
        let (id, pos, comp, url) = row?;
        if !p.url.is_empty() && url == p.url {
            return Ok(Some(id));
        }
        if normalize_company(&comp) == company && title_similarity(&title, &normalize_title(&pos)) >= 0.6 {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Speichert Stellen: bekannte werden aktualisiert (zuletzt gesehen), neue erhalten Dublettenzuordnung,
/// Bewerbungsabgleich und Matching-Score.
pub fn upsert_postings(
    conn: &Connection,
    postings: &[JobPosting],
    profile_id: Option<i64>,
    matcher: &matching::Matcher,
) -> AppResult<UpsertStats> {
    let mut stats = UpsertStats { found: postings.len(), ..Default::default() };
    for p in postings {
        if p.title.trim().is_empty() || p.external_id.trim().is_empty() {
            continue;
        }
        let fp = fingerprint(p);
        let existing: Option<(i64, String)> = conn
            .query_row("SELECT id, completeness FROM jobs WHERE source = ?1 AND external_id = ?2", params![p.source, p.external_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let completeness = if p.is_partial() { "partial" } else { "full" };
        if let Some((id, old_completeness)) = existing {
            stats.known += 1;
            // Zuletzt gesehen; fehlende Details ergänzen, wenn jetzt vorhanden (Cache: keine erneute Detailabfrage)
            conn.execute("UPDATE jobs SET last_seen_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), state = CASE WHEN state = 'expired' THEN 'seen' ELSE state END WHERE id = ?1", [id])?;
            if old_completeness == "partial" && completeness == "full" {
                let score = matcher.score(p);
                conn.execute(
                    "UPDATE jobs SET description = ?2, tasks = ?3, requirements = ?4, completeness = 'full', score = ?5, score_details = ?6, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
                    params![id, p.description, p.tasks, p.requirements, score.total, serde_json::to_string(&score)?],
                )?;
            }
            continue;
        }
        let dup = find_duplicate(conn, p, &fp)?;
        let applied = applied_application(conn, p)?;
        let score = matcher.score(p);
        let state = if applied.is_some() { "applied" } else { "new" };
        conn.execute(
            "INSERT INTO jobs (source, external_id, url, title, company, location, remote_type, employment_type, salary_min, salary_max, salary_text,
                               published_at, valid_through, description, tasks, requirements, completeness, fingerprint, duplicate_of, state, score, score_details,
                               application_id, profile_id)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
            params![
                p.source, p.external_id, p.url, p.title.trim(), p.company.trim(), p.location.trim(), p.remote_type, p.employment_type,
                p.salary_min, p.salary_max, p.salary_text, p.published_at, p.valid_through, p.description, p.tasks, p.requirements,
                completeness, fp, dup, state, score.total, serde_json::to_string(&score)?, applied, profile_id
            ],
        )?;
        let id = conn.last_insert_rowid();
        if let Some(orig) = dup {
            stats.duplicates += 1;
            // Vollständigere Fassung wird kanonisch übernommen, wenn das Original nur teilweise ist
            let orig_partial: bool = conn.query_row("SELECT completeness = 'partial' FROM jobs WHERE id = ?1", [orig], |r| r.get(0))?;
            if orig_partial && completeness == "full" {
                conn.execute("UPDATE jobs SET duplicate_of = ?1 WHERE id = ?2 OR duplicate_of = ?2", params![id, orig])?;
                conn.execute("UPDATE jobs SET duplicate_of = NULL, state = (SELECT state FROM jobs WHERE id = ?2) WHERE id = ?1", params![id, orig])?;
            }
        } else {
            stats.new += 1;
            stats.new_ids.push(id);
        }
    }
    Ok(stats)
}

/// Markiert Stellen mit abgelaufenem Gültigkeitsdatum bzw. lange nicht mehr gesehene als abgelaufen.
pub fn mark_expired(conn: &Connection) -> AppResult<usize> {
    Ok(conn.execute(
        "UPDATE jobs SET state = 'expired', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE state IN ('new','seen')
           AND ((valid_through IS NOT NULL AND valid_through < date('now'))
             OR (source IN ('ba','watchlist','rss') AND last_seen_at < datetime('now','-21 days')))",
        [],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn normalization() {
        assert_eq!(normalize_title("Data Analyst (m/w/d)"), "data analyst");
        assert_eq!(normalize_title("Werkstudent*in Controlling (all genders)"), "werkstudent controlling");
        assert_eq!(normalize_title("Junior Consultant m/w/d – SAP"), "junior consultant sap");
        assert_eq!(normalize_company("Bertelsmann SE & Co. KGaA"), "bertelsmann");
        assert_eq!(normalize_company("Dr. Oetker GmbH"), "dr oetker");
        assert_eq!(normalize_city("33330 Gütersloh, Nordrhein-Westfalen"), "gütersloh");
        assert!(title_similarity("junior data analyst", "data analyst junior") > 0.99);
    }

    #[test]
    fn html_and_sections() {
        let t = html_to_text("<h3>Deine Aufgaben</h3><ul><li>Reports &amp; Analysen</li><li>SQL</li></ul><h3>Dein Profil</h3><p>Studium der Wirtschaftsinformatik</p><h3>Wir bieten</h3><p>Obst</p><script>alert(1)</script>");
        assert!(t.contains("- Reports & Analysen"));
        assert!(!t.contains("alert"));
        let (tasks, reqs) = split_sections(&t);
        assert_eq!(tasks, "- Reports & Analysen\n- SQL");
        assert_eq!(reqs, "Studium der Wirtschaftsinformatik");
    }

    fn posting(source: &str, id: &str, title: &str, company: &str, loc: &str, desc: &str) -> JobPosting {
        JobPosting { source: source.into(), external_id: id.into(), url: format!("https://example.org/{id}"), title: title.into(), company: company.into(), location: loc.into(), description: desc.into(), ..Default::default() }
    }

    #[test]
    fn dedupe_known_and_applied() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let m = matching::Matcher::empty();
        let a = posting("ba", "1", "Data Analyst (m/w/d)", "Muster GmbH", "33330 Gütersloh", "");
        let b = posting("mail", "x", "Data Analyst m/w/d", "Muster AG", "Gütersloh", "Volltext");
        let c = posting("rss", "y", "Senior Data Analyst", "Muster GmbH", "Gütersloh", "x");
        let s1 = upsert_postings(&conn, std::slice::from_ref(&a), None, &m).unwrap();
        assert_eq!((s1.new, s1.duplicates), (1, 0));
        let s2 = upsert_postings(&conn, &[a.clone(), b, c], None, &m).unwrap();
        assert_eq!((s2.known, s2.duplicates, s2.new), (1, 1, 1), "bekannt, Dublette, neu (Senior ist andere Stelle)");
        // Vollständigere Dublette (mail) wurde kanonisch
        let canon: (String, Option<i64>) = conn.query_row("SELECT source, duplicate_of FROM jobs WHERE external_id = 'x'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(canon.1, None);
        let ba_dup: Option<i64> = conn.query_row("SELECT duplicate_of FROM jobs WHERE external_id = '1'", [], |r| r.get(0)).unwrap();
        assert!(ba_dup.is_some());
        // Bereits beworben
        conn.execute("INSERT INTO companies (name) VALUES ('Beispiel AG')", []).unwrap();
        conn.execute("INSERT INTO applications (company_id, position, status, sort_order) VALUES (1, 'Process Analyst', 'applied', 1)", []).unwrap();
        upsert_postings(&conn, &[posting("ba", "9", "Process Analyst (w/m/d)", "Beispiel GmbH", "Bielefeld", "")], None, &m).unwrap();
        let st: String = conn.query_row("SELECT state FROM jobs WHERE external_id = '9'", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "applied");
    }

    #[test]
    fn expiry() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let mut p = posting("rss", "e", "Analyst", "X", "Y", "");
        p.valid_through = Some("2020-01-01".into());
        upsert_postings(&conn, &[p], None, &matching::Matcher::empty()).unwrap();
        assert_eq!(mark_expired(&conn).unwrap(), 1);
    }
}

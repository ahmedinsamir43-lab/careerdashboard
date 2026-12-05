//! Profil-Matching (P4–P7): regelbasierte Kompetenzmatrix zwischen Stellenanzeige und Master-Profil.
//! Deterministisch und ohne KI. Jede Anforderung wird mit Belegen aus dem Profil verknüpft
//! (erfüllt / teilweise / nicht belegt). Kategorien ohne Anforderungen werden nicht bewertet und
//! nicht mitgezählt. Das Ergebnis ist eine Profil-Passung – ausdrücklich kein „ATS-Score“.

use crate::discovery::{html_to_text, matching::VOCAB, split_sections};
use crate::error::AppResult;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const CATEGORIES: &[(&str, &str)] = &[
    ("domain", "Fachkompetenz"),
    ("experience", "Erfahrung"),
    ("technical", "Technik"),
    ("education", "Ausbildung"),
    ("soft", "Soft Skills"),
    ("other", "Sonstiges"),
];

/// Standardgewichte laut Spezifikation P5 (in Prozent), in den Einstellungen änderbar.
pub fn default_weights() -> Vec<(String, f64)> {
    vec![("domain".into(), 30.0), ("experience".into(), 25.0), ("technical".into(), 20.0), ("education".into(), 10.0), ("soft".into(), 10.0), ("other".into(), 5.0)]
}

#[derive(Debug, Clone, Default)]
pub struct ProfileData {
    pub headline: String,
    pub summary: String,
    /// (Name, Kategorie, Niveau 1–5, Suchbegriffe)
    pub skills: Vec<(String, String, i64, Vec<String>)>,
    /// (Titel, Unternehmen, Text, Monate)
    pub experience: Vec<(String, String, String, f64)>,
    /// (Abschluss, Fach, Einrichtung)
    pub education: Vec<(String, String, String)>,
    pub certificates: Vec<String>,
    /// (Sprache, Niveau)
    pub languages: Vec<(String, String)>,
    pub projects: Vec<(String, String)>,
}

fn months_between(start: Option<String>, end: Option<String>, current: bool) -> f64 {
    let parse = |s: &str| -> Option<(i32, u32)> {
        let mut it = s.split('-');
        Some((it.next()?.parse().ok()?, it.next().and_then(|m| m.parse().ok()).unwrap_or(1)))
    };
    let Some((y1, m1)) = start.as_deref().and_then(parse) else { return 0.0 };
    let (y2, m2) = if current || end.is_none() {
        let now = chrono::Utc::now().date_naive();
        (chrono::Datelike::year(&now), chrono::Datelike::month(&now))
    } else {
        match end.as_deref().and_then(parse) {
            Some(x) => x,
            None => return 0.0,
        }
    };
    (((y2 - y1) * 12 + m2 as i32 - m1 as i32) as f64).max(0.0) + 1.0
}

impl ProfileData {
    pub fn load(conn: &Connection) -> AppResult<Self> {
        let mut p = ProfileData::default();
        (p.headline, p.summary) = conn.query_row("SELECT headline, summary || ' ' || career_goals FROM profile WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut st = conn.prepare("SELECT name, category, level, keywords FROM profile_skills ORDER BY sort_order, id")?;
        p.skills = st
            .query_map([], |r| {
                let kw: String = r.get(3)?;
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, kw.split([',', ';']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()))
            })?
            .collect::<Result<_, _>>()?;
        let mut st = conn.prepare(
            "SELECT title, company, description || ' ' || task || ' ' || approach || ' ' || methods || ' ' || technologies || ' ' || result || ' ' || impact,
                    start_date, end_date, current FROM profile_experience ORDER BY sort_order, id",
        )?;
        p.experience = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, months_between(r.get(3)?, r.get(4)?, r.get(5)?))))?
            .collect::<Result<_, _>>()?;
        let mut st = conn.prepare("SELECT degree, field, institution FROM profile_education ORDER BY sort_order, id")?;
        p.education = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        let mut st = conn.prepare("SELECT name || ' ' || issuer FROM profile_certificates")?;
        p.certificates = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut st = conn.prepare("SELECT language, level FROM profile_languages")?;
        p.languages = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let mut st = conn.prepare("SELECT name, problem || ' ' || approach || ' ' || methods || ' ' || technologies || ' ' || result FROM profile_projects")?;
        p.projects = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(p)
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty() && self.experience.is_empty() && self.education.is_empty()
    }

    /// Gesamter Profiltext (klein) für Belegprüfungen.
    pub fn corpus(&self) -> String {
        let mut s = format!("{} {}", self.headline, self.summary);
        for (n, _, _, kw) in &self.skills {
            s.push_str(&format!(" {n} {}", kw.join(" ")));
        }
        for (t, c, d, _) in &self.experience {
            s.push_str(&format!(" {t} {c} {d}"));
        }
        for (d, f, i) in &self.education {
            s.push_str(&format!(" {d} {f} {i}"));
        }
        for c in &self.certificates {
            s.push_str(&format!(" {c}"));
        }
        for (l, lv) in &self.languages {
            s.push_str(&format!(" {l} {lv}"));
        }
        for (n, d) in &self.projects {
            s.push_str(&format!(" {n} {d}"));
        }
        s.to_lowercase()
    }

    /// Kompakte Profilzusammenfassung für KI-Agenten (begrenzte Länge, kleine Kontexte).
    pub fn compact(&self, max: usize) -> String {
        let mut s = String::new();
        if !self.headline.is_empty() {
            s.push_str(&format!("Kopfzeile: {}\n", self.headline));
        }
        if !self.skills.is_empty() {
            s.push_str(&format!("Skills: {}\n", self.skills.iter().map(|(n, _, l, _)| format!("{n} ({l}/5)")).collect::<Vec<_>>().join(", ")));
        }
        for (t, c, d, m) in &self.experience {
            s.push_str(&format!("Erfahrung: {t} bei {c} ({:.0} Monate): {}\n", m, d.split_whitespace().take(40).collect::<Vec<_>>().join(" ")));
        }
        for (d, f, i) in &self.education {
            s.push_str(&format!("Ausbildung: {d} {f}, {i}\n"));
        }
        if !self.certificates.is_empty() {
            s.push_str(&format!("Zertifikate: {}\n", self.certificates.join(", ")));
        }
        if !self.languages.is_empty() {
            s.push_str(&format!("Sprachen: {}\n", self.languages.iter().map(|(l, v)| format!("{l} {v}")).collect::<Vec<_>>().join(", ")));
        }
        for (n, d) in &self.projects {
            s.push_str(&format!("Projekt: {n}: {}\n", d.split_whitespace().take(25).collect::<Vec<_>>().join(" ")));
        }
        s.chars().take(max).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Requirement {
    pub id: usize,
    pub text: String,
    pub category: String,
    pub must: bool,
    /// met | partial | missing
    pub status: String,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CategoryScore {
    pub key: String,
    pub label: String,
    pub weight: f64,
    pub score: Option<f64>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MatchReport {
    /// 0–100 über bewertbare Kategorien; None ohne erkennbare Anforderungen oder ohne Profil
    pub score: Option<f64>,
    pub categories: Vec<CategoryScore>,
    pub requirements: Vec<Requirement>,
    pub keywords: Vec<(String, bool)>,
    pub missing_must: Vec<String>,
    pub suggestions: Vec<String>,
    pub notes: Vec<String>,
    pub method: String,
}

fn re(p: &str) -> regex::Regex {
    regex::Regex::new(p).unwrap()
}

/// Zerlegt eine Anzeige in einzelne Anforderungen (aus dem Anforderungsabschnitt, sonst Aufzählungen).
pub fn extract_requirements(job_text: &str) -> Vec<(String, bool)> {
    let text = if job_text.contains('<') { html_to_text(job_text) } else { job_text.to_string() };
    let (_, reqs) = split_sections(&text);
    let source = if reqs.trim().is_empty() { text.clone() } else { reqs };
    let bullet = re(r"^\s*(?:[-•*·▪●◦–]|\d+[.)])\s*");
    let has_bullets = source.lines().any(|l| bullet.is_match(l));
    let can = re(r"(?i)wünschenswert|von vorteil|idealerweise|nice to have|ein plus|optional|gerne auch|preferred|bonus|wäre schön|vorteilhaft|plus\b");
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut seen = HashSet::new();
    for line in source.lines() {
        // Mit Aufzählung: nur Aufzählungspunkte (Fließtext/Einleitung ignorieren)
        if has_bullets && !bullet.is_match(line) {
            continue;
        }
        let l = bullet.replace(line, "").trim().trim_end_matches(['.', ';', ',']).to_string();
        // Mehrere Anforderungen in einem Satz bleiben zusammen (Belegprüfung erfolgt je Begriff)
        if l.chars().count() < 6 || l.chars().count() > 300 || l.ends_with(':') {
            continue;
        }
        if seen.insert(l.to_lowercase()) {
            out.push((l.clone(), !can.is_match(&l)));
        }
        if out.len() >= 40 {
            break;
        }
    }
    out
}

fn categorize(req: &str, technical_terms: &[String]) -> &'static str {
    let l = req.to_lowercase();
    if re(r"(?i)(deutsch|englisch|französisch|spanisch|german|english|sprachkenntnis|führerschein|reisebereitschaft|driving licen)").is_match(&l) {
        return "other";
    }
    if re(r"(?i)(studium|abschluss|ausbildung|bachelor|master|diplom|promotion|degree|university|hochschul|berufsausbildung|weiterbildung)").is_match(&l) {
        return "education";
    }
    if re(r"(?i)(\d+\+?\s*(jahre|years)|berufserfahrung|praxiserfahrung|years of experience|erste erfahrung|mehrjährige)").is_match(&l) {
        return "experience";
    }
    if VOCAB.iter().filter(|v| !is_language(v)).any(|v| contains_term(&l, v)) || technical_terms.iter().any(|t| contains_term(&l, t)) {
        return "technical";
    }
    if re(r"(?i)(team|kommunikat|selbstständig|eigenverantwort|analytisch|strukturiert|zuverlässig|belastbar|flexib|lösungsorient|kundenorient|organisationstalent|communication|teamplayer|proaktiv|hands-on|motivation|sorgfalt)").is_match(&l) {
        return "soft";
    }
    "domain"
}

fn is_language(v: &str) -> bool {
    ["Englisch", "Französisch", "Spanisch", "Führerschein"].contains(&v)
}

pub fn contains_term(haystack_lower: &str, term: &str) -> bool {
    let t = term.trim().to_lowercase();
    if t.chars().count() < 2 {
        return false;
    }
    contains_word(haystack_lower, &t)
}

/// `needle` (kleingeschrieben, nicht leer) kommt als ganzes Wort/ganze Phrase in `hay` (kleingeschrieben) vor:
/// davor und danach kein Buchstabe und keine Ziffer. Ohne Regex – wird je Begriff und Bewerbung hundertfach
/// aufgerufen; eine Unicode-Regex pro Aufruf kostete im Performancetest über eine Sekunde.
pub fn contains_word(hay: &str, needle: &str) -> bool {
    !needle.is_empty()
        && hay.match_indices(needle).any(|(i, m)| {
            let before = hay[..i].chars().next_back();
            let after = hay[i + m.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
}

const STOP: &[&str] = &[
    "und", "oder", "mit", "der", "die", "das", "den", "dem", "des", "ein", "eine", "einer", "eines", "für", "von", "im", "in", "zu", "zur", "zum", "auf", "bei", "sowie",
    "sehr", "gute", "guten", "gutes", "erste", "ersten", "kenntnisse", "erfahrung", "erfahrungen", "idealerweise", "bereich", "bereichen", "of", "and", "the", "with", "in", "for",
    "you", "your", "have", "skills", "knowledge", "experience", "wünschenswert", "vorteil", "ihre", "deine", "dein", "ihr", "hast", "bringst", "mit", "sie", "du", "als", "eine",
    "abgeschlossenes", "abgeschlossene", "fundierte", "fundiertes", "ausgeprägte", "ausgeprägtes", "hohe", "hohes", "starke", "plus",
];

pub(crate) fn content_tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#')
        .filter(|w| w.chars().count() >= 4 && !STOP.contains(w))
        .map(String::from)
        .collect()
}

fn lang_rank(l: &str) -> u8 {
    match l {
        "native" => 7,
        "C2" => 6,
        "C1" => 5,
        "B2" => 4,
        "B1" => 3,
        "A2" => 2,
        "A1" => 1,
        _ => 0,
    }
}

fn evidence_for(req: &str, cat: &str, p: &ProfileData, corpus: &str) -> (String, Vec<String>) {
    let l = req.to_lowercase();
    let mut ev = Vec::new();
    // Sprachen
    for (name, de, en) in [("Deutsch", "deutsch", "german"), ("Englisch", "englisch", "english"), ("Französisch", "französisch", "french"), ("Spanisch", "spanisch", "spanish")] {
        if l.contains(de) || l.contains(en) {
            let need = if re(r"(?i)verhandlungssicher|fließend|sehr gut|exzellent|fluent|excellent|business").is_match(&l) { 5 } else if re(r"(?i)\bgut|good").is_match(&l) { 4 } else { 3 };
            match p.languages.iter().find(|(x, _)| x.to_lowercase().contains(de) || x.to_lowercase().contains(en) || x.eq_ignore_ascii_case(name)) {
                Some((x, lv)) if lang_rank(lv) >= need => return ("met".into(), vec![format!("Sprache: {x} {lv}")]),
                Some((x, lv)) => return ("partial".into(), vec![format!("Sprache: {x} {lv} (gefordert höher)")]),
                None => {}
            }
        }
    }
    // Berufserfahrung in Jahren
    if let Some(c) = re(r"(\d+)\+?\s*(?:jahre|years)").captures(&l) {
        let need: f64 = c[1].parse().unwrap_or(0.0);
        let have = p.experience.iter().map(|e| e.3).sum::<f64>() / 12.0;
        if have > 0.0 {
            let ev = vec![format!("Berufserfahrung gesamt ca. {have:.1} Jahre (aus Profildaten berechnet)")];
            return (if have + 0.01 >= need { "met" } else if have >= need * 0.5 { "partial" } else { "missing" }.into(), ev);
        }
    }
    // Skills (Name/Synonyme)
    for (n, _, lv, kw) in &p.skills {
        if contains_term(&l, n) || kw.iter().any(|k| contains_term(&l, k)) {
            ev.push(format!("Skill: {n} (Niveau {lv}/5)"));
        }
    }
    // Ausbildung
    if cat == "education" {
        for (d, f, i) in &p.education {
            let toks = content_tokens(&format!("{d} {f}"));
            if toks.iter().any(|t| l.contains(t.as_str())) || (l.contains("studium") && !d.is_empty()) {
                ev.push(format!("Ausbildung: {d} {f} ({i})").replace("  ", " "));
            }
        }
    }
    // Fachbegriffe in Erfahrung/Projekten/Zertifikaten
    let toks = content_tokens(req);
    for (t, c, d, _) in &p.experience {
        let txt = format!("{t} {d}").to_lowercase();
        let hits: Vec<&String> = toks.iter().filter(|w| contains_term(&txt, w)).collect();
        if hits.len() >= 2 || hits.iter().any(|w| w.chars().count() >= 7) || VOCAB.iter().any(|v| contains_term(&l, v) && contains_term(&txt, v)) {
            ev.push(format!("Erfahrung: {t} bei {c}"));
        }
    }
    for (n, d) in &p.projects {
        let txt = format!("{n} {d}").to_lowercase();
        if VOCAB.iter().any(|v| contains_term(&l, v) && contains_term(&txt, v)) || toks.iter().filter(|w| contains_term(&txt, w)).count() >= 2 {
            ev.push(format!("Projekt: {n}"));
        }
    }
    for c in &p.certificates {
        // Wie bei der Erfahrung: ein einzelnes allgemeines Wort („Data“) reicht nicht als Beleg
        let cl = c.to_lowercase();
        let hits: Vec<&String> = toks.iter().filter(|w| contains_term(&cl, w)).collect();
        if hits.len() >= 2 || hits.iter().any(|w| w.chars().count() >= 7) || VOCAB.iter().any(|v| contains_term(&l, v) && contains_term(&cl, v)) {
            ev.push(format!("Zertifikat: {c}"));
        }
    }
    ev.dedup();
    if !ev.is_empty() {
        // Direkt belegt, wenn ein Skill/Zertifikat/Ausbildung passt oder mehrere Belege vorliegen
        let direct = ev.iter().any(|e| e.starts_with("Skill") || e.starts_with("Zertifikat") || e.starts_with("Ausbildung")) || ev.len() >= 2;
        return (if direct { "met" } else { "partial" }.into(), ev);
    }
    // Schwacher Hinweis: Begriffe kommen irgendwo im Profil vor
    let hits = toks.iter().filter(|w| contains_term(corpus, w)).count();
    if !toks.is_empty() && hits * 2 >= toks.len() && hits >= 1 {
        return ("partial".into(), vec![format!("Begriffe im Profil erwähnt: {}", toks.iter().filter(|w| contains_term(corpus, w)).cloned().collect::<Vec<_>>().join(", "))]);
    }
    ("missing".into(), vec![])
}

/// Berechnet die Kompetenzmatrix und den gewichteten Score.
pub fn analyze(job_text: &str, profile: &ProfileData, weights: &[(String, f64)]) -> MatchReport {
    let mut rep = MatchReport { method: "regelbasiert".into(), ..Default::default() };
    let corpus = profile.corpus();
    let tech_terms: Vec<String> = profile.skills.iter().filter(|s| s.1 == "technical").flat_map(|s| std::iter::once(s.0.clone()).chain(s.3.clone())).collect();
    for (i, (text, must)) in extract_requirements(job_text).into_iter().enumerate() {
        let cat = categorize(&text, &tech_terms);
        let (status, evidence) = evidence_for(&text, cat, profile, &corpus);
        rep.requirements.push(Requirement { id: i + 1, text, category: cat.into(), must, status, evidence });
    }
    let job_lower = job_text.to_lowercase();
    rep.keywords = VOCAB.iter().filter(|v| contains_term(&job_lower, v)).map(|v| (v.to_string(), contains_term(&corpus, v))).collect();
    if profile.is_empty() {
        rep.notes.push("Master-Profil ist leer – ohne Skills, Erfahrung oder Ausbildung ist keine Bewertung möglich.".into());
    }
    if rep.requirements.is_empty() {
        rep.notes.push("Keine Anforderungen erkannt (Anzeige fehlt oder ohne Anforderungsabschnitt/Aufzählung).".into());
    }
    let mut total = (0.0, 0.0);
    for (key, label) in CATEGORIES {
        let w = weights.iter().find(|(k, _)| k == key).map(|x| x.1).unwrap_or(0.0);
        let reqs: Vec<&Requirement> = rep.requirements.iter().filter(|r| r.category == *key).collect();
        let score = if reqs.is_empty() || profile.is_empty() {
            None
        } else {
            let (got, max): (f64, f64) = reqs.iter().fold((0.0, 0.0), |a, r| {
                let wt = if r.must { 2.0 } else { 1.0 };
                let v = match r.status.as_str() { "met" => 1.0, "partial" => 0.5, _ => 0.0 };
                (a.0 + v * wt, a.1 + wt)
            });
            Some((got / max * 100.0).round())
        };
        if let Some(s) = score {
            total.0 += s * w;
            total.1 += w;
        }
        rep.categories.push(CategoryScore { key: key.to_string(), label: label.to_string(), weight: w, score, count: reqs.len() });
    }
    rep.score = (total.1 > 0.0).then(|| (total.0 / total.1).round());
    rep.missing_must = rep.requirements.iter().filter(|r| r.must && r.status == "missing").map(|r| r.text.clone()).collect();
    // Verbesserungsvorschläge (ohne Erfindungen)
    for r in rep.requirements.iter().filter(|r| r.status == "partial" && r.must).take(5) {
        rep.suggestions.push(format!("„{}“ ist nur indirekt belegt ({}) – im Lebenslauf konkreter beschreiben, sofern zutreffend.", r.text, r.evidence.join("; ")));
    }
    let kw_missing: Vec<String> = rep.keywords.iter().filter(|(_, ok)| !ok).map(|(k, _)| k.clone()).take(8).collect();
    if !kw_missing.is_empty() {
        rep.suggestions.push(format!("Begriffe der Anzeige ohne Beleg im Profil: {} – nur ergänzen, wenn tatsächlich vorhanden.", kw_missing.join(", ")));
    }
    if !rep.missing_must.is_empty() {
        rep.suggestions.push(format!("{} Pflichtanforderung(en) nicht belegt – im Anschreiben ggf. Übertragbares oder Lernbereitschaft begründen, keine Qualifikationen behaupten.", rep.missing_must.len()));
    }
    rep
}

pub fn load_weights(conn: &Connection) -> Vec<(String, f64)> {
    let raw: Option<String> = conn.query_row("SELECT value FROM settings WHERE key = 'matching.weights'", [], |r| r.get(0)).ok();
    let mut w = default_weights();
    if let Some(v) = raw.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) {
        for (k, x) in w.iter_mut() {
            if let Some(n) = v[k.as_str()].as_f64().filter(|n| (0.0..=100.0).contains(n)) {
                *x = n;
            }
        }
    }
    w
}


// ----------------------------------------------------------------------------- Persistenz

/// Gespeicherter Bericht (regelbasiert); KI-Teil folgt optional über `apply_ai`.
pub struct Stored {
    pub id: i64,
    pub subject_type: String,
    pub subject_id: i64,
    pub title: String,
    pub report: MatchReport,
}

fn subject_text(conn: &Connection, subject_type: &str, id: i64) -> AppResult<(String, String)> {
    let sql = match subject_type {
        "application" => "SELECT position, job_description FROM applications WHERE id = ?1",
        "job" => "SELECT title, description FROM jobs WHERE id = ?1",
        _ => return Err(crate::error::AppError::Validation("Ungültiger Bezug".into())),
    };
    conn.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| crate::error::AppError::NotFound(format!("{subject_type} {id}")))
}

/// Analysiert eine Bewerbung oder Stelle und speichert den Bericht. Bei Bewerbungen wird
/// `match_score` (regelbasiert) aktualisiert – in einer Transaktion.
pub fn analyze_subject(conn: &mut Connection, subject_type: &str, id: i64) -> AppResult<Stored> {
    let (title, text) = subject_text(conn, subject_type, id)?;
    if text.trim().is_empty() {
        return Err(crate::error::AppError::Validation("Keine Stellenanzeige hinterlegt – bitte den Anzeigentext einfügen.".into()));
    }
    let profile = ProfileData::load(conn)?;
    let report = analyze(&text, &profile, &load_weights(conn));
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO match_reports (subject_type, subject_id, rule_score, report) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![subject_type, id, report.score, serde_json::to_string(&report)?],
    )?;
    let rid = tx.last_insert_rowid();
    if subject_type == "application" {
        tx.execute("UPDATE applications SET match_score = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1", rusqlite::params![id, report.score])?;
    }
    tx.commit()?;
    Ok(Stored { id: rid, subject_type: subject_type.into(), subject_id: id, title, report })
}

pub fn analyze_application(conn: &mut Connection, id: i64) -> AppResult<Stored> {
    analyze_subject(conn, "application", id)
}

/// Eingabe für den Agenten `profile_matcher`.
pub fn ai_input(conn: &Connection, s: &Stored) -> AppResult<serde_json::Value> {
    let profile = ProfileData::load(conn)?;
    if profile.is_empty() {
        return Err(crate::error::AppError::Validation("Master-Profil ist leer – keine KI-Einschätzung möglich.".into()));
    }
    if s.report.requirements.is_empty() {
        return Err(crate::error::AppError::Validation("Keine Anforderungen erkannt – keine KI-Einschätzung möglich.".into()));
    }
    let reqs: Vec<serde_json::Value> = s.report.requirements.iter().map(|r| serde_json::json!({"id": r.id, "text": r.text, "must": r.must})).collect();
    Ok(serde_json::json!({"requirements": reqs, "profile": profile.compact(5000), "profile_corpus": profile.corpus(), "job_title": s.title}))
}

pub fn link_ai_job(conn: &Connection, report_id: i64, job_id: i64) -> AppResult<()> {
    conn.execute("UPDATE match_reports SET ai_job_id = ?2, ai_score = NULL WHERE id = ?1", [report_id, job_id])?;
    Ok(())
}

/// KI-Score aus den Einzelbewertungen (gleiche Gewichtung wie die Regeln: Pflicht 2, Kann 1;
/// erfüllt 1, teilweise 0,5). Unbelegte Bewertungen sind bereits auf „teilweise“ herabgestuft.
pub fn ai_score(report: &MatchReport, output: &serde_json::Value) -> Option<f64> {
    let a = output["assessments"].as_array()?;
    let (mut got, mut max) = (0.0f64, 0.0f64);
    for r in &report.requirements {
        let wt = if r.must { 2.0 } else { 1.0 };
        let st = a.iter().find(|x| x["id"].as_u64() == Some(r.id as u64)).and_then(|x| x["status"].as_str()).unwrap_or("missing");
        got += wt * match st { "met" => 1.0, "partial" => 0.5, _ => 0.0 };
        max += wt;
    }
    (max > 0.0).then(|| (got / max * 100.0).round())
}

/// Hybrid-Score (P4): 60 % Regeln, 40 % KI. Ohne einen der Teile kein Hybrid.
pub fn hybrid(rule: Option<f64>, ai: Option<f64>) -> Option<f64> {
    Some((rule? * 0.6 + ai? * 0.4).round())
}

/// Wird vom KI-Worker nach Abschluss eines `profile_matcher`-Auftrags aufgerufen.
pub fn apply_ai(conn: &mut Connection, job_id: i64, output: &serde_json::Value) -> AppResult<()> {
    let row: Option<(i64, String, i64, Option<f64>, String)> = conn
        .query_row("SELECT id, subject_type, subject_id, rule_score, report FROM match_reports WHERE ai_job_id = ?1 ORDER BY id DESC LIMIT 1", [job_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .optional()?;
    let Some((rid, st, sid, rule, rep)) = row else { return Ok(()) };
    let report: MatchReport = serde_json::from_str(&rep)?;
    let ai = ai_score(&report, output);
    let tx = conn.transaction()?;
    tx.execute("UPDATE match_reports SET ai_score = ?2 WHERE id = ?1", rusqlite::params![rid, ai])?;
    if st == "application" {
        if let Some(h) = hybrid(rule, ai) {
            tx.execute("UPDATE applications SET match_score = ?2 WHERE id = ?1", rusqlite::params![sid, h])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Neuester Bericht inkl. KI-Teil (Auftragsstatus, Bewertungen, Hybrid-Score).
pub fn latest(conn: &Connection, subject_type: &str, id: i64) -> AppResult<Option<serde_json::Value>> {
    use serde_json::{json, Value};
    let parse = |s: Option<String>| s.and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    let row = conn
        .query_row(
            "SELECT id, rule_score, ai_score, report, ai_job_id, created_at FROM match_reports WHERE subject_type = ?1 AND subject_id = ?2 ORDER BY id DESC LIMIT 1",
            rusqlite::params![subject_type, id],
            |r| {
                let (rule, ai) = (r.get::<_, Option<f64>>(1)?, r.get::<_, Option<f64>>(2)?);
                Ok(json!({"id": r.get::<_, i64>(0)?, "rule_score": rule, "ai_score": ai, "hybrid_score": hybrid(rule, ai),
                    "report": parse(r.get(3)?), "ai_job_id": r.get::<_, Option<i64>>(4)?, "created_at": r.get::<_, String>(5)?, "ai": null}))
            },
        )
        .optional()?;
    let Some(mut v) = row else { return Ok(None) };
    if let Some(j) = v["ai_job_id"].as_i64() {
        v["ai"] = conn
            .query_row("SELECT status, output, error, model, tokens_in, tokens_out, duration_ms FROM ai_jobs WHERE id = ?1", [j], |r| {
                Ok(json!({"job_id": j, "status": r.get::<_, String>(0)?, "output": parse(r.get(1)?), "error": r.get::<_, String>(2)?, "model": r.get::<_, String>(3)?,
                    "tokens_in": r.get::<_, Option<i64>>(4)?, "tokens_out": r.get::<_, Option<i64>>(5)?, "duration_ms": r.get::<_, Option<i64>>(6)?}))
            })
            .optional()?
            .unwrap_or(Value::Null);
    }
    Ok(Some(v))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn profile() -> ProfileData {
        ProfileData {
            headline: "Data Analyst".into(),
            skills: vec![
                ("SQL".into(), "technical".into(), 4, vec![]),
                ("Power BI".into(), "technical".into(), 3, vec!["PowerBI".into()]),
                ("Teamfähigkeit".into(), "soft".into(), 4, vec!["Team".into()]),
            ],
            experience: vec![("Werkstudent Controlling".into(), "Muster GmbH".into(), "Reporting und Datenanalyse mit SQL, Aufbau von Dashboards".into(), 18.0)],
            education: vec![("B.Sc.".into(), "Wirtschaftsinformatik".into(), "FH Bielefeld".into())],
            languages: vec![("Deutsch".into(), "native".into()), ("Englisch".into(), "B2".into())],
            ..Default::default()
        }
    }

    /// Testdaten: Profil + Bewerbung 1 mit Anzeige (für Queue-Tests).
    pub fn seed_application(db: &crate::db::Db) {
        let c = db.conn();
        c.execute_batch(&format!(
            "UPDATE profile SET headline = 'Data Analyst' WHERE id = 1;
             INSERT INTO profile_skills (name, category, level) VALUES ('SQL', 'technical', 4), ('Teamfähigkeit', 'soft', 4);
             INSERT INTO profile_languages (language, level) VALUES ('Englisch', 'C1');
             INSERT INTO companies (name) VALUES ('Muster GmbH');
             INSERT INTO applications (company_id, position, job_description) VALUES (1, 'Data Analyst', '{}');",
            JOB.replace('\'', "''")
        ))
        .unwrap();
    }

    #[test]
    fn stored_report_and_hybrid() {
        let db = crate::db::Db::open_in_memory().unwrap();
        seed_application(&db);
        let s = analyze_application(&mut db.conn(), 1).unwrap();
        assert!(s.report.score.is_some());
        let ms: Option<f64> = db.conn().query_row("SELECT match_score FROM applications WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(ms, s.report.score);
        let inp = ai_input(&db.conn(), &s).unwrap();
        assert_eq!(inp["requirements"].as_array().unwrap().len(), 6);
        assert_eq!(hybrid(Some(50.0), Some(100.0)), Some(70.0));
        assert_eq!(hybrid(Some(50.0), None), None);
        let all_met: Vec<serde_json::Value> = s.report.requirements.iter().map(|r| serde_json::json!({"id": r.id, "status": "met"})).collect();
        assert_eq!(ai_score(&s.report, &serde_json::json!({"assessments": all_met})), Some(100.0));
        db.conn().execute("UPDATE applications SET job_description = '' WHERE id = 1", []).unwrap();
        assert!(analyze_application(&mut db.conn(), 1).is_err());
        assert!(latest(&db.conn(), "application", 1).unwrap().is_some());
    }

    const JOB: &str = "Deine Aufgaben\n- Reports erstellen\nDein Profil\n- Abgeschlossenes Studium der Wirtschaftsinformatik oder vergleichbar\n- Mindestens 3 Jahre Berufserfahrung im Reporting\n- Sehr gute SQL-Kenntnisse\n- Erfahrung mit Python ist von Vorteil\n- Verhandlungssichere Englischkenntnisse\n- Teamfähigkeit und analytisches Denken\nWir bieten\n- Obst";

    #[test]
    fn requirements_and_must_can() {
        let r = extract_requirements(JOB);
        assert_eq!(r.len(), 6);
        assert!(r.iter().find(|x| x.0.contains("Python")).is_some_and(|x| !x.1));
        assert!(r.iter().find(|x| x.0.contains("SQL")).is_some_and(|x| x.1));
    }

    #[test]
    fn matrix_and_score() {
        let rep = analyze(JOB, &profile(), &default_weights());
        let by = |s: &str| rep.requirements.iter().find(|r| r.text.contains(s)).unwrap().clone();
        assert_eq!((by("Studium").category.as_str(), by("Studium").status.as_str()), ("education", "met"));
        assert_eq!((by("3 Jahre").category.as_str(), by("3 Jahre").status.as_str()), ("experience", "partial")); // 1,5 von 3 Jahren
        assert_eq!((by("SQL").category.as_str(), by("SQL").status.as_str()), ("technical", "met"));
        assert_eq!(by("Python").status, "missing");
        assert_eq!((by("Englisch").category.as_str(), by("Englisch").status.as_str()), ("other", "partial"));
        assert_eq!(by("Teamfähigkeit").status, "met");
        assert!(rep.keywords.contains(&("Python".to_string(), false)));
        assert!(rep.score.is_some());
        assert!(rep.categories.iter().any(|c| c.key == "domain" && c.score.is_none()), "Fachkompetenz ohne Anforderungen wird nicht bewertet");
        assert!(rep.missing_must.is_empty(), "Python ist Kann-Anforderung");
    }

    #[test]
    fn single_generic_word_in_certificate_is_no_evidence() {
        let mut p = profile();
        p.certificates = vec!["Power BI Data Analyst".into()];
        let rep = analyze("Ihr Profil:\n- Erfahrung mit Azure Data Factory zwingend erforderlich\n- Zertifizierung Power BI Data Analyst", &p, &default_weights());
        let by = |s: &str| rep.requirements.iter().find(|r| r.text.contains(s)).unwrap().clone();
        assert_eq!(by("Azure").status, "missing", "nur „Data“ stimmt überein");
        assert_eq!(by("Zertifizierung").status, "met");
    }

    #[test]
    fn empty_profile_not_scored() {
        let rep = analyze(JOB, &ProfileData::default(), &default_weights());
        assert_eq!(rep.score, None);
        assert!(!rep.notes.is_empty());
    }
}

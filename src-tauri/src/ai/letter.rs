//! Agent „Cover Letter“ (Phase 7): Eingaben deterministisch aus Profil, Matching und Recherche.
//!
//! Das Modell erhält nummerierte Fakten (F1…) und Zitate (R1…) und muss jeden Absatz darauf
//! beziehen. Die Nachprüfung entfernt Sätze mit Zahlen, die in keinem Fakt stehen, und Sätze, die
//! Begriffe nicht erfüllter Anforderungen enthalten (keine erfundenen Qualifikationen).

use crate::error::{validation, AppResult};
use crate::interview::questions;
use crate::matching::{self, ProfileData};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashSet;

const STOP: &[&str] = &[
    "und", "oder", "sowie", "eine", "einer", "einen", "mit", "für", "von", "der", "die", "das", "den", "dem", "des", "ihre", "ihren", "sie", "wir",
    "the", "and", "with", "for", "your", "you", "erfahrung", "erfahrungen", "kenntnisse", "experience", "knowledge", "sehr", "gute", "guten", "gutes",
    "idealerweise", "bereich", "bereichen", "abgeschlossenes", "abgeschlossene", "studium", "ausbildung", "vergleichbare", "vergleichbar",
    "qualifikation", "mehrjährige", "erste", "fundierte", "sicherer", "sicherem", "umgang", "teamfähigkeit", "arbeitsweise", "deutsch", "englisch",
    "jahre", "jahren", "years", "strong", "skills", "degree", "bzw", "etc", "wünschenswert", "vorteil", "plus",
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#')
        .filter(|w| w.chars().count() >= 3 && !STOP.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .map(String::from)
        .collect()
}

fn cut(s: &str, max: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max {
        t
    } else {
        format!("{} …", t.chars().take(max).collect::<String>())
    }
}

/// Eingabe für den Agenten (Fakten, Zitate, erfüllte Anforderungen, verbotene Begriffe).
pub fn build_input(conn: &Connection, application_id: i64, lang: &str) -> AppResult<Value> {
    if !matches!(lang, "de" | "en") {
        return validation("Sprache muss de oder en sein");
    }
    let ctx = questions::load_ctx(conn, application_id)?;
    let job_text: String = conn.query_row("SELECT job_description FROM applications WHERE id = ?1", [application_id], |r| r.get(0))?;
    let profile = ProfileData::load(conn)?;
    let mut facts: Vec<String> = vec![];
    if !ctx.headline.trim().is_empty() {
        facts.push(format!("Kopfzeile: {}", ctx.headline.trim()));
    }
    for e in ctx.experiences.iter().take(6) {
        let since = if e.start.len() >= 4 { format!(" ({} {})", if e.current { "seit" } else { "ab" }, &e.start[..4]) } else { String::new() };
        let body = [&e.description, &e.task, &e.approach, &e.result, &e.impact].iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        facts.push(format!("{} bei {}{}{}", e.title.trim(), e.company.trim(), since, if body.is_empty() { String::new() } else { format!(": {}", cut(&body, 320)) }));
    }
    for (n, d) in profile.projects.iter().take(3) {
        if !n.trim().is_empty() {
            facts.push(format!("Projekt {}: {}", n.trim(), cut(d, 220)));
        }
    }
    for (d, f, i) in profile.education.iter().take(3) {
        let t = [d.trim(), f.trim()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        facts.push(format!("Ausbildung: {t}, {}", i.trim()));
    }
    if !ctx.skills.is_empty() {
        facts.push(format!("Skills: {}", ctx.skills.iter().take(25).cloned().collect::<Vec<_>>().join(", ")));
    }
    if !profile.certificates.is_empty() {
        facts.push(format!("Zertifikate: {}", profile.certificates.iter().map(|c| c.trim()).collect::<Vec<_>>().join(", ")));
    }
    if !profile.languages.is_empty() {
        facts.push(format!("Sprachen: {}", profile.languages.iter().map(|(l, lv)| format!("{l} {lv}")).collect::<Vec<_>>().join(", ")));
    }
    if facts.is_empty() {
        return validation("Das Profil ist leer – ohne Profilangaben kann kein belegtes Anschreiben entstehen");
    }

    // Nicht erfüllte Anforderungen (frisch berechnet) → Begriffe, die das Anschreiben nicht behaupten darf
    let report = matching::analyze(&job_text, &profile, &matching::load_weights(conn));
    let corpus = profile.corpus();
    let mut missing: Vec<String> = vec![];
    let mut seen = HashSet::new();
    for r in report.requirements.iter().filter(|r| r.status == "missing") {
        for w in words(&r.text) {
            if !matching::contains_term(&corpus, &w) && seen.insert(w.clone()) {
                missing.push(w);
            }
        }
    }
    let met: Vec<String> = report.requirements.iter().filter(|r| r.status == "met").map(|r| cut(&r.text, 160)).take(8).collect();

    let (address, sample) = style_of_letter(conn, application_id)?;

    Ok(json!({
        "address": address,
        "style_sample": sample,
        "language": lang,
        "company": ctx.company,
        "position": ctx.position,
        "sender_name": ctx.name,
        "job": cut(&job_text, 3500),
        "facts": facts.iter().enumerate().map(|(i, t)| json!({"id": format!("F{}", i + 1), "text": t})).collect::<Vec<_>>(),
        "research": ctx.research.iter().take(8).enumerate().map(|(i, q)| json!({"id": format!("R{}", i + 1), "text": cut(&q.1, 300)})).collect::<Vec<_>>(),
        "met": met,
        "missing_terms": missing.into_iter().take(40).collect::<Vec<_>>(),
    }))
}

/// Stil des eigenen Anschreibens (Kopie der Bewerbung, sonst Master): Anredeform und Brieftext als Stilmuster.
/// Das Muster liefert nur Ton, Länge und Aufbau – Inhalte daraus sind keine Belege (Nachprüfung nutzt nur Fakten/Zitate).
pub fn style_of_letter(conn: &Connection, application_id: i64) -> AppResult<(Option<&'static str>, Option<String>)> {
    use rusqlite::OptionalExtension;
    let doc: Option<(String, String, String)> = conn
        .query_row(
            "SELECT mode, model, latex_source FROM documents WHERE kind = 'cover_letter' AND (application_id = ?1 OR (is_master = 1 AND application_id IS NULL))
             ORDER BY application_id IS NULL, updated_at DESC LIMIT 1",
            [application_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((mode, model, latex)) = doc else { return Ok((None, None)) };
    let text = if mode == "latex" {
        crate::tailor::latex_letter_body(&latex)
    } else {
        let v: Value = serde_json::from_str(&model).unwrap_or(Value::Null);
        let paras: Vec<String> = v.pointer("/content/content").and_then(Value::as_array).into_iter().flatten()
            .map(|p| p.get("content").and_then(Value::as_array).into_iter().flatten().filter_map(|t| t.get("text").and_then(Value::as_str)).collect::<String>())
            .filter(|p| !p.trim().is_empty())
            .collect();
        (!paras.is_empty()).then(|| paras.join("\n\n"))
    };
    let Some(text) = text else { return Ok((None, None)) };
    let opening = if mode == "latex" { latex.split("\\opening{").nth(1).and_then(|r| r.split('}').next()).unwrap_or("").to_string() } else { String::new() };
    Ok((address_form(&format!("{opening} {text}")), Some(cut(&text, 1800))))
}

/// Anredeform eines Brieftextes: „du“ (ihr/euch/euer, „Liebes …-Team“) oder „sie“ (Sie/Ihnen/Ihr…).
fn address_form(text: &str) -> Option<&'static str> {
    static DU: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"\b(euch|euer|eure[mnrs]?|dich|dir|dein[emnrs]?|Liebes?|Hallo)\b").unwrap());
    static SIE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"[a-zäöüß,] (Sie|Ihnen|Ihre[mnrs]?)\b|Sehr geehrte").unwrap());
    let (du, sie) = (DU.find_iter(text).count(), SIE.find_iter(text).count());
    match (du, sie) {
        (0, 0) => None,
        (d, s) if d > s => Some("du"),
        _ => Some("sie"),
    }
}

pub fn schema() -> Value {
    json!({
        "type": "object", "required": ["subject", "salutation", "paragraphs", "closing"],
        "properties": {
            "subject": {"type": "string", "maxLength": 200},
            "salutation": {"type": "string", "maxLength": 120},
            "paragraphs": {"type": "array", "minItems": 1, "maxItems": 6, "items": {"type": "object", "required": ["text", "refs"], "properties": {
                "text": {"type": "string", "minLength": 1, "maxLength": 1400},
                "refs": {"type": "array", "maxItems": 6, "items": {"type": "string", "maxLength": 6}}}}},
            "closing": {"type": "string", "maxLength": 120}
        }
    })
}

/// (system, user) für den Agenten.
pub fn messages(input: &Value, ctx_chars: usize, wrap: impl Fn(&str, &str, usize) -> String, data_rule: &str) -> Result<(String, String), String> {
    let facts = input["facts"].as_array().filter(|a| !a.is_empty()).ok_or("Keine Profilangaben (Fakten) vorhanden")?;
    let s = |k: &str| input[k].as_str().unwrap_or("").trim().to_string();
    if s("position").is_empty() {
        return Err("Position fehlt".into());
    }
    let lang = if s("language") == "en" { "Englisch" } else { "Deutsch" };
    let list = |a: &Value| a.as_array().into_iter().flatten().map(|f| format!("[{}] {}", f["id"].as_str().unwrap_or(""), f["text"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
    let mut user = format!(
        "Stelle: {} bei {}\nAbsender: {}\n\n{}\n\n{}",
        s("position"),
        s("company"),
        s("sender_name"),
        wrap("Fakten aus dem Profil", &list(&Value::Array(facts.clone())), ctx_chars / 2),
        wrap("Stellenanzeige", &s("job"), ctx_chars / 3)
    );
    if input["research"].as_array().is_some_and(|a| !a.is_empty()) {
        user = format!("{user}\n\n{}", wrap("Belegte Zitate zum Unternehmen", &list(&input["research"]), ctx_chars / 4));
    }
    let met = input["met"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("; ")).unwrap_or_default();
    if !met.is_empty() {
        user = format!("{user}\n\nLaut Abgleich durch das Profil belegt: {met}");
    }
    if let Some(sample) = input["style_sample"].as_str().filter(|x| !x.trim().is_empty()) {
        user = format!(
            "{user}\n\n{}",
            wrap("Stilmuster: frühere eigene Bewerbung – nur Ton, Satzlänge, Absatzzahl und Aufbau übernehmen, KEINE Inhalte, Namen, Projekte oder Zahlen daraus", sample, ctx_chars / 4)
        );
    }
    let address = match (input["address"].as_str(), lang) {
        (Some("du"), "Deutsch") => "Sprich das Unternehmen wie im Stilmuster in der Du-Form an (ihr, euch, euer); Anrede z. B. „Liebes …-Team,“. ",
        (Some("sie"), "Deutsch") => "Verwende die Sie-Form. ",
        _ => "",
    };
    let system = format!(
        "{address}Du schreibst den Hauptteil eines Bewerbungsanschreibens auf {lang}: 3–4 Absätze (Einstieg mit Bezug zur Stelle, passende Erfahrung, Motivation für das Unternehmen, Schluss). \
         Verwende ausschließlich die nummerierten Fakten [F…] und Zitate [R…]; jeder Absatz nennt in \"refs\" die Kennungen, auf denen er beruht (Einstieg/Schluss dürfen leer sein). \
         Erfinde keine Erfahrungen, Werkzeuge, Abschlüsse, Zahlen, Zeiträume oder Erfolge. Behaupte keine Kenntnisse, die nicht in den Fakten stehen. \
         Unbekanntes (z. B. Eintrittstermin, Gehaltsvorstellung) als Platzhalter in eckigen Klammern. Keine Adresse, kein Datum, keine Signatur in den Absätzen; Anrede in \"salutation\", Grußformel in \"closing\". {data_rule}"
    );
    Ok((system, user))
}

fn numbers(s: &str) -> HashSet<String> {
    regex::Regex::new(r"\d+(?:[.,]\d+)?").unwrap().find_iter(s).map(|m| m.as_str().replace(',', ".")).collect()
}

/// Satzweise Nachprüfung; ergänzt `_warnings` und `_removed` (entfernte Sätze mit Grund).
pub fn postprocess(input: &Value, mut out: Value) -> Value {
    let mut warn: Vec<String> = vec![];
    let mut removed: Vec<Value> = vec![];
    let srcs: Vec<(String, String)> = ["facts", "research"]
        .iter()
        .flat_map(|k| input[*k].as_array().cloned().unwrap_or_default())
        .map(|f| (f["id"].as_str().unwrap_or("").to_string(), f["text"].as_str().unwrap_or("").to_string()))
        .collect();
    let ids: HashSet<&str> = srcs.iter().map(|(i, _)| i.as_str()).collect();
    let known_numbers = numbers(&srcs.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" "));
    let missing: Vec<String> = input["missing_terms"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_lowercase)).collect();
    let sentence_re = regex::Regex::new(r"[^.!?]+(?:[.!?]+|$)").unwrap();
    let term_hit = |s: &str| -> Option<String> {
        let lower = s.to_lowercase();
        missing.iter().find(|t| matching::contains_term(&lower, t)).cloned()
    };
    let mut paras: Vec<Value> = vec![];
    for p in out["paragraphs"].as_array().cloned().unwrap_or_default() {
        let refs: Vec<String> = p["refs"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).filter(|r| ids.contains(r)).map(String::from).collect();
        let text = p["text"].as_str().unwrap_or("");
        let mut keep: Vec<String> = vec![];
        for m in sentence_re.find_iter(text) {
            let sent = m.as_str().trim();
            if sent.is_empty() {
                continue;
            }
            let new_nums: Vec<String> = numbers(sent).difference(&known_numbers).cloned().collect();
            if !new_nums.is_empty() {
                removed.push(json!({"text": sent, "reason": format!("Zahl ohne Beleg im Profil: {}", new_nums.join(", "))}));
            } else if let Some(t) = term_hit(sent) {
                removed.push(json!({"text": sent, "reason": format!("„{t}“ ist eine nicht erfüllte Anforderung – nicht als eigene Qualifikation behaupten")}));
            } else {
                keep.push(sent.to_string());
            }
        }
        if !keep.is_empty() {
            paras.push(json!({"text": keep.join(" "), "refs": refs}));
        }
    }
    if !removed.is_empty() {
        warn.push(format!("{} Satz/Sätze ohne Beleg entfernt (siehe Liste)", removed.len()));
    }
    for k in ["subject", "salutation", "closing"] {
        let v = out[k].as_str().unwrap_or("").to_string();
        if term_hit(&v).is_some() {
            out[k] = json!("");
        }
    }
    if paras.is_empty() {
        warn.push("Kein Absatz hat die Prüfung bestanden – bitte Profil ergänzen oder neu erzeugen".into());
    }
    out["paragraphs"] = Value::Array(paras);
    out["_removed"] = Value::Array(removed);
    out["_warnings"] = json!(warn);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_is_built_from_profile_and_gaps() {
        let db = crate::db::Db::open_in_memory().unwrap();
        let c = db.conn();
        c.execute_batch(
            "UPDATE profile SET first_name = 'Mia', last_name = 'Beispiel', headline = 'Data Analyst' WHERE id = 1;
             INSERT INTO profile_experience (title, company, start_date, current, description, result) VALUES
               ('Data Analyst', 'Nordwerk GmbH', '2022-04-01', 1, 'Reporting mit SQL und Power BI.', 'Berichtszeit um 40 % reduziert.');
             INSERT INTO profile_skills (name, category, level) VALUES ('SQL', 'technical', 4), ('Power BI', 'technical', 3);
             INSERT INTO companies (name) VALUES ('Alpha AG');
             INSERT INTO applications (company_id, position, job_description) VALUES (1, 'BI Analyst',
               'Ihr Profil:
- Sehr gute SQL-Kenntnisse
- Erfahrung mit Kubernetes zwingend erforderlich
- Power BI wünschenswert');",
        )
        .unwrap();
        let input = build_input(&c, 1, "de").unwrap();
        let facts = input["facts"].as_array().unwrap();
        assert!(facts.iter().any(|f| f["text"].as_str().unwrap().contains("Nordwerk GmbH (seit 2022)")));
        assert!(facts.iter().any(|f| f["text"].as_str().unwrap().starts_with("Skills: SQL")));
        let missing: Vec<&str> = input["missing_terms"].as_array().unwrap().iter().filter_map(|x| x.as_str()).collect();
        assert!(missing.contains(&"kubernetes"), "{missing:?}");
        assert!(!missing.contains(&"sql"));
        assert_eq!(input["sender_name"], "Mia Beispiel");
        assert!(build_input(&c, 1, "fr").is_err());
        assert!(build_input(&c, 99, "de").is_err());
    }

    #[test]
    fn unbacked_numbers_and_missing_skills_are_removed() {
        let input = json!({"facts": [{"id": "F1", "text": "Data Analyst bei Nordwerk GmbH (seit 2022): Berichtszeit um 40 % reduziert."}],
            "research": [{"id": "R1", "text": "Alpha AG entwickelt Software für Logistik."}], "missing_terms": ["kubernetes"], "position": "BI Analyst"});
        let out = postprocess(&input, json!({
            "subject": "Bewerbung als BI Analyst", "salutation": "Sehr geehrte Damen und Herren,", "closing": "Mit freundlichen Grüßen",
            "paragraphs": [
                {"text": "Seit 2022 arbeite ich als Data Analyst bei der Nordwerk GmbH. Dort habe ich die Berichtszeit um 40 % reduziert. Insgesamt habe ich 8 Jahre Erfahrung.", "refs": ["F1", "F9"]},
                {"text": "Mit Kubernetes arbeite ich täglich.", "refs": ["F1"]},
                {"text": "Ihre Software für die Logistik begeistert mich!", "refs": ["R1"]}
            ]}));
        let p = out["paragraphs"].as_array().unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0]["text"], "Seit 2022 arbeite ich als Data Analyst bei der Nordwerk GmbH. Dort habe ich die Berichtszeit um 40 % reduziert.");
        assert_eq!(p[0]["refs"], json!(["F1"]));
        assert_eq!(out["_removed"].as_array().unwrap().len(), 2);
        assert!(out["_removed"][0]["reason"].as_str().unwrap().contains('8'));
        assert!(out["_removed"][1]["reason"].as_str().unwrap().contains("kubernetes"));
        assert_eq!(out["_warnings"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn own_latex_letter_sets_address_form_and_style_sample() {
        let db = crate::db::Db::open_in_memory().unwrap();
        crate::matching::tests::seed_application(&db);
        let mut c = db.conn();
        let src = std::fs::read_to_string(format!("{}/tests/fixtures/latex/muster_anschreiben.tex", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let body = crate::tailor::latex_letter_body(&src).unwrap();
        assert!(body.starts_with("eine Disposition ist nur so gut") && body.contains("\n\n") && !body.contains('\\') && !body.contains("Viele Grüße"), "{body}");
        // Ohne Anschreiben-Dokument: kein Stil
        assert_eq!(style_of_letter(&c, 1).unwrap(), (None, None));
        let project = crate::db::documents::ZipProject { main_name: "main.tex".into(), main_source: src, files: vec![] };
        crate::db::documents::import_project(&mut c, "Muster", "cover_letter", &project).unwrap();
        let (addr, sample) = style_of_letter(&c, 1).unwrap();
        assert_eq!(addr, Some("du"));
        assert!(sample.unwrap().contains("Englisch beherrsche ich"));
        assert_eq!(address_form("Sehr geehrte Damen und Herren, gern stelle ich Ihnen meine Erfahrung vor."), Some("sie"));
        // Prompt: Du-Form und Stilmuster als markierte Daten, Muster ist keine Belegquelle
        c.execute_batch("INSERT INTO profile_experience (company, title, start_date, current, description) VALUES ('Werkhof Logistik GmbH', 'Praktikant', '2025-09-01', 0, 'Transporte mit Speditionen abgestimmt.');").unwrap();
        let input = build_input(&c, 1, "de").unwrap();
        assert_eq!(input["address"], "du");
        let (sys, user) = messages(&input, 8000, |t, b, _| format!("<<{t}>>\n{b}"), "").unwrap();
        assert!(sys.starts_with("Sprich das Unternehmen wie im Stilmuster in der Du-Form an"));
        assert!(user.contains("<<Stilmuster: frühere eigene Bewerbung"));
        let out = postprocess(&input, json!({"subject": "", "salutation": "", "closing": "",
            "paragraphs": [{"text": "Ich kann im Februar 2027 starten.", "refs": []}]}));
        assert_eq!(out["paragraphs"].as_array().unwrap().len(), 0, "Zahlen aus dem Stilmuster gelten nicht als Beleg");
    }
}

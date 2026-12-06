//! Interview-Simulator (V3): Sitzungsplan, deterministische Antwortanalyse (STAR-Merkmale, Länge,
//! Konkretheit, Perspektive, Füllwörter, Schlüsselbegriffe), höchstens eine Rückfrage je Frage und
//! Abschlussauswertung. Der Punktwert ist eine gekennzeichnete Heuristik, keine Bewertung durch Menschen.
//! Optionales KI-Feedback (Agent „interview_coach“) wird nur ergänzend angezeigt.

use super::questions;
use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

pub const METHOD: &str = "Heuristik (regelbasiert)";
const STAR_CATEGORIES: &[&str] = &["technical", "situational"];

fn re(p: &str) -> regex::Regex {
    regex::Regex::new(p).unwrap()
}

fn count(p: &str, text: &str) -> usize {
    re(p).find_iter(text).count()
}

/// Schlüsselbegriffe aus dem zitierten Teil einer Frage („…“ bzw. “…”) – z. B. der Anforderung
pub fn keywords_for(question: &str) -> Vec<String> {
    let quoted = re(r"[„“\x22]([^“”\x22]{3,300})[“”\x22]");
    let Some(c) = quoted.captures(question) else { return Vec::new() };
    const STOP: &[&str] = &["sehr", "gute", "guten", "gutes", "erfahrung", "kenntnisse", "mehrjährige", "idealerweise", "sowie", "einer", "eines", "einem", "experience", "knowledge", "with", "strong", "good", "bereich", "ersten", "abgeschlossenes", "abgeschlossene"];
    let mut seen = HashSet::new();
    c[1].split(|ch: char| !ch.is_alphanumeric() && ch != '+' && ch != '#')
        .filter(|w| w.chars().count() >= 3 && !STOP.contains(&w.to_lowercase().as_str()))
        .filter(|w| seen.insert(w.to_lowercase()))
        .take(8)
        .map(String::from)
        .collect()
}

struct Followups {
    result: &'static str,
    action: &'static str,
    own: &'static str,
    numbers: &'static str,
    example: &'static str,
    longer: &'static str,
}

const FU_DE: Followups = Followups {
    result: "Was war das konkrete Ergebnis – und woran haben Sie es gemessen?",
    action: "Was haben Sie dabei persönlich konkret getan?",
    own: "Welchen Anteil hatten Sie persönlich daran?",
    numbers: "Können Sie das Ergebnis mit einer Zahl oder einem Vergleich greifbar machen?",
    example: "Können Sie dafür ein konkretes Beispiel nennen?",
    longer: "Können Sie das bitte etwas ausführlicher erläutern?",
};
const FU_EN: Followups = Followups {
    result: "What was the concrete result, and how did you measure it?",
    action: "What exactly did you do yourself?",
    own: "What was your personal contribution?",
    numbers: "Can you make the result tangible with a number or a comparison?",
    example: "Can you give a concrete example?",
    longer: "Could you elaborate on that a little more?",
};

/// Analysiert eine Antwort. `followup` = Antwort auf eine Rückfrage (kürzer erwartet, keine weitere Rückfrage).
pub fn analyze(question: &str, category: &str, answer: &str, lang: &str, company: &str, seconds: Option<f64>, followup: bool) -> Value {
    let en = lang == "en";
    let lower = answer.to_lowercase();
    let words = answer.split_whitespace().count();
    let star_needed = STAR_CATEGORIES.contains(&category) && !followup;

    let s = count(r"(?i)\b(damals|situation|ausgangslage|im (rahmen|projekt)|in meine[mr]|bei meine[mr]|als ich|während|bei der|in my|when i|at my|context|background|back then)\b", answer) > 0;
    let t = count(r"(?i)\b(aufgabe|ziel|verantwortlich|sollte|musste|zuständig|herausforderung|problem|task|goal|responsible|had to|challenge|my role)\b", answer) > 0;
    let a = count(r"(?i)\b(ich habe|habe ich|ich bin|bin ich|ich \w+te|umgesetzt|entwickelt|analysiert|eingeführt|organisiert|entschieden|vorgeschlagen|programmiert|aufgebaut|i (did|built|developed|analy[sz]ed|introduced|organi[sz]ed|decided|proposed|implemented|created|led|set up|wrote))\b", answer) > 0;
    let r = count(r"(?i)\b(ergebnis|dadurch|erreicht|gesenkt|gesteigert|verbessert|reduziert|erfolgreich|gelernt|am ende|schließlich|eingespart|result|as a result|achieved|reduced|increased|improved|learned|in the end|eventually|saved)\b", answer) > 0;
    let numbers = count(r"\d+(?:[.,]\d+)?\s?(?:%|prozent|percent|stunden|tage|wochen|monate|hours|days|weeks|months|€|eur|k)?", answer);
    let (ich, wir) = if en {
        (count(r"(?i)\b(i|me|my|myself)\b", answer), count(r"(?i)\b(we|us|our)\b", answer))
    } else {
        (count(r"(?i)\b(ich|mir|mich|mein\w*)\b", answer), count(r"(?i)\b(wir|uns|unser\w*)\b", answer))
    };
    let filler_pat = if en { r"(?i)\b(um+|uh+|like|you know|basically|actually|kind of|sort of)\b" } else { r"(?i)\b(äh+m?|ähm|halt|irgendwie|sozusagen|quasi|eigentlich|genau)\b" };
    let mut fillers: BTreeMap<String, usize> = BTreeMap::new();
    for m in re(filler_pat).find_iter(answer) {
        *fillers.entry(m.as_str().to_lowercase()).or_default() += 1;
    }
    let filler_total: usize = fillers.values().sum();
    let keywords = keywords_for(question);
    let (hit, missing): (Vec<String>, Vec<String>) = keywords.iter().cloned().partition(|k| lower.contains(&k.to_lowercase()));
    let core = super::research::core_name(company);
    let mentions_company = !core.is_empty() && lower.contains(&core);
    let has_example = count(r"(?i)\b(zum beispiel|beispielsweise|z\.\s?b\.|etwa|als ich|for example|for instance|when i|e\.g\.)", answer) > 0;
    let has_reason = count(r"(?i)\b(weil|da ich|deshalb|reizt|motiviert|begeistert|interessiert|because|since|motivat\w*|excite\w*|interest\w*)\b", answer) > 0;

    // Bewertungsbestandteile (Punkte, Maximum, Bezeichnung)
    let mut parts: Vec<(f64, f64, &str)> = Vec::new();
    let (lo, hi) = if followup { (20usize, 150usize) } else if category == "reverse" { (6, 80) } else { (60, 250) };
    let len_pts = if words < lo { 20.0 * words as f64 / lo as f64 } else if words > hi { (20.0 - (words - hi) as f64 / 10.0).max(8.0) } else { 20.0 };
    parts.push((len_pts, 20.0, "Länge"));
    match category {
        _ if star_needed => {
            parts.push(([s, t, a, r].iter().filter(|x| **x).count() as f64 * 10.0, 40.0, "STAR-Struktur"));
        }
        "motivation" => {
            parts.push((if mentions_company { 15.0 } else { 0.0 } + if has_reason { 15.0 } else { 0.0 }, 30.0, "Bezug und Begründung"));
        }
        "reverse" => {
            let open = count(r"(?i)\b(wie|was|welche\w*|woran|warum|how|what|which|why)\b", answer) > 0;
            parts.push((if answer.contains('?') { 20.0 } else { 0.0 } + if open { 10.0 } else { 0.0 }, 30.0, "Offene Frage"));
        }
        _ => {
            parts.push((if has_example || a { 20.0 } else { 0.0 }, 20.0, "Beispiel"));
        }
    }
    if category != "reverse" {
        parts.push((if numbers > 0 { 15.0 } else { 0.0 }, 15.0, "Konkretheit (Zahlen)"));
        parts.push((if ich >= 2 && ich >= wir { 10.0 } else if ich > 0 { 5.0 } else { 0.0 }, 10.0, "Eigene Rolle (ich)"));
    }
    if !keywords.is_empty() {
        parts.push((15.0 * hit.len() as f64 / keywords.len() as f64, 15.0, "Begriffe der Frage"));
    }
    let filler_rate = if words > 0 { filler_total as f64 / words as f64 } else { 0.0 };
    let penalty = (filler_rate * 200.0).min(10.0);
    let max: f64 = parts.iter().map(|p| p.1).sum();
    let raw: f64 = parts.iter().map(|p| p.0).sum();
    let score = if words == 0 { 0.0 } else { ((raw / max * 100.0) - penalty).clamp(0.0, 100.0).round() };

    // Rückmeldungen (UI-Sprache Deutsch)
    let mut strengths: Vec<String> = Vec::new();
    let mut improve: Vec<String> = Vec::new();
    if star_needed {
        let missing_star: Vec<&str> = [(s, "Situation"), (t, "Aufgabe"), (a, "Vorgehen"), (r, "Ergebnis")].iter().filter(|x| !x.0).map(|x| x.1).collect();
        if missing_star.is_empty() {
            strengths.push("Vollständige STAR-Struktur erkennbar".into());
        } else {
            improve.push(format!("STAR ergänzen: {} fehlt bzw. ist nicht erkennbar", missing_star.join(", ")));
        }
    }
    if words < lo {
        improve.push(format!("Recht kurz ({words} Wörter) – ausführlicher und mit Beispiel antworten"));
    } else if words > hi {
        improve.push(format!("Recht lang ({words} Wörter) – auf das Wesentliche kürzen"));
    } else {
        strengths.push(format!("Angemessene Länge ({words} Wörter)"));
    }
    if category != "reverse" {
        if numbers > 0 {
            strengths.push("Konkrete Zahlen/Mengen genannt".into());
        } else {
            improve.push("Ergebnis greifbar machen (Zahl, Zeitraum, Vergleich) – nur belegbare Werte".into());
        }
        if wir > ich && ich < 2 {
            improve.push("Eigenen Beitrag deutlicher machen („ich“ statt nur „wir“)".into());
        }
    }
    match category {
        "motivation" if !mentions_company && !company.is_empty() => improve.push(format!("Konkreten Bezug zu {company} herstellen (z. B. aus der Recherche)")),
        "motivation" if mentions_company => strengths.push("Bezug zum Unternehmen hergestellt".into()),
        "reverse" if !answer.contains('?') => improve.push("Als offene Frage formulieren".into()),
        _ => {}
    }
    if !keywords.is_empty() {
        if missing.is_empty() {
            strengths.push("Begriffe aus der Frage aufgegriffen".into());
        } else if !hit.is_empty() || keywords.len() <= 3 {
            improve.push(format!("Begriffe der Frage aufgreifen: {}", missing.join(", ")));
        }
    }
    if filler_total >= 3 && filler_rate > 0.02 {
        improve.push(format!("Füllwörter reduzieren ({})", fillers.iter().map(|(k, v)| format!("{k} ×{v}")).collect::<Vec<_>>().join(", ")));
    }
    let wpm = seconds.filter(|s| *s >= 5.0).map(|s| (words as f64 / s * 60.0).round());
    if let Some(w) = wpm {
        if w > 170.0 {
            improve.push(format!("Sprechtempo hoch ({w:.0} Wörter/Min.) – ruhiger sprechen"));
        } else if w < 90.0 {
            improve.push(format!("Sprechtempo eher langsam ({w:.0} Wörter/Min.)"));
        }
    }

    // Höchstens eine Rückfrage je Hauptfrage
    let fu = if en { &FU_EN } else { &FU_DE };
    let next: Option<String> = if followup || words == 0 {
        None
    } else if star_needed && !r {
        Some(fu.result.into())
    } else if star_needed && !a {
        Some(fu.action.into())
    } else if category != "reverse" && wir > ich && ich < 2 {
        Some(fu.own.into())
    } else if star_needed && numbers == 0 {
        Some(fu.numbers.into())
    } else if category == "motivation" && !mentions_company && !company.is_empty() {
        Some(if en { format!("What exactly appeals to you about {company}?") } else { format!("Was genau spricht Sie an {company} an?") })
    } else if category == "personal" && !has_example && !a {
        Some(fu.example.into())
    } else if words < 30 && category != "reverse" {
        Some(fu.longer.into())
    } else {
        None
    };

    json!({
        "method": METHOD, "score": score, "words": words, "seconds": seconds, "wpm": wpm,
        "star": {"needed": star_needed, "situation": s, "task": t, "action": a, "result": r},
        "numbers": numbers, "ich": ich, "wir": wir, "fillers": fillers, "keywords_hit": hit, "keywords_missing": missing,
        "parts": parts.iter().map(|(p, m, l)| json!({"label": l, "points": (p * 10.0).round() / 10.0, "max": m})).collect::<Vec<_>>(),
        "filler_penalty": (penalty * 10.0).round() / 10.0,
        "strengths": strengths, "improvements": improve, "followup": next,
    })
}

// ----------------------------------------------------------------------------- Sitzungen

fn closing(lang: &str) -> &'static str {
    if lang == "en" { "Do you have any questions for us?" } else { "Haben Sie noch Fragen an uns?" }
}

/// Plant eine Sitzung: Einstiegsfrage, dann abwechselnd die gewählten Kategorien (wenig geübte zuerst),
/// zum Schluss „Haben Sie noch Fragen an uns?“ (wenn Rückfragen gewählt).
pub fn plan(conn: &Connection, application_id: Option<i64>, lang: &str, count: usize, categories: &[String]) -> AppResult<Vec<Value>> {
    let cats: Vec<&str> = questions::CATEGORIES.iter().copied().filter(|c| categories.is_empty() || categories.iter().any(|x| x == c)).collect();
    if cats.is_empty() {
        return Err(AppError::Validation("Keine gültige Kategorie gewählt".into()));
    }
    let count = count.clamp(2, 15);
    // Kandidaten: gespeicherte Fragen der Bewerbung (Sprache passend), sonst frisch erzeugte
    let mut pool: Vec<(Option<i64>, String, String)> = Vec::new();
    if let Some(app) = application_id {
        let mut st = conn.prepare(
            "SELECT id, category, question FROM interview_questions WHERE application_id = ?1 AND language = ?2 ORDER BY practiced, sort_order, id",
        )?;
        pool = st.query_map(params![app, lang], |r| Ok((Some(r.get(0)?), r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    }
    if pool.is_empty() {
        let ctx = match application_id {
            Some(app) => questions::load_ctx(conn, app)?,
            None => questions::Ctx::default(),
        };
        pool = questions::generate(&ctx, lang).into_iter().map(|g| (None, g.category, g.question)).collect();
    }
    let mut out: Vec<Value> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut take = |cat: &str, out: &mut Vec<Value>| -> bool {
        if let Some((id, c, q)) = pool.iter().find(|(_, c, q)| c == cat && !used.contains(q)) {
            used.insert(q.clone());
            out.push(json!({"question_id": id, "category": c, "question": q}));
            true
        } else {
            false
        }
    };
    // Einstieg mit „Erzählen Sie etwas über sich“, danach persönliche Fragen zuletzt in der Runde
    let mut main: Vec<&str> = cats.iter().copied().filter(|c| *c != "reverse" && *c != "personal").collect();
    let has_personal = cats.contains(&"personal");
    if has_personal {
        main.push("personal");
    }
    let want_reverse = cats.contains(&"reverse");
    let slots = if want_reverse { count - 1 } else { count };
    if has_personal {
        take("personal", &mut out);
    }
    let mut progress = true;
    while out.len() < slots && progress {
        progress = false;
        for c in &main {
            if out.len() >= slots {
                break;
            }
            progress |= take(c, &mut out);
        }
    }
    if want_reverse {
        out.push(json!({"question_id": null, "category": "reverse", "question": closing(lang)}));
    }
    if out.is_empty() {
        return Err(AppError::Validation("Keine Fragen für diese Auswahl vorhanden".into()));
    }
    Ok(out)
}

pub fn start(conn: &Connection, application_id: Option<i64>, lang: &str, count: usize, categories: &[String], use_ai: bool) -> AppResult<Value> {
    if !matches!(lang, "de" | "en") {
        return Err(AppError::Validation("Sprache muss de oder en sein".into()));
    }
    let p = plan(conn, application_id, lang, count, categories)?;
    conn.execute(
        "INSERT INTO interview_sessions (application_id, language, plan, use_ai) VALUES (?1, ?2, ?3, ?4)",
        params![application_id, lang, Value::Array(p).to_string(), use_ai as i64],
    )?;
    get(conn, conn.last_insert_rowid())
}

fn parse(s: String) -> Value {
    serde_json::from_str(&s).unwrap_or(Value::Null)
}

/// Sitzung mit Antworten (inkl. Status eines KI-Feedbacks) und aktueller Frage
pub fn get(conn: &Connection, id: i64) -> AppResult<Value> {
    let mut v = conn
        .query_row(
            "SELECT s.id, s.application_id, s.language, s.status, s.plan, s.position, s.followup, s.use_ai, s.summary, s.started_at, s.finished_at,
                    a.position, c.name
             FROM interview_sessions s LEFT JOIN applications a ON a.id = s.application_id LEFT JOIN companies c ON c.id = a.company_id WHERE s.id = ?1",
            [id],
            |r| {
                Ok(json!({"id": r.get::<_, i64>(0)?, "application_id": r.get::<_, Option<i64>>(1)?, "language": r.get::<_, String>(2)?, "status": r.get::<_, String>(3)?,
                    "plan": parse(r.get(4)?), "position": r.get::<_, i64>(5)?, "followup": r.get::<_, String>(6)?, "use_ai": r.get::<_, i64>(7)? == 1,
                    "summary": parse(r.get(8)?), "started_at": r.get::<_, String>(9)?, "finished_at": r.get::<_, Option<String>>(10)?,
                    "job_title": r.get::<_, Option<String>>(11)?, "company": r.get::<_, Option<String>>(12)?}))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound("Sitzung nicht gefunden".into()))?;
    let mut st = conn.prepare(
        "SELECT x.id, x.position, x.kind, x.question_id, x.category, x.question, x.answer, x.input_mode, x.duration_s, x.analysis, x.ai_job_id, x.created_at,
                j.status, j.output, j.error
         FROM interview_answers x LEFT JOIN ai_jobs j ON j.id = x.ai_job_id WHERE x.session_id = ?1 ORDER BY x.position, x.kind DESC",
    )?;
    let answers: Vec<Value> = st
        .query_map([id], |r| {
            let ai = match r.get::<_, Option<i64>>(10)? {
                Some(j) => json!({"job_id": j, "status": r.get::<_, Option<String>>(12)?, "output": r.get::<_, Option<String>>(13)?.map(parse), "error": r.get::<_, Option<String>>(14)?}),
                None => Value::Null,
            };
            Ok(json!({"id": r.get::<_, i64>(0)?, "position": r.get::<_, i64>(1)?, "kind": r.get::<_, String>(2)?, "question_id": r.get::<_, Option<i64>>(3)?,
                "category": r.get::<_, String>(4)?, "question": r.get::<_, String>(5)?, "answer": r.get::<_, String>(6)?, "input_mode": r.get::<_, String>(7)?,
                "duration_s": r.get::<_, Option<f64>>(8)?, "analysis": parse(r.get(9)?), "ai": ai, "created_at": r.get::<_, String>(11)?}))
        })?
        .collect::<Result<_, _>>()?;
    let pos = v["position"].as_u64().unwrap_or(0) as usize;
    let current = if v["status"] != "active" {
        Value::Null
    } else if let Some(fu) = v["followup"].as_str().filter(|s| !s.is_empty()) {
        let base = &v["plan"][pos];
        json!({"kind": "followup", "category": base["category"], "question": fu, "position": pos})
    } else {
        match v["plan"].get(pos) {
            Some(p) => json!({"kind": "main", "category": p["category"], "question": p["question"], "position": pos}),
            None => Value::Null,
        }
    };
    v["current"] = current;
    v["total"] = json!(v["plan"].as_array().map(|a| a.len()).unwrap_or(0));
    v["answers"] = Value::Array(answers);
    Ok(v)
}

/// Speichert die Antwort auf die aktuelle Frage (bzw. Rückfrage) und schaltet weiter.
/// Rückgabe: Kennung der gespeicherten Antwort (None bei „überspringen“).
pub fn answer(conn: &mut Connection, session_id: i64, text: &str, input_mode: &str, duration_s: Option<f64>, skip: bool) -> AppResult<Option<i64>> {
    if !matches!(input_mode, "text" | "voice") {
        return Err(AppError::Validation("Ungültige Eingabeart".into()));
    }
    let text = text.trim();
    if !skip && text.is_empty() {
        return Err(AppError::Validation("Antwort ist leer".into()));
    }
    if text.chars().count() > 20_000 {
        return Err(AppError::Validation("Antwort ist zu lang (max. 20000 Zeichen)".into()));
    }
    let s = get(conn, session_id)?;
    if s["status"] != "active" {
        return Err(AppError::Validation("Sitzung ist bereits beendet".into()));
    }
    let cur = s["current"].clone();
    if cur.is_null() {
        return Err(AppError::Validation("Keine offene Frage".into()));
    }
    let pos = cur["position"].as_i64().unwrap_or(0);
    let is_fu = cur["kind"] == "followup";
    let category = cur["category"].as_str().unwrap_or("personal").to_string();
    let question = cur["question"].as_str().unwrap_or("").to_string();
    let lang = s["language"].as_str().unwrap_or("de").to_string();
    let company = s["company"].as_str().unwrap_or("").to_string();
    let question_id = s["plan"][pos as usize]["question_id"].as_i64();
    let tx = conn.transaction()?;
    let mut answer_id = None;
    let mut next_followup = String::new();
    if !skip {
        let analysis = analyze(&question, &category, text, &lang, &company, duration_s, is_fu);
        if !is_fu {
            next_followup = analysis["followup"].as_str().unwrap_or("").to_string();
        }
        tx.execute(
            "INSERT INTO interview_answers (session_id, position, kind, question_id, category, question, answer, input_mode, duration_s, analysis)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![session_id, pos, if is_fu { "followup" } else { "main" }, question_id, category, question, text, input_mode, duration_s, analysis.to_string()],
        )?;
        answer_id = Some(tx.last_insert_rowid());
    }
    if next_followup.is_empty() {
        tx.execute("UPDATE interview_sessions SET position = position + 1, followup = '' WHERE id = ?1", [session_id])?;
    } else {
        tx.execute("UPDATE interview_sessions SET followup = ?2 WHERE id = ?1", params![session_id, next_followup])?;
    }
    tx.commit()?;
    Ok(answer_id)
}

pub fn link_ai(conn: &Connection, answer_id: i64, job_id: i64) -> AppResult<()> {
    conn.execute("UPDATE interview_answers SET ai_job_id = ?2 WHERE id = ?1", params![answer_id, job_id])?;
    Ok(())
}

/// Eingabe für den KI-Agenten „interview_coach“
pub fn ai_input(conn: &Connection, answer_id: i64) -> AppResult<Value> {
    conn.query_row(
        "SELECT x.question, x.answer, x.category, x.kind, s.language, x.analysis, COALESCE(a.position,''), COALESCE(c.name,'')
         FROM interview_answers x JOIN interview_sessions s ON s.id = x.session_id
         LEFT JOIN applications a ON a.id = s.application_id LEFT JOIN companies c ON c.id = a.company_id WHERE x.id = ?1",
        [answer_id],
        |r| {
            let an = parse(r.get(5)?);
            Ok(json!({"question": r.get::<_, String>(0)?, "answer": r.get::<_, String>(1)?, "category": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?,
                "language": r.get::<_, String>(4)?, "position": r.get::<_, String>(6)?, "company": r.get::<_, String>(7)?,
                "rule_feedback": an["improvements"], "star": an["star"]}))
        },
    )
    .map_err(AppError::from)
}

/// Beendet die Sitzung (oder bricht sie ab) und erstellt die Abschlussauswertung.
/// Geübte Fragen erhalten Zähler und letzten Punktwert.
pub fn finish(conn: &mut Connection, session_id: i64, cancel: bool) -> AppResult<Value> {
    let s = get(conn, session_id)?;
    if s["status"] != "active" {
        return Ok(s);
    }
    let answers = s["answers"].as_array().cloned().unwrap_or_default();
    let mains: Vec<&Value> = answers.iter().filter(|a| a["kind"] == "main").collect();
    let score = |a: &Value| a["analysis"]["score"].as_f64().unwrap_or(0.0);
    let avg = (!mains.is_empty()).then(|| (mains.iter().map(|a| score(a)).sum::<f64>() / mains.len() as f64).round());
    let mut by_cat: BTreeMap<String, (f64, usize)> = BTreeMap::new();
    for a in &mains {
        let e = by_cat.entry(a["category"].as_str().unwrap_or("").to_string()).or_default();
        e.0 += score(a);
        e.1 += 1;
    }
    let mut tips: BTreeMap<String, usize> = BTreeMap::new();
    for a in &answers {
        for t in a["analysis"]["improvements"].as_array().into_iter().flatten() {
            // gleiche Hinweisart zusammenfassen (Text bis zum ersten Doppelpunkt/Klammer)
            let key = t.as_str().unwrap_or("").split([':', '(']).next().unwrap_or("").trim().to_string();
            *tips.entry(key).or_default() += 1;
        }
    }
    let mut top: Vec<(String, usize)> = tips.into_iter().filter(|(k, _)| !k.is_empty()).collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let strengths: BTreeMap<String, usize> = answers.iter().flat_map(|a| a["analysis"]["strengths"].as_array().cloned().unwrap_or_default()).fold(BTreeMap::new(), |mut m, t| {
        *m.entry(t.as_str().unwrap_or("").split('(').next().unwrap_or("").trim().to_string()).or_default() += 1;
        m
    });
    let mut strong: Vec<(String, usize)> = strengths.into_iter().filter(|(k, _)| !k.is_empty()).collect();
    strong.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let speaking: f64 = answers.iter().filter_map(|a| a["duration_s"].as_f64()).sum();
    let summary = json!({
        "method": METHOD, "score": avg, "answered": mains.len(), "followups": answers.len() - mains.len(), "planned": s["total"],
        "by_category": by_cat.iter().map(|(k, (sum, n))| json!({"category": k, "score": (sum / *n as f64).round(), "count": n})).collect::<Vec<_>>(),
        "top_improvements": top.iter().take(3).map(|(k, n)| json!({"text": k, "count": n})).collect::<Vec<_>>(),
        "top_strengths": strong.iter().take(3).map(|(k, n)| json!({"text": k, "count": n})).collect::<Vec<_>>(),
        "voice_answers": answers.iter().filter(|a| a["input_mode"] == "voice").count(), "speaking_seconds": speaking,
    });
    let tx = conn.transaction()?;
    for a in &mains {
        if let Some(q) = a["question_id"].as_i64() {
            // updated_at bleibt unverändert: Üben gilt nicht als Bearbeiten (Zähler schützt vor Neuerzeugung)
            tx.execute("UPDATE interview_questions SET practiced = practiced + 1, last_score = ?2 WHERE id = ?1", params![q, score(a)])?;
        }
    }
    tx.execute(
        "UPDATE interview_sessions SET status = ?2, summary = ?3, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        params![session_id, if cancel { "cancelled" } else { "done" }, summary.to_string()],
    )?;
    tx.commit()?;
    get(conn, session_id)
}

pub fn list(conn: &Connection, application_id: Option<i64>) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT s.id, s.application_id, s.language, s.status, s.summary, s.started_at, s.finished_at, json_array_length(s.plan),
                (SELECT COUNT(*) FROM interview_answers x WHERE x.session_id = s.id AND x.kind = 'main')
         FROM interview_sessions s WHERE (?1 IS NULL OR s.application_id = ?1) ORDER BY s.id DESC LIMIT 50",
    )?;
    let rows = st.query_map([application_id], |r| {
        let summary = parse(r.get(4)?);
        Ok(json!({"id": r.get::<_, i64>(0)?, "application_id": r.get::<_, Option<i64>>(1)?, "language": r.get::<_, String>(2)?, "status": r.get::<_, String>(3)?,
            "score": summary["score"], "started_at": r.get::<_, String>(5)?, "finished_at": r.get::<_, Option<String>>(6)?, "total": r.get::<_, i64>(7)?, "answered": r.get::<_, i64>(8)?}))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn delete(conn: &Connection, session_id: i64) -> AppResult<()> {
    conn.execute("DELETE FROM interview_sessions WHERE id = ?1", [session_id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "Im Projekt bei meinem letzten Arbeitgeber dauerten die Monatsberichte zwei Tage, weil alles manuell lief. \
        Meine Aufgabe war es, den Prozess zu beschleunigen. Ich habe die Datenquellen analysiert, eine SQL-Abfrage aufgebaut und \
        das Dashboard in Power BI selbst umgesetzt. Ich habe außerdem die Kolleginnen geschult. Das Ergebnis: Der Bericht dauert jetzt \
        2 Stunden statt 2 Tagen, und die Fehlerquote ist um 30 % gesunken.";

    #[test]
    fn star_answer_scores_high_without_followup() {
        let a = analyze("In der Anzeige steht „Sehr gute SQL-Kenntnisse“. Welche Erfahrung bringen Sie dafür mit?", "technical", GOOD, "de", "Muster GmbH", Some(20.0), false);
        assert_eq!(a["star"], json!({"needed": true, "situation": true, "task": true, "action": true, "result": true}));
        assert!(a["score"].as_f64().unwrap() >= 85.0, "{a}");
        assert!(a["followup"].is_null(), "{a}");
        assert_eq!(a["keywords_hit"], json!(["SQL"]));
        assert_eq!(a["method"], METHOD);
        assert!(a["improvements"].as_array().unwrap().iter().any(|t| t.as_str().unwrap().contains("Sprechtempo")), "rund 65 Wörter in 20 s");
    }

    #[test]
    fn weak_answers_get_one_targeted_followup() {
        let a = analyze("Erzählen Sie von einem Erfolg.", "situational", "Äh, wir haben halt ein Projekt gemacht, äh, das war irgendwie gut und wir waren zufrieden. Äh ja.", "de", "", None, false);
        assert_eq!(a["followup"], "Was war das konkrete Ergebnis – und woran haben Sie es gemessen?");
        assert!(a["score"].as_f64().unwrap() < 40.0);
        let imp = a["improvements"].to_string();
        assert!(imp.contains("STAR ergänzen") && imp.contains("Füllwörter") && imp.contains("Eigenen Beitrag"), "{imp}");
        let m = analyze("Warum möchten Sie bei Muster GmbH arbeiten?", "motivation", "Ich suche eine neue Herausforderung in einem modernen Umfeld mit netten Kollegen und guten Perspektiven für meine Entwicklung.", "de", "Muster GmbH", None, false);
        assert_eq!(m["followup"], "Was genau spricht Sie an Muster GmbH an?");
        let en = analyze("Tell us about a success.", "situational", "We did a project.", "en", "", None, false);
        assert_eq!(en["followup"], "What was the concrete result, and how did you measure it?");
        // Antwort auf eine Rückfrage löst keine weitere Rückfrage aus
        assert!(analyze("Was war das Ergebnis?", "situational", "Kurz.", "de", "", None, true)["followup"].is_null());
        let r = analyze("Haben Sie noch Fragen an uns?", "reverse", "Wie sieht die Einarbeitung aus?", "de", "", None, false);
        assert!(r["score"].as_f64().unwrap() >= 90.0, "{r}");
        assert_eq!(keywords_for("Die Anzeige nennt “Python and SQL experience”."), ["Python", "and", "SQL"]);
    }

    #[test]
    fn session_flow_with_followup_and_summary() {
        let db = crate::db::Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        conn.execute("INSERT INTO companies (name) VALUES ('Muster GmbH')", []).unwrap();
        conn.execute("INSERT INTO applications (company_id, position, job_description) VALUES (1, 'Data Analyst', 'Ihr Profil:\n- Sehr gute SQL-Kenntnisse')", []).unwrap();
        questions::regenerate(&mut conn, 1, "de").unwrap();
        let s = start(&conn, Some(1), "de", 4, &["personal".into(), "technical".into(), "reverse".into()], false).unwrap();
        let id = s["id"].as_i64().unwrap();
        assert_eq!(s["total"], 4);
        assert_eq!(s["current"]["question"], "Erzählen Sie uns etwas über sich.");
        assert_eq!(s["plan"][3]["question"], "Haben Sie noch Fragen an uns?");
        assert_eq!(s["plan"][1]["category"], "technical");
        assert!(answer(&mut conn, id, "  ", "text", None, false).is_err());
        assert!(answer(&mut conn, id, "x", "telepathie", None, false).is_err());
        // Kurze Antwort → Rückfrage, dann weiter
        answer(&mut conn, id, "Ich bin Analyst.", "text", None, false).unwrap();
        let s = get(&conn, id).unwrap();
        assert_eq!(s["current"]["kind"], "followup");
        answer(&mut conn, id, "Zum Beispiel habe ich 2025 ein Reporting mit SQL aufgebaut.", "voice", Some(6.0), false).unwrap();
        assert_eq!(get(&conn, id).unwrap()["current"]["position"], 1);
        answer(&mut conn, id, GOOD, "text", None, false).unwrap();
        answer(&mut conn, id, "", "text", None, true).unwrap(); // überspringen
        let s = get(&conn, id).unwrap();
        assert_eq!(s["current"]["question"], "Haben Sie noch Fragen an uns?");
        answer(&mut conn, id, "Woran messen Sie Erfolg in den ersten sechs Monaten?", "text", None, false).unwrap();
        assert!(get(&conn, id).unwrap()["current"].is_null());
        let done = finish(&mut conn, id, false).unwrap();
        assert_eq!(done["status"], "done");
        let sum = &done["summary"];
        assert_eq!(sum["answered"], 3);
        assert_eq!(sum["followups"], 1);
        assert_eq!(sum["voice_answers"], 1);
        assert_eq!(sum["method"], METHOD);
        assert!(sum["score"].as_f64().is_some());
        assert!(answer(&mut conn, id, "zu spät", "text", None, false).is_err());
        let practiced: i64 = conn.query_row("SELECT SUM(practiced) FROM interview_questions WHERE application_id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(practiced, 2, "Einstieg + technische Frage (Schlussfrage ist nicht gespeichert)");
        // Geübte Fragen bleiben bei Neuerzeugung erhalten
        let before = questions::list(&conn, 1).unwrap().len();
        questions::regenerate(&mut conn, 1, "de").unwrap();
        assert_eq!(questions::list(&conn, 1).unwrap().len(), before);
        assert_eq!(list(&conn, Some(1)).unwrap()[0]["answered"], 3);
        // Ohne Bewerbung: allgemeine Fragen
        let g = start(&conn, None, "en", 3, &[], false).unwrap();
        assert_eq!(g["current"]["question"], "Tell us a little about yourself.");
        assert_eq!(finish(&mut conn, g["id"].as_i64().unwrap(), true).unwrap()["status"], "cancelled");
        assert!(start(&conn, None, "de", 3, &["unbekannt".into()], false).is_err());
    }
}

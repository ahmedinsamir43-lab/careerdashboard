//! Commands für KI (Warteschlange, Einstellungen), Profil-Matching und Lebenslauf-Import.
//! Netzwerkzugriffe (nur Loopback zu Ollama) laufen blockierend außerhalb des Async-Runtimes.

use super::AppState;
use crate::ai::{self, agents, queue};
use crate::db::{entities, Db};
use crate::error::{validation, AppError, AppResult};
use crate::matching;
use rusqlite::OptionalExtension;
use serde_json::{json, Map, Value};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub const EV_JOB: &str = "ai-job";
pub const EV_TOKEN: &str = "ai-token";

async fn blocking<T, F>(app: &AppHandle, f: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>())).await.map_err(|e| AppError::Internal(e.to_string()))?
}

fn put_setting(db: &Db, key: &str, value: &Value) -> AppResult<()> {
    db.conn().execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        (key, value.to_string()),
    )?;
    Ok(())
}

/// Startet den einzigen KI-Worker (sequenzielle Inferenz).
pub fn start_worker(app: AppHandle) {
    std::thread::Builder::new()
        .name("ai-worker".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            let _ = state.ai.recover(&state.db);
            let emit = |e: queue::Event| {
                let _ = match e {
                    queue::Event::Job(j) => app.emit(EV_JOB, j),
                    queue::Event::Token(t) => app.emit(EV_TOKEN, t),
                };
            };
            loop {
                match state.ai.process_next(&state.db, &emit) {
                    queue::Step::Processed(_) => continue,
                    queue::Step::Waiting(msg) => {
                        let _ = app.emit(EV_JOB, queue::JobEvent { status: "waiting".into(), message: msg, ..Default::default() });
                        state.ai.wait(Duration::from_secs(10));
                    }
                    queue::Step::Idle | queue::Step::Paused => state.ai.wait(Duration::from_secs(60)),
                }
            }
        })
        .expect("KI-Worker konnte nicht gestartet werden");
}

// ----------------------------------------------------------------------------- Status & Einstellungen

#[tauri::command]
pub async fn ai_status(app: AppHandle) -> AppResult<Value> {
    blocking(&app, |st| {
        let ol = crate::system::ollama_status();
        let installed: Vec<String> = ol.models.iter().map(|m| m.name.clone()).collect();
        let configured = crate::discovery::runner::setting(&st.db, "ai.model");
        let model = ai::pick_model(&configured, &installed).ok();
        let stats = queue::stats(&st.db)?;
        Ok(json!({
            "reachable": ol.reachable, "version": ol.version, "error": ol.error, "models": ol.models,
            "configured_model": configured, "model": model, "default_model": ai::DEFAULT_MODEL,
            "mode": ai::mode(&st.db).key, "modes": ai::MODES, "paused": ai::paused(&st.db),
            "current": st.ai.current(), "waiting": st.ai.waiting_reason(), "free_memory_mb": ai::free_memory_mb(),
            "queue": stats, "agents": agents::AGENTS,
            "budget": {"limit_eur": crate::analytics::BUDGET_EUR, "spent_eur": crate::analytics::spent_this_month(&st.db.conn()), "note": "Nur lokale Modelle – Kosten 0 €. Cloud-Provider sind deaktiviert (Budget 0 €)."},
            "providers": [
                {"key": "ollama", "name": "Ollama (lokal)", "enabled": true, "cost": "0 €"},
                {"key": "openai", "name": "OpenAI", "enabled": false, "cost": "kostenpflichtig", "reason": "Budget 0 € – Cloud-KI deaktiviert"},
                {"key": "anthropic", "name": "Anthropic", "enabled": false, "cost": "kostenpflichtig", "reason": "Budget 0 € – Cloud-KI deaktiviert"},
                {"key": "gemini", "name": "Google Gemini", "enabled": false, "cost": "kostenpflichtig", "reason": "Budget 0 € – Cloud-KI deaktiviert"}
            ]
        }))
    })
    .await
}

#[tauri::command]
pub async fn ai_configure(state: State<'_, AppState>, mode: Option<String>, model: Option<String>) -> AppResult<()> {
    if let Some(m) = mode {
        if !ai::MODES.iter().any(|x| x.key == m) {
            return validation("Unbekannter Modus");
        }
        put_setting(&state.db, "ai.mode", &json!(m))?;
    }
    if let Some(m) = model {
        let ok = m.is_empty() || (m.len() <= 100 && m.chars().all(|c| c.is_ascii_alphanumeric() || "._:-/".contains(c)));
        if !ok {
            return validation("Ungültiger Modellname");
        }
        put_setting(&state.db, "ai.model", &json!(m))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn ai_pause(state: State<'_, AppState>, paused: bool) -> AppResult<()> {
    put_setting(&state.db, "ai.paused", &json!(paused))?;
    if !paused {
        state.ai.notify();
    }
    Ok(())
}

// ----------------------------------------------------------------------------- Aufträge

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ai_enqueue(app: AppHandle, agent: String, input: Value, priority: Option<i64>, ref_type: Option<String>, ref_id: Option<i64>, fresh: Option<bool>) -> AppResult<Value> {
    blocking(&app, move |st| {
        st.ai.enqueue(&st.db, queue::EnqueueRequest { agent, input, priority: priority.unwrap_or(2), ref_type: ref_type.unwrap_or_default(), ref_id, fresh: fresh.unwrap_or(false) })
    })
    .await
}

#[tauri::command]
pub async fn ai_jobs(state: State<'_, AppState>, ref_type: Option<String>, ref_id: Option<i64>, limit: Option<i64>) -> AppResult<Vec<Value>> {
    queue::list(&state.db, ref_type.as_deref(), ref_id, limit.unwrap_or(50))
}

#[tauri::command]
pub async fn ai_job(state: State<'_, AppState>, id: i64) -> AppResult<Value> {
    queue::get(&state.db, id)
}

#[tauri::command]
pub async fn ai_cancel(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.ai.cancel(&state.db, id)
}

#[tauri::command]
pub async fn ai_retry(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.ai.retry(&state.db, id)
}

/// Entfernt abgeschlossene Aufträge (inkl. Cache).
#[tauri::command]
pub async fn ai_clear(state: State<'_, AppState>) -> AppResult<usize> {
    Ok(state.db.conn().execute("DELETE FROM ai_jobs WHERE status IN ('done','error','cancelled')", [])?)
}

// ----------------------------------------------------------------------------- Matching

#[tauri::command]
pub async fn match_weights(state: State<'_, AppState>) -> AppResult<Value> {
    let w = matching::load_weights(&state.db.conn());
    Ok(Value::Array(
        matching::CATEGORIES
            .iter()
            .map(|(k, l)| json!({"key": k, "label": l, "weight": w.iter().find(|x| x.0 == *k).map(|x| x.1).unwrap_or(0.0)}))
            .collect(),
    ))
}

#[tauri::command]
pub async fn match_weights_set(state: State<'_, AppState>, weights: Option<Map<String, Value>>) -> AppResult<()> {
    let Some(w) = weights else {
        state.db.conn().execute("DELETE FROM settings WHERE key = 'matching.weights'", [])?;
        return Ok(());
    };
    let mut out = Map::new();
    for (k, _) in matching::CATEGORIES {
        let v = w.get(*k).and_then(|v| v.as_f64()).ok_or_else(|| AppError::Validation(format!("Gewicht für {k} fehlt")))?;
        if !(0.0..=100.0).contains(&v) {
            return validation("Gewichte müssen zwischen 0 und 100 liegen");
        }
        out.insert(k.to_string(), json!(v));
    }
    if out.values().filter_map(|v| v.as_f64()).sum::<f64>() <= 0.0 {
        return validation("Mindestens ein Gewicht muss größer als 0 sein");
    }
    put_setting(&state.db, "matching.weights", &Value::Object(out))
}

fn subject(t: &str) -> AppResult<&'static str> {
    match t {
        "application" => Ok("application"),
        "job" => Ok("job"),
        _ => validation("Ungültiger Bezug"),
    }
}

#[tauri::command]
pub async fn match_analyze(state: State<'_, AppState>, subject_type: String, id: i64) -> AppResult<Value> {
    let t = subject(&subject_type)?;
    let mut conn = state.db.conn();
    matching::analyze_subject(&mut conn, t, id)?;
    Ok(matching::latest(&conn, t, id)?.unwrap_or(Value::Null))
}

#[tauri::command]
pub async fn match_latest(state: State<'_, AppState>, subject_type: String, id: i64) -> AppResult<Value> {
    Ok(matching::latest(&state.db.conn(), subject(&subject_type)?, id)?.unwrap_or(Value::Null))
}

/// Erstellt einen frischen Regelbericht und reiht die semantische KI-Einschätzung ein.
#[tauri::command]
pub async fn match_ai(app: AppHandle, subject_type: String, id: i64) -> AppResult<Value> {
    let t = subject(&subject_type)?;
    blocking(&app, move |st| {
        let (stored, input) = {
            let mut conn = st.db.conn();
            let s = matching::analyze_subject(&mut conn, t, id)?;
            let input = matching::ai_input(&conn, &s)?;
            (s, input)
        };
        let job = st.ai.enqueue(&st.db, queue::EnqueueRequest { agent: "profile_matcher".into(), input, priority: 2, ref_type: t.into(), ref_id: Some(id), fresh: false })?;
        let jid = job["id"].as_i64().unwrap_or(0);
        let conn = &mut st.db.conn();
        matching::link_ai_job(conn, stored.id, jid)?;
        if job["status"] == "done" {
            matching::apply_ai(conn, jid, &job["output"])?;
        }
        Ok(matching::latest(conn, t, id)?.unwrap_or(Value::Null))
    })
    .await
}

// ----------------------------------------------------------------------------- Lebenslauf-Import

const MAX_DOCX: usize = 10 * 1024 * 1024;
const MAX_XML: u64 = 20 * 1024 * 1024;

/// Extrahiert Fließtext aus einer DOCX-Datei (nur `word/document.xml`, größenbegrenzt).
pub fn docx_text(bytes: &[u8]) -> AppResult<String> {
    use quick_xml::events::Event;
    use std::io::Read;
    if bytes.len() > MAX_DOCX {
        return validation("Datei ist zu groß (max. 10 MB)");
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| AppError::Validation("Keine gültige DOCX-Datei".into()))?;
    let mut xml = String::new();
    {
        let f = zip.by_name("word/document.xml").map_err(|_| AppError::Validation("DOCX ohne Dokumentinhalt".into()))?;
        if f.size() > MAX_XML {
            return validation("Dokumentinhalt ist zu groß");
        }
        f.take(MAX_XML).read_to_string(&mut xml).map_err(|_| AppError::Validation("DOCX konnte nicht gelesen werden".into()))?;
    }
    let mut r = quick_xml::Reader::from_str(&xml);
    let mut out = String::new();
    let mut in_t = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == b"w:t" => in_t = true,
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:t" => in_t = false,
                b"w:p" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"w:tab" => out.push('\t'),
                b"w:br" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Text(t)) if in_t => out.push_str(&t.unescape().map(|c| c.into_owned()).unwrap_or_default()),
            Ok(Event::Eof) => break,
            Err(_) => return validation("DOCX-Inhalt ist fehlerhaft"),
            _ => {}
        }
    }
    let lines: Vec<&str> = out.lines().map(str::trim_end).collect();
    Ok(lines.join("\n").trim().to_string())
}

#[tauri::command]
pub async fn cv_docx_text(data: String) -> AppResult<String> {
    use base64::Engine;
    if data.len() > MAX_DOCX * 4 / 3 + 16 {
        return validation("Datei ist zu groß (max. 10 MB)");
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.as_bytes()).map_err(|_| AppError::Validation("Ungültige Datei".into()))?;
    docx_text(&bytes)
}

fn obj(v: &Value, keys: &[&str]) -> Map<String, Value> {
    let mut m = Map::new();
    for k in keys {
        match &v[*k] {
            Value::Null => {}
            x => {
                m.insert(k.to_string(), x.clone());
            }
        }
    }
    m
}

/// Übernimmt die vom Nutzer bestätigten Einträge (Vorschau) transaktional in das Profil.
/// Vorhandene Skills/Sprachen (gleicher Name) werden übersprungen, Profiltexte nur ergänzt, wenn leer.
pub fn apply_cv(conn: &mut rusqlite::Connection, data: &Value) -> AppResult<Value> {
    let tx = conn.transaction()?;
    let mut counts = Map::new();
    let mut count = |k: &str| *counts.entry(k.to_string()).or_insert(json!(0)) = json!(counts.get(k).and_then(|v| v.as_i64()).unwrap_or(0) + 1);
    let lower_set = |sql: &str| -> AppResult<Vec<String>> {
        let mut st = tx.prepare(sql)?;
        let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        Ok(v.into_iter().map(|s| s.to_lowercase()).collect())
    };
    let mut skills = lower_set("SELECT name FROM profile_skills")?;
    let mut langs = lower_set("SELECT language FROM profile_languages")?;
    let (headline, summary): (String, String) = tx.query_row("SELECT headline, summary FROM profile WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut prof = Map::new();
    for (k, cur) in [("headline", headline), ("summary", summary)] {
        if let Some(s) = data[k].as_str().filter(|s| !s.trim().is_empty()) {
            if cur.trim().is_empty() {
                prof.insert(k.into(), json!(s.trim()));
            }
        }
    }
    if !prof.is_empty() {
        entities::update(&tx, entities::def("profile")?, 1, &prof)?;
        count("profile");
    }
    let date = |v: &Value| -> Value {
        match v.as_str() {
            Some(s) if s.len() == 4 => json!(format!("{s}-01-01")),
            Some(s) if s.len() == 7 => json!(format!("{s}-01")),
            _ => Value::Null,
        }
    };
    for e in data["experience"].as_array().into_iter().flatten() {
        let mut m = obj(e, &["company", "title", "location", "description"]);
        m.insert("start_date".into(), date(&e["start_date"]));
        m.insert("end_date".into(), date(&e["end_date"]));
        m.insert("current".into(), json!(e["current"].as_bool().unwrap_or(false)));
        entities::insert(&tx, entities::def("experience")?, &m)?;
        count("experience");
    }
    for e in data["education"].as_array().into_iter().flatten() {
        let mut m = obj(e, &["institution", "degree", "field", "grade", "location", "description"]);
        m.insert("start_date".into(), date(&e["start_date"]));
        m.insert("end_date".into(), date(&e["end_date"]));
        entities::insert(&tx, entities::def("education")?, &m)?;
        count("education");
    }
    for s in data["skills"].as_array().into_iter().flatten() {
        let name = s["name"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() || skills.contains(&name.to_lowercase()) {
            continue;
        }
        let cat = s["category"].as_str().filter(|c| ["domain", "technical", "soft", "method", "other"].contains(c)).unwrap_or("other");
        entities::insert(&tx, entities::def("skill")?, &obj(&json!({"name": name, "category": cat, "level": 3}), &["name", "category", "level"]))?;
        skills.push(name.to_lowercase());
        count("skills");
    }
    for l in data["languages"].as_array().into_iter().flatten() {
        let name = l["language"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() || langs.contains(&name.to_lowercase()) {
            continue;
        }
        let level = l["level"].as_str().filter(|c| ["A1", "A2", "B1", "B2", "C1", "C2", "native"].contains(c)).unwrap_or("B2");
        entities::insert(&tx, entities::def("language")?, &obj(&json!({"language": name, "level": level}), &["language", "level"]))?;
        langs.push(name.to_lowercase());
        count("languages");
    }
    for c in data["certificates"].as_array().into_iter().flatten() {
        entities::insert(&tx, entities::def("certificate")?, &obj(c, &["name", "issuer"]))?;
        count("certificates");
    }
    let mut projects = lower_set("SELECT name FROM profile_projects")?;
    for p in data["projects"].as_array().into_iter().flatten() {
        let name = p["name"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() || projects.contains(&name.to_lowercase()) {
            continue;
        }
        let mut m = obj(p, &["name", "role", "context"]);
        m.insert("start_date".into(), date(&p["start_date"]));
        m.insert("end_date".into(), date(&p["end_date"]));
        entities::insert(&tx, entities::def("project")?, &m)?;
        projects.push(name.to_lowercase());
        count("projects");
    }
    tx.commit()?;
    Ok(Value::Object(counts))
}

/// Lebenslauf aus LaTeX-Quelltext regelbasiert lesen (ohne KI); nur Vorschau, schreibt nichts.
#[tauri::command]
pub fn cv_parse_latex(source: String) -> AppResult<Value> {
    if source.len() > 2_000_000 {
        return validation("LaTeX-Datei ist zu groß (max. 2 MB)");
    }
    Ok(crate::cvparse::parse_latex_cv(&source))
}

#[tauri::command]
pub async fn cv_import_apply(state: State<'_, AppState>, data: Value) -> AppResult<Value> {
    if data.to_string().len() > 300_000 {
        return validation("Importdaten sind zu groß");
    }
    apply_cv(&mut state.db.conn(), &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn docx_extraction_and_limits() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(br#"<w:document><w:body><w:p><w:r><w:t>Max Muster</w:t></w:r></w:p><w:p><w:r><w:t>SQL</w:t><w:tab/><w:t xml:space="preserve">&amp; Python</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
            z.finish().unwrap();
        }
        assert_eq!(docx_text(buf.get_ref()).unwrap(), "Max Muster\nSQL\t& Python");
        assert!(docx_text(b"kein zip").is_err());
    }

    #[test]
    fn cv_apply_is_transactional_and_dedupes() {
        let db = Db::open_in_memory().unwrap();
        db.conn().execute("INSERT INTO profile_skills (name, category, level) VALUES ('SQL', 'technical', 4)", []).unwrap();
        let data = json!({
            "headline": "Data Analyst",
            "experience": [{"company": "Muster GmbH", "title": "Werkstudent", "start_date": "2023-04", "end_date": null, "current": true}],
            "education": [{"institution": "FH Bielefeld", "degree": "B.Sc.", "start_date": "2020"}],
            "skills": [{"name": "sql", "category": "technical"}, {"name": "Power BI", "category": "technical"}],
            "languages": [{"language": "Englisch", "level": "C1"}],
            "certificates": [],
            "projects": [{"name": "Tourenplaner", "context": "Prototyp mit Python"}, {"name": "tourenplaner"}]
        });
        let c = apply_cv(&mut db.conn(), &data).unwrap();
        assert_eq!(c["projects"], 1);
        assert_eq!(c["skills"], 1);
        assert_eq!(c["experience"], 1);
        let start: String = db.conn().query_row("SELECT start_date FROM profile_education", [], |r| r.get(0)).unwrap();
        assert_eq!(start, "2020-01-01");
        // Fehler in einem Eintrag → nichts wird übernommen
        let bad = json!({"experience": [{"company": "A", "title": "B"}], "languages": [{"language": "X"}], "certificates": [{"name": 5}]});
        assert!(apply_cv(&mut db.conn(), &bad).is_err());
        let n: i64 = db.conn().query_row("SELECT COUNT(*) FROM profile_experience", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }
}

// ----------------------------------------------------------------------------- Anschreiben (Phase 7)

/// Cover-Letter-Agent für eine Bewerbung einreihen (Eingabe wird in Rust aus Profil/Matching/Recherche gebaut).
#[tauri::command]
pub async fn cover_letter_enqueue(app: AppHandle, application_id: i64, language: String, fresh: Option<bool>) -> AppResult<Value> {
    blocking(&app, move |st| {
        let input = crate::ai::letter::build_input(&st.db.conn(), application_id, &language)?;
        st.ai.enqueue(&st.db, queue::EnqueueRequest { agent: "cover_letter".into(), input, priority: 1, ref_type: "application".into(), ref_id: Some(application_id), fresh: fresh.unwrap_or(false) })
    })
    .await
}

/// Neuester Anschreiben-Auftrag einer Bewerbung (auch aus Workflows).
#[tauri::command]
pub async fn cover_letter_latest(app: AppHandle, application_id: i64) -> AppResult<Option<Value>> {
    blocking(&app, move |st| {
        let id: Option<i64> = st
            .db
            .conn()
            .query_row("SELECT id FROM ai_jobs WHERE agent = 'cover_letter' AND ref_type = 'application' AND ref_id = ?1 ORDER BY id DESC LIMIT 1", [application_id], |r| r.get(0))
            .optional()?;
        id.map(|id| queue::get(&st.db, id)).transpose()
    })
    .await
}

/// Lektorat eines Dokuments durch den Agenten „Quality Assurance“ (Hinweise nur mit wörtlichem Zitat).
#[tauri::command]
pub async fn qa_enqueue(app: AppHandle, document_id: i64, fresh: Option<bool>) -> AppResult<Value> {
    blocking(&app, move |st| {
        let input = crate::ai::review::qa_input(&st.db.conn(), document_id)?;
        st.ai.enqueue(&st.db, queue::EnqueueRequest { agent: "quality_assurance".into(), input, priority: 1, ref_type: "document".into(), ref_id: Some(document_id), fresh: fresh.unwrap_or(false) })
    })
    .await
}

#[tauri::command]
pub async fn qa_latest(app: AppHandle, document_id: i64) -> AppResult<Option<Value>> {
    blocking(&app, move |st| {
        let id: Option<i64> = st
            .db
            .conn()
            .query_row("SELECT id FROM ai_jobs WHERE agent = 'quality_assurance' AND ref_type = 'document' AND ref_id = ?1 ORDER BY id DESC LIMIT 1", [document_id], |r| r.get(0))
            .optional()?;
        id.map(|id| queue::get(&st.db, id)).transpose()
    })
    .await
}

/// Regelbasierte Prüfung eines Dokuments (ohne KI).
#[tauri::command]
pub async fn document_check(app: AppHandle, document_id: i64) -> AppResult<Vec<crate::qa::Issue>> {
    blocking(&app, move |st| crate::qa::check_document(&st.db.conn(), document_id)).await
}

/// Textbericht zu den Kennzahlen eines Zeitraums (Agent „Analytics“).
#[tauri::command]
pub async fn analytics_ai_enqueue(app: AppHandle, from: Option<String>, to: Option<String>, fresh: Option<bool>) -> AppResult<Value> {
    blocking(&app, move |st| {
        let rep = crate::analytics::report(&st.db.conn(), &crate::analytics::Period::new(from, to)?)?;
        let input = crate::ai::review::analytics_input(&rep)?;
        st.ai.enqueue(&st.db, queue::EnqueueRequest { agent: "analytics".into(), input, priority: 1, ref_type: String::new(), ref_id: None, fresh: fresh.unwrap_or(false) })
    })
    .await
}

#[tauri::command]
pub async fn analytics_ai_latest(app: AppHandle) -> AppResult<Option<Value>> {
    blocking(&app, move |st| {
        let id: Option<i64> = st.db.conn().query_row("SELECT id FROM ai_jobs WHERE agent = 'analytics' ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional()?;
        id.map(|id| queue::get(&st.db, id)).transpose()
    })
    .await
}

//! Commands für das Interview Center (Phase 6): Recherche, Fragen/STAR, Selbstpräsentation,
//! Simulator und optionale lokale Spracherkennung. Netzwerk und Prozesse laufen blockierend
//! außerhalb des Async-Runtimes; das Frontend übergibt nur Kennungen, Texte und Audiodaten.

use super::AppState;
use crate::ai::queue;
use crate::error::{AppError, AppResult};
use crate::interview::{coach, questions, research, speech};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

async fn blocking<T, F>(app: &AppHandle, f: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>())).await.map_err(|e| AppError::Internal(e.to_string()))?
}

/// Bewerbungen für die Auswahl im Interview Center (Interviewphase zuerst) mit Vorbereitungsstand
#[tauri::command]
pub async fn interview_overview(state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    let conn = state.db.conn();
    let mut st = conn.prepare(
        "SELECT a.id, a.position, a.status, a.company_id, c.name, c.website,
                (SELECT COUNT(*) FROM interview_questions q WHERE q.application_id = a.id),
                (SELECT COUNT(*) FROM interview_questions q WHERE q.application_id = a.id AND (q.answer <> '' OR q.action <> '' OR q.result <> '')),
                (SELECT MIN(p.starts_at) FROM appointments p WHERE p.application_id = a.id AND p.kind = 'interview' AND p.starts_at >= strftime('%Y-%m-%dT%H:%M','now')),
                (SELECT created_at FROM company_research r WHERE r.company_id = a.company_id ORDER BY r.id DESC LIMIT 1),
                (SELECT json_extract(s.summary, '$.score') FROM interview_sessions s WHERE s.application_id = a.id AND s.status = 'done' ORDER BY s.id DESC LIMIT 1)
         FROM applications a JOIN companies c ON c.id = a.company_id
         WHERE a.archived = 0
         ORDER BY CASE a.status WHEN 'interview' THEN 0 WHEN 'second_interview' THEN 0 WHEN 'screening' THEN 1 WHEN 'offer' THEN 2 WHEN 'applied' THEN 3 ELSE 4 END, a.updated_at DESC",
    )?;
    let rows = st.query_map([], |r| {
        Ok(json!({"id": r.get::<_, i64>(0)?, "position": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?, "company_id": r.get::<_, i64>(3)?,
            "company": r.get::<_, String>(4)?, "website": r.get::<_, String>(5)?, "questions": r.get::<_, i64>(6)?, "answered": r.get::<_, i64>(7)?,
            "next_interview": r.get::<_, Option<String>>(8)?, "research_at": r.get::<_, Option<String>>(9)?, "last_score": r.get::<_, Option<f64>>(10)?}))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ----------------------------------------------------------------------------- Recherche

#[tauri::command]
pub async fn interview_research_run(app: AppHandle, company_id: i64, use_wikipedia: Option<bool>) -> AppResult<Value> {
    blocking(&app, move |st| research::run(&st.db, company_id, use_wikipedia.unwrap_or(true))).await
}

#[tauri::command]
pub async fn interview_research_latest(state: State<'_, AppState>, company_id: i64) -> AppResult<Value> {
    research::latest(&state.db.conn(), company_id)
}

#[tauri::command]
pub async fn interview_research_notes(state: State<'_, AppState>, company_id: i64) -> AppResult<Vec<Value>> {
    research::notes(&state.db.conn(), company_id)
}

#[tauri::command]
pub async fn interview_research_note_add(state: State<'_, AppState>, company_id: i64, url: String, title: String, text: String) -> AppResult<i64> {
    research::add_note(&state.db.conn(), company_id, &url, &title, &text)
}

#[tauri::command]
pub async fn interview_research_note_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.db.conn().execute("DELETE FROM research_notes WHERE id = ?1", [id])?;
    Ok(())
}

/// Reiht die optionale KI-Zusammenfassung (Agent „research“) ein; Aussagen werden gegen die Zitate geprüft.
#[tauri::command]
pub async fn interview_research_ai(app: AppHandle, research_id: i64) -> AppResult<Value> {
    blocking(&app, move |st| {
        let r = research::get(&st.db.conn(), research_id)?;
        let sections = r["sections"].as_object().cloned().unwrap_or_default();
        let input = research::ai_input(r["company"].as_str().unwrap_or(""), &sections);
        let job = st.ai.enqueue(&st.db, queue::EnqueueRequest { agent: "research".into(), input, priority: 2, ref_type: "research".into(), ref_id: Some(research_id), fresh: false })?;
        let conn = st.db.conn();
        conn.execute("UPDATE company_research SET ai_job_id = ?2 WHERE id = ?1", [research_id, job["id"].as_i64().unwrap_or(0)])?;
        research::get(&conn, research_id)
    })
    .await
}

// ----------------------------------------------------------------------------- Fragen & Selbstpräsentation

#[tauri::command]
pub async fn interview_questions(state: State<'_, AppState>, application_id: i64) -> AppResult<Vec<Value>> {
    questions::list(&state.db.conn(), application_id)
}

#[tauri::command]
pub async fn interview_questions_generate(state: State<'_, AppState>, application_id: i64, language: String) -> AppResult<Value> {
    questions::regenerate(&mut state.db.conn(), application_id, &language)
}

#[tauri::command]
pub async fn interview_prep_get(state: State<'_, AppState>, application_id: i64) -> AppResult<Value> {
    questions::prep_get(&state.db.conn(), application_id)
}

#[tauri::command]
pub async fn interview_prep_save(state: State<'_, AppState>, application_id: i64, data: Value) -> AppResult<Value> {
    questions::prep_save(&state.db.conn(), application_id, &data)
}

// ----------------------------------------------------------------------------- Simulator

#[tauri::command]
pub async fn interview_session_start(
    state: State<'_, AppState>,
    application_id: Option<i64>,
    language: String,
    count: Option<usize>,
    categories: Option<Vec<String>>,
    use_ai: Option<bool>,
) -> AppResult<Value> {
    coach::start(&state.db.conn(), application_id, &language, count.unwrap_or(6), &categories.unwrap_or_default(), use_ai.unwrap_or(false))
}

/// Antwort speichern und weiterschalten; mit KI-Feedback wird ein Auftrag eingereiht (sequenziell).
/// Ein Fehler beim Einreihen (z. B. KI nicht eingerichtet) bricht die Sitzung nicht ab.
#[tauri::command]
pub async fn interview_session_answer(
    app: AppHandle,
    session_id: i64,
    answer: String,
    input_mode: Option<String>,
    duration_s: Option<f64>,
    skip: Option<bool>,
) -> AppResult<Value> {
    blocking(&app, move |st| {
        let id = coach::answer(&mut st.db.conn(), session_id, &answer, input_mode.as_deref().unwrap_or("text"), duration_s, skip.unwrap_or(false))?;
        let mut warning = String::new();
        let use_ai = st.db.conn().query_row("SELECT use_ai FROM interview_sessions WHERE id = ?1", [session_id], |r| r.get::<_, i64>(0))? == 1;
        if let (Some(aid), true) = (id, use_ai) {
            let input = coach::ai_input(&st.db.conn(), aid)?;
            match st.ai.enqueue(&st.db, queue::EnqueueRequest { agent: "interview_coach".into(), input, priority: 2, ref_type: "interview_answer".into(), ref_id: Some(aid), fresh: false }) {
                Ok(job) => coach::link_ai(&st.db.conn(), aid, job["id"].as_i64().unwrap_or(0))?,
                Err(e) => warning = format!("KI-Feedback nicht möglich: {e}"),
            }
        }
        let mut s = coach::get(&st.db.conn(), session_id)?;
        s["warning"] = json!(warning);
        Ok(s)
    })
    .await
}

#[tauri::command]
pub async fn interview_session_finish(state: State<'_, AppState>, session_id: i64, cancel: Option<bool>) -> AppResult<Value> {
    coach::finish(&mut state.db.conn(), session_id, cancel.unwrap_or(false))
}

#[tauri::command]
pub async fn interview_session_get(state: State<'_, AppState>, session_id: i64) -> AppResult<Value> {
    coach::get(&state.db.conn(), session_id)
}

#[tauri::command]
pub async fn interview_sessions(state: State<'_, AppState>, application_id: Option<i64>) -> AppResult<Vec<Value>> {
    coach::list(&state.db.conn(), application_id)
}

#[tauri::command]
pub async fn interview_session_delete(state: State<'_, AppState>, session_id: i64) -> AppResult<()> {
    coach::delete(&state.db.conn(), session_id)
}

// ----------------------------------------------------------------------------- Sprache (lokal)

#[tauri::command]
pub async fn interview_speech_status(state: State<'_, AppState>) -> AppResult<speech::Status> {
    Ok(speech::status(&state.data_dir))
}

/// Transkribiert eine Aufnahme (Base64-WAV, 16 kHz mono) lokal mit whisper.cpp. Audio wird nicht gespeichert.
#[tauri::command]
pub async fn interview_transcribe(app: AppHandle, wav_base64: String, language: String) -> AppResult<Value> {
    use base64::Engine;
    if wav_base64.len() > speech::MAX_WAV_BYTES / 3 * 4 + 8 {
        return Err(AppError::Validation("Aufnahme ist zu lang (max. 10 Minuten)".into()));
    }
    let wav = base64::engine::general_purpose::STANDARD.decode(wav_base64.as_bytes()).map_err(|_| AppError::Validation("Ungültige Aufnahme".into()))?;
    blocking(&app, move |st| {
        let (text, seconds) = speech::transcribe(&st.data_dir, &wav, &language, st.ai.current().is_some())?;
        Ok(json!({"text": text, "seconds": seconds}))
    })
    .await
}

//! Commands der Bewerbungsmappe: Anlagen (PDF) und Zusammenstellung zu einer PDF.
//! Dateien kommen als Daten (Base64) aus dem Dateiauswahldialog der Oberfläche, nie als Pfad;
//! der Exportort wird im nativen Dialog gewählt.

use super::AppState;
use crate::bundle::{self, Item};
use crate::error::{validation, AppError, AppResult};
use base64::Engine as _;
use serde_json::Value;
use tauri::ipc::Response;
use tauri::{Manager, State};

#[tauri::command]
pub async fn attachment_list(state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    bundle::attachment_list(&state.db.conn())
}

#[tauri::command]
pub async fn attachment_add(state: State<'_, AppState>, file_name: String, data_base64: String, kind: String, application_id: Option<i64>) -> AppResult<Value> {
    if data_base64.len() > bundle::MAX_FILE * 4 / 3 + 8 {
        return validation("PDF ist zu groß (max. 20 MB)");
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(data_base64.as_bytes())
        .map_err(|_| AppError::Validation("Ungültige Dateidaten".into()))?;
    // Prüfen (Parsen) außerhalb der Datenbanksperre
    let data = tauri::async_runtime::spawn_blocking(move || bundle::inspect(&data).map(|_| data))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))??;
    bundle::attachment_add(&state.db.conn(), &file_name, &data, &kind, application_id)
}

#[tauri::command]
pub async fn attachment_update(state: State<'_, AppState>, id: i64, title: String, kind: String, application_id: Option<i64>) -> AppResult<Value> {
    bundle::attachment_update(&state.db.conn(), id, &title, &kind, application_id)
}

#[tauri::command]
pub async fn attachment_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    bundle::attachment_delete(&mut state.db.conn(), id)
}

#[tauri::command]
pub async fn attachment_pdf(state: State<'_, AppState>, id: i64) -> AppResult<Response> {
    Ok(Response::new(bundle::attachment_data(&state.db.conn(), id)?))
}

#[tauri::command]
pub async fn bundle_list(state: State<'_, AppState>, application_id: Option<i64>) -> AppResult<Vec<Value>> {
    bundle::bundle_list(&state.db.conn(), &state.data_dir, application_id)
}

#[tauri::command]
pub async fn bundle_suggest(state: State<'_, AppState>, application_id: i64) -> AppResult<Vec<Item>> {
    bundle::suggest(&state.db.conn(), application_id)
}

#[tauri::command]
pub async fn bundle_save(state: State<'_, AppState>, id: Option<i64>, application_id: Option<i64>, title: String, items: Vec<Item>) -> AppResult<i64> {
    bundle::bundle_save(&state.db.conn(), id, application_id, &title, &items)
}

#[tauri::command]
pub async fn bundle_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    bundle::bundle_delete(&state.db.conn(), &state.data_dir, id)
}

/// Fügt die Mappe zusammen. Teile werden unter Datenbanksperre geladen, das Zusammenfügen läuft ohne Sperre.
#[tauri::command]
pub async fn bundle_build(app: tauri::AppHandle, id: i64) -> AppResult<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (title, parts, warnings) = bundle::collect_parts(&state.db.conn(), &state.data_dir, id)?;
        let titles: Vec<String> = parts.iter().map(|p| p.title.clone()).collect();
        let (pdf, counts) = bundle::merge(&title, &parts)?;
        drop(parts);
        let conn = state.db.conn();
        bundle::store_build(&conn, &state.data_dir, id, &titles, &pdf, &counts, warnings)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn bundle_pdf(state: State<'_, AppState>, id: i64) -> AppResult<Response> {
    let data = std::fs::read(bundle::bundle_pdf(&state.data_dir, id)).map_err(|_| AppError::NotFound("Mappe wurde noch nicht zusammengefügt".into()))?;
    Ok(Response::new(data))
}

/// Speichert die zusammengefügte PDF an einem im nativen Dialog gewählten Ort.
#[tauri::command]
pub async fn bundle_export(app: tauri::AppHandle, id: i64, file_name: String) -> AppResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = bundle::bundle_pdf(&app.state::<AppState>().data_dir, id);
        if !src.is_file() {
            return validation("Bitte die Mappe zuerst zusammenfügen");
        }
        let Some(target) = super::save_dialog(&app, &file_name, ("PDF", &["pdf"])) else { return Ok(None) };
        std::fs::copy(&src, &target)?;
        Ok(Some(target.display().to_string()))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

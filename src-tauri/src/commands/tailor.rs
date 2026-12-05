//! Commands „An Anzeige anpassen“: Vorschläge berechnen, ausgewählte übernehmen, Unterlagen aus Muster erstellen.

use super::AppState;
use crate::error::{validation, AppResult};
use crate::tailor::{self, Applied, Plan};
use serde_json::Value;
use tauri::State;

#[tauri::command]
pub async fn tailor_preview(state: State<'_, AppState>, document_id: i64) -> AppResult<Plan> {
    tailor::plan(&state.db.conn(), document_id)
}

#[tauri::command]
pub async fn tailor_apply(state: State<'_, AppState>, document_id: i64, change_ids: Vec<String>) -> AppResult<Applied> {
    if change_ids.is_empty() {
        return validation("Keine Änderung ausgewählt");
    }
    if change_ids.len() > 200 || change_ids.iter().any(|c| c.len() > 200) {
        return validation("Ungültige Auswahl");
    }
    let mut conn = state.db.conn();
    let tx = conn.transaction()?;
    let a = tailor::apply(&tx, document_id, Some(&change_ids), "Vor Anpassung an die Anzeige")?;
    tx.commit()?;
    Ok(a)
}

#[tauri::command]
pub async fn tailor_prepare(state: State<'_, AppState>, application_id: i64) -> AppResult<Value> {
    tailor::prepare(&mut state.db.conn(), application_id)
}

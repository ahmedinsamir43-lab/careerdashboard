//! Commands für Analytics, Business Impact und Kosten (Phase 7). Nur lesende Auswertungen,
//! dazu Zeitmessung (aktive Sekunden je Bereich) und die manuellen Impact-Einstellungen.

use super::AppState;
use crate::analytics::{self, ImpactSettings, Period};
use crate::error::AppResult;
use serde_json::Value;
use tauri::State;

#[tauri::command]
pub async fn analytics_report(state: State<'_, AppState>, from: Option<String>, to: Option<String>) -> AppResult<Value> {
    analytics::report(&state.db.conn(), &Period::new(from, to)?)
}

#[tauri::command]
pub async fn analytics_impact(state: State<'_, AppState>, from: Option<String>, to: Option<String>) -> AppResult<Value> {
    analytics::impact(&state.db.conn(), &Period::new(from, to)?)
}

#[tauri::command]
pub async fn analytics_costs(state: State<'_, AppState>, from: Option<String>, to: Option<String>) -> AppResult<Value> {
    analytics::costs(&state.db.conn(), &Period::new(from, to)?)
}

#[tauri::command]
pub async fn analytics_dashboard(state: State<'_, AppState>) -> AppResult<Value> {
    analytics::dashboard_summary(&state.db)
}

/// Aktive Zeit erfassen (nur wenn die Zeitmessung eingeschaltet ist; sonst still verworfen).
#[tauri::command]
pub async fn activity_track(state: State<'_, AppState>, area: String, seconds: i64) -> AppResult<bool> {
    let conn = state.db.conn();
    if !analytics::impact_settings(&conn).tracking {
        return Ok(false);
    }
    analytics::track(&conn, &area, seconds)?;
    Ok(true)
}

#[tauri::command]
pub async fn impact_settings_set(state: State<'_, AppState>, settings: ImpactSettings) -> AppResult<()> {
    analytics::save_impact_settings(&state.db.conn(), &settings)
}

/// Gemessene Zeiten löschen (Datenhoheit).
#[tauri::command]
pub async fn activity_clear(state: State<'_, AppState>) -> AppResult<usize> {
    Ok(state.db.conn().execute("DELETE FROM activity_log", [])?)
}

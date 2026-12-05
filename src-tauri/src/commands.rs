//! Tauri-Commands: dünne Schicht über `db` und `system`. Jeder Command validiert seine
//! Eingaben über die Domänenschicht; es gibt keinen Command für rohes SQL oder Shell-Aufrufe.

use crate::db::{applications, entities, migrations, Db};
use crate::error::{validation, AppError, AppResult};
use crate::system::{self, Monitor};
use serde_json::{Map, Value};
use std::path::PathBuf;
use tauri::State;

pub struct AppState {
    pub db: Db,
    pub monitor: Monitor,
    pub data_dir: PathBuf,
}

type Obj = Map<String, Value>;

// ----------------------------------------------------------------------------- Entitäten

#[tauri::command]
pub async fn entity_list(state: State<'_, AppState>, entity: String, filter: Option<Obj>) -> AppResult<Vec<Value>> {
    entities::list(&state.db.conn(), entities::def(&entity)?, filter.as_ref())
}

#[tauri::command]
pub async fn entity_get(state: State<'_, AppState>, entity: String, id: i64) -> AppResult<Value> {
    entities::get(&state.db.conn(), entities::def(&entity)?, id)
}

#[tauri::command]
pub async fn entity_create(state: State<'_, AppState>, entity: String, data: Obj) -> AppResult<Value> {
    entities::insert(&state.db.conn(), entities::def(&entity)?, &data)
}

#[tauri::command]
pub async fn entity_update(state: State<'_, AppState>, entity: String, id: i64, data: Obj) -> AppResult<Value> {
    if entity == "application" {
        return applications::update(&mut state.db.conn(), id, data);
    }
    entities::update(&state.db.conn(), entities::def(&entity)?, id, &data)
}

#[tauri::command]
pub async fn entity_delete(state: State<'_, AppState>, entity: String, id: i64) -> AppResult<()> {
    entities::delete(&state.db.conn(), entities::def(&entity)?, id)
}

#[tauri::command]
pub async fn entity_reorder(state: State<'_, AppState>, entity: String, ids: Vec<i64>) -> AppResult<()> {
    entities::reorder(&mut state.db.conn(), entities::def(&entity)?, &ids)
}

// ----------------------------------------------------------------------------- Bewerbungen

#[tauri::command]
pub async fn application_overview(state: State<'_, AppState>, include_archived: bool) -> AppResult<Vec<Value>> {
    applications::overview(&state.db.conn(), include_archived)
}

#[tauri::command]
pub async fn application_get(state: State<'_, AppState>, id: i64) -> AppResult<Value> {
    applications::get_detail(&state.db.conn(), id)
}

#[tauri::command]
pub async fn application_create(state: State<'_, AppState>, data: Obj) -> AppResult<Value> {
    applications::create(&mut state.db.conn(), data)
}

#[tauri::command]
pub async fn application_move(
    state: State<'_, AppState>,
    id: i64,
    status: String,
    ordered_ids: Vec<i64>,
    note: Option<String>,
) -> AppResult<Value> {
    let note = note.unwrap_or_default();
    if note.len() > 2000 {
        return validation("Notiz ist zu lang");
    }
    applications::move_to(&mut state.db.conn(), id, &status, &ordered_ids, &note, "manual")
}

#[tauri::command]
pub async fn application_archive(state: State<'_, AppState>, id: i64, archived: bool) -> AppResult<Value> {
    applications::set_archived(&state.db.conn(), id, archived)
}

#[tauri::command]
pub async fn application_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    applications::delete(&mut state.db.conn(), id)
}

// ----------------------------------------------------------------------------- Einstellungen

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

#[tauri::command]
pub async fn settings_get_all(state: State<'_, AppState>) -> AppResult<Obj> {
    let conn = state.db.conn();
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Map::new();
    for row in rows {
        let (k, v) = row?;
        out.insert(k, serde_json::from_str(&v).unwrap_or(Value::Null));
    }
    Ok(out)
}

#[tauri::command]
pub async fn settings_set(state: State<'_, AppState>, key: String, value: Value) -> AppResult<()> {
    if !valid_key(&key) {
        return validation("Ungültiger Einstellungsschlüssel");
    }
    let json = serde_json::to_string(&value)?;
    if json.len() > 100_000 {
        return validation("Einstellungswert ist zu groß");
    }
    state.db.conn().execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        (key, json),
    )?;
    Ok(())
}

// ----------------------------------------------------------------------------- System

#[tauri::command]
pub async fn system_stats(state: State<'_, AppState>) -> AppResult<system::SystemStats> {
    Ok(state.monitor.stats(&state.data_dir, state.db.path()))
}

#[tauri::command]
pub async fn ollama_status() -> AppResult<system::OllamaStatus> {
    tauri::async_runtime::spawn_blocking(system::ollama_status)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn environment_check(state: State<'_, AppState>) -> AppResult<system::EnvironmentReport> {
    let stats = state.monitor.stats(&state.data_dir, state.db.path());
    let version = migrations::schema_version(&state.db.conn())?;
    let data_dir = state.data_dir.clone();
    let db_path = state.db.path().map(PathBuf::from);
    tauri::async_runtime::spawn_blocking(move || {
        system::environment_report(&data_dir, db_path.as_deref(), version, &stats)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn backup_create(state: State<'_, AppState>) -> AppResult<String> {
    let stamp: String = state
        .db
        .conn()
        .query_row("SELECT strftime('%Y%m%d-%H%M%S','now','localtime')", [], |r| r.get(0))?;
    let dir = state.data_dir.join("backups");
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(format!("careeros-{stamp}.db"));
    state.db.backup_to(&target)?;
    Ok(target.display().to_string())
}

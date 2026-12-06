//! Commands für das Workflow Center (Phase 5): Katalog, Workflows, Läufe, Freigaben, Monitoring.
//! Die Ausführung erfolgt ausschließlich im Hintergrund-Worker (`start_engine`), sequenziell.

use super::AppState;
use crate::error::{AppError, AppResult};
use crate::workflow::{self, catalog, engine, graph};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub const EV_CHANGED: &str = "workflow-changed";

async fn blocking<T, F>(app: &AppHandle, f: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>())).await.map_err(|e| AppError::Internal(e.to_string()))?
}

pub fn ctx(st: &AppState) -> engine::Ctx<'_> {
    engine::Ctx { db: &st.db, ai: &st.ai, google: &st.google, mail: &st.mail, compiler: &st.compiler, data_dir: &st.data_dir }
}

/// Hintergrund-Worker: Ereignisse zuordnen, Zeitpläne prüfen, Läufe ausführen (ein Lauf gleichzeitig).
pub fn start_engine(app: AppHandle) {
    std::thread::Builder::new()
        .name("workflow-engine".into())
        .spawn(move || {
            let st = app.state::<AppState>();
            {
                let conn = st.db.conn();
                let _ = workflow::ensure_builtins(&conn);
            }
            let _ = engine::recover(&st.db);
            loop {
                match engine::tick(&ctx(&st)) {
                    Ok(changed) if !changed.is_empty() => {
                        let _ = app.emit(EV_CHANGED, json!({"runs": changed}));
                        continue;
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("Workflow-Engine: {e}"),
                }
                st.workflows.wait(Duration::from_secs(5));
            }
        })
        .expect("Workflow-Engine konnte nicht gestartet werden");
}

fn changed(app: &AppHandle, st: &AppState) {
    st.workflows.notify();
    let _ = app.emit(EV_CHANGED, json!({}));
}

#[tauri::command]
pub async fn workflow_catalog() -> AppResult<Value> {
    Ok(json!({
        "nodes": catalog::NODES, "condition_fields": catalog::CONDITION_FIELDS, "variables_help": catalog::VARIABLES_HELP,
        "max_nodes": graph::MAX_NODES, "max_depth": engine::MAX_DEPTH, "max_runs_per_hour": engine::MAX_RUNS_PER_HOUR,
    }))
}

#[tauri::command]
pub async fn workflow_list(state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    workflow::list(&state.db.conn())
}

#[tauri::command]
pub async fn workflow_get(state: State<'_, AppState>, id: i64) -> AppResult<Value> {
    workflow::get(&state.db.conn(), id)
}

/// Prüft einen Graphen ohne zu speichern (Live-Validierung im Editor).
#[tauri::command]
pub async fn workflow_validate(graph: Value) -> AppResult<Value> {
    let g: graph::Graph = match serde_json::from_value(graph) {
        Ok(g) => g,
        Err(e) => return Ok(json!({"ok": false, "errors": [format!("Ungültiges Format: {e}")], "warnings": []})),
    };
    Ok(match graph::validate(&g) {
        Ok(c) => json!({"ok": true, "errors": [], "warnings": c.warnings, "order": c.order.iter().map(|&i| g.nodes[i].id.clone()).collect::<Vec<_>>()}),
        Err(e) => json!({"ok": false, "errors": e, "warnings": []}),
    })
}

#[tauri::command]
pub async fn workflow_save(app: AppHandle, id: Option<i64>, name: String, description: String, graph: Value) -> AppResult<Value> {
    let st = app.state::<AppState>();
    let r = workflow::save(&st.db.conn(), id, &name, &description, &graph)?;
    changed(&app, &st);
    Ok(r)
}

#[tauri::command]
pub async fn workflow_set_enabled(app: AppHandle, id: i64, enabled: bool) -> AppResult<Value> {
    let st = app.state::<AppState>();
    let r = workflow::set_enabled(&st.db.conn(), id, enabled)?;
    changed(&app, &st);
    Ok(r)
}

#[tauri::command]
pub async fn workflow_delete(app: AppHandle, id: i64) -> AppResult<()> {
    let st = app.state::<AppState>();
    workflow::delete(&st.db.conn(), id)?;
    changed(&app, &st);
    Ok(())
}

#[tauri::command]
pub async fn workflow_duplicate(app: AppHandle, id: i64) -> AppResult<Value> {
    let st = app.state::<AppState>();
    let r = workflow::duplicate(&st.db.conn(), id)?;
    changed(&app, &st);
    Ok(r)
}

#[tauri::command]
pub async fn workflow_reset(app: AppHandle, id: i64) -> AppResult<Value> {
    let st = app.state::<AppState>();
    let r = workflow::reset_builtin(&st.db.conn(), id)?;
    changed(&app, &st);
    Ok(r)
}

#[tauri::command]
pub async fn workflow_run(app: AppHandle, id: i64, ref_type: Option<String>, ref_id: Option<i64>) -> AppResult<i64> {
    let st = app.state::<AppState>();
    let r = workflow::run_manual(&st.db.conn(), id, ref_type.as_deref().unwrap_or(""), ref_id)?;
    changed(&app, &st);
    Ok(r)
}

#[tauri::command]
pub async fn workflow_runs(state: State<'_, AppState>, workflow_id: Option<i64>, limit: Option<i64>) -> AppResult<Vec<Value>> {
    workflow::runs(&state.db.conn(), workflow_id, limit.unwrap_or(50))
}

#[tauri::command]
pub async fn workflow_run_detail(state: State<'_, AppState>, id: i64) -> AppResult<Value> {
    workflow::run_detail(&state.db.conn(), id)
}

#[tauri::command]
pub async fn workflow_cancel(app: AppHandle, id: i64) -> AppResult<()> {
    blocking(&app, move |st| engine::cancel(&st.db, &st.ai, id)).await?;
    changed(&app, &app.state::<AppState>());
    Ok(())
}

#[tauri::command]
pub async fn workflow_decide(app: AppHandle, run_id: i64, node_id: String, approved: bool, note: Option<String>) -> AppResult<()> {
    let st = app.state::<AppState>();
    engine::decide(&st.db, run_id, &node_id, approved, note.as_deref().unwrap_or(""))?;
    changed(&app, &st);
    Ok(())
}

#[tauri::command]
pub async fn workflow_approvals(state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    workflow::approvals(&state.db.conn())
}

#[tauri::command]
pub async fn workflow_stats(state: State<'_, AppState>) -> AppResult<Value> {
    workflow::stats(&state.db.conn())
}

#[tauri::command]
pub async fn workflow_report_latest(state: State<'_, AppState>) -> AppResult<Option<Value>> {
    workflow::latest_report(&state.db.conn())
}

//! Tauri-Commands: dünne Schicht über `db` und `system`. Jeder Command validiert seine
//! Eingaben über die Domänenschicht; es gibt keinen Command für rohes SQL oder Shell-Aufrufe.

use crate::db::{applications, entities, migrations, Db};
use crate::error::{validation, AppError, AppResult};
use crate::system::{self, Monitor};
use serde_json::{Map, Value};
use std::path::PathBuf;
use tauri::State;

pub mod ai;
pub mod analytics;
pub mod bundle;
pub mod tailor;
pub mod discovery;
pub mod inbox;
pub mod interview;
pub mod workflow;

pub struct AppState {
    pub db: Db,
    pub monitor: Monitor,
    pub compiler: crate::latex::Compiler,
    pub discovery: crate::discovery::runner::Discovery,
    pub ai: crate::ai::queue::Queue,
    pub google: crate::google::Google,
    pub mail: crate::mail::Mail,
    pub workflows: crate::workflow::engine::Engine,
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
    if entity == "appointment" {
        crate::calendar::ensure_editable(&state.db.conn(), id)?;
    }
    entities::update(&state.db.conn(), entities::def(&entity)?, id, &data)
}

#[tauri::command]
pub async fn entity_delete(state: State<'_, AppState>, entity: String, id: i64) -> AppResult<()> {
    if entity == "appointment" {
        crate::calendar::ensure_editable(&state.db.conn(), id)?;
    }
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

/// Schnellbearbeitung: mehrere Bewerbungen auf einen Status setzen. Rückgabe: Historien-IDs für „Rückgängig“.
#[tauri::command]
pub async fn applications_move_many(state: State<'_, AppState>, ids: Vec<i64>, status: String, note: Option<String>, on: Option<String>) -> AppResult<Vec<i64>> {
    let note = note.unwrap_or_default();
    if note.len() > 2000 {
        return validation("Notiz ist zu lang");
    }
    applications::move_many(&mut state.db.conn(), &ids, &status, &note, on.as_deref())
}

/// „Absage nach Gespräch“: Gespräch vor der Absage nachtragen (Rückgabe: Historien-IDs für „Rückgängig“).
#[tauri::command]
pub async fn applications_reject_after_interview(state: State<'_, AppState>, ids: Vec<i64>, stage: String, on: Option<String>) -> AppResult<Vec<i64>> {
    applications::reject_after_interview(&mut state.db.conn(), &ids, &stage, on.as_deref())
}

/// Datum eines Verlaufseintrags ändern (YYYY-MM-DD).
#[tauri::command]
pub async fn status_history_set_date(state: State<'_, AppState>, id: i64, date: String) -> AppResult<()> {
    applications::set_history_day(&state.db.conn(), id, &date)
}

#[tauri::command]
pub async fn applications_undo_moves(state: State<'_, AppState>, history_ids: Vec<i64>) -> AppResult<usize> {
    applications::undo_moves(&mut state.db.conn(), &history_ids)
}

/// Excel-Übersicht wählen (Dialog in Rust) oder die zuletzt gewählte erneut lesen; nur Vorschau.
#[tauri::command]
pub async fn excel_import_preview(app: tauri::AppHandle, reuse: bool) -> AppResult<Option<Value>> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let last = crate::discovery::runner::setting(&state.db, "excel.import_path");
        let path = if reuse && !last.is_empty() {
            std::path::PathBuf::from(last)
        } else {
            let Some(p) = app.dialog().file().add_filter("Excel", &["xlsx", "xlsm"]).blocking_pick_file().and_then(|p| p.into_path().ok()) else {
                return Ok(None);
            };
            p
        };
        let bytes = read_excel(&path)?;
        state.db.conn().execute(
            "INSERT INTO settings (key, value) VALUES ('excel.import_path', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            [serde_json::to_string(&path.to_string_lossy())?],
        )?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let preview = crate::excel::preview(&state.db.conn(), &bytes, &name)?;
        Ok(Some(preview))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

fn read_excel(path: &std::path::Path) -> AppResult<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|_| AppError::Validation("Excel-Datei nicht gefunden – bitte neu auswählen".into()))?;
    if meta.len() > 20 * 1024 * 1024 {
        return validation("Excel-Datei ist zu groß (max. 20 MB)");
    }
    std::fs::read(path).map_err(|e| AppError::Validation(format!("Excel-Datei konnte nicht gelesen werden (in Excel geöffnet?): {e}")))
}

/// Übernimmt die gewählten Zeilen der zuletzt eingelesenen Excel-Datei.
#[tauri::command]
pub async fn excel_import_apply(state: State<'_, AppState>, rows: Vec<usize>) -> AppResult<Value> {
    let last = crate::discovery::runner::setting(&state.db, "excel.import_path");
    if last.is_empty() {
        return validation("Keine Excel-Datei gewählt");
    }
    let bytes = read_excel(std::path::Path::new(&last))?;
    crate::excel::apply(&mut state.db.conn(), &bytes, &rows)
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
    if key == "impact" || key.starts_with("demo.") {
        return validation("Diese Einstellung wird über einen eigenen Dialog geändert");
    }
    if key.starts_with("excel.") {
        return validation("Der Excel-Pfad wird nur über die Dateiauswahl gesetzt");
    }
    if key.starts_with("discovery.portal_") {
        return validation("Die Portalsuche wird nur über den Einwilligungsdialog geschaltet");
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
    Ok(state.monitor.stats(&state.data_dir, state.db.path().as_deref()))
}

#[tauri::command]
pub async fn ollama_status() -> AppResult<system::OllamaStatus> {
    tauri::async_runtime::spawn_blocking(system::ollama_status)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[tauri::command]
pub async fn environment_check(state: State<'_, AppState>) -> AppResult<system::EnvironmentReport> {
    let stats = state.monitor.stats(&state.data_dir, state.db.path().as_deref());
    let version = migrations::schema_version(&state.db.conn())?;
    let data_dir = state.data_dir.clone();
    let db_path = state.db.path();
    tauri::async_runtime::spawn_blocking(move || {
        system::environment_report(&data_dir, db_path.as_deref(), version, &stats)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))
}

/// „Über CAREER OS“: Version, Datenordner, letzte Protokolleinträge und vorhandene Sicherungen.
#[tauri::command]
pub async fn app_info(state: State<'_, AppState>) -> AppResult<Value> {
    let dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut backups: Vec<(std::time::SystemTime, Value)> = std::fs::read_dir(dir.join("backups"))
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().extension().is_some_and(|x| x == "db"))
                    .filter_map(|e| {
                        let m = e.metadata().ok()?;
                        let at = m.modified().ok()?;
                        let stamp = chrono::DateTime::<chrono::Local>::from(at).format("%Y-%m-%d %H:%M").to_string();
                        Some((at, serde_json::json!({"name": e.file_name().to_string_lossy(), "size": m.len(), "modified": stamp})))
                    })
                    .collect()
            })
            .unwrap_or_default();
        backups.sort_by_key(|b| std::cmp::Reverse(b.0));
        Ok(serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "data_dir": dir.display().to_string(),
            "log_file": crate::crashlog::log_path(&dir).display().to_string(),
            "log": crate::crashlog::tail(&dir, 30),
            "backups": backups.into_iter().take(10).map(|b| b.1).collect::<Vec<_>>(),
        }))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn backup_create(state: State<'_, AppState>) -> AppResult<String> {
    let stamp: String = state
        .db
        .conn()
        .query_row("SELECT strftime('%Y%m%d-%H%M%S','now','localtime')", [], |r| r.get(0))?;
    let dir = state.data_dir.join("backups");
    std::fs::create_dir_all(&dir)?;
    let prefix = if crate::demo::enabled() { "careeros-demo" } else { "careeros" };
    let target = dir.join(format!("{prefix}-{stamp}.db"));
    state.db.backup_to(&target)?;
    Ok(target.display().to_string())
}

// ----------------------------------------------------------------------------- Demo-Modus (O1)

#[tauri::command]
pub async fn demo_status(state: State<'_, AppState>) -> AppResult<Value> {
    let seeded: Option<String> = state
        .db
        .conn()
        .query_row("SELECT value FROM settings WHERE key = 'demo.seeded'", [], |r| r.get(0))
        .ok();
    Ok(serde_json::json!({
        "enabled": crate::demo::enabled(),
        "seeded_at": seeded.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
        "demo_db_exists": crate::demo::db_path(&state.data_dir, true).exists(),
    }))
}

/// Demo-Modus ein-/ausschalten bzw. Demo-Daten zurücksetzen. Nur ohne laufende Hintergrundarbeit,
/// damit kein Auftrag in die falsche Datenbank schreibt. Das Frontend lädt danach neu.
#[tauri::command]
pub async fn demo_set(state: State<'_, AppState>, enabled: bool, reset: Option<bool>) -> AppResult<Value> {
    if state.ai.current().is_some() {
        return validation("Ein KI-Auftrag läuft gerade – bitte warten oder abbrechen");
    }
    if state.discovery.is_running() {
        return validation("Ein Suchlauf ist aktiv – bitte warten oder abbrechen");
    }
    let running: i64 = state.db.conn().query_row("SELECT COUNT(*) FROM workflow_runs WHERE status = 'running'", [], |r| r.get(0))?;
    if running > 0 {
        return validation("Ein Workflow-Lauf ist aktiv – bitte warten");
    }
    if reset == Some(true) && !enabled {
        return validation("Zurücksetzen nur im Demo-Modus");
    }
    crate::demo::switch(&state.db, &state.data_dir, enabled, reset.unwrap_or(false))?;
    state.ai.notify();
    demo_status(state).await
}

// ----------------------------------------------------------------------------- Dokumente

use crate::db::documents::{self as docs, AssetInfo};
use crate::latex::{self, CompileResult};
use base64::Engine as _;
use tauri::ipc::Response;
use tauri_plugin_dialog::DialogExt;

fn pdf_path(state: &AppState, id: i64) -> PathBuf {
    crate::bundle::document_pdf(&state.data_dir, id)
}

#[tauri::command]
pub async fn document_assets(state: State<'_, AppState>, document_id: i64) -> AppResult<Vec<AssetInfo>> {
    docs::list_assets(&state.db.conn(), document_id)
}

#[tauri::command]
pub async fn document_asset_put(state: State<'_, AppState>, document_id: i64, name: String, data_base64: String) -> AppResult<AssetInfo> {
    if data_base64.len() > docs::MAX_ASSET * 4 / 3 + 8 {
        return validation("Datei ist zu groß (max. 15 MB)");
    }
    let data = base64::engine::general_purpose::STANDARD
        .decode(data_base64.as_bytes())
        .map_err(|_| AppError::Validation("Ungültige Dateidaten".into()))?;
    docs::put_asset(&state.db.conn(), document_id, &name, &data)
}

#[tauri::command]
pub async fn document_asset_get(state: State<'_, AppState>, id: i64) -> AppResult<Response> {
    let (_, data) = docs::get_asset(&state.db.conn(), id)?;
    Ok(Response::new(data))
}

#[tauri::command]
pub async fn document_asset_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let n = state.db.conn().execute("DELETE FROM document_assets WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(AppError::NotFound(format!("Datei #{id}")));
    }
    Ok(())
}

#[tauri::command]
pub async fn latex_compile(
    app: tauri::AppHandle,
    document_id: i64,
    source: String,
    engine: String,
    timeout_secs: Option<u64>,
) -> AppResult<CompileResult> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let (trusted, files) = {
            let conn = state.db.conn();
            let trusted: bool = conn
                .query_row("SELECT trusted FROM documents WHERE id = ?1", [document_id], |r| r.get(0))
                .map_err(|_| AppError::NotFound(format!("Dokument #{document_id}")))?;
            (trusted, docs::work_files(&conn, document_id)?)
        };
        if !trusted {
            return validation("Importiertes Projekt wurde noch nicht zur Kompilierung freigegeben");
        }
        let timeout = std::time::Duration::from_secs(timeout_secs.unwrap_or(120).clamp(5, 600));
        let result = state.compiler.compile(
            &engine,
            &source,
            files,
            &state.data_dir.join("compile"),
            &pdf_path(&state, document_id),
            timeout,
        )?;
        if !result.cancelled {
            state.db.conn().execute(
                "UPDATE documents SET last_compiled_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), last_compile_ok = ?1 WHERE id = ?2",
                (result.ok, document_id),
            )?;
        }
        Ok(result)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn latex_cancel(state: State<'_, AppState>) -> AppResult<bool> {
    Ok(state.compiler.cancel())
}

/// Letztes erfolgreich kompiliertes PDF als Rohdaten.
#[tauri::command]
pub async fn latex_pdf(state: State<'_, AppState>, document_id: i64) -> AppResult<Response> {
    let path = pdf_path(&state, document_id);
    let data = std::fs::read(&path).map_err(|_| AppError::NotFound("Noch kein erfolgreich kompiliertes PDF".into()))?;
    Ok(Response::new(data))
}

#[tauri::command]
pub async fn latex_engines() -> AppResult<Vec<String>> {
    Ok(latex::ENGINES.iter().filter(|e| system::find_program(e).is_some()).map(|s| s.to_string()).collect())
}

pub(crate) fn save_dialog(app: &tauri::AppHandle, file_name: &str, filter: (&str, &[&str])) -> Option<PathBuf> {
    app.dialog()
        .file()
        .set_file_name(docs::sanitize_file_name(file_name))
        .add_filter(filter.0, filter.1)
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
}

/// Exportiert das letzte kompilierte PDF. Der Speicherort wird im nativen Dialog gewählt (nicht vom Frontend).
#[tauri::command]
pub async fn document_export_pdf(app: tauri::AppHandle, document_id: i64, file_name: String) -> AppResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let src = pdf_path(&app.state::<AppState>(), document_id);
        if !src.is_file() {
            return validation("Bitte zuerst erfolgreich kompilieren");
        }
        let Some(target) = save_dialog(&app, &file_name, ("PDF", &["pdf"])) else { return Ok(None) };
        std::fs::copy(&src, &target)?;
        Ok(Some(target.display().to_string()))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

/// Exportiert den LaTeX-Quelltext; mit Dateien (Foto, Projektdateien) als ZIP.
#[tauri::command]
pub async fn document_export_latex(app: tauri::AppHandle, document_id: i64, file_name: String, source: String) -> AppResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::Write;
        use tauri::Manager;
        let files = docs::work_files(&app.state::<AppState>().db.conn(), document_id)?;
        if files.is_empty() {
            let Some(target) = save_dialog(&app, &format!("{file_name}.tex"), ("LaTeX", &["tex"])) else { return Ok(None) };
            std::fs::write(&target, source)?;
            return Ok(Some(target.display().to_string()));
        }
        let Some(target) = save_dialog(&app, &format!("{file_name}.zip"), ("ZIP", &["zip"])) else { return Ok(None) };
        let mut w = zip::ZipWriter::new(std::fs::File::create(&target)?);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let zerr = |e: zip::result::ZipError| AppError::Internal(e.to_string());
        w.start_file("main.tex", opt).map_err(zerr)?;
        w.write_all(source.as_bytes())?;
        for f in files {
            w.start_file(f.name, opt).map_err(zerr)?;
            w.write_all(&f.data)?;
        }
        w.finish().map_err(zerr)?;
        Ok(Some(target.display().to_string()))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[derive(serde::Serialize)]
pub struct TexFile {
    pub name: String,
    pub content: String,
}

/// Öffnet eine .tex-Datei über den nativen Dialog und gibt den Inhalt zurück (Vorlagen-/Dokumentimport).
#[tauri::command]
pub async fn document_open_tex(app: tauri::AppHandle) -> AppResult<Option<TexFile>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = app.dialog().file().add_filter("LaTeX", &["tex"]).blocking_pick_file().and_then(|p| p.into_path().ok()) else {
            return Ok(None);
        };
        if std::fs::metadata(&path)?.len() > 2_000_000 {
            return validation("Datei ist zu groß (max. 2 MB)");
        }
        let content = String::from_utf8(std::fs::read(&path)?).map_err(|_| AppError::Validation("Datei ist nicht UTF-8-kodiert".into()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Some(TexFile { name, content }))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

/// Importiert eine LaTeX-Datei (.tex) oder ein Projekt (ZIP, z. B. Overleaf-Export) als neues,
/// noch nicht freigegebenes Master-Dokument. `kind = "auto"` erkennt Brief/Lebenslauf am Quelltext.
#[tauri::command]
pub async fn document_import_zip(app: tauri::AppHandle, kind: String) -> AppResult<Option<Value>> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let Some(path) = app.dialog().file().add_filter("LaTeX", &["tex", "zip"]).blocking_pick_file().and_then(|p| p.into_path().ok()) else {
            return Ok(None);
        };
        let project = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("tex")) {
            if std::fs::metadata(&path)?.len() > 2_000_000 {
                return validation("Datei ist zu groß (max. 2 MB)");
            }
            let main_source = String::from_utf8(std::fs::read(&path)?).map_err(|_| AppError::Validation("Datei ist nicht UTF-8-kodiert".into()))?;
            docs::ZipProject { main_name: "main.tex".into(), main_source, files: vec![] }
        } else {
            docs::read_zip_project(std::fs::File::open(&path)?)?
        };
        let kind = if kind == "auto" { docs::detect_kind(&project.main_source).to_string() } else { kind };
        let title = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Importiertes Projekt".into());
        let state = app.state::<AppState>();
        let mut conn = state.db.conn();
        let id = docs::import_project(&mut conn, &title, &kind, &project)?;
        Ok(Some(entities::get(&conn, entities::def("document")?, id)?))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

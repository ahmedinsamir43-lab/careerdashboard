pub mod commands;
pub mod db;
pub mod error;
pub mod latex;
pub mod system;

use commands::AppState;
use tauri::Manager;

pub const DB_FILE: &str = "careeros.db";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db = db::Db::open(&data_dir.join(DB_FILE))?;
            // Reste abgebrochener Kompilierungen aufräumen
            let _ = std::fs::remove_dir_all(data_dir.join("compile"));
            app.manage(AppState { db, monitor: system::Monitor::default(), compiler: latex::Compiler::default(), data_dir });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::entity_list,
            commands::entity_get,
            commands::entity_create,
            commands::entity_update,
            commands::entity_delete,
            commands::entity_reorder,
            commands::application_overview,
            commands::application_get,
            commands::application_create,
            commands::application_move,
            commands::application_archive,
            commands::application_delete,
            commands::settings_get_all,
            commands::settings_set,
            commands::system_stats,
            commands::ollama_status,
            commands::environment_check,
            commands::backup_create,
            commands::document_assets,
            commands::document_asset_put,
            commands::document_asset_get,
            commands::document_asset_delete,
            commands::latex_compile,
            commands::latex_cancel,
            commands::latex_pdf,
            commands::latex_engines,
            commands::document_export_pdf,
            commands::document_export_latex,
            commands::document_open_tex,
            commands::document_import_zip,
        ])
        .run(tauri::generate_context!())
        .expect("CAREER OS konnte nicht gestartet werden");
}

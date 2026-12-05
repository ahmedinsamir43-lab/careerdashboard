pub mod commands;
pub mod db;
pub mod error;
pub mod system;

use commands::AppState;
use tauri::Manager;

pub const DB_FILE: &str = "careeros.db";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db = db::Db::open(&data_dir.join(DB_FILE))?;
            app.manage(AppState { db, monitor: system::Monitor::default(), data_dir });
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
        ])
        .run(tauri::generate_context!())
        .expect("CAREER OS konnte nicht gestartet werden");
}

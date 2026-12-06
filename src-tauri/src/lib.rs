pub mod ai;
#[cfg(test)]
mod audit;
#[cfg(test)]
mod perf;
#[cfg(test)]
mod integration;
pub mod analytics;
pub mod bundle;
pub mod tailor;
pub mod calendar;
pub mod commands;
pub mod crashlog;
pub mod cvparse;
pub mod db;
pub mod demo;
pub mod excel;
pub mod discovery;
pub mod error;
pub mod google;
pub mod inbox;
pub mod interview;
pub mod latex;
pub mod mail;
pub mod matching;
pub mod net;
pub mod qa;
pub mod system;
pub mod workflow;

use commands::AppState;
use tauri::Manager;

pub const DB_FILE: &str = demo::MAIN_DB;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Muss als erstes Plugin registriert werden. Zweiter Start (z. B. Doppelklick auf die Verknüpfung): vorhandenes Fenster nach vorn statt
        // zweiter Prozess auf derselben Datenbank
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            crashlog::init(&data_dir);
            if let Err(e) = start(app, data_dir.clone()) {
                // Ohne Konsole (Windows) wäre ein Startfehler unsichtbar: protokollieren, Fenster schließen
                // (die Oberfläche bräuchte die Datenbank), Meldung zeigen und nach dem Schließen beenden
                crashlog::write("START", &e.to_string());
                START_FAILED.store(true, std::sync::atomic::Ordering::SeqCst);
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.destroy();
                }
                use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                let handle = app.handle().clone();
                app.dialog()
                    .message(format!(
                        "CAREER OS konnte nicht starten:\n\n{e}\n\nDeine Daten wurden nicht verändert. Sie liegen in:\n{}\n\nProtokoll: {}",
                        data_dir.display(),
                        crashlog::log_path(&data_dir).display()
                    ))
                    .title("CAREER OS – Start fehlgeschlagen")
                    .kind(MessageDialogKind::Error)
                    .show(move |_| handle.exit(1));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::entity_list,
            commands::bundle::attachment_list,
            commands::bundle::attachment_add,
            commands::bundle::attachment_update,
            commands::bundle::attachment_delete,
            commands::bundle::attachment_pdf,
            commands::bundle::bundle_list,
            commands::bundle::bundle_suggest,
            commands::bundle::bundle_save,
            commands::bundle::bundle_delete,
            commands::bundle::bundle_build,
            commands::bundle::bundle_pdf,
            commands::bundle::bundle_export,
            commands::tailor::tailor_preview,
            commands::tailor::tailor_apply,
            commands::tailor::tailor_prepare,
            commands::entity_get,
            commands::entity_create,
            commands::entity_update,
            commands::entity_delete,
            commands::entity_reorder,
            commands::application_overview,
            commands::application_get,
            commands::application_create,
            commands::application_move,
            commands::applications_move_many,
            commands::status_history_set_date,
            commands::applications_reject_after_interview,
            commands::applications_undo_moves,
            commands::excel_import_preview,
            commands::excel_import_apply,
            commands::application_archive,
            commands::application_delete,
            commands::analytics::analytics_report,
            commands::analytics::analytics_impact,
            commands::analytics::analytics_costs,
            commands::analytics::analytics_dashboard,
            commands::analytics::activity_track,
            commands::analytics::impact_settings_set,
            commands::analytics::activity_clear,
            commands::demo_status,
            commands::demo_set,
            commands::settings_get_all,
            commands::settings_set,
            commands::system_stats,
            commands::ollama_status,
            commands::environment_check,
            commands::backup_create,
            commands::app_info,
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
            commands::discovery::discovery_sources,
            commands::discovery::discovery_source_set,
            commands::discovery::discovery_portal_consent,
            commands::discovery::discovery_run,
            commands::discovery::discovery_cancel,
            commands::discovery::discovery_status,
            commands::discovery::discovery_runs,
            commands::discovery::discovery_feed,
            commands::discovery::discovery_job,
            commands::discovery::discovery_rescore,
            commands::discovery::discovery_import,
            commands::discovery::discovery_take_over,
            commands::discovery::discovery_browser_status,
            commands::discovery::discovery_browser_setup,
            commands::discovery::discovery_browser_open,
            commands::discovery::discovery_browser_capture,
            commands::discovery::discovery_browser_close,
            commands::discovery::open_external,
            commands::ai::ai_status,
            commands::ai::ai_configure,
            commands::ai::ai_pause,
            commands::ai::ai_enqueue,
            commands::ai::ai_jobs,
            commands::ai::ai_job,
            commands::ai::ai_cancel,
            commands::ai::ai_retry,
            commands::ai::ai_clear,
            commands::ai::cover_letter_enqueue,
            commands::ai::cover_letter_latest,
            commands::ai::qa_enqueue,
            commands::ai::qa_latest,
            commands::ai::document_check,
            commands::ai::analytics_ai_enqueue,
            commands::ai::analytics_ai_latest,
            commands::ai::match_weights,
            commands::ai::match_weights_set,
            commands::ai::match_analyze,
            commands::ai::match_latest,
            commands::ai::match_ai,
            commands::ai::cv_docx_text,
            commands::ai::cv_import_apply,
            commands::ai::cv_parse_latex,
            commands::inbox::google_status,
            commands::inbox::google_set_client,
            commands::inbox::google_clear_client,
            commands::inbox::google_connect,
            commands::inbox::google_cancel_connect,
            commands::inbox::imap_status,
            commands::inbox::imap_connect,
            commands::inbox::imap_disconnect,
            commands::inbox::google_disconnect,
            commands::inbox::mail_sync,
            commands::inbox::mail_import_text,
            commands::inbox::mail_import_files,
            commands::inbox::inbox_list,
            commands::inbox::inbox_counts,
            commands::inbox::inbox_get,
            commands::inbox::inbox_update,
            commands::inbox::inbox_apply_status,
            commands::inbox::inbox_create_appointment,
            commands::inbox::draft_template,
            commands::inbox::drafts_list,
            commands::inbox::draft_create,
            commands::inbox::draft_update,
            commands::inbox::draft_approve,
            commands::inbox::draft_send,
            commands::inbox::draft_delete,
            commands::inbox::draft_mailto,
            commands::inbox::sync_runs,
            commands::inbox::calendar_events,
            commands::inbox::calendar_conflicts,
            commands::inbox::calendar_export_ics,
            commands::inbox::calendar_import_ics,
            commands::inbox::calendar_import_ics_text,
            commands::inbox::google_calendar_sync,
            commands::workflow::workflow_catalog,
            commands::workflow::workflow_list,
            commands::workflow::workflow_get,
            commands::workflow::workflow_validate,
            commands::workflow::workflow_save,
            commands::workflow::workflow_set_enabled,
            commands::workflow::workflow_delete,
            commands::workflow::workflow_duplicate,
            commands::workflow::workflow_reset,
            commands::workflow::workflow_run,
            commands::workflow::workflow_runs,
            commands::workflow::workflow_run_detail,
            commands::workflow::workflow_cancel,
            commands::workflow::workflow_decide,
            commands::workflow::workflow_approvals,
            commands::workflow::workflow_stats,
            commands::workflow::workflow_report_latest,
            commands::interview::interview_overview,
            commands::interview::interview_research_run,
            commands::interview::interview_research_latest,
            commands::interview::interview_research_notes,
            commands::interview::interview_research_note_add,
            commands::interview::interview_research_note_delete,
            commands::interview::interview_research_ai,
            commands::interview::interview_questions,
            commands::interview::interview_questions_generate,
            commands::interview::interview_prep_get,
            commands::interview::interview_prep_save,
            commands::interview::interview_session_start,
            commands::interview::interview_session_answer,
            commands::interview::interview_session_finish,
            commands::interview::interview_session_get,
            commands::interview::interview_sessions,
            commands::interview::interview_session_delete,
            commands::interview::interview_speech_status,
            commands::interview::interview_transcribe,
        ])
        .build(tauri::generate_context!())
        .expect("CAREER OS konnte nicht gestartet werden")
        .run(|_, event| {
            // Nach einem Startfehler gibt es kein Fenster mehr – offen bleiben, bis der Dialog geschlossen ist
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = event {
                if START_FAILED.load(std::sync::atomic::Ordering::SeqCst) {
                    api.prevent_exit();
                }
            }
        });
}

static START_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Datenbank öffnen (inkl. Sicherung vor Migrationen), Zustand und Hintergrunddienste starten.
fn start(app: &mut tauri::App, data_dir: std::path::PathBuf) -> error::AppResult<()> {
    // Demo-Modus (O1): eigene Datenbank, Schalter als Datei im Datenverzeichnis
    let demo_on = demo::flag_set(&data_dir);
    demo::set_enabled(demo_on);
    let db = db::Db::open(&demo::db_path(&data_dir, demo_on))?;
    if demo_on && !analytics::is_demo(&db.conn()) {
        demo::seed(&mut db.conn())?;
    }
    // Reste abgebrochener Kompilierungen aufräumen
    let _ = std::fs::remove_dir_all(data_dir.join("compile"));
    app.manage(AppState { db, monitor: system::Monitor::default(), compiler: latex::Compiler::default(), discovery: Default::default(), ai: Default::default(), google: Default::default(), mail: Default::default(), workflows: Default::default(), data_dir });
    commands::discovery::start_scheduler(app.handle().clone());
    commands::ai::start_worker(app.handle().clone());
    commands::workflow::start_engine(app.handle().clone());
    Ok(())
}

//! Commands für Google-Anbindung, Posteingang, Antwortentwürfe und Kalender (Phase 4).
//! Netzwerk, Dateien und Schlüssel bleiben im Backend; das Frontend übergibt nur IDs und Inhalte.

use super::{save_dialog, AppState};
use crate::error::{validation, AppError, AppResult};
use crate::google::{calendar as gcal, oauth, SCOPES};
use crate::{calendar, inbox};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

pub const EV_INBOX: &str = "inbox-changed";

async fn blocking<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&AppState) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>())).await.map_err(|e| AppError::Internal(e.to_string()))?
}

// ----------------------------------------------------------------------------- Google

#[tauri::command]
pub async fn google_status(state: State<'_, AppState>) -> AppResult<Value> {
    let client = state.google.client().unwrap_or(None);
    let conn = state.db.conn();
    let mut st = conn.prepare("SELECT id, email, status, last_error, last_sync_at, last_calendar_sync_at, created_at FROM mail_accounts WHERE provider = 'google' ORDER BY id")?;
    let accounts: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "email": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?, "last_error": r.get::<_, String>(3)?,
                "last_sync_at": r.get::<_, Option<String>>(4)?, "last_calendar_sync_at": r.get::<_, Option<String>>(5)?, "created_at": r.get::<_, String>(6)?}))
        })?
        .collect::<Result<_, _>>()?;
    let keyring_ok = state.google.client().is_ok();
    Ok(json!({
        "client_configured": client.is_some(),
        "client_id_hint": client.map(|c| format!("{}…", c.client_id.chars().take(12).collect::<String>())),
        "keyring_available": keyring_ok,
        "connecting": state.google.is_connecting(),
        "mock": state.google.ep.mock,
        "scopes": SCOPES,
        "accounts": accounts,
    }))
}

#[tauri::command]
pub async fn google_set_client(state: State<'_, AppState>, client_id: String, client_secret: String) -> AppResult<()> {
    state.google.set_client(&client_id, &client_secret)
}

#[tauri::command]
pub async fn google_clear_client(state: State<'_, AppState>) -> AppResult<()> {
    let n: i64 = state.db.conn().query_row("SELECT COUNT(*) FROM mail_accounts WHERE provider = 'google'", [], |r| r.get(0))?;
    if n > 0 {
        return validation("Bitte zuerst das verbundene Konto trennen");
    }
    state.google.clear_client()
}

/// Öffnet den Systembrowser für die Google-Anmeldung und wartet (max. 5 Minuten) auf die Rückleitung.
#[tauri::command]
pub async fn google_connect(app: AppHandle) -> AppResult<Value> {
    let handle = app.clone();
    blocking(app, move |st| {
        let existing: Option<String> = st.db.conn().query_row("SELECT email FROM mail_accounts WHERE provider = 'google' LIMIT 1", [], |r| r.get(0)).ok();
        let mock = st.google.ep.mock;
        let open = move |url: &str| -> AppResult<()> {
            if mock {
                // Testmodus: der lokale Mock antwortet wie Google mit einer Weiterleitung
                let u = url.to_string();
                std::thread::spawn(move || {
                    let _ = ureq::get(&u).call();
                });
                return Ok(());
            }
            use tauri_plugin_opener::OpenerExt;
            handle.opener().open_url(url, None::<&str>).map_err(|e| AppError::Internal(format!("Browser konnte nicht geöffnet werden: {e}")))
        };
        let (email, tokens) = oauth::connect(&st.google, &open, oauth::TIMEOUT)?;
        if let Some(e) = existing.filter(|e| *e != email) {
            let _ = st.google.revoke(&email);
            return validation(format!("Es ist bereits {e} verbunden – bitte zuerst trennen"));
        }
        let c = st.db.conn();
        c.execute(
            "INSERT INTO mail_accounts (provider, email, scopes, status) VALUES ('google', ?1, ?2, 'connected')
             ON CONFLICT(email) DO UPDATE SET scopes = excluded.scopes, status = 'connected', last_error = ''",
            rusqlite::params![email, tokens.scope],
        )?;
        let id: i64 = c.query_row("SELECT id FROM mail_accounts WHERE email = ?1", [&email], |r| r.get(0))?;
        Ok(json!({"id": id, "email": email}))
    })
    .await
}

#[tauri::command]
pub async fn google_cancel_connect(state: State<'_, AppState>) -> AppResult<()> {
    state.google.cancel_connect.store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// IMAP-Konten (GMX, WEB.DE): Status und Anbieter-Vorgaben.
#[tauri::command]
pub async fn imap_status(state: State<'_, AppState>) -> AppResult<Value> {
    Ok(json!({"accounts": crate::mail::Mail::accounts(&state.db)?, "presets": crate::mail::PRESETS, "mock": state.mail.is_mock(), "keyring_available": state.mail.store.get("imap:probe").is_ok()}))
}

/// Verbindet ein GMX-/WEB.DE-Konto: Anmeldung prüfen, Passwort im Schlüsselspeicher ablegen.
#[tauri::command]
pub async fn imap_connect(app: AppHandle, email: String, password: String) -> AppResult<Value> {
    let emitter = app.clone();
    let r = blocking(app, move |st| st.mail.connect(&st.db, &email, &password)).await;
    let _ = emitter.emit(EV_INBOX, ());
    r
}

#[tauri::command]
pub async fn imap_disconnect(app: AppHandle, account_id: i64) -> AppResult<()> {
    blocking(app, move |st| st.mail.disconnect(&st.db, account_id)).await
}

/// Trennt das Konto: Zugriff bei Google widerrufen, Tokens löschen. E-Mails bleiben lokal erhalten.
#[tauri::command]
pub async fn google_disconnect(app: AppHandle, account_id: i64) -> AppResult<()> {
    blocking(app, move |st| {
        let email: String = st.db.conn().query_row("SELECT email FROM mail_accounts WHERE id = ?1 AND provider = 'google'", [account_id], |r| r.get(0)).map_err(|_| AppError::NotFound(format!("Konto #{account_id}")))?;
        st.google.revoke(&email)?;
        let c = st.db.conn();
        c.execute("UPDATE appointments SET google_event_id = '', synced_at = NULL WHERE source <> 'google'", [])?;
        c.execute("DELETE FROM appointments WHERE source = 'google'", [])?;
        c.execute("DELETE FROM mail_accounts WHERE id = ?1", [account_id])?;
        Ok(())
    })
    .await
}

// ----------------------------------------------------------------------------- Posteingang

#[tauri::command]
pub async fn mail_sync(app: AppHandle, trigger: Option<String>) -> AppResult<inbox::MailSync> {
    let trigger = if trigger.as_deref() == Some("auto") { "auto" } else { "manual" };
    let emitter = app.clone();
    let r = blocking(app, move |st| {
        let has_google: bool = st.db.conn().query_row("SELECT EXISTS(SELECT 1 FROM mail_accounts WHERE provider = 'google')", [], |r| r.get(0))?;
        let mut total: Option<inbox::MailSync> = None;
        let mut errors = Vec::new();
        if has_google {
            match inbox::sync_gmail(&st.google, &st.db, trigger) {
                Ok(s) => total = Some(s),
                Err(e) => errors.push(format!("Gmail: {e}")),
            }
        }
        match st.mail.sync_all(&st.db, trigger) {
            Ok(Some(s)) => {
                let t = total.get_or_insert_with(Default::default);
                t.fetched += s.fetched;
                t.new += s.new;
                t.auto_status += s.auto_status;
                t.run_id = s.run_id;
                errors.extend(s.errors);
            }
            Ok(None) => {}
            Err(e) => errors.push(e.to_string()),
        }
        match total {
            Some(mut t) => {
                t.errors = errors;
                Ok(t)
            }
            None if !errors.is_empty() => Err(AppError::Internal(errors.join(" · "))),
            None => validation("Kein E-Mail-Konto verbunden"),
        }
    })
    .await;
    let _ = emitter.emit(EV_INBOX, ());
    r
}

/// Import eingefügter Rohtexte (.eml-Inhalt oder kopierte Nachricht).
#[tauri::command]
pub async fn mail_import_text(app: AppHandle, raw: String) -> AppResult<Value> {
    let emitter = app.clone();
    let r = blocking(app, move |st| {
        let run = inbox::run_start(&st.db.conn(), None, "import", "import")?;
        let auto = crate::discovery::runner::setting(&st.db, inbox::SETTING_AUTO_STATUS) == "1";
        let res = inbox::import_eml(&mut st.db.conn(), raw.as_bytes(), auto);
        match &res {
            Ok(s) => inbox::run_finish(&st.db.conn(), run, true, 1, usize::from(s.is_some()), if s.is_none() { "bereits vorhanden" } else { "" })?,
            Err(e) => inbox::run_finish(&st.db.conn(), run, false, 1, 0, &e.to_string())?,
        }
        Ok(json!({"stored": res?}))
    })
    .await;
    let _ = emitter.emit(EV_INBOX, ());
    r
}

/// Import von .eml-Dateien über den nativen Dateidialog (max. 200 Dateien, je 15 MB).
#[tauri::command]
pub async fn mail_import_files(app: AppHandle) -> AppResult<Value> {
    let emitter = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || -> AppResult<Value> {
        let Some(paths) = app.dialog().file().add_filter("E-Mail", &["eml"]).blocking_pick_files() else { return Ok(json!({"files": 0, "new": 0, "duplicates": 0, "errors": []})) };
        let st = app.state::<AppState>();
        let auto = crate::discovery::runner::setting(&st.db, inbox::SETTING_AUTO_STATUS) == "1";
        let run = inbox::run_start(&st.db.conn(), None, "import", "import")?;
        let (mut new, mut dup, mut errors) = (0usize, 0usize, Vec::<String>::new());
        let files: Vec<_> = paths.into_iter().filter_map(|p| p.into_path().ok()).take(200).collect();
        for p in &files {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let res = std::fs::metadata(p).map_err(AppError::from).and_then(|m| if m.len() as usize > inbox::mime::MAX_RAW { validation("zu groß") } else { Ok(()) }).and_then(|_| Ok(std::fs::read(p)?)).and_then(|raw| inbox::import_eml(&mut st.db.conn(), &raw, auto));
            match res {
                Ok(Some(_)) => new += 1,
                Ok(None) => dup += 1,
                Err(e) => errors.push(format!("{name}: {e}")),
            }
        }
        inbox::run_finish(&st.db.conn(), run, errors.len() < files.len() || files.is_empty(), files.len(), new, &errors.join("; "))?;
        Ok(json!({"files": files.len(), "new": new, "duplicates": dup, "errors": errors}))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?;
    let _ = emitter.emit(EV_INBOX, ());
    r
}

#[tauri::command]
pub async fn inbox_list(state: State<'_, AppState>, filter: Option<inbox::ListFilter>) -> AppResult<Vec<Value>> {
    inbox::list(&state.db.conn(), &filter.unwrap_or_default())
}

#[tauri::command]
pub async fn inbox_counts(state: State<'_, AppState>) -> AppResult<Value> {
    let c = state.db.conn();
    let unread: i64 = c.query_row("SELECT COUNT(*) FROM emails WHERE archived = 0 AND is_read = 0 AND category <> 'job_alert'", [], |r| r.get(0))?;
    let open = inbox::list(&c, &inbox::ListFilter { open_suggestions: Some(true), ..Default::default() })?.len();
    Ok(json!({"unread": unread, "suggestions": open}))
}

#[tauri::command]
pub async fn inbox_get(state: State<'_, AppState>, id: i64) -> AppResult<Value> {
    inbox::get(&state.db.conn(), id)
}

#[tauri::command]
pub async fn inbox_update(state: State<'_, AppState>, id: i64, patch: Map<String, Value>) -> AppResult<Value> {
    inbox::update(&state.db.conn(), id, &patch)?;
    inbox::get(&state.db.conn(), id)
}

#[tauri::command]
pub async fn inbox_apply_status(state: State<'_, AppState>, id: i64) -> AppResult<Value> {
    inbox::apply_status(&mut state.db.conn(), id)
}

#[tauri::command]
pub async fn inbox_create_appointment(state: State<'_, AppState>, email_id: i64, data: Value) -> AppResult<Value> {
    let c = state.db.conn();
    let id = inbox::create_appointment(&c, email_id, &data)?;
    let (s, e, p): (String, Option<String>, Option<i64>) = c.query_row("SELECT starts_at, ends_at, prep_minutes FROM appointments WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let conflicts = calendar::conflicts(&c, &s, e.as_deref(), p, Some(id))?;
    Ok(json!({"id": id, "conflicts": conflicts}))
}

// ----------------------------------------------------------------------------- Entwürfe

#[tauri::command]
pub async fn draft_template(state: State<'_, AppState>, email_id: Option<i64>, application_id: Option<i64>, intent: String) -> AppResult<Value> {
    inbox::template(&state.db.conn(), email_id, application_id, &intent)
}

#[tauri::command]
pub async fn drafts_list(state: State<'_, AppState>, email_id: Option<i64>, application_id: Option<i64>) -> AppResult<Vec<Value>> {
    inbox::drafts_for(&state.db.conn(), email_id, application_id)
}

#[tauri::command]
pub async fn draft_create(state: State<'_, AppState>, email_id: Option<i64>, application_id: Option<i64>, to: String, subject: String, body: String) -> AppResult<Value> {
    inbox::draft_create(&state.db.conn(), email_id, application_id, &to, &subject, &body)
}

#[tauri::command]
pub async fn draft_update(state: State<'_, AppState>, id: i64, to: String, subject: String, body: String) -> AppResult<Value> {
    inbox::draft_update(&state.db.conn(), id, &to, &subject, &body)
}

/// Ausdrückliche Freigabe (separater Schritt in der UI); Änderungen heben sie wieder auf.
#[tauri::command]
pub async fn draft_approve(state: State<'_, AppState>, id: i64, approved: bool) -> AppResult<Value> {
    inbox::draft_approve(&state.db.conn(), id, approved)
}

#[tauri::command]
pub async fn draft_send(app: AppHandle, id: i64) -> AppResult<Value> {
    blocking(app, move |st| inbox::send_draft(&st.google, &st.mail, &st.db, id)).await
}

#[tauri::command]
pub async fn draft_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    inbox::draft_delete(&state.db.conn(), id)
}

/// Manuelle Alternative ohne Konto: Entwurf im Standard-Mailprogramm öffnen (Versand dort durch den Nutzer).
#[tauri::command]
pub async fn draft_mailto(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let url = inbox::mailto(&state.db.conn(), id)?;
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(url, None::<&str>).map_err(|e| AppError::Internal(format!("Mailprogramm konnte nicht geöffnet werden: {e}")))
}

#[tauri::command]
pub async fn sync_runs(state: State<'_, AppState>, limit: Option<i64>) -> AppResult<Vec<Value>> {
    inbox::runs(&state.db.conn(), limit.unwrap_or(30))
}

// ----------------------------------------------------------------------------- Kalender

#[tauri::command]
pub async fn calendar_events(state: State<'_, AppState>, from: String, to: String) -> AppResult<Vec<calendar::CalEvent>> {
    calendar::events(&state.db.conn(), &from, &to)
}

#[tauri::command]
pub async fn calendar_conflicts(state: State<'_, AppState>, starts_at: String, ends_at: Option<String>, prep_minutes: Option<i64>, exclude_id: Option<i64>) -> AppResult<Vec<Value>> {
    calendar::conflicts(&state.db.conn(), &starts_at, ends_at.as_deref().filter(|s| !s.is_empty()), prep_minutes, exclude_id)
}

/// Exportiert lokale Termine (alle oder Auswahl) als ICS-Datei über den nativen Speichern-Dialog.
#[tauri::command]
pub async fn calendar_export_ics(app: AppHandle, ids: Option<Vec<i64>>) -> AppResult<Option<usize>> {
    tauri::async_runtime::spawn_blocking(move || {
        let items = calendar::load_for_export(&app.state::<AppState>().db.conn(), ids.as_deref())?;
        if items.is_empty() {
            return validation("Keine Termine zum Exportieren");
        }
        let Some(target) = save_dialog(&app, "career-os-termine.ics", ("Kalender", &["ics"])) else { return Ok(None) };
        std::fs::write(target, calendar::to_ics(&items))?;
        Ok(Some(items.len()))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn calendar_import_ics(app: AppHandle) -> AppResult<Option<Value>> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = app.dialog().file().add_filter("Kalender", &["ics"]).blocking_pick_file().and_then(|p| p.into_path().ok()) else { return Ok(None) };
        if std::fs::metadata(&path)?.len() > 5 * 1024 * 1024 {
            return validation("ICS-Datei ist zu groß (max. 5 MB)");
        }
        let text = String::from_utf8_lossy(&std::fs::read(&path)?).into_owned();
        let (new, updated) = calendar::import_ics(&mut app.state::<AppState>().db.conn(), &text)?;
        Ok(Some(json!({"new": new, "updated": updated})))
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?
}

#[tauri::command]
pub async fn calendar_import_ics_text(state: State<'_, AppState>, text: String) -> AppResult<Value> {
    let (new, updated) = calendar::import_ics(&mut state.db.conn(), &text)?;
    Ok(json!({"new": new, "updated": updated}))
}

#[tauri::command]
pub async fn google_calendar_sync(app: AppHandle, trigger: Option<String>) -> AppResult<gcal::CalSync> {
    let trigger = if trigger.as_deref() == Some("auto") { "auto" } else { "manual" };
    blocking(app, move |st| {
        let _lock = st.google.sync_lock.try_lock().map_err(|_| AppError::Validation("Ein Abgleich läuft bereits".into()))?;
        let (account_id, email): (i64, String) = st
            .db
            .conn()
            .query_row("SELECT id, email FROM mail_accounts WHERE provider = 'google' ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| AppError::Validation("Kein Google-Konto verbunden".into()))?;
        let run = inbox::run_start(&st.db.conn(), Some(account_id), "calendar", trigger)?;
        let res = gcal::sync(&st.google, &email, &st.db, 60);
        match &res {
            Ok(s) => inbox::run_finish(&st.db.conn(), run, true, s.pulled + s.pushed, s.pushed, &format!("{} hochgeladen, {} übernommen, {} entfernt", s.pushed, s.pulled, s.removed_local + s.removed_remote))?,
            Err(e) => inbox::run_finish(&st.db.conn(), run, false, 0, 0, &e.to_string())?,
        }
        res
    })
    .await
}

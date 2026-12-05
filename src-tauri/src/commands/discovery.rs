//! Tauri-Commands für Job Discovery und Suchmonitor. Netzwerk, Prozesse und Datenbank bleiben in
//! Rust; das Frontend übergibt nur IDs, Quellenschlüssel und Inhalte, die hier validiert werden.

use super::AppState;
use crate::db::applications;
use crate::discovery::{adapters, html_to_text, portals, runner, sources, split_sections, JobPosting};
use crate::error::{validation, AppError, AppResult};
use crate::net;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub const EV_PROGRESS: &str = "discovery-progress";
pub const EV_FINISHED: &str = "discovery-finished";

fn row_to_json(r: &rusqlite::Row, cols: &[String]) -> rusqlite::Result<Value> {
    let mut m = Map::new();
    for (i, c) in cols.iter().enumerate() {
        let v = match r.get_ref(i)? {
            rusqlite::types::ValueRef::Null => Value::Null,
            rusqlite::types::ValueRef::Integer(x) => json!(x),
            rusqlite::types::ValueRef::Real(x) => json!(x),
            rusqlite::types::ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
            rusqlite::types::ValueRef::Blob(_) => Value::Null,
        };
        m.insert(c.clone(), v);
    }
    Ok(Value::Object(m))
}

fn query(conn: &rusqlite::Connection, sql: &str, p: &[&dyn rusqlite::ToSql]) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(sql)?;
    let cols: Vec<String> = st.column_names().map(|s| s.to_string()).collect();
    let rows = st.query_map(p, |r| row_to_json(r, &cols))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Führt blockierende Arbeit (Netzwerk, Sidecar) außerhalb des async-Runtimes aus.
async fn blocking<T, F>(app: &AppHandle, f: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<T> + Send + 'static,
{
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>())).await.map_err(|e| AppError::Internal(e.to_string()))?
}

// ----------------------------------------------------------------------------- Quellen

#[tauri::command]
pub async fn discovery_sources(state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    // Vor dem Sperren der Verbindung ermitteln (blocked_until öffnet sie selbst)
    let blocked: Vec<(&str, Option<String>)> = portals::PORTALS.iter().map(|k| (*k, portals::blocked_until(&state.db, k))).collect();
    let conn = state.db.conn();
    let mut out = Vec::new();
    for s in sources::SOURCES {
        let row: Option<(bool, String, String, String, Option<String>)> = conn
            .query_row("SELECT enabled, config, last_status, last_error, last_run_at FROM job_sources WHERE key = ?1", [s.key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .optional()?;
        let (enabled, config, last_status, last_error, last_run_at) = row.unwrap_or((true, "{}".into(), "idle".into(), String::new(), None));
        let mut v = serde_json::to_value(s)?;
        v["enabled"] = json!(enabled);
        v["config"] = serde_json::from_str(&config).unwrap_or(json!({}));
        v["last_status"] = json!(last_status);
        v["last_error"] = json!(last_error);
        v["last_run_at"] = json!(last_run_at);
        v["portal_search"] = json!(portals::is_portal(s.key));
        v["blocked_until"] = json!(blocked.iter().find(|(k, _)| *k == s.key).and_then(|(_, b)| b.clone()));
        out.push(v);
    }
    Ok(out)
}

/// Opt-in-Portalsuche ein-/ausschalten. Einschalten nur mit ausdrücklicher Bestätigung der Risiken.
#[tauri::command]
pub async fn discovery_portal_consent(state: State<'_, AppState>, enabled: bool, accepted: bool) -> AppResult<Value> {
    portals::set_consent(&state.db, enabled, accepted)
}

#[tauri::command]
pub async fn discovery_source_set(state: State<'_, AppState>, key: String, enabled: bool, config: Option<Value>) -> AppResult<()> {
    if sources::info(&key).is_none() {
        return validation("Unbekannte Quelle");
    }
    let cfg = match (key.as_str(), config) {
        ("rss", Some(c)) => {
            let feeds: Vec<String> = c["feeds"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
            if feeds.len() > 30 {
                return validation("Höchstens 30 Feeds");
            }
            for f in &feeds {
                net::check_url(f)?;
            }
            json!({ "feeds": feeds })
        }
        (_, Some(_)) => return validation("Diese Quelle hat keine Einstellungen"),
        (_, None) => Value::Null,
    };
    let conn = state.db.conn();
    conn.execute(
        "INSERT INTO job_sources (key, enabled) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET enabled = excluded.enabled, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![key, enabled],
    )?;
    if !cfg.is_null() {
        conn.execute("UPDATE job_sources SET config = ?2 WHERE key = ?1", params![key, cfg.to_string()])?;
    }
    Ok(())
}

// ----------------------------------------------------------------------------- Suchläufe

fn spawn_run(app: AppHandle, profile_id: i64, trigger: &'static str) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let emit = |p: runner::Progress| {
            let _ = app.emit(EV_PROGRESS, p);
        };
        match state.discovery.run_profile(&state.db, &state.data_dir, profile_id, trigger, &emit) {
            Ok(s) => {
                let _ = app.emit(EV_FINISHED, s);
            }
            Err(e) => {
                let _ = app.emit(EV_PROGRESS, runner::Progress { phase: "error".into(), message: e.to_string(), ..Default::default() });
            }
        }
    });
}

#[tauri::command]
pub async fn discovery_run(app: AppHandle, state: State<'_, AppState>, profile_id: i64) -> AppResult<()> {
    if state.discovery.is_running() {
        return validation("Es läuft bereits ein Suchlauf");
    }
    crate::discovery::matching::SearchProfile::load(&state.db.conn(), profile_id)?;
    spawn_run(app, profile_id, "manual");
    Ok(())
}

#[tauri::command]
pub async fn discovery_cancel(state: State<'_, AppState>) -> AppResult<()> {
    state.discovery.cancel();
    Ok(())
}

#[tauri::command]
pub async fn discovery_status(state: State<'_, AppState>) -> AppResult<Value> {
    let new: i64 = state.db.conn().query_row("SELECT COUNT(*) FROM jobs WHERE state = 'new' AND duplicate_of IS NULL", [], |r| r.get(0))?;
    Ok(json!({ "running": state.discovery.is_running(), "new_jobs": new }))
}

#[tauri::command]
pub async fn discovery_runs(state: State<'_, AppState>, limit: Option<i64>) -> AppResult<Vec<Value>> {
    let limit = limit.unwrap_or(50).clamp(1, 500);
    let mut v = query(
        &state.db.conn(),
        "SELECT r.*, p.name AS profile_name FROM search_runs r LEFT JOIN search_profiles p ON p.id = r.profile_id ORDER BY r.id DESC LIMIT ?1",
        &[&limit],
    )?;
    for r in &mut v {
        let s = r["sources"].as_str().unwrap_or("[]").to_string();
        r["sources"] = serde_json::from_str(&s).unwrap_or(json!([]));
    }
    Ok(v)
}

/// Zeitplan-Thread: solange die App läuft, minütlich Leerlauf-Browser schließen und alle
/// 5 Minuten fällige Suchprofile nacheinander ausführen.
pub fn start_scheduler(app: AppHandle) {
    std::thread::spawn(move || {
        let mut tick = 0u64;
        loop {
            std::thread::sleep(Duration::from_secs(60));
            tick += 1;
            let state = app.state::<AppState>();
            state.discovery.browser.close_if_idle();
            if tick % 5 != 0 || state.discovery.is_running() {
                continue;
            }
            let Ok(ids) = runner::Discovery::due_profiles(&state.db) else { continue };
            for id in ids {
                let emit = |p: runner::Progress| {
                    let _ = app.emit(EV_PROGRESS, p);
                };
                if let Ok(s) = state.discovery.run_profile(&state.db, &state.data_dir, id, "schedule", &emit) {
                    let _ = app.emit(EV_FINISHED, s);
                }
            }
        }
    });
}

// ----------------------------------------------------------------------------- Feed

#[derive(Deserialize, Default)]
pub struct FeedFilter {
    pub state: Option<String>, // active | favorite | dismissed | applied | expired | all
    pub min_score: Option<f64>,
    pub source: Option<String>,
    pub profile_id: Option<i64>,
    pub q: Option<String>,
    pub remote: Option<String>,
    pub limit: Option<i64>,
}

#[tauri::command]
pub async fn discovery_feed(state: State<'_, AppState>, filter: Option<FeedFilter>) -> AppResult<Vec<Value>> {
    feed(&state.db.conn(), filter.unwrap_or_default())
}

/// Job-Feed ohne Dubletten, nach Status/Score sortiert (auch für den Performancetest).
pub fn feed(conn: &rusqlite::Connection, f: FeedFilter) -> AppResult<Vec<Value>> {
    let mut sql = String::from(
        "SELECT j.id, j.source, j.url, j.title, j.company, j.location, j.remote_type, j.employment_type, j.salary_min, j.salary_max, j.salary_text,
                j.published_at, j.valid_through, j.completeness, j.state, j.score, j.score_details, j.application_id, j.profile_id, j.first_seen_at, j.last_seen_at,
                (SELECT group_concat(d.source || '|' || d.url, '\n') FROM jobs d WHERE d.duplicate_of = j.id) AS also_on
         FROM jobs j WHERE j.duplicate_of IS NULL",
    );
    let mut p: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    match f.state.as_deref().unwrap_or("active") {
        "active" => sql.push_str(" AND j.state IN ('new','seen','favorite')"),
        "all" => {}
        s @ ("new" | "seen" | "favorite" | "dismissed" | "applied" | "expired") => {
            sql.push_str(" AND j.state = ?");
            p.push(Box::new(s.to_string()));
        }
        _ => return validation("Ungültiger Filter"),
    }
    if let Some(m) = f.min_score {
        sql.push_str(" AND j.score >= ?");
        p.push(Box::new(m));
    }
    if let Some(s) = f.source.filter(|s| !s.is_empty()) {
        sql.push_str(" AND (j.source = ? OR EXISTS (SELECT 1 FROM jobs d WHERE d.duplicate_of = j.id AND d.source = ?))");
        p.push(Box::new(s.clone()));
        p.push(Box::new(s));
    }
    if let Some(id) = f.profile_id {
        sql.push_str(" AND j.profile_id = ?");
        p.push(Box::new(id));
    }
    if let Some(r) = f.remote.filter(|s| !s.is_empty()) {
        sql.push_str(" AND j.remote_type = ?");
        p.push(Box::new(r));
    }
    if let Some(q) = f.q.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty()) {
        sql.push_str(" AND (lower(j.title) LIKE ? ESCAPE '\\' OR lower(j.company) LIKE ? ESCAPE '\\' OR lower(j.location) LIKE ? ESCAPE '\\')");
        let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        for _ in 0..3 {
            p.push(Box::new(like.clone()));
        }
    }
    sql.push_str(" ORDER BY CASE j.state WHEN 'favorite' THEN 0 WHEN 'new' THEN 1 ELSE 2 END, j.score IS NULL, j.score DESC, j.first_seen_at DESC, j.id DESC LIMIT ?");
    p.push(Box::new(f.limit.unwrap_or(300).clamp(1, 1000)));
    let refs: Vec<&dyn rusqlite::ToSql> = p.iter().map(|b| b.as_ref()).collect();
    let mut v = query(conn, &sql, &refs)?;
    for j in &mut v {
        let d = j["score_details"].as_str().unwrap_or("{}").to_string();
        j["score_details"] = serde_json::from_str(&d).unwrap_or(json!({}));
    }
    Ok(v)
}

#[tauri::command]
pub async fn discovery_job(state: State<'_, AppState>, id: i64) -> AppResult<Value> {
    let conn = state.db.conn();
    let mut v = query(&conn, "SELECT * FROM jobs WHERE id = ?1", &[&id])?.pop().ok_or_else(|| AppError::NotFound("Stelle".into()))?;
    let d = v["score_details"].as_str().unwrap_or("{}").to_string();
    v["score_details"] = serde_json::from_str(&d).unwrap_or(json!({}));
    v["duplicates"] = json!(query(&conn, "SELECT id, source, url, title, company, location, first_seen_at FROM jobs WHERE duplicate_of = ?1 ORDER BY id", &[&id])?);
    // Zuerst gesehen beim Öffnen: „neu“ → „gesehen“
    conn.execute("UPDATE jobs SET state = 'seen' WHERE id = ?1 AND state = 'new'", [id])?;
    Ok(v)
}

/// Bewertet alle aktiven Stellen neu (z. B. nach Profiländerung).
#[tauri::command]
pub async fn discovery_rescore(state: State<'_, AppState>) -> AppResult<usize> {
    let conn = state.db.conn();
    let matcher = crate::discovery::matching::Matcher::load(&conn, None)?;
    let mut st = conn.prepare("SELECT id, profile_id, source, title, company, location, remote_type, salary_min, salary_max, description, tasks, requirements FROM jobs WHERE state IN ('new','seen','favorite')")?;
    let rows: Vec<(i64, Option<i64>, JobPosting)> = st
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                JobPosting { source: r.get(2)?, title: r.get(3)?, company: r.get(4)?, location: r.get(5)?, remote_type: r.get(6)?, salary_min: r.get(7)?, salary_max: r.get(8)?, description: r.get(9)?, tasks: r.get(10)?, requirements: r.get(11)?, ..Default::default() },
            ))
        })?
        .filter_map(Result::ok)
        .collect();
    drop(st);
    let mut cache: std::collections::HashMap<i64, crate::discovery::matching::Matcher> = Default::default();
    for (id, pid, p) in &rows {
        let m = match pid {
            Some(pid) => {
                if !cache.contains_key(pid) {
                    let prof = crate::discovery::matching::SearchProfile::load(&conn, *pid).ok();
                    cache.insert(*pid, crate::discovery::matching::Matcher::load(&conn, prof.as_ref())?);
                }
                &cache[pid]
            }
            None => &matcher,
        };
        let s = m.score(p);
        conn.execute("UPDATE jobs SET score = ?2, score_details = ?3 WHERE id = ?1", params![id, s.total, serde_json::to_string(&s)?])?;
    }
    Ok(rows.len())
}

// ----------------------------------------------------------------------------- Import

fn clean_posting(mut p: JobPosting, allowed_source: Option<&str>) -> AppResult<JobPosting> {
    let limit = |s: &mut String, n: usize| {
        if s.chars().count() > n {
            *s = s.chars().take(n).collect();
        }
    };
    if sources::info(&p.source).is_none() {
        p.source = "manual".into();
    }
    if let Some(src) = allowed_source {
        if p.source != src && !(src == "mail" || src == "browser") {
            p.source = src.into();
        }
    }
    p.title = p.title.trim().to_string();
    if p.title.is_empty() {
        return validation("Titel fehlt");
    }
    if !p.url.is_empty() {
        net::check_url(&p.url)?;
    }
    if !["", "onsite", "hybrid", "remote"].contains(&p.remote_type.as_str()) {
        p.remote_type = String::new();
    }
    limit(&mut p.title, 300);
    limit(&mut p.company, 300);
    limit(&mut p.location, 300);
    limit(&mut p.description, 60_000);
    limit(&mut p.tasks, 20_000);
    limit(&mut p.requirements, 20_000);
    if p.external_id.trim().is_empty() {
        p.external_id = if p.url.is_empty() { format!("manual:{}", crate::discovery::fingerprint(&p)) } else { p.url.clone() };
    }
    limit(&mut p.external_id, 500);
    if (p.tasks.is_empty() || p.requirements.is_empty()) && !p.description.is_empty() {
        let (t, r) = split_sections(&p.description);
        if p.tasks.is_empty() {
            p.tasks = t;
        }
        if p.requirements.is_empty() {
            p.requirements = r;
        }
    }
    Ok(p)
}

/// Importiert Stellen. `kind`: email | mcp | feed | url | postings (bestätigte Vorschau aus
/// manueller Eingabe oder Browser-Übernahme).
#[tauri::command]
pub async fn discovery_import(app: AppHandle, state: State<'_, AppState>, kind: String, payload: Value, profile_id: Option<i64>) -> AppResult<runner::RunSummary> {
    if state.discovery.is_running() {
        return validation("Bitte warten, bis der laufende Suchlauf beendet ist");
    }
    let text = payload.as_str().unwrap_or("");
    if text.len() > 8 * 1024 * 1024 {
        return validation("Import ist zu groß");
    }
    let (source, postings): (&str, Vec<JobPosting>) = match kind.as_str() {
        "email" => ("mail", adapters::parse_alert_email(text)),
        "mcp" => ("mcp", adapters::parse_indeed_mcp(text)),
        "feed" => ("rss", adapters::parse_feed(text)?),
        "url" => {
            let url = text.trim().to_string();
            net::check_url(&url)?;
            if !sources::may_fetch_automatically(&url) {
                return validation("Dieses Portal erlaubt keinen automatischen Abruf. Nutze den assistierten Modus, den Job-Alert-Import oder die manuelle Eingabe.");
            }
            let jobs = blocking(&app, move |st| st.discovery.fetch_career_page(&st.db, &st.data_dir, &url, "")).await?;
            ("manual", jobs.into_iter().map(|mut j| { j.source = "manual".into(); j }).collect())
        }
        "postings" => {
            let list: Vec<JobPosting> = serde_json::from_value(payload.clone())?;
            if list.len() > 200 {
                return validation("Höchstens 200 Stellen je Import");
            }
            ("manual", list)
        }
        _ => return validation("Unbekannte Importart"),
    };
    let cleaned: Vec<JobPosting> = postings.into_iter().filter_map(|p| clean_posting(p, None).ok()).collect();
    // Protokolliert wird der Importweg (z. B. „mail“), bei bestätigten Einzelstellen deren Quelle
    let src = if kind == "postings" { cleaned.first().map(|p| p.source.clone()).unwrap_or_else(|| source.to_string()) } else { source.to_string() };
    state.discovery.import(&state.db, &src, cleaned, profile_id)
}

// ----------------------------------------------------------------------------- Übernahme

/// Übernimmt eine Stelle als Bewerbungsentwurf (kein Versand, keine Formularbefüllung).
#[tauri::command]
pub async fn discovery_take_over(state: State<'_, AppState>, id: i64, company: Option<String>) -> AppResult<Value> {
    take_over_job(&mut state.db.conn(), id, company)
}

/// Übernimmt eine Stelle als Bewerbung (Entwurf) bzw. liefert die bestehende (auch für Workflows).
pub fn take_over_job(conn: &mut rusqlite::Connection, id: i64, company: Option<String>) -> AppResult<Value> {
    let j = query(conn, "SELECT * FROM jobs WHERE id = ?1", &[&id])?.pop().ok_or_else(|| AppError::NotFound("Stelle".into()))?;
    if let Some(app_id) = j["application_id"].as_i64() {
        if conn.query_row("SELECT 1 FROM applications WHERE id = ?1", [app_id], |_| Ok(())).optional()?.is_some() {
            return Ok(json!({ "application_id": app_id, "existing": true }));
        }
    }
    let company = company.filter(|c| !c.trim().is_empty()).or_else(|| j["company"].as_str().map(String::from).filter(|c| !c.trim().is_empty()));
    let Some(company) = company else { return validation("Unternehmen fehlt – bitte angeben") };
    let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
    let mut desc = s("description");
    if desc.is_empty() {
        desc = [s("tasks"), s("requirements")].join("\n\n").trim().to_string();
    }
    let mut d = Map::new();
    d.insert("company_name".into(), json!(company));
    d.insert("position".into(), json!(s("title")));
    d.insert("location".into(), json!(s("location")));
    let rt = s("remote_type");
    d.insert("remote_type".into(), json!(if rt.is_empty() { "onsite".into() } else { rt }));
    d.insert("employment_type".into(), json!(s("employment_type")));
    d.insert("source".into(), json!(sources::info(&s("source")).map(|i| i.name).unwrap_or("Job Discovery")));
    d.insert("job_url".into(), json!(s("url")));
    d.insert("job_description".into(), json!(desc));
    if let Some(v) = j["salary_min"].as_f64() {
        d.insert("salary_min".into(), json!(v.round() as i64));
    }
    if let Some(v) = j["salary_max"].as_f64() {
        d.insert("salary_max".into(), json!(v.round() as i64));
    }
    if let Some(v) = j["score"].as_f64() {
        d.insert("match_score".into(), json!(v.clamp(0.0, 100.0)));
    }
    d.insert("notes".into(), json!(format!("Aus Job Discovery übernommen ({}). Score regelbasiert.", s("source"))));
    d.insert("history_source".into(), json!("import"));
    let app = applications::create(conn, d)?;
    let app_id = app["id"].as_i64().unwrap_or_default();
    conn.execute("UPDATE jobs SET application_id = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1 OR duplicate_of = ?1", params![id, app_id])?;
    Ok(json!({ "application_id": app_id, "existing": false }))
}

// ----------------------------------------------------------------------------- Browser (assistiert)

#[tauri::command]
pub async fn discovery_browser_status(app: AppHandle) -> AppResult<Value> {
    blocking(&app, |st| {
        let path = runner::setting(&st.db, "discovery.browser_path");
        let mut v = serde_json::to_value(st.discovery.browser.status(&st.data_dir, &path))?;
        v["package"] = json!(crate::discovery::browser::PLAYWRIGHT_PKG);
        Ok(v)
    })
    .await
}

#[tauri::command]
pub async fn discovery_browser_setup(state: State<'_, AppState>) -> AppResult<String> {
    let dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || crate::discovery::browser::Browser::setup(&dir)).await.map_err(|e| AppError::Internal(e.to_string()))?
}

fn fill_assist(template: &str, q: &str, l: &str, r: i64) -> String {
    let enc = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
    // StepStone erwartet Pfadsegmente mit Bindestrichen
    let path_q = q.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
    let path_l = l.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-");
    if template.contains("/jobs/{q}/in-{l}") {
        return template.replace("{q}", &enc(&path_q)).replace("{l}", &enc(&path_l)).replace("{r}", &r.to_string());
    }
    template.replace("{q}", &enc(q)).replace("{l}", &enc(l)).replace("{r}", &r.to_string())
}

/// Öffnet ein sichtbares Browserfenster mit der Suchseite eines Portals (der Nutzer navigiert selbst).
#[tauri::command]
pub async fn discovery_browser_open(app: AppHandle, source: String, query: String, location: String, radius: i64) -> AppResult<String> {
    let info = sources::info(&source).ok_or_else(|| AppError::Validation("Unbekannte Quelle".into()))?;
    let tpl = info.assist_url.ok_or_else(|| AppError::Validation("Für diese Quelle gibt es keinen assistierten Modus".into()))?;
    if query.len() > 200 || location.len() > 200 {
        return validation("Eingabe zu lang");
    }
    let url = fill_assist(tpl, &query, &location, radius.clamp(0, 200));
    net::check_url(&url)?;
    blocking(&app, move |st| {
        let path = runner::setting(&st.db, "discovery.browser_path");
        let r = st.discovery.browser.request(&st.data_dir, &path, json!({"cmd": "open", "url": url}), Duration::from_secs(90))?;
        Ok(r["url"].as_str().unwrap_or("").to_string())
    })
    .await
}

/// Liest die aktuell im assistierten Browser geöffnete Seite und liefert eine Vorschau zur Bestätigung.
#[tauri::command]
pub async fn discovery_browser_capture(app: AppHandle) -> AppResult<Value> {
    let r = blocking(&app, |st| {
        let path = runner::setting(&st.db, "discovery.browser_path");
        st.discovery.browser.request(&st.data_dir, &path, json!({"cmd": "capture"}), Duration::from_secs(60))
    })
    .await?;
    if r["blocked"].as_bool() == Some(true) {
        return validation("Die Seite zeigt einen Zugriffsschutz/Captcha. Dieser wird nicht umgangen – bitte die Anzeige manuell übernehmen.");
    }
    let url = r["url"].as_str().unwrap_or("").to_string();
    let html = r["html"].as_str().unwrap_or("");
    let source = sources::source_for_url(&url);
    let mut jobs = adapters::parse_jsonld(html, &url, source);
    if jobs.is_empty() {
        // Keine strukturierten Daten: Seitentext als Entwurf (Nutzer prüft/ergänzt vor dem Import)
        let text = html_to_text(html);
        let (tasks, requirements) = split_sections(&text);
        jobs.push(JobPosting {
            source: source.into(),
            external_id: url.clone(),
            url: url.clone(),
            title: r["title"].as_str().unwrap_or("").to_string(),
            description: text.chars().take(30_000).collect(),
            tasks,
            requirements,
            ..Default::default()
        });
    }
    Ok(json!({ "url": url, "structured": jobs.iter().any(|j| !j.company.is_empty()), "postings": jobs }))
}

#[tauri::command]
pub async fn discovery_browser_close(app: AppHandle) -> AppResult<()> {
    blocking(&app, |st| {
        st.discovery.browser.close();
        Ok(())
    })
    .await
}

// ----------------------------------------------------------------------------- Externe Links

/// Öffnet eine http(s)-Adresse im Standardbrowser des Systems.
#[tauri::command]
pub async fn open_external(app: AppHandle, url: String) -> AppResult<()> {
    let u = net::check_url(&url)?;
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(u.as_str(), None::<&str>).map_err(|e| AppError::Internal(e.to_string()))
}

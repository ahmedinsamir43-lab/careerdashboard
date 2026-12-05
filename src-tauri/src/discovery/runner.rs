//! Suchläufe: sequenzielle Abarbeitung der Quellen eines Suchprofils, Vorfilter, Speicherung,
//! Laufprotokoll, Fortschrittsmeldungen, Abbruch, Antwort-Cache und Zeitplan.

use super::adapters::{self, BaQuery};
use super::matching::{Matcher, SearchProfile};
use super::{browser::Browser, mark_expired, portals, sources, upsert_postings, JobPosting, UpsertStats};
use crate::db::Db;
use crate::error::{validation, AppError, AppResult};
use crate::net;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const POLITE_DELAY: Duration = Duration::from_millis(1200);
const MAX_BA_QUERIES: usize = 8;
const MAX_DETAIL_PAGES: usize = 12;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Progress {
    pub run_id: i64,
    pub phase: String, // start | source | source_done | done
    pub source: String,
    pub message: String,
    pub step: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct SourceResult {
    pub source: String,
    pub status: String, // ok | error | blocked | skipped
    pub found: usize,
    pub new: usize,
    pub filtered: usize,
    pub error: String,
    pub duration_ms: u128,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RunSummary {
    pub run_id: i64,
    pub status: String,
    pub found: usize,
    pub new: usize,
    pub duplicates: usize,
    pub filtered: usize,
    pub sources: Vec<SourceResult>,
    /// Neue Stellen mit hohem Score (für Benachrichtigungen)
    pub highlights: Vec<Value>,
}

#[derive(Default)]
pub struct Discovery {
    running: AtomicBool,
    cancel: AtomicBool,
    cache: Mutex<HashMap<String, (Instant, String)>>,
    robots: Mutex<HashMap<String, (Instant, String)>>,
    pub browser: Browser,
    /// Zeitpunkt des letzten Portal-Seitenaufrufs (Drosselung über alle Portale)
    last_portal: Mutex<Option<Instant>>,
}

struct RunGuard<'a>(&'a AtomicBool);
impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Liest eine Einstellung (JSON-Wert) als Text: Strings direkt, true → "1", Zahlen als Text.
pub fn setting(db: &Db, key: &str) -> String {
    let raw = db.conn().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get::<_, String>(0)).optional().ok().flatten().unwrap_or_default();
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::String(s)) => s,
        Ok(Value::Bool(b)) => if b { "1".into() } else { String::new() },
        Ok(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

impl Discovery {
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// GET mit 30-Minuten-Cache (identische Abfragen in kurzer Folge belasten die Quelle nicht erneut).
    fn cached_get(&self, url: &str, headers: &[(&str, &str)]) -> AppResult<String> {
        if let Some((t, body)) = self.cache.lock().unwrap().get(url) {
            if t.elapsed() < CACHE_TTL {
                return Ok(body.clone());
            }
        }
        std::thread::sleep(POLITE_DELAY);
        let r = net::get(url, headers)?;
        match r.status {
            200 => {}
            403 | 429 => return Err(AppError::Internal(format!("blockiert: HTTP {} – Zugriff wird nicht wiederholt", r.status))),
            404 => return Err(AppError::Internal("nicht gefunden (HTTP 404)".into())),
            s => return Err(AppError::Internal(format!("HTTP {s}"))),
        }
        let mut c = self.cache.lock().unwrap();
        c.retain(|_, (t, _)| t.elapsed() < CACHE_TTL);
        c.insert(url.to_string(), (Instant::now(), r.body.clone()));
        Ok(r.body)
    }

    /// robots.txt-Prüfung (Ergebnis 6 h zwischengespeichert). Fehlende robots.txt = erlaubt.
    pub fn robots_ok(&self, url: &str) -> AppResult<bool> {
        let u = net::check_url(url)?;
        let origin = u.origin().ascii_serialization();
        let cached = self.robots.lock().unwrap().get(&origin).filter(|(t, _)| t.elapsed() < Duration::from_secs(6 * 3600)).map(|(_, b)| b.clone());
        let body = match cached {
            Some(b) => b,
            None => {
                let r = net::get(&format!("{origin}/robots.txt"), &[])?;
                let b = match r.status {
                    200 => r.body,
                    401 | 403 => "User-agent: *\nDisallow: /".into(), // wie Google: gesperrt = alles verboten
                    _ => String::new(),
                };
                self.robots.lock().unwrap().insert(origin, (Instant::now(), b.clone()));
                b
            }
        };
        let path = match u.query() {
            Some(q) => format!("{}?{}", u.path(), q),
            None => u.path().to_string(),
        };
        Ok(net::robots_allows(&body, &path))
    }

    // ------------------------------------------------------------------------- Quellen

    fn fetch_ba(&self, p: &SearchProfile) -> AppResult<Vec<JobPosting>> {
        let titles: Vec<String> = if p.titles.is_empty() { p.keywords.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect() } else { p.titles.clone() };
        if titles.is_empty() {
            return validation("Suchprofil ohne Jobtitel/Stichworte");
        }
        let regions: Vec<String> = if p.regions.is_empty() { vec![String::new()] } else { p.regions.clone() };
        let angebotsart = if p.employment_types.iter().all(|t| t == "internship") && !p.employment_types.is_empty() { 4 } else { 1 };
        let arbeitszeit = {
            let mut a = Vec::new();
            if p.employment_types.iter().any(|t| t == "fulltime") {
                a.push("vz");
            }
            if p.employment_types.iter().any(|t| t == "parttime" || t == "working_student") {
                a.push("tz");
            }
            if p.remote == "remote" {
                a.push("ho");
            }
            (!a.is_empty()).then(|| a.join(";"))
        };
        let mut out = Vec::new();
        let mut errors = Vec::new();
        for (i, (t, r)) in titles.iter().flat_map(|t| regions.iter().map(move |r| (t, r))).enumerate() {
            if i >= MAX_BA_QUERIES || self.cancelled() {
                break;
            }
            let q = BaQuery { was: t.clone(), wo: r.clone(), umkreis: p.radius_km, angebotsart: Some(angebotsart), arbeitszeit: arbeitszeit.clone(), veroeffentlichtseit: Some(30), size: 50 };
            match self.cached_get(&adapters::ba_url(&q), &[("X-API-Key", adapters::BA_PUBLIC_KEY), ("Accept", "application/json")]).and_then(|b| adapters::parse_ba(&b)) {
                Ok(v) => out.extend(v),
                Err(e) => errors.push(e.to_string()),
            }
        }
        if out.is_empty() && !errors.is_empty() {
            return Err(AppError::Internal(errors.join("; ")));
        }
        Ok(out)
    }

    fn fetch_rss(&self, db: &Db) -> AppResult<Vec<JobPosting>> {
        let cfg: String = db.conn().query_row("SELECT config FROM job_sources WHERE key = 'rss'", [], |r| r.get(0)).optional()?.unwrap_or_else(|| "{}".into());
        let feeds: Vec<String> = serde_json::from_str::<Value>(&cfg)?["feeds"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        if feeds.is_empty() {
            return validation("Keine Feed-Adressen hinterlegt");
        }
        let mut out = Vec::new();
        for f in feeds {
            if self.cancelled() {
                break;
            }
            out.extend(adapters::parse_feed(&self.cached_get(&f, &[("Accept", "application/rss+xml, application/atom+xml, application/xml")])?)?);
        }
        Ok(out)
    }

    /// Karriereseite: strukturierte Daten der Seite; sonst bis zu 12 Detailseiten derselben Domain
    /// (je robots.txt-Prüfung); optional mit Browser-Rendering für JavaScript-Seiten.
    pub fn fetch_career_page(&self, db: &Db, data_dir: &Path, url: &str, company: &str) -> AppResult<Vec<JobPosting>> {
        if !sources::may_fetch_automatically(url) {
            return validation("Für dieses Portal ist kein automatischer Abruf zulässig – bitte Import oder assistierten Modus nutzen");
        }
        if !self.robots_ok(url)? {
            return Err(AppError::Internal("blockiert: robots.txt untersagt den Abruf".into()));
        }
        let html = self.cached_get(url, &[("Accept", "text/html")])?;
        let mut jobs = adapters::parse_jsonld(&html, url, "watchlist");
        let mut links = adapters::job_links(&html, url);
        if jobs.is_empty() && links.is_empty() && setting(db, "discovery.browser_render") == "1" {
            // JavaScript-gerenderte Karriereseite: einmalig headless rendern
            let path = setting(db, "discovery.browser_path");
            let r = self.browser.request(data_dir, &path, json!({"cmd": "fetch", "url": url}), Duration::from_secs(60))?;
            if r["blocked"].as_bool() == Some(true) {
                return Err(AppError::Internal("blockiert: Seite zeigt Zugriffsschutz/Captcha – wird nicht umgangen".into()));
            }
            let h = r["html"].as_str().unwrap_or("");
            jobs = adapters::parse_jsonld(h, url, "watchlist");
            links = adapters::job_links(h, url);
        }
        if jobs.is_empty() {
            let known: std::collections::HashSet<String> = {
                let conn = db.conn();
                let mut st = conn.prepare("SELECT url FROM jobs WHERE source = 'watchlist'")?;
                let v = st.query_map([], |r| r.get::<_, String>(0))?.filter_map(Result::ok).collect();
                v
            };
            for l in links.into_iter().filter(|l| !known.contains(l)).take(MAX_DETAIL_PAGES) {
                if self.cancelled() {
                    break;
                }
                if !self.robots_ok(&l).unwrap_or(false) {
                    continue;
                }
                if let Ok(h) = self.cached_get(&l, &[("Accept", "text/html")]) {
                    jobs.extend(adapters::parse_jsonld(&h, &l, "watchlist"));
                }
            }
        }
        for j in &mut jobs {
            if j.company.is_empty() {
                j.company = company.to_string();
            }
        }
        Ok(jobs)
    }

    /// Wartet den Mindestabstand seit dem letzten Portal-Seitenaufruf ab (abbrechbar).
    fn portal_wait(&self) {
        let wait = portals::delay();
        let since = self.last_portal.lock().unwrap().map(|t| t.elapsed()).unwrap_or(wait);
        let mut left = wait.saturating_sub(since);
        while !left.is_zero() && !self.cancelled() {
            let step = left.min(Duration::from_millis(200));
            std::thread::sleep(step);
            left = left.saturating_sub(step);
        }
    }

    /// Opt-in-Portalsuche (siehe `portals.rs`): je Jobtitel eine Ergebnisseite, höchstens zwei, gedrosselt.
    fn fetch_portal(&self, db: &Db, data_dir: &Path, key: &str, p: &SearchProfile, status: &dyn Fn(String)) -> AppResult<Vec<JobPosting>> {
        let titles: Vec<String> = if p.titles.is_empty() { p.keywords.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect() } else { p.titles.clone() };
        if titles.is_empty() {
            return validation("Suchprofil ohne Jobtitel/Stichworte");
        }
        let region = p.regions.first().cloned().unwrap_or_default();
        let path = setting(db, "discovery.browser_path");
        let mut out = Vec::new();
        let mut recognized = false;
        for t in titles.iter().take(portals::MAX_QUERIES) {
            if self.cancelled() {
                break;
            }
            let url = portals::search_url(key, t, &region, p.radius_km)?;
            let cached = self.cache.lock().unwrap().get(&url).filter(|(at, _)| at.elapsed() < CACHE_TTL).map(|(_, h)| h.clone());
            let (html, final_url) = match cached {
                Some(h) => (h, url.clone()),
                None => {
                    status(format!("{}: warte auf Mindestabstand …", sources::info(key).map(|s| s.name).unwrap_or(key)));
                    self.portal_wait();
                    if self.cancelled() {
                        break;
                    }
                    status(format!("{}: Ergebnisseite „{t}“ wird gelesen …", sources::info(key).map(|s| s.name).unwrap_or(key)));
                    let r = self.browser.request(data_dir, &path, json!({"cmd": "fetch", "url": url, "wait": "load", "settle": 2500, "light": true}), Duration::from_secs(75));
                    *self.last_portal.lock().unwrap() = Some(Instant::now());
                    let r = r?;
                    let final_url = r["url"].as_str().unwrap_or(&url).to_string();
                    if let Some(reason) = portals::block_reason(r["status"].as_u64().unwrap_or(0), &final_url, r["title"].as_str().unwrap_or(""), r["text"].as_str().unwrap_or(""), r["blocked"].as_bool() == Some(true)) {
                        portals::mark_blocked(db, key, &reason)?;
                        return Err(AppError::Internal(format!("blockiert: {reason} – Portal pausiert 24 h, keine Umgehung")));
                    }
                    let h = r["html"].as_str().unwrap_or("").to_string();
                    let mut c = self.cache.lock().unwrap();
                    c.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
                    c.insert(url.clone(), (Instant::now(), h.clone()));
                    (h, final_url)
                }
            };
            let parsed = portals::parse(key, &html, &final_url);
            recognized |= parsed.recognized;
            out.extend(parsed.jobs);
        }
        if !recognized && !self.cancelled() {
            return Err(AppError::Internal("Seitenstruktur nicht erkannt – das Portal hat sein Layout vermutlich geändert; nichts übernommen".into()));
        }
        Ok(out)
    }

    fn fetch_watchlist(&self, db: &Db, data_dir: &Path) -> AppResult<Vec<JobPosting>> {
        let entries: Vec<(i64, String, String, String, String)> = {
            let conn = db.conn();
            let mut st = conn.prepare("SELECT id, name, ats, ats_token, careers_url FROM company_watchlist WHERE enabled = 1 ORDER BY id")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.filter_map(Result::ok).collect();
            v
        };
        if entries.is_empty() {
            return validation("Watchlist ist leer");
        }
        let mut out = Vec::new();
        for (id, name, ats, token, url) in entries {
            if self.cancelled() {
                break;
            }
            let r = if ats == "url" {
                self.fetch_career_page(db, data_dir, &url, &name)
            } else {
                adapters::ats_url(&ats, &token).and_then(|u| self.cached_get(&u, &[("Accept", "application/json, application/xml")])).and_then(|b| match ats.as_str() {
                    "greenhouse" => adapters::parse_greenhouse(&b, &name),
                    "lever" => adapters::parse_lever(&b, &name),
                    "personio" => adapters::parse_personio(&b, &name, &token),
                    _ => adapters::parse_smartrecruiters(&b, &name),
                })
            };
            let status = match &r {
                Ok(v) => format!("ok: {} Stellen", v.len()),
                Err(e) => format!("Fehler: {e}"),
            };
            db.conn().execute("UPDATE company_watchlist SET last_checked_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), last_status = ?2 WHERE id = ?1", params![id, status])?;
            if let Ok(v) = r {
                out.extend(v);
            }
        }
        Ok(out)
    }

    // ------------------------------------------------------------------------- Läufe

    fn source_enabled(db: &Db, key: &str) -> bool {
        db.conn().query_row("SELECT enabled FROM job_sources WHERE key = ?1", [key], |r| r.get::<_, bool>(0)).optional().ok().flatten().unwrap_or(true)
    }

    fn record_source(db: &Db, r: &SourceResult) -> AppResult<()> {
        let st = match r.status.as_str() {
            "ok" | "error" | "blocked" | "skipped" => r.status.as_str(),
            _ => "error",
        };
        db.conn().execute(
            "INSERT INTO job_sources (key, last_status, last_error, last_run_at) VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M:%fZ','now'))
             ON CONFLICT(key) DO UPDATE SET last_status = excluded.last_status, last_error = excluded.last_error, last_run_at = excluded.last_run_at,
               updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            params![r.source, st, r.error],
        )?;
        Ok(())
    }

    fn store(db: &Db, postings: Vec<JobPosting>, matcher: &Matcher, profile_id: Option<i64>) -> AppResult<(UpsertStats, usize)> {
        let (keep, filtered): (Vec<_>, Vec<_>) = postings.into_iter().partition(|p| matcher.prefilter(p).is_none());
        let mut conn = db.conn();
        let tx = conn.transaction()?;
        let stats = upsert_postings(&tx, &keep, profile_id, matcher)?;
        tx.commit()?;
        Ok((stats, filtered.len()))
    }

    fn highlights(db: &Db, ids: &[i64]) -> Vec<Value> {
        if ids.is_empty() {
            return vec![];
        }
        let threshold: f64 = setting(db, "discovery.notify_score").parse().unwrap_or(70.0);
        let conn = db.conn();
        let mut out = Vec::new();
        for id in ids {
            if let Ok(Some((t, c, s))) = conn
                .query_row("SELECT title, company, score FROM jobs WHERE id = ?1 AND duplicate_of IS NULL AND score >= ?2", params![id, threshold], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?)))
                .optional()
            {
                out.push(json!({"id": id, "title": t, "company": c, "score": s}));
            }
        }
        out.sort_by(|a, b| b["score"].as_f64().partial_cmp(&a["score"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        out.truncate(10);
        out
    }

    /// Führt einen Suchlauf für ein Suchprofil aus (blockierend; Aufruf aus einem Hintergrundthread).
    pub fn run_profile(&self, db: &Db, data_dir: &Path, profile_id: i64, trigger: &str, emit: &dyn Fn(Progress)) -> AppResult<RunSummary> {
        if self.running.swap(true, Ordering::SeqCst) {
            return validation("Es läuft bereits ein Suchlauf");
        }
        let _guard = RunGuard(&self.running);
        self.cancel.store(false, Ordering::SeqCst);
        let profile = SearchProfile::load(&db.conn(), profile_id)?;
        let matcher = Matcher::load(&db.conn(), Some(&profile))?;
        let run_id = {
            let conn = db.conn();
            conn.execute("INSERT INTO search_runs (profile_id, trigger) VALUES (?1, ?2)", params![profile_id, if trigger == "schedule" { "schedule" } else { "manual" }])?;
            conn.last_insert_rowid()
        };
        let keys: Vec<String> = if profile.sources.is_empty() { vec!["ba".into(), "watchlist".into(), "rss".into()] } else { profile.sources.clone() };
        let total = keys.len();
        emit(Progress { run_id, phase: "start".into(), message: format!("Suchlauf „{}“ gestartet", profile.name), total, ..Default::default() });
        let mut summary = RunSummary { run_id, ..Default::default() };
        for (i, key) in keys.iter().enumerate() {
            if self.cancelled() {
                break;
            }
            let t0 = Instant::now();
            let mut res = SourceResult { source: key.clone(), ..Default::default() };
            let info = sources::info(key);
            emit(Progress { run_id, phase: "source".into(), source: key.clone(), message: format!("{} wird abgefragt …", info.map(|s| s.name).unwrap_or(key)), step: i + 1, total });
            let fetched: AppResult<Vec<JobPosting>> = match info.map(|s| s.access) {
                None => Err(AppError::Validation("Unbekannte Quelle".into())),
                Some(sources::Access::Automated) if !Self::source_enabled(db, key) => {
                    res.status = "skipped".into();
                    res.error = "Quelle deaktiviert".into();
                    Ok(vec![])
                }
                Some(sources::Access::Automated) => match key.as_str() {
                    "ba" => self.fetch_ba(&profile),
                    "watchlist" => self.fetch_watchlist(db, data_dir),
                    "rss" => self.fetch_rss(db),
                    _ => Ok(vec![]),
                },
                Some(sources::Access::ImportOnly) if portals::is_portal(key) => match portals::skip_reason(db, key, Self::source_enabled(db, key)) {
                    Some(reason) => {
                        res.status = "skipped".into();
                        res.error = reason;
                        Ok(vec![])
                    }
                    None => self.fetch_portal(db, data_dir, key, &profile, &|m| emit(Progress { run_id, phase: "source".into(), source: key.clone(), message: m, step: i + 1, total })),
                },
                Some(_) => {
                    res.status = "skipped".into();
                    res.error = "Keine automatische Suche zulässig – Import oder assistierter Modus".into();
                    Ok(vec![])
                }
            };
            match fetched {
                Ok(postings) => {
                    res.found = postings.len();
                    let (stats, filtered) = Self::store(db, postings, &matcher, Some(profile_id))?;
                    res.new = stats.new;
                    res.filtered = filtered;
                    summary.found += res.found;
                    summary.new += stats.new;
                    summary.duplicates += stats.duplicates;
                    summary.filtered += filtered;
                    summary.highlights.extend(Self::highlights(db, &stats.new_ids));
                    if res.status.is_empty() {
                        res.status = "ok".into();
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    res.status = if msg.contains("blockiert") { "blocked".into() } else { "error".into() };
                    res.error = msg;
                }
            }
            res.duration_ms = t0.elapsed().as_millis();
            Self::record_source(db, &res)?;
            emit(Progress { run_id, phase: "source_done".into(), source: key.clone(), message: format!("{}: {} gefunden, {} neu{}", key, res.found, res.new, if res.error.is_empty() { String::new() } else { format!(" – {}", res.error) }), step: i + 1, total });
            summary.sources.push(res);
        }
        let expired = mark_expired(&db.conn())?;
        let cancelled = self.cancelled();
        let errors = summary.sources.iter().filter(|s| s.status == "error" || s.status == "blocked").count();
        let ok = summary.sources.iter().filter(|s| s.status == "ok").count();
        summary.status = if cancelled {
            "cancelled"
        } else if errors == 0 {
            "ok"
        } else if ok > 0 {
            "partial"
        } else {
            "error"
        }
        .into();
        {
            let conn = db.conn();
            conn.execute(
                "UPDATE search_runs SET status = ?2, found = ?3, new_count = ?4, duplicates = ?5, filtered = ?6, sources = ?7, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
                params![run_id, summary.status, summary.found as i64, summary.new as i64, summary.duplicates as i64, summary.filtered as i64, serde_json::to_string(&summary.sources)?],
            )?;
            conn.execute("UPDATE search_profiles SET last_run_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1", [profile_id])?;
        }
        summary.highlights.truncate(10);
        emit(Progress { run_id, phase: "done".into(), message: format!("Fertig: {} gefunden, {} neu, {} Dubletten, {} gefiltert, {} abgelaufen", summary.found, summary.new, summary.duplicates, summary.filtered, expired), step: total, total, ..Default::default() });
        Ok(summary)
    }

    /// Import (Job-Alert, MCP-Export, Text, Browser-Übernahme): wird wie ein Lauf protokolliert.
    pub fn import(&self, db: &Db, source: &str, postings: Vec<JobPosting>, profile_id: Option<i64>) -> AppResult<RunSummary> {
        if postings.is_empty() {
            return validation("Keine Stellen erkannt");
        }
        let profile = match profile_id {
            Some(id) => Some(SearchProfile::load(&db.conn(), id)?),
            None => None,
        };
        let matcher = Matcher::load(&db.conn(), profile.as_ref())?;
        let found = postings.len();
        // Importe werden nicht vorgefiltert (bewusst ausgewählt), nur bewertet
        let stats = {
            let mut conn = db.conn();
            let tx = conn.transaction()?;
            let s = upsert_postings(&tx, &postings, profile_id, &matcher)?;
            tx.commit()?;
            s
        };
        let res = SourceResult { source: source.into(), status: "ok".into(), found, new: stats.new, ..Default::default() };
        let run_id = {
            let conn = db.conn();
            conn.execute(
                "INSERT INTO search_runs (profile_id, trigger, status, found, new_count, duplicates, sources, finished_at) VALUES (?1, 'import', 'ok', ?2, ?3, ?4, ?5, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                params![profile_id, found as i64, stats.new as i64, stats.duplicates as i64, serde_json::to_string(&[&res])?],
            )?;
            conn.last_insert_rowid()
        };
        Ok(RunSummary { run_id, status: "ok".into(), found, new: stats.new, duplicates: stats.duplicates, filtered: 0, sources: vec![res], highlights: Self::highlights(db, &stats.new_ids) })
    }

    /// Fällige geplante Profile (täglich/wöchentlich, seit dem letzten Lauf).
    pub fn due_profiles(db: &Db) -> AppResult<Vec<i64>> {
        let conn = db.conn();
        let mut st = conn.prepare(
            "SELECT id FROM search_profiles WHERE enabled = 1 AND (
               (schedule = 'daily' AND (last_run_at IS NULL OR last_run_at < strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 day'))) OR
               (schedule = 'weekly' AND (last_run_at IS NULL OR last_run_at < strftime('%Y-%m-%dT%H:%M:%fZ','now','-7 days'))))
             ORDER BY id",
        )?;
        let v = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_and_import() {
        let db = Db::open_in_memory().unwrap();
        db.conn().execute("INSERT INTO search_profiles (name, schedule, titles) VALUES ('A', 'daily', '[\"Data Analyst\"]'), ('B', 'manual', '[]'), ('C', 'weekly', '[]')", []).unwrap();
        db.conn().execute("UPDATE search_profiles SET last_run_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-8 days') WHERE name = 'C'", []).unwrap();
        assert_eq!(Discovery::due_profiles(&db).unwrap(), vec![1, 3]);
        let d = Discovery::default();
        let posts = adapters::parse_indeed_mcp("**Job Title:** Data Analyst\n**Company:** X GmbH\n**Location:** Bielefeld\n**View Job URL:** https://de.indeed.com/viewjob?jk=0123456789abcdef\n");
        let s = d.import(&db, "mcp", posts.clone(), Some(1)).unwrap();
        assert_eq!((s.found, s.new), (1, 1));
        let s2 = d.import(&db, "mcp", posts, Some(1)).unwrap();
        assert_eq!(s2.new, 0);
        let runs: i64 = db.conn().query_row("SELECT COUNT(*) FROM search_runs WHERE trigger = 'import'", [], |r| r.get(0)).unwrap();
        assert_eq!(runs, 2);
        assert!(d.import(&db, "mcp", vec![], None).is_err());
    }

    #[test]
    fn run_skips_import_only_sources_and_reports_errors() {
        let db = Db::open_in_memory().unwrap();
        // Quellen: Portal (nur Import) + RSS ohne Feeds (Fehler) → Lauf „error“, kein Netzwerkzugriff
        db.conn().execute("INSERT INTO search_profiles (name, titles, sources) VALUES ('P', '[\"Analyst\"]', '[\"indeed\",\"rss\"]')", []).unwrap();
        let d = Discovery::default();
        let events = Mutex::new(Vec::new());
        let s = d.run_profile(&db, Path::new("."), 1, "manual", &|p| events.lock().unwrap().push(p.phase)).unwrap();
        assert_eq!(s.sources[0].status, "skipped");
        assert_eq!(s.sources[1].status, "error");
        assert_eq!(s.status, "error");
        assert_eq!(events.lock().unwrap().first().map(String::as_str), Some("start"));
        assert_eq!(events.lock().unwrap().last().map(String::as_str), Some("done"));
        assert!(!d.is_running());
        let st: String = db.conn().query_row("SELECT last_status FROM job_sources WHERE key = 'rss'", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "error");
    }
}

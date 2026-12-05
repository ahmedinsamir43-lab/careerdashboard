//! Workflow-Engine (W5): persistente, sequenzielle Ausführung im Hintergrund-Thread.
//!
//! - Ereignisse kommen aus der Outbox `workflow_events` (SQL-Trigger), Zeitpläne werden je Tick geprüft.
//! - Ein Lauf arbeitet die Knoten in topologischer Reihenfolge ab; jeder Schritt wird in
//!   `workflow_steps` gespeichert (je Lauf und Knoten höchstens einmal) → Wiederaufnahme nach Neustart.
//! - KI-Knoten reihen einen Auftrag in die vorhandene KI-Warteschlange ein und warten (sequenziell, 8-GB-Regel);
//!   Freigabe-Knoten warten auf eine Entscheidung in der UI.
//! - Schutz: azyklische Graphen, Kaskadentiefe ≤ [`MAX_DEPTH`], keine Selbstauslösung, Ratenlimit je Workflow,
//!   Doppelstart-Sperre je Ereignis, Anlage von Objekten nur einmal je Lauf/Knoten (`workflow_effects`).
//! - Kein Versand: Workflows erzeugen höchstens Entwürfe; Senden bleibt eine Freigabe-Aktion in der Inbox.

use super::catalog;
use super::graph::{self, cfg, cfg_list, cfg_num, GNode, Graph};
use crate::ai::queue::{self, EnqueueRequest, Queue};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::google::Google;
use crate::mail::Mail;
use chrono::{Datelike, Duration as CDuration, Local, NaiveDate, NaiveDateTime, Timelike};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

pub const MAX_DEPTH: i64 = 3;
pub const MAX_RUNS_PER_HOUR: i64 = 30;

/// Zugriff auf die App-Dienste (im Test mit Attrappen).
pub struct Ctx<'a> {
    pub db: &'a Db,
    pub ai: &'a Queue,
    pub google: &'a Google,
    pub mail: &'a Mail,
    pub compiler: &'a crate::latex::Compiler,
    pub data_dir: &'a Path,
}

#[derive(Default)]
pub struct Engine {
    signal: Mutex<bool>,
    cv: Condvar,
}

impl Engine {
    pub fn notify(&self) {
        let mut s = self.signal.lock().unwrap_or_else(|p| p.into_inner());
        *s = true;
        self.cv.notify_all();
    }

    pub fn wait(&self, dur: Duration) {
        let s = self.signal.lock().unwrap_or_else(|p| p.into_inner());
        let (mut s, _) = self.cv.wait_timeout_while(s, dur, |s| !*s).unwrap_or_else(|p| p.into_inner());
        *s = false;
    }
}

fn now_s() -> &'static str {
    "strftime('%Y-%m-%dT%H:%M:%fZ','now')"
}

/// Nach einem Neustart: laufende Läufe wieder einreihen; unterbrochene Schritte werden neu ausgeführt
/// (Datenbankaktionen sind atomar bzw. über `workflow_effects` gegen Doppelanlage geschützt).
pub fn recover(db: &Db) -> AppResult<usize> {
    let c = db.conn();
    c.execute("DELETE FROM workflow_steps WHERE status = 'running'", [])?;
    Ok(c.execute("UPDATE workflow_runs SET status = 'queued' WHERE status = 'running'", [])?)
}

// ----------------------------------------------------------------------------- Läufe anlegen

pub struct StartReq<'a> {
    pub workflow_id: i64,
    pub trigger: &'a str,
    pub ref_type: &'a str,
    pub ref_id: Option<i64>,
    pub payload: Value,
    pub dedup: Option<String>,
    pub depth: i64,
}

/// Legt einen Lauf an (Momentaufnahme des Graphen). `None` = Doppelstart verhindert.
pub fn start_run(conn: &Connection, r: StartReq) -> AppResult<Option<i64>> {
    let (graph_s, name): (String, String) = conn
        .query_row("SELECT graph, name FROM workflows WHERE id = ?1", [r.workflow_id], |x| Ok((x.get(0)?, x.get(1)?)))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Workflow #{}", r.workflow_id)))?;
    let g = graph::parse(&graph_s).map_err(AppError::Validation)?;
    graph::validate(&g).map_err(|e| AppError::Validation(format!("„{name}“ ist ungültig: {}", e.join("; "))))?;
    let recent: i64 = conn.query_row(
        "SELECT COUNT(*) FROM workflow_runs WHERE workflow_id = ?1 AND trigger <> 'manual' AND created_at >= strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 hour')",
        [r.workflow_id],
        |x| x.get(0),
    )?;
    let (status, error) = if r.trigger != "manual" && recent >= MAX_RUNS_PER_HOUR {
        // Nur ein Hinweis-Lauf je Stunde, damit eine Ereignisflut die Historie nicht flutet
        let last_limited: bool = conn
            .query_row("SELECT error LIKE 'Ratenlimit%' FROM workflow_runs WHERE workflow_id = ?1 ORDER BY id DESC LIMIT 1", [r.workflow_id], |x| x.get(0))
            .optional()?
            .unwrap_or(false);
        if last_limited {
            return Ok(None);
        }
        ("cancelled", format!("Ratenlimit: mehr als {MAX_RUNS_PER_HOUR} automatische Läufe in einer Stunde – weitere Ereignisse dieser Stunde werden verworfen"))
    } else if r.depth > MAX_DEPTH {
        ("cancelled", format!("Kaskade zu tief (> {MAX_DEPTH} Workflows nacheinander ausgelöst) – möglicher Kreislauf zwischen Workflows, Lauf nicht gestartet"))
    } else {
        ("queued", String::new())
    };
    let n = conn.execute(
        "INSERT OR IGNORE INTO workflow_runs (workflow_id, status, trigger, ref_type, ref_id, payload, dedup_key, depth, graph, error, finished_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, CASE WHEN ?2 = 'cancelled' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END)",
        params![r.workflow_id, status, r.trigger, r.ref_type, r.ref_id, r.payload.to_string(), r.dedup, r.depth.min(10), graph_s, error],
    )?;
    if n == 0 {
        return Ok(None);
    }
    Ok(Some(conn.last_insert_rowid()))
}

/// Ordnet neue Ereignisse aus der Outbox den aktiven Workflows zu.
pub fn dispatch_events(db: &Db) -> AppResult<usize> {
    let mut conn = db.conn();
    let tx = conn.transaction()?;
    let events: Vec<(i64, String, i64, String, Option<i64>)> = {
        let mut st = tx.prepare("SELECT id, kind, ref_id, payload, origin_run FROM workflow_events WHERE processed = 0 ORDER BY id LIMIT 200")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;
        v
    };
    if events.is_empty() {
        return Ok(0);
    }
    let wfs: Vec<(i64, String, String)> = {
        let mut st = tx.prepare("SELECT id, trigger_kind, graph FROM workflows WHERE enabled = 1")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        v
    };
    let mut started = 0;
    for (eid, kind, ref_id, payload, origin) in &events {
        let payload: Value = serde_json::from_str(payload).unwrap_or(json!({}));
        let (origin_wf, origin_depth): (Option<i64>, i64) = match origin {
            Some(o) => tx.query_row("SELECT workflow_id, depth FROM workflow_runs WHERE id = ?1", [o], |r| Ok((Some(r.get(0)?), r.get(1)?))).optional()?.unwrap_or((None, 0)),
            None => (None, -1),
        };
        for (wid, tk, gs) in wfs.iter().filter(|w| w.1 == format!("trigger.{kind}")) {
            if origin_wf == Some(*wid) {
                continue; // keine Selbstauslösung
            }
            let Ok(g) = graph::parse(gs) else { continue };
            let Some(t) = g.nodes.iter().find(|n| n.kind == *tk) else { continue };
            if !trigger_matches(&tx, t, kind, *ref_id, &payload)? {
                continue;
            }
            let ref_type = match kind.as_str() {
                "application_created" | "status_changed" => "application",
                "job_found" => "job",
                "email_received" => "email",
                _ => "appointment",
            };
            let r = start_run(&tx, StartReq { workflow_id: *wid, trigger: kind, ref_type, ref_id: Some(*ref_id), payload: payload.clone(), dedup: Some(format!("ev:{eid}")), depth: origin_depth + 1 })?;
            started += r.is_some() as usize;
        }
    }
    let max = events.last().map(|e| e.0).unwrap_or(0);
    tx.execute("UPDATE workflow_events SET processed = 1 WHERE processed = 0 AND id <= ?1", [max])?;
    tx.execute("DELETE FROM workflow_events WHERE processed = 1 AND created_at < strftime('%Y-%m-%dT%H:%M:%fZ','now','-30 days')", [])?;
    tx.commit()?;
    Ok(started)
}

fn trigger_matches(conn: &Connection, t: &GNode, kind: &str, ref_id: i64, payload: &Value) -> AppResult<bool> {
    Ok(match kind {
        "job_found" => {
            let score: Option<f64> = conn.query_row("SELECT score FROM jobs WHERE id = ?1", [ref_id], |r| r.get(0)).optional()?.flatten();
            score.unwrap_or(0.0) >= cfg_num(t, "min_score")
        }
        "email_received" => {
            let cat = payload["category"].as_str().unwrap_or("");
            cat != "job_alert" && cfg_list(t, "categories").iter().any(|c| c == cat)
        }
        "appointment_created" => {
            let k = cfg(t, "kind");
            k.is_empty() || payload["kind"].as_str() == Some(k.as_str())
        }
        "status_changed" => {
            let to = cfg_list(t, "to");
            to.is_empty() || to.iter().any(|s| Some(s.as_str()) == payload["to"].as_str())
        }
        _ => true,
    })
}

/// Fällige Zeitpläne starten (einmal je Tag; verpasste Zeitpunkte am selben Tag nachholen).
pub fn check_schedules(db: &Db, now: NaiveDateTime) -> AppResult<usize> {
    let conn = db.conn();
    let wfs: Vec<(i64, String)> = {
        let mut st = conn.prepare("SELECT id, graph FROM workflows WHERE enabled = 1 AND trigger_kind = 'trigger.schedule'")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        v
    };
    let mut n = 0;
    for (id, gs) in wfs {
        let Ok(g) = graph::parse(&gs) else { continue };
        let Some(t) = g.nodes.iter().find(|n| n.kind == "trigger.schedule") else { continue };
        if !schedule_due(t, now) {
            continue;
        }
        let key = format!("schedule:{}", now.date());
        if start_run(&conn, StartReq { workflow_id: id, trigger: "schedule", ref_type: "", ref_id: None, payload: json!({"date": now.date().to_string()}), dedup: Some(key), depth: 0 })?.is_some() {
            n += 1;
        }
    }
    Ok(n)
}

pub fn schedule_due(t: &GNode, now: NaiveDateTime) -> bool {
    let Ok(at) = chrono::NaiveTime::parse_from_str(&cfg(t, "time"), "%H:%M") else { return false };
    let wd = now.weekday().num_days_from_monday();
    let day_ok = match cfg(t, "days").as_str() {
        "daily" => true,
        "weekdays" => wd < 5,
        "mon" => wd == 0,
        "fri" => wd == 4,
        _ => false,
    };
    day_ok && now.time() >= at
}

// ----------------------------------------------------------------------------- Ausführung

#[derive(Default, Clone, Debug)]
pub struct Subject {
    pub application: Option<i64>,
    pub job: Option<i64>,
    pub email: Option<i64>,
    pub appointment: Option<i64>,
}

fn resolve_subject(conn: &Connection, ref_type: &str, ref_id: Option<i64>) -> AppResult<Subject> {
    let mut s = Subject::default();
    let Some(id) = ref_id else { return Ok(s) };
    let app_of = |sql: &str| -> AppResult<Option<i64>> { Ok(conn.query_row(sql, [id], |r| r.get::<_, Option<i64>>(0)).optional()?.flatten()) };
    match ref_type {
        "application" => s.application = Some(id),
        "job" => {
            s.job = Some(id);
            s.application = app_of("SELECT application_id FROM jobs WHERE id = ?1")?;
        }
        "email" => {
            s.email = Some(id);
            s.application = app_of("SELECT application_id FROM emails WHERE id = ?1")?;
        }
        "appointment" => {
            s.appointment = Some(id);
            s.application = app_of("SELECT application_id FROM appointments WHERE id = ?1")?;
        }
        _ => {}
    }
    // Bezug kann inzwischen gelöscht sein
    if let Some(a) = s.application {
        if conn.query_row("SELECT 1 FROM applications WHERE id = ?1", [a], |_| Ok(())).optional()?.is_none() {
            s.application = None;
        }
    }
    Ok(s)
}

struct RunCtx {
    id: i64,
    name: String,
    ref_type: String,
    ref_id: Option<i64>,
    payload: Value,
    subject: Subject,
    /// Ausgaben bereits ausgeführter Knoten in Ausführungsreihenfolge
    outputs: Vec<(String, Value)>,
}

impl RunCtx {
    fn last(&self, key: &str) -> Option<&Value> {
        self.outputs.iter().rev().find_map(|(_, o)| o.get(key).filter(|v| !v.is_null()))
    }
}

pub enum Out {
    Ok(Value, String),
    Wait(Value, Option<i64>, String),
    /// Übersprungen, Folgeknoten laufen weiter
    Skip(String),
    Err(String),
}

fn step_put(conn: &Connection, run: i64, n: &GNode, status: &str, output: &Value, message: &str, ai_job: Option<i64>) -> AppResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO workflow_steps (run_id, node_id, node_type, status, output, message, ai_job_id, finished_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, CASE WHEN ?4 IN ('ok','error','skipped','cancelled') THEN {0} END)
             ON CONFLICT(run_id, node_id) DO UPDATE SET status = excluded.status, output = excluded.output, message = excluded.message,
               ai_job_id = COALESCE(excluded.ai_job_id, ai_job_id), finished_at = excluded.finished_at",
            now_s()
        ),
        params![run, n.id, n.kind, status, output.to_string(), message.chars().take(1000).collect::<String>(), ai_job],
    )?;
    Ok(())
}

fn finish_run(conn: &Connection, run: i64, status: &str, error: &str) -> AppResult<()> {
    conn.execute(
        &format!("UPDATE workflow_runs SET status = ?2, error = ?3, current_node = '', finished_at = {0} WHERE id = ?1 AND status NOT IN ('cancelled')", now_s()),
        params![run, status, error.chars().take(1000).collect::<String>()],
    )?;
    conn.execute(&format!("UPDATE workflows SET last_run_at = {0} WHERE id = (SELECT workflow_id FROM workflow_runs WHERE id = ?1)", now_s()), [run])?;
    Ok(())
}

/// Ergebnis eines Schritts für die Ablaufsteuerung: läuft der Fluss über diesen Knoten weiter (und welcher Zweig)?
fn passes(status: &str, output: &Value, n: &GNode) -> Option<String> {
    match status {
        "ok" => Some(output["_branch"].as_str().unwrap_or("").to_string()),
        "skipped" if output["_pass"] == true => Some(String::new()),
        "error" if n.continue_on_error => Some(String::new()),
        _ => None,
    }
}

/// Führt den nächsten wartenden Lauf so weit wie möglich aus. Rückgabe: bearbeitete Lauf-ID.
pub fn process_next(ctx: &Ctx) -> AppResult<Option<i64>> {
    let id: Option<i64> = ctx.db.conn().query_row("SELECT id FROM workflow_runs WHERE status = 'queued' ORDER BY id LIMIT 1", [], |r| r.get(0)).optional()?;
    let Some(id) = id else { return Ok(None) };
    if let Err(e) = execute(ctx, id) {
        finish_run(&ctx.db.conn(), id, "error", &e.to_string())?;
    }
    Ok(Some(id))
}

/// Wartende Läufe wieder einreihen, deren KI-Auftrag abgeschlossen ist.
pub fn poll_waiting(db: &Db) -> AppResult<usize> {
    Ok(db.conn().execute(
        "UPDATE workflow_runs SET status = 'queued' WHERE status = 'waiting' AND id IN (
           SELECT s.run_id FROM workflow_steps s JOIN ai_jobs j ON j.id = s.ai_job_id
           WHERE s.status = 'waiting' AND j.status IN ('done','error','cancelled'))",
        [],
    )?)
}

pub fn execute(ctx: &Ctx, run_id: i64) -> AppResult<()> {
    let (wf_name, ref_type, ref_id, payload, graph_s): (String, String, Option<i64>, String, String) = ctx.db.conn().query_row(
        "SELECT w.name, r.ref_type, r.ref_id, r.payload, r.graph FROM workflow_runs r JOIN workflows w ON w.id = r.workflow_id WHERE r.id = ?1",
        [run_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    ctx.db.conn().execute(&format!("UPDATE workflow_runs SET status = 'running', started_at = COALESCE(started_at, {0}) WHERE id = ?1", now_s()), [run_id])?;
    let g: Graph = graph::parse(&graph_s).map_err(AppError::Validation)?;
    let checked = graph::validate(&g).map_err(|e| AppError::Validation(e.join("; ")))?;
    let subject = resolve_subject(&ctx.db.conn(), &ref_type, ref_id)?;
    let mut rc = RunCtx { id: run_id, name: wf_name, ref_type, ref_id, payload: serde_json::from_str(&payload).unwrap_or(json!({})), subject, outputs: Vec::new() };
    let steps: HashMap<String, (String, Value, Option<i64>)> = {
        let conn = ctx.db.conn();
        let mut st = conn.prepare("SELECT node_id, status, output, ai_job_id FROM workflow_steps WHERE run_id = ?1")?;
        let v = st
            .query_map([run_id], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(json!({})), r.get(3)?))))?
            .collect::<Result<_, _>>()?;
        v
    };
    let mut state: HashMap<String, (String, Value)> = HashMap::new();
    for &i in &checked.order {
        let n = &g.nodes[i];
        // Abbruch durch Nutzer?
        let status: String = ctx.db.conn().query_row("SELECT status FROM workflow_runs WHERE id = ?1", [run_id], |r| r.get(0))?;
        if status == "cancelled" {
            return Ok(());
        }
        let t = catalog::node(&n.kind).ok_or_else(|| AppError::Internal("Unbekannter Knoten".into()))?;
        let mut existing = steps.get(&n.id).cloned();
        // Wartender Schritt: KI-Ergebnis übernehmen oder weiter warten
        if let Some((st, out, job)) = &existing {
            if st == "waiting" {
                match job.map(|j| ai_result(ctx, &rc, n, j, out)).transpose()? {
                    Some(Some((status, out, msg))) => {
                        step_put(&ctx.db.conn(), run_id, n, &status, &out, &msg, None)?;
                        existing = Some((status, out, *job));
                    }
                    _ => {
                        ctx.db.conn().execute("UPDATE workflow_runs SET status = 'waiting', current_node = ?2 WHERE id = ?1 AND status = 'running'", params![run_id, n.id])?;
                        return Ok(());
                    }
                }
            }
        }
        if let Some((st, out, _)) = existing {
            if st == "error" && !n.continue_on_error {
                finish_run(&ctx.db.conn(), run_id, "error", out["_error"].as_str().unwrap_or("Schritt fehlgeschlagen"))?;
                return Ok(());
            }
            if st == "cancelled" {
                return Ok(());
            }
            if passes(&st, &out, n).is_some() && st == "ok" {
                absorb(&mut rc, &n.id, &out);
            }
            state.insert(n.id.clone(), (st, out));
            continue;
        }
        // Aktiv, wenn mindestens eine eingehende Verbindung durchlässt (Auslöser immer)
        let active = t.category == "trigger"
            || g.incoming(&n.id).any(|e| {
                state.get(&e.source).and_then(|(st, out)| g.node(&e.source).and_then(|src| passes(st, out, src))).is_some_and(|b| b == e.branch)
            });
        if !active {
            let out = json!({});
            step_put(&ctx.db.conn(), run_id, n, "skipped", &out, "Zweig nicht gewählt", None)?;
            state.insert(n.id.clone(), ("skipped".into(), out));
            continue;
        }
        ctx.db.conn().execute("UPDATE workflow_runs SET current_node = ?2 WHERE id = ?1", params![run_id, n.id])?;
        let result = if let Some(p) = t.phase {
            Out::Skip(format!("{} ist für Phase {p} geplant – übersprungen", t.name))
        } else {
            match needs_ok(&rc, t.needs) {
                Err(e) => Out::Err(e),
                Ok(()) => {
                    let before: i64 = ctx.db.conn().query_row("SELECT COALESCE(MAX(id), 0) FROM workflow_events", [], |r| r.get(0))?;
                    let r = exec(ctx, &mut rc, n).unwrap_or_else(|e| Out::Err(e.to_string()));
                    // Ereignisse aus dieser Aktion dem Lauf zuordnen (Kaskadentiefe, keine Selbstauslösung).
                    // Abgerufene E-Mails sind echte externe Ereignisse und werden nicht zugeordnet.
                    if n.kind != "integration.mail_sync" {
                        ctx.db.conn().execute("UPDATE workflow_events SET origin_run = ?1 WHERE id > ?2 AND origin_run IS NULL", params![run_id, before])?;
                    }
                    r
                }
            }
        };
        let conn = ctx.db.conn();
        match result {
            Out::Ok(out, msg) => {
                step_put(&conn, run_id, n, "ok", &out, &msg, None)?;
                drop(conn);
                absorb(&mut rc, &n.id, &out);
                state.insert(n.id.clone(), ("ok".into(), out));
            }
            Out::Skip(msg) => {
                let out = json!({"_pass": true});
                step_put(&conn, run_id, n, "skipped", &out, &msg, None)?;
                state.insert(n.id.clone(), ("skipped".into(), out));
            }
            Out::Wait(out, job, msg) => {
                step_put(&conn, run_id, n, "waiting", &out, &msg, job)?;
                conn.execute("UPDATE workflow_runs SET status = 'waiting' WHERE id = ?1 AND status = 'running'", [run_id])?;
                return Ok(());
            }
            Out::Err(msg) => {
                let out = json!({"_error": msg});
                step_put(&conn, run_id, n, "error", &out, &msg, None)?;
                if !n.continue_on_error {
                    finish_run(&conn, run_id, "error", &format!("{}: {msg}", if n.label.is_empty() { t.name } else { &n.label }))?;
                    return Ok(());
                }
                state.insert(n.id.clone(), ("error".into(), out));
            }
        }
    }
    finish_run(&ctx.db.conn(), run_id, "ok", "")?;
    Ok(())
}

fn absorb(rc: &mut RunCtx, node_id: &str, out: &Value) {
    if let Some(a) = out["application_id"].as_i64() {
        rc.subject.application.get_or_insert(a);
    }
    rc.outputs.push((node_id.to_string(), out.clone()));
}

fn needs_ok(rc: &RunCtx, needs: &str) -> Result<(), String> {
    if needs.is_empty() {
        return Ok(());
    }
    let s = &rc.subject;
    let ok = needs.split('|').any(|n| match n {
        "application" => s.application.is_some(),
        "job" => s.job.is_some(),
        "email" => s.email.is_some(),
        "appointment" => s.appointment.is_some(),
        _ => false,
    });
    if ok {
        return Ok(());
    }
    let label = needs.split('|').map(|n| match n {
        "application" => "Bewerbung",
        "job" => "Stellenanzeige",
        "email" => "E-Mail",
        _ => "Termin",
    });
    Err(format!("Kein Bezug: benötigt {}", label.collect::<Vec<_>>().join(" oder ")))
}

// ----------------------------------------------------------------------------- Variablen & Bedingungen

fn local_now() -> NaiveDateTime {
    Local::now().naive_local()
}

fn vars(conn: &Connection, rc: &RunCtx) -> AppResult<HashMap<String, String>> {
    let mut v = HashMap::new();
    v.insert("date".into(), local_now().format("%d.%m.%Y").to_string());
    if let Some(a) = rc.subject.application {
        if let Some((pos, comp, status, score)) = conn
            .query_row("SELECT a.position, c.name, a.status, a.match_score FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1", [a], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<f64>>(3)?))
            })
            .optional()?
        {
            v.insert("position".into(), pos);
            v.insert("company".into(), comp);
            v.insert("status".into(), catalog::STATUSES.iter().find(|s| s.0 == status).map(|s| s.1.to_string()).unwrap_or(status));
            if let Some(s) = score {
                v.insert("score".into(), format!("{s:.0}"));
            }
        }
    }
    if let Some(j) = rc.subject.job {
        if let Some((t, c, s)) = conn.query_row("SELECT title, company, score FROM jobs WHERE id = ?1", [j], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<f64>>(2)?))).optional()? {
            v.entry("position".into()).or_insert_with(|| t.clone());
            v.entry("company".into()).or_insert_with(|| c.clone());
            v.insert("job.title".into(), t);
            v.insert("job.company".into(), c);
            if let Some(s) = s {
                v.entry("score".into()).or_insert(format!("{s:.0}"));
            }
        }
    }
    if let Some(e) = rc.subject.email {
        if let Some(s) = conn.query_row("SELECT subject FROM emails WHERE id = ?1", [e], |r| r.get::<_, String>(0)).optional()? {
            v.insert("email.subject".into(), s);
        }
    }
    if let Some(a) = rc.subject.appointment {
        if let Some((t, s)) = conn.query_row("SELECT title, starts_at FROM appointments WHERE id = ?1", [a], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()? {
            v.insert("appointment.title".into(), t);
            v.insert("appointment.start".into(), crate::calendar::parse_local(&s).map(|d| d.format("%d.%m.%Y %H:%M").to_string()).unwrap_or(s));
        }
    }
    if let Some(s) = rc.last("score").and_then(Value::as_f64) {
        v.insert("score".into(), format!("{s:.0}"));
    }
    for (id, out) in &rc.outputs {
        if let Some(o) = out.as_object() {
            for (k, x) in o.iter().filter(|(k, _)| !k.starts_with('_')) {
                let s = match x {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    _ => continue,
                };
                v.insert(format!("{id}.{k}"), s);
            }
        }
    }
    Ok(v)
}

pub fn render(tpl: &str, vars: &HashMap<String, String>) -> String {
    let re = regex::Regex::new(r"\{\{\s*([A-Za-z0-9_.\-]+)\s*\}\}").unwrap();
    re.replace_all(tpl, |c: &regex::Captures| vars.get(&c[1]).cloned().unwrap_or_default()).trim().to_string()
}

fn cond_value(conn: &Connection, rc: &RunCtx, field: &str) -> AppResult<Option<String>> {
    let s = &rc.subject;
    let q = |sql: &str, id: Option<i64>| -> AppResult<Option<String>> {
        let Some(id) = id else { return Ok(None) };
        Ok(conn.query_row(sql, [id], |r| r.get::<_, Option<rusqlite::types::Value>>(0)).optional()?.flatten().and_then(|v| match v {
            rusqlite::types::Value::Integer(i) => Some(i.to_string()),
            rusqlite::types::Value::Real(f) => Some(f.to_string()),
            rusqlite::types::Value::Text(t) => Some(t),
            _ => None,
        }))
    };
    Ok(match field {
        "score" => match rc.last("score").and_then(Value::as_f64) {
            Some(x) => Some(x.to_string()),
            None => q("SELECT match_score FROM applications WHERE id = ?1", s.application)?.or(q("SELECT score FROM jobs WHERE id = ?1", s.job)?),
        },
        "has_application" => Some(s.application.is_some().to_string()),
        "application.status" => q("SELECT status FROM applications WHERE id = ?1", s.application)?,
        "application.priority" => q("SELECT priority FROM applications WHERE id = ?1", s.application)?,
        "email.category" => q("SELECT category FROM emails WHERE id = ?1", s.email)?,
        "email.confidence" => q("SELECT ROUND(confidence * 100) FROM emails WHERE id = ?1", s.email)?,
        "job.score" => q("SELECT score FROM jobs WHERE id = ?1", s.job)?,
        "appointment.kind" => q("SELECT kind FROM appointments WHERE id = ?1", s.appointment)?,
        "ai.fit" => rc.last("fit").and_then(Value::as_f64).map(|x| x.to_string()),
        "qa.issues" => rc.last("issues_count").and_then(Value::as_i64).map(|x| x.to_string()),
        _ => None,
    })
}

pub fn compare(actual: &str, op: &str, expected: &str) -> bool {
    let num = |s: &str| s.trim().replace(',', ".").parse::<f64>().ok();
    match op {
        ">=" | "<=" | ">" | "<" => match (num(actual), num(expected)) {
            (Some(a), Some(b)) => match op {
                ">=" => a >= b,
                "<=" => a <= b,
                ">" => a > b,
                _ => a < b,
            },
            _ => false,
        },
        "==" | "!=" => {
            let eq = match (num(actual), num(expected)) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                _ => {
                    let norm = |s: &str| match s.trim().to_lowercase().as_str() {
                        "ja" | "wahr" => "true".to_string(),
                        "nein" | "falsch" => "false".to_string(),
                        x => x.to_string(),
                    };
                    norm(actual) == norm(expected)
                }
            };
            eq == (op == "==")
        }
        "in" => expected.split(',').any(|e| e.trim().eq_ignore_ascii_case(actual.trim())),
        _ => false,
    }
}

// ----------------------------------------------------------------------------- Knoten

fn effect(conn: &Connection, run: i64, node: &str, entity: &str) -> AppResult<Option<i64>> {
    Ok(conn.query_row("SELECT entity_id FROM workflow_effects WHERE run_id = ?1 AND node_id = ?2 AND entity = ?3", params![run, node, entity], |r| r.get(0)).optional()?)
}

fn effect_put(conn: &Connection, run: i64, node: &str, entity: &str, id: i64) -> AppResult<()> {
    conn.execute("INSERT INTO workflow_effects (run_id, node_id, entity, entity_id) VALUES (?1, ?2, ?3, ?4)", params![run, node, entity, id])?;
    Ok(())
}

fn subject_aj(rc: &RunCtx) -> (&'static str, i64) {
    match (rc.subject.application, rc.subject.job) {
        (Some(a), _) => ("application", a),
        (None, Some(j)) => ("job", j),
        _ => ("", 0),
    }
}

fn job_text(conn: &Connection, t: &str, id: i64) -> AppResult<String> {
    Ok(if t == "application" {
        conn.query_row("SELECT job_description FROM applications WHERE id = ?1", [id], |r| r.get::<_, String>(0))?
    } else {
        let (d, ta, rq): (String, String, String) = conn.query_row("SELECT description, tasks, requirements FROM jobs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if d.trim().is_empty() {
            format!("{ta}\n\n{rq}")
        } else {
            d
        }
    })
}

fn enqueue(ctx: &Ctx, agent: &str, input: Value, ref_type: &str, ref_id: i64) -> AppResult<Value> {
    ctx.ai.enqueue(ctx.db, EnqueueRequest { agent: agent.into(), input, priority: 2, ref_type: ref_type.into(), ref_id: Some(ref_id), fresh: false })
}

/// Abgeschlossenen KI-Auftrag übernehmen: `Some((status, output, message))` oder `None` (wartet noch).
fn ai_result(ctx: &Ctx, rc: &RunCtx, n: &GNode, job_id: i64, partial: &Value) -> AppResult<Option<(String, Value, String)>> {
    let job = queue::get(ctx.db, job_id)?;
    match job["status"].as_str().unwrap_or("") {
        "done" => {
            let mut out = partial.clone();
            out["ai_job"] = json!(job_id);
            let msg = match n.kind.as_str() {
                "agent.profile_matching" => {
                    let (t, id) = subject_aj(rc);
                    let latest = crate::matching::latest(&ctx.db.conn(), t, id)?.unwrap_or(Value::Null);
                    out["score"] = latest["hybrid_score"].clone();
                    out["rule_score"] = latest["rule_score"].clone();
                    out["ai_score"] = latest["ai_score"].clone();
                    out["fit"] = job["output"]["overall"].clone();
                    format!("Hybrid-Score {}", out["score"].as_f64().map(|s| format!("{s:.0}")).unwrap_or("–".into()))
                }
                "agent.job_analysis" => {
                    out["analysis"] = job["output"].clone();
                    format!("{} Muss-, {} Kann-Anforderungen erkannt", job["output"]["must_have"].as_array().map_or(0, Vec::len), job["output"]["nice_to_have"].as_array().map_or(0, Vec::len))
                }
                "agent.cover_letter" => {
                    out["proposal"] = job["output"].clone();
                    let n = job["output"]["paragraphs"].as_array().map_or(0, Vec::len);
                    let removed = job["output"]["_removed"].as_array().map_or(0, Vec::len);
                    format!("Anschreiben-Entwurf: {n} Absätze{} – Einfügen nur im Document Studio (KI-Panel)", if removed > 0 { format!(", {removed} unbelegte Sätze entfernt") } else { String::new() })
                }
                _ => {
                    out["proposal"] = job["output"].clone();
                    "Vorschlag liegt vor (nicht übernommen – im Workflow Center prüfen)".into()
                }
            };
            Ok(Some(("ok".into(), out, format!("{msg}{}", if job["cached"] == true { " · aus Cache" } else { "" }))))
        }
        "error" | "cancelled" => {
            let e = format!("KI-Auftrag #{job_id} {}: {}", if job["status"] == "error" { "fehlgeschlagen" } else { "abgebrochen" }, job["error"].as_str().unwrap_or(""));
            Ok(Some(("error".into(), json!({"_error": e, "ai_job": job_id}), e)))
        }
        _ => Ok(None),
    }
}

fn ai_wait(ctx: &Ctx, rc: &RunCtx, n: &GNode, job: Value, partial: Value) -> AppResult<Out> {
    let jid = job["id"].as_i64().unwrap_or(0);
    if job["status"] == "done" {
        if let Some((st, out, msg)) = ai_result(ctx, rc, n, jid, &partial)? {
            return Ok(if st == "ok" { Out::Ok(out, msg) } else { Out::Err(msg) });
        }
    }
    Ok(Out::Wait(partial, Some(jid), format!("Wartet auf lokale KI (Auftrag #{jid}, sequenziell)")))
}

fn exec(ctx: &Ctx, rc: &mut RunCtx, n: &GNode) -> AppResult<Out> {
    let run = rc.id;
    match n.kind.as_str() {
        k if k.starts_with("trigger.") => Ok(Out::Ok(json!({"ref_type": rc.ref_type, "ref_id": rc.ref_id, "event": rc.payload}), "ausgelöst".into())),

        "condition.compare" => {
            let (field, op, val) = (cfg(n, "field"), cfg(n, "op"), cfg(n, "value"));
            let actual = cond_value(&ctx.db.conn(), rc, &field)?;
            let label = catalog::CONDITION_FIELDS.iter().find(|f| f.0 == field).map(|f| f.1).unwrap_or(&field);
            let (res, msg) = match &actual {
                Some(a) => {
                    let r = compare(a, &op, &val);
                    (r, format!("{label}: {a} {op} {val} → {}", if r { "ja" } else { "nein" }))
                }
                None => (false, format!("{label}: kein Wert vorhanden → nein")),
            };
            Ok(Out::Ok(json!({"_branch": res.to_string(), "value": actual}), msg))
        }

        "data.text" => {
            let text = render(&cfg(n, "template"), &vars(&ctx.db.conn(), rc)?);
            Ok(Out::Ok(json!({"text": text}), format!("{} Zeichen", text.chars().count())))
        }

        "data.take_over_job" => {
            let job = rc.subject.job.unwrap_or_default();
            let mut conn = ctx.db.conn();
            let r = crate::commands::discovery::take_over_job(&mut conn, job, None)?;
            let app = r["application_id"].as_i64().unwrap_or_default();
            if r["existing"] == false && effect(&conn, run, &n.id, "application")?.is_none() {
                effect_put(&conn, run, &n.id, "application", app)?;
            }
            rc.subject.application = Some(app);
            Ok(Out::Ok(json!({"application_id": app, "existing": r["existing"]}), if r["existing"] == true { format!("Bewerbung #{app} vorhanden") } else { format!("Bewerbung #{app} angelegt (Entwurf)") }))
        }

        "approval.manual" => {
            let msg = render(&cfg(n, "message"), &vars(&ctx.db.conn(), rc)?);
            Ok(Out::Wait(json!({"message": msg}), None, format!("Wartet auf Freigabe: {msg}")))
        }

        "agent.job_analysis" => {
            let (t, id) = subject_aj(rc);
            let text = job_text(&ctx.db.conn(), t, id)?;
            if text.trim().chars().count() < 40 {
                return Ok(Out::Err("Kein Anzeigentext hinterlegt – Analyse nicht möglich".into()));
            }
            let job = enqueue(ctx, "job_analyst", json!({"text": text}), t, id)?;
            ai_wait(ctx, rc, n, job, json!({}))
        }

        "agent.profile_matching" => {
            let (t, id) = subject_aj(rc);
            let (stored, input) = {
                let mut conn = ctx.db.conn();
                let s = crate::matching::analyze_subject(&mut conn, t, id)?;
                let input = crate::matching::ai_input(&conn, &s)?;
                (s, input)
            };
            let job = enqueue(ctx, "profile_matcher", input, t, id)?;
            let jid = job["id"].as_i64().unwrap_or(0);
            crate::matching::link_ai_job(&ctx.db.conn(), stored.id, jid)?;
            if job["status"] == "done" {
                let _ = crate::matching::apply_ai(&mut ctx.db.conn(), jid, &job["output"]);
            }
            ai_wait(ctx, rc, n, job, json!({"rule_score": stored.report.score}))
        }

        "agent.research" => {
            let app = rc.subject.application.unwrap_or_default();
            let company: i64 = ctx.db.conn().query_row("SELECT company_id FROM applications WHERE id = ?1", [app], |r| r.get(0))?;
            let recent: Option<(i64, String)> = ctx
                .db
                .conn()
                .query_row(
                    "SELECT id, created_at FROM company_research WHERE company_id = ?1 AND created_at >= strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 day') ORDER BY id DESC LIMIT 1",
                    [company],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let r = match recent {
                Some((id, _)) => crate::interview::research::get(&ctx.db.conn(), id)?,
                None => crate::interview::research::run(ctx.db, company, cfg(n, "sources") != "web")?,
            };
            let quotes: usize = r["sections"].as_object().map(|o| o.values().filter_map(|v| v.as_array()).map(|a| a.len()).sum()).unwrap_or(0);
            let ok_sources = r["sources"].as_array().map(|a| a.iter().filter(|s| s["status"] == "ok").count()).unwrap_or(0);
            let msg = match (recent.is_some(), r["status"].as_str()) {
                (true, _) => format!("Recherche vom {} wiederverwendet: {quotes} belegte Zitate", r["created_at"].as_str().unwrap_or("").get(..10).unwrap_or("")),
                (false, Some("error")) => "Keine verwertbare Quelle erreichbar – Protokoll im Interview Center".to_string(),
                _ => format!("{ok_sources} Quelle(n), {quotes} belegte Zitate"),
            };
            Ok(Out::Ok(json!({"research_id": r["id"], "quotes": quotes, "status": r["status"]}), msg))
        }

        "agent.interview_questions" => {
            let app = rc.subject.application.unwrap_or_default();
            let lang = if cfg(n, "language") == "en" { "en" } else { "de" };
            let r = crate::interview::questions::regenerate(&mut ctx.db.conn(), app, lang)?;
            Ok(Out::Ok(r.clone(), format!("{} neu, {} insgesamt (bearbeitete Fragen bleiben erhalten)", r["added"], r["total"])))
        }

        "agent.self_presentation" => {
            let app = rc.subject.application.unwrap_or_default();
            let conn = ctx.db.conn();
            let prep = crate::interview::questions::prep_get(&conn, app)?;
            if prep["pitch"].as_str().is_some_and(|p| !p.trim().is_empty()) {
                return Ok(Out::Ok(json!({"created": false}), "Selbstpräsentation bereits vorhanden – unverändert".into()));
            }
            let d = &prep["draft"];
            let saved = crate::interview::questions::prep_save(
                &conn,
                app,
                &json!({"pitch": d["pitch"], "pitch_en": if prep["pitch_en"].as_str().unwrap_or("").is_empty() { d["pitch_en"].clone() } else { prep["pitch_en"].clone() },
                    "motivation": if prep["motivation"].as_str().unwrap_or("").is_empty() { d["motivation"].clone() } else { prep["motivation"].clone() }, "notes": prep["notes"]}),
            )?;
            let placeholders = d["pitch"].as_str().unwrap_or("").matches("[Platzhalter").count();
            Ok(Out::Ok(json!({"created": true, "seconds": saved["seconds"]["pitch"], "placeholders": placeholders}), format!("Entwurf angelegt (ca. {} s Sprechzeit, {placeholders} Platzhalter zu füllen)", saved["seconds"]["pitch"])))
        }

        "agent.cover_letter" => {
            let app = rc.subject.application.unwrap_or_default();
            let lang = if cfg(n, "language") == "en" { "en" } else { "de" };
            let input = match crate::ai::letter::build_input(&ctx.db.conn(), app, lang) {
                Ok(i) => i,
                Err(e) => return Ok(Out::Err(e.to_string())),
            };
            let job = enqueue(ctx, "cover_letter", input, "application", app)?;
            ai_wait(ctx, rc, n, job, json!({}))
        }

        "agent.email_reply" => {
            let email = rc.subject.email.unwrap_or_default();
            let draft_id = rc.last("draft_id").and_then(Value::as_i64).or(ctx
                .db
                .conn()
                .query_row("SELECT id FROM email_drafts WHERE reply_to_email_id = ?1 AND status = 'draft' ORDER BY id DESC LIMIT 1", [email], |r| r.get(0))
                .optional()?);
            let Some(draft_id) = draft_id else { return Ok(Out::Err("Kein Antwortentwurf vorhanden – zuerst „Antwortentwurf“ ausführen".into())) };
            let input = {
                let conn = ctx.db.conn();
                let (body, from_name, subj, ebody): (String, String, String, String) = conn.query_row(
                    "SELECT d.body, e.from_name, e.subject, e.body FROM email_drafts d JOIN emails e ON e.id = ?2 WHERE d.id = ?1",
                    params![draft_id, email],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?;
                let position = vars(&conn, rc)?.get("position").cloned().unwrap_or_default();
                let intent = rc.last("intent").and_then(Value::as_str).unwrap_or("reply").to_string();
                json!({"intent": intent, "language": rc.last("language").and_then(Value::as_str).unwrap_or("de"), "sender_name": from_name, "position": position,
                    "draft": body, "email_subject": subj, "email_body": ebody.chars().take(4000).collect::<String>()})
            };
            let job = enqueue(ctx, "email", input, "", email)?;
            ai_wait(ctx, rc, n, job, json!({"draft_id": draft_id}))
        }

        "action.match_rules" => {
            let (t, id) = subject_aj(rc);
            let s = crate::matching::analyze_subject(&mut ctx.db.conn(), t, id)?;
            let score = s.report.score;
            Ok(Out::Ok(json!({"score": score, "report_id": s.id, "requirements": s.report.requirements.len()}), match score {
                Some(x) => format!("Score {x:.0} (regelbasiert, {} Anforderungen)", s.report.requirements.len()),
                None => "Kein Score berechenbar (keine Anforderungen erkannt)".into(),
            }))
        }

        "action.classify_email" => {
            let id = rc.subject.email.unwrap_or_default();
            let conn = ctx.db.conn();
            let (from, subj, body, cat, src): (String, String, String, String, String) =
                conn.query_row("SELECT from_addr, subject, body, category, category_source FROM emails WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
            if src == "manual" {
                return Ok(Out::Ok(json!({"category": cat, "manual": true}), format!("Kategorie manuell gesetzt: {cat}")));
            }
            let c = crate::inbox::classify::classify(&from, &subj, &body);
            if c.category != cat {
                conn.execute("UPDATE emails SET category = ?2, confidence = ?3, reasons = ?4 WHERE id = ?1", params![id, c.category, c.confidence, serde_json::to_string(&c.reasons)?])?;
            }
            let label = catalog::MAIL_CATEGORIES.iter().find(|m| m.0 == c.category).map(|m| m.1).unwrap_or(&c.category);
            Ok(Out::Ok(json!({"category": c.category, "confidence": c.confidence, "reasons": c.reasons}), format!("{label} ({:.0} %)", c.confidence * 100.0)))
        }

        "action.draft_reply" => {
            let mut conn = ctx.db.conn();
            if let Some(d) = effect(&conn, run, &n.id, "email_draft")? {
                return Ok(Out::Ok(json!({"draft_id": d}), format!("Entwurf #{d} bereits angelegt")));
            }
            let email = rc.subject.email;
            let mut intent = cfg(n, "intent");
            if intent == "auto" {
                let cat: String = match email {
                    Some(e) => conn.query_row("SELECT category FROM emails WHERE id = ?1", [e], |r| r.get(0))?,
                    None => String::new(),
                };
                intent = match (email, cat.as_str()) {
                    (None, _) => "followup",
                    (_, "invitation") => "accept",
                    (_, "rejection") => "thanks",
                    (_, "confirmation") => return Ok(Out::Skip("Eingangsbestätigung – keine Antwort nötig".into())),
                    _ => "reply",
                }
                .into();
            }
            let tpl = crate::inbox::template(&conn, email, rc.subject.application, &intent)?;
            let s = |k: &str| tpl[k].as_str().unwrap_or("").to_string();
            let tx = conn.transaction()?;
            let d = crate::inbox::draft_create(&tx, email, tpl["application_id"].as_i64().or(rc.subject.application), &s("to"), &s("subject"), &s("body"))?;
            let did = d["id"].as_i64().unwrap_or_default();
            effect_put(&tx, run, &n.id, "email_draft", did)?;
            tx.commit()?;
            Ok(Out::Ok(json!({"draft_id": did, "intent": intent, "language": s("language")}), format!("Entwurf #{did} angelegt – Versand nur nach Freigabe in der Inbox")))
        }

        "action.set_status" => {
            let app = rc.subject.application.unwrap_or_default();
            let status = cfg(n, "status");
            let before: String = ctx.db.conn().query_row("SELECT status FROM applications WHERE id = ?1", [app], |r| r.get(0))?;
            crate::db::applications::move_to(&mut ctx.db.conn(), app, &status, &[], &format!("Workflow „{}“", rc.name), "workflow")?;
            let label = |k: &str| catalog::STATUSES.iter().find(|s| s.0 == k).map(|s| s.1).unwrap_or("?").to_string();
            Ok(Out::Ok(json!({"from": before, "to": status}), if before == status { format!("Status war bereits „{}“", label(&status)) } else { format!("{} → {}", label(&before), label(&status)) }))
        }

        "action.create_task" => {
            let mut conn = ctx.db.conn();
            if let Some(id) = effect(&conn, run, &n.id, "task")? {
                return Ok(Out::Ok(json!({"task_id": id}), format!("Aufgabe #{id} bereits angelegt")));
            }
            let title: String = render(&cfg(n, "title"), &vars(&conn, rc)?).chars().take(200).collect();
            if title.is_empty() {
                return Ok(Out::Err("Titel ist leer".into()));
            }
            let base = base_date(&conn, rc)?.date();
            let due = base + CDuration::days(cfg_num(n, "due_days") as i64);
            let prio = cfg(n, "priority").parse::<i64>().unwrap_or(2).clamp(1, 3);
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO tasks (application_id, title, description, due_on, priority) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![rc.subject.application, title, format!("Angelegt von Workflow „{}“ (Lauf #{run})", rc.name), due.to_string(), prio],
            )?;
            let id = tx.last_insert_rowid();
            effect_put(&tx, run, &n.id, "task", id)?;
            tx.commit()?;
            Ok(Out::Ok(json!({"task_id": id, "title": title, "due_on": due.to_string()}), format!("Aufgabe „{title}“ fällig {}", due.format("%d.%m.%Y"))))
        }

        "action.create_appointment" => {
            let mut conn = ctx.db.conn();
            if let Some(id) = effect(&conn, run, &n.id, "appointment")? {
                return Ok(Out::Ok(json!({"appointment_id": id}), format!("Termin #{id} bereits angelegt")));
            }
            let title: String = render(&cfg(n, "title"), &vars(&conn, rc)?).chars().take(200).collect();
            let start = base_date(&conn, rc)? + CDuration::minutes((cfg_num(n, "offset_hours") * 60.0) as i64);
            let start = start.with_second(0).unwrap_or(start);
            let end = start + CDuration::minutes(cfg_num(n, "duration_minutes").max(5.0) as i64);
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO appointments (application_id, title, kind, starts_at, ends_at, notes, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'local')",
                params![rc.subject.application, title, cfg(n, "kind"), crate::calendar::fmt_local(start), crate::calendar::fmt_local(end), format!("Angelegt von Workflow „{}“", rc.name)],
            )?;
            let id = tx.last_insert_rowid();
            effect_put(&tx, run, &n.id, "appointment", id)?;
            tx.commit()?;
            let conflicts = crate::calendar::conflicts(&conn, &crate::calendar::fmt_local(start), Some(&crate::calendar::fmt_local(end)), None, Some(id))?;
            Ok(Out::Ok(
                json!({"appointment_id": id, "starts_at": crate::calendar::fmt_local(start), "conflicts": conflicts.len()}),
                format!("Termin „{title}“ am {}{}", start.format("%d.%m.%Y %H:%M"), if conflicts.is_empty() { String::new() } else { format!(" – überschneidet {} Termin(e)", conflicts.len()) }),
            ))
        }

        "action.generate_document" => generate_document(&mut ctx.db.conn(), rc, n),
        "action.tailor_documents" => tailor_documents(&mut ctx.db.conn(), rc.subject.application.unwrap_or_default()),
        "action.qa_documents" => qa_documents(&ctx.db.conn(), rc.subject.application.unwrap_or_default()),
        "action.compile_pdf" => compile_pdf(ctx, rc.subject.application.unwrap_or_default()),
        "action.report" => report(&ctx.db.conn()),

        "integration.mail_sync" => {
            let (google, any): (bool, bool) = ctx.db.conn().query_row(
                "SELECT EXISTS(SELECT 1 FROM mail_accounts WHERE provider = 'google'), EXISTS(SELECT 1 FROM mail_accounts)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if !any {
                return Ok(Out::Skip("Kein E-Mail-Konto verbunden – übersprungen".into()));
            }
            let (mut new, mut fetched, mut errors) = (0usize, 0usize, Vec::<String>::new());
            if google {
                match crate::inbox::sync_gmail(ctx.google, ctx.db, "auto") {
                    Ok(s) => {
                        new += s.new;
                        fetched += s.fetched;
                    }
                    Err(e) => errors.push(format!("Gmail: {e}")),
                }
            }
            match ctx.mail.sync_all(ctx.db, "auto") {
                Ok(Some(s)) => {
                    new += s.new;
                    fetched += s.fetched;
                    errors.extend(s.errors);
                }
                Ok(None) => {}
                Err(e) => errors.push(e.to_string()),
            }
            if fetched == 0 && !errors.is_empty() {
                return Ok(Out::Err(errors.join(" · ")));
            }
            Ok(Out::Ok(json!({"new": new, "fetched": fetched, "errors": errors}), format!("{new} neue E-Mail(s){}", if errors.is_empty() { String::new() } else { format!(" · Fehler: {}", errors.join("; ")) })))
        }

        "integration.calendar_sync" => {
            let acc: Option<(i64, String)> = ctx.db.conn().query_row("SELECT id, email FROM mail_accounts WHERE provider = 'google' ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            let Some((aid, email)) = acc else { return Ok(Out::Skip("Kein Google-Konto verbunden – übersprungen".into())) };
            let Ok(_lock) = ctx.google.sync_lock.try_lock() else { return Ok(Out::Err("Ein Kalenderabgleich läuft bereits".into())) };
            let r = crate::inbox::run_start(&ctx.db.conn(), Some(aid), "calendar", "auto")?;
            match crate::google::calendar::sync(ctx.google, &email, ctx.db, 60) {
                Ok(s) => {
                    crate::inbox::run_finish(&ctx.db.conn(), r, true, s.pulled + s.pushed, s.pushed, &format!("{} hochgeladen, {} übernommen (Workflow)", s.pushed, s.pulled))?;
                    Ok(Out::Ok(json!({"pushed": s.pushed, "pulled": s.pulled}), format!("{} hochgeladen, {} übernommen", s.pushed, s.pulled)))
                }
                Err(e) => {
                    crate::inbox::run_finish(&ctx.db.conn(), r, false, 0, 0, &e.to_string())?;
                    Ok(Out::Err(e.to_string()))
                }
            }
        }

        other => Ok(Out::Err(format!("Knotentyp {other} ist nicht ausführbar"))),
    }
}

/// Bezugszeitpunkt: Beginn des auslösenden Termins, sonst jetzt (lokal).
fn base_date(conn: &Connection, rc: &RunCtx) -> AppResult<NaiveDateTime> {
    if let Some(a) = rc.subject.appointment {
        if let Some(s) = conn.query_row("SELECT starts_at FROM appointments WHERE id = ?1", [a], |r| r.get::<_, String>(0)).optional()? {
            if let Some(t) = crate::calendar::parse_local(&s) {
                return Ok(t);
            }
        }
    }
    Ok(local_now())
}

fn generate_document(conn: &mut Connection, rc: &RunCtx, n: &GNode) -> AppResult<Out> {
    let app = rc.subject.application.unwrap_or_default();
    let kind = cfg(n, "kind");
    let kind_label = catalog::NODES.iter().find(|x| x.key == "action.generate_document").and_then(|t| t.fields[0].options.iter().find(|o| o.0 == kind)).map(|o| o.1).unwrap_or("Dokument");
    let tx = conn.transaction()?;
    let out = match crate::tailor::copy_from_master(&tx, app, &kind, kind_label)? {
        crate::tailor::Copy::Existing(id) => Out::Ok(json!({"document_id": id, "existing": true}), format!("{kind_label} #{id} für diese Bewerbung vorhanden")),
        crate::tailor::Copy::NoMaster => Out::Err(format!("Kein Master-{kind_label} vorhanden – im Document Studio ein Dokument als Master markieren")),
        crate::tailor::Copy::Created(id) => {
            effect_put(&tx, rc.id, &n.id, "document", id)?;
            let company: String = tx.query_row("SELECT c.name FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1", [app], |r| r.get(0))?;
            Out::Ok(json!({"document_id": id, "existing": false}), format!("{kind_label} „{kind_label} – {company}“ aus Master erstellt"))
        }
    };
    tx.commit()?;
    Ok(out)
}

/// Passt alle noch unbearbeiteten Unterlagen der Bewerbung an die Anzeige an (nur vorausgewählte Änderungen).
fn tailor_documents(conn: &mut Connection, app: i64) -> AppResult<Out> {
    let docs: Vec<(i64, String)> = {
        let mut st = conn.prepare("SELECT id, title FROM documents WHERE application_id = ?1 ORDER BY id")?;
        let v = st.query_map([app], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        v
    };
    if docs.is_empty() {
        return Ok(Out::Skip("Keine Unterlagen zur Bewerbung – zuerst „Dokument erzeugen“".into()));
    }
    let tx = conn.transaction()?;
    let (mut done, mut kept, mut total) = (Vec::new(), Vec::new(), 0usize);
    let mut coverage = json!(null);
    for (id, title) in docs {
        if !crate::tailor::untouched(&tx, id)? {
            kept.push(title);
            continue;
        }
        let a = crate::tailor::apply(&tx, id, None, "Vor Anpassung an die Anzeige (Workflow)")?;
        if coverage.is_null() {
            let p = crate::tailor::plan(&tx, id)?;
            coverage = json!(p.coverage);
        }
        total += a.applied.len();
        done.push(json!({"document_id": id, "title": title, "applied": a.applied}));
    }
    tx.commit()?;
    let mut msg = format!("{} Dokument(e) angepasst, {total} Änderung(en)", done.len());
    if !kept.is_empty() {
        msg.push_str(&format!(" · bereits bearbeitet, nur Vorschläge im Document Studio: {}", kept.join(", ")));
    }
    Ok(Out::Ok(json!({"documents": done, "kept": kept, "changes": total, "coverage": coverage}), msg))
}

fn collect_text(v: &Value, out: &mut String) {
    match v {
        Value::Object(o) => {
            if let Some(Value::String(t)) = o.get("text") {
                out.push_str(t);
                out.push(' ');
            }
            for (k, x) in o {
                if k != "text" {
                    collect_text(x, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_text(x, out)),
        Value::String(s) => {
            out.push_str(s);
            out.push(' ');
        }
        _ => {}
    }
}

/// id, Titel, Art, Modus, Modell, LaTeX-Quelle, letzte Übersetzung, Übersetzung erfolgreich
type DocRow = (i64, String, String, String, String, String, Option<String>, Option<bool>);

pub fn qa_documents(conn: &Connection, app: i64) -> AppResult<Out> {
    let (position, company): (String, String) = conn.query_row("SELECT a.position, c.name FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1", [app], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let docs: Vec<DocRow> = {
        let mut st = conn.prepare("SELECT id, title, kind, mode, model, latex_source, last_compiled_at, last_compile_ok FROM documents WHERE application_id = ?1 ORDER BY id")?;
        let v = st.query_map([app], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?.collect::<Result<_, _>>()?;
        v
    };
    let mut issues: Vec<Value> = Vec::new();
    let mut push = |doc: &str, sev: &str, msg: String| issues.push(json!({"document": doc, "severity": sev, "message": msg}));
    if docs.is_empty() {
        push("", "warning", "Keine Unterlagen zu dieser Bewerbung".into());
    }
    let (email, phone): (String, String) = conn.query_row("SELECT email, phone FROM profile WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or_default();
    if email.trim().is_empty() || phone.trim().is_empty() {
        push("", "warning", "Kontaktdaten im Profil unvollständig (E-Mail/Telefon)".into());
    }
    let placeholder = regex::Regex::new(r"\[[^\]\n]{2,40}\]|\bTODO\b|\bXXX\b|Lorem ipsum").unwrap();
    for (_, title, kind, mode, model, latex, compiled, ok) in &docs {
        let mut text = String::new();
        if mode == "latex" {
            text = latex.clone();
        } else {
            collect_text(&serde_json::from_str(model).unwrap_or(Value::Null), &mut text);
        }
        let found: Vec<String> = placeholder.find_iter(&text).take(5).map(|m| m.as_str().to_string()).collect();
        // LaTeX-Optionen wie [utf8] sind keine Platzhalter
        let found: Vec<String> = if mode == "latex" { found.into_iter().filter(|f| f.contains(' ') || !f.starts_with('[')).collect() } else { found };
        if !found.is_empty() {
            push(title, "error", format!("Platzhalter/Entwurfsreste: {}", found.join(", ")));
        }
        let lower = text.to_lowercase();
        if matches!(kind.as_str(), "cover_letter" | "motivation") {
            let key = crate::inbox::company_key(&company);
            if !key.is_empty() && !lower.contains(&company.to_lowercase()) && !lower.contains(&key) {
                push(title, "warning", format!("Unternehmen „{company}“ wird nicht genannt"));
            }
            if !position.trim().is_empty() && !lower.contains(&position.to_lowercase()) {
                push(title, "warning", format!("Position „{position}“ wird nicht genannt"));
            }
        }
        match (compiled, ok) {
            (None, _) => push(title, "info", "Noch kein PDF erzeugt".into()),
            (_, Some(false)) => push(title, "error", "Letzte Kompilierung fehlgeschlagen".into()),
            _ => {}
        }
    }
    let errors = issues.iter().filter(|i| i["severity"] == "error").count();
    let count = issues.iter().filter(|i| i["severity"] != "info").count();
    Ok(Out::Ok(
        json!({"issues": issues, "issues_count": count, "errors": errors, "checked": docs.len()}),
        if count == 0 { format!("{} Dokument(e) geprüft – keine Auffälligkeiten (Regelprüfung)", docs.len()) } else { format!("{count} Hinweis(e), davon {errors} kritisch") },
    ))
}

fn compile_pdf(ctx: &Ctx, app: i64) -> AppResult<Out> {
    let docs: Vec<(i64, String, String, String, bool, String)> = {
        let conn = ctx.db.conn();
        let mut st = conn.prepare("SELECT id, title, mode, latex_source, trusted, model FROM documents WHERE application_id = ?1 ORDER BY id")?;
        let v = st.query_map([app], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<Result<_, _>>()?;
        v
    };
    let visual: Vec<&str> = docs.iter().filter(|d| d.2 != "latex").map(|d| d.1.as_str()).collect();
    let latex: Vec<_> = docs.iter().filter(|d| d.2 == "latex").collect();
    if latex.is_empty() {
        return Ok(Out::Skip(if visual.is_empty() {
            "Keine Dokumente zu kompilieren".into()
        } else {
            format!("Visuelle Dokumente ({}) werden im Document Studio kompiliert (Konvertierung im Editor) – übersprungen", visual.join(", "))
        }));
    }
    let mut done = Vec::new();
    for (id, title, _, source, trusted, model) in latex {
        if !trusted {
            return Ok(Out::Err(format!("„{title}“ ist ein importiertes Projekt ohne Freigabe zur Kompilierung")));
        }
        let engine = serde_json::from_str::<Value>(model).ok().and_then(|m| m["settings"]["engine"].as_str().map(String::from)).filter(|e| crate::latex::ENGINES.contains(&e.as_str()));
        let engine = engine.unwrap_or_else(|| if source.contains("{fontspec}") { "xelatex".into() } else { "pdflatex".into() });
        let files = crate::db::documents::work_files(&ctx.db.conn(), *id)?;
        let res = ctx.compiler.compile(&engine, source, files, &ctx.data_dir.join("compile"), &crate::bundle::document_pdf(ctx.data_dir, *id), Duration::from_secs(180))?;
        if !res.cancelled {
            ctx.db.conn().execute("UPDATE documents SET last_compiled_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), last_compile_ok = ?1 WHERE id = ?2", params![res.ok, id])?;
        }
        if !res.ok {
            return Ok(Out::Err(format!("„{title}“: Kompilierung fehlgeschlagen{}", res.errors.first().map(|e| format!(" – {}", e.message)).unwrap_or_default())));
        }
        done.push(title.clone());
    }
    Ok(Out::Ok(json!({"compiled": done.len(), "visual": visual}), format!("PDF erzeugt: {}{}", done.join(", "), if visual.is_empty() { String::new() } else { format!(" · im Document Studio: {}", visual.join(", ")) })))
}

pub fn report(conn: &Connection) -> AppResult<Out> {
    let now = local_now();
    let today = now.date();
    let count = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> AppResult<i64> { Ok(conn.query_row(sql, p, |r| r.get(0))?) };
    let list = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> AppResult<Vec<String>> {
        let mut st = conn.prepare(sql)?;
        let v = st.query_map(p, |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
        Ok(v)
    };
    let d0 = format!("{today}T00:00");
    let d2 = format!("{}T00:00", today + CDuration::days(2));
    let appts = list(
        "SELECT substr(starts_at, 9, 2) || '.' || substr(starts_at, 6, 2) || '. ' || substr(starts_at, 12, 5) || ' ' || title FROM appointments WHERE starts_at >= ?1 AND starts_at < ?2 ORDER BY starts_at LIMIT 8",
        &[&d0, &d2],
    )?;
    let ts = today.to_string();
    let tasks = list("SELECT title || CASE WHEN due_on < ?1 THEN ' (überfällig)' ELSE '' END FROM tasks WHERE done = 0 AND due_on IS NOT NULL AND due_on <= ?1 ORDER BY due_on LIMIT 8", &[&ts])?;
    let tasks_n = count("SELECT COUNT(*) FROM tasks WHERE done = 0 AND due_on IS NOT NULL AND due_on <= ?1", &[&ts])?;
    let jobs_n = count("SELECT COUNT(*) FROM jobs WHERE duplicate_of IS NULL AND state = 'new' AND first_seen_at >= strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 day')", &[])?;
    let top = list(
        "SELECT title || ' – ' || company || ' (' || CAST(ROUND(score) AS INTEGER) || ')' FROM jobs WHERE duplicate_of IS NULL AND state = 'new' AND score >= 60 AND first_seen_at >= strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 day') ORDER BY score DESC LIMIT 3",
        &[],
    )?;
    let unread = count("SELECT COUNT(*) FROM emails WHERE is_read = 0 AND archived = 0 AND category <> 'job_alert'", &[])?;
    let drafts = count("SELECT COUNT(*) FROM email_drafts WHERE status IN ('draft','approved')", &[])?;
    let follow = count("SELECT COUNT(*) FROM applications WHERE archived = 0 AND status = 'applied' AND applied_on IS NOT NULL AND applied_on <= ?1", &[&(today - CDuration::days(14)).to_string()])?;
    let approvals = count("SELECT COUNT(*) FROM workflow_steps WHERE status = 'waiting' AND node_type = 'approval.manual'", &[])?;
    let mut text = format!("Briefing {} (gezählt aus deinen Daten)\n", now.format("%d.%m.%Y %H:%M"));
    text += &format!("• Termine heute/morgen: {}\n", if appts.is_empty() { "keine".into() } else { appts.join("; ") });
    text += &format!("• Fällige Aufgaben: {tasks_n}{}\n", if tasks.is_empty() { String::new() } else { format!(" – {}", tasks.join("; ")) });
    text += &format!("• Neue Stellen (24 h): {jobs_n}{}\n", if top.is_empty() { String::new() } else { format!(" – Top: {}", top.join("; ")) });
    text += &format!("• Ungelesene E-Mails: {unread} · Entwürfe offen: {drafts}\n");
    text += &format!("• Nachfassen (beworben vor ≥ 14 Tagen): {follow}\n");
    text += &format!("• Offene Workflow-Freigaben: {approvals}");
    Ok(Out::Ok(
        json!({"text": text, "counts": {"appointments": appts.len(), "tasks_due": tasks_n, "new_jobs": jobs_n, "unread": unread, "drafts": drafts, "follow_up": follow, "approvals": approvals}}),
        format!("Briefing: {} Termine, {tasks_n} Aufgaben, {jobs_n} neue Stellen, {unread} ungelesen", appts.len()),
    ))
}

// ----------------------------------------------------------------------------- Bedienung

/// Freigabe-Knoten entscheiden.
pub fn decide(db: &Db, run: i64, node: &str, approved: bool, note: &str) -> AppResult<()> {
    let conn = db.conn();
    let n = conn.execute(
        &format!(
            "UPDATE workflow_steps SET status = 'ok', output = json_set(output, '$._branch', ?3, '$.note', ?4, '$.decided_at', {0}), message = ?5, finished_at = {0}
             WHERE run_id = ?1 AND node_id = ?2 AND status = 'waiting' AND node_type = 'approval.manual'",
            now_s()
        ),
        params![run, node, if approved { "approved" } else { "rejected" }, note.chars().take(500).collect::<String>(), if approved { "Freigegeben" } else { "Abgelehnt" }],
    )?;
    if n == 0 {
        return Err(AppError::Validation("Keine offene Freigabe für diesen Schritt".into()));
    }
    conn.execute("UPDATE workflow_runs SET status = 'queued' WHERE id = ?1 AND status = 'waiting'", [run])?;
    Ok(())
}

/// Lauf abbrechen (wartende KI-Aufträge werden ebenfalls abgebrochen).
pub fn cancel(db: &Db, ai: &Queue, run: i64) -> AppResult<()> {
    let jobs: Vec<i64> = {
        let conn = db.conn();
        let n = conn.execute(&format!("UPDATE workflow_runs SET status = 'cancelled', error = 'Vom Nutzer abgebrochen', finished_at = {0} WHERE id = ?1 AND status IN ('queued','running','waiting')", now_s()), [run])?;
        if n == 0 {
            return Err(AppError::Validation("Lauf ist bereits beendet".into()));
        }
        conn.execute(&format!("UPDATE workflow_steps SET status = 'cancelled', finished_at = {0} WHERE run_id = ?1 AND status IN ('waiting','running')", now_s()), [run])?;
        let mut st = conn.prepare("SELECT ai_job_id FROM workflow_steps WHERE run_id = ?1 AND ai_job_id IS NOT NULL")?;
        let v = st.query_map([run], |r| r.get(0))?.collect::<Result<_, _>>()?;
        v
    };
    for j in jobs {
        let _ = ai.cancel(db, j);
    }
    Ok(())
}

/// Ein Takt der Engine. Rückgabe: Läufe, deren Zustand sich geändert hat.
pub fn tick(ctx: &Ctx) -> AppResult<Vec<i64>> {
    dispatch_events(ctx.db)?;
    check_schedules(ctx.db, local_now())?;
    poll_waiting(ctx.db)?;
    let mut changed = Vec::new();
    // Höchstens einige Läufe je Takt, damit Ereignisse zeitnah zugeordnet werden
    for _ in 0..5 {
        match process_next(ctx)? {
            Some(id) => changed.push(id),
            None => break,
        }
    }
    Ok(changed)
}

pub fn today() -> NaiveDate {
    local_now().date()
}

pub fn map_of(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow;
    use std::sync::Arc;

    struct T {
        db: Db,
        ai: Queue,
        google: Google,
        mail: Mail,
        compiler: crate::latex::Compiler,
        dir: std::path::PathBuf,
    }

    impl T {
        fn new() -> Self {
            // Netzabrufe der Unternehmensrecherche auf einen geschlossenen Loopback-Port umleiten (kein echter Abruf im Test)
            std::env::set_var("CAREER_OS_RESEARCH_MOCK", "127.0.0.1:9");
            let db = Db::open_in_memory().unwrap();
            workflow::ensure_builtins(&db.conn()).unwrap();
            db.conn()
                .execute_batch(
                    "INSERT INTO companies (name, website) VALUES ('Muster GmbH', 'https://www.muster.de');
                     INSERT INTO applications (company_id, position, status, contact_email, job_description)
                       VALUES (1, 'Data Analyst', 'applied', 'hr@muster.de', 'Aufgaben: Reporting mit SQL und Power BI. Profil: SQL, Python von Vorteil, Deutsch C1.');",
                )
                .unwrap();
            let dir = std::env::temp_dir().join(format!("wf-test-{}-{}", std::process::id(), rand_id()));
            T { db, ai: Queue::default(), google: Google::default(), mail: Mail::new(Arc::new(crate::google::MemStore::default()), None, None), compiler: Default::default(), dir }
        }
        fn ctx(&self) -> Ctx<'_> {
            Ctx { db: &self.db, ai: &self.ai, google: &self.google, mail: &self.mail, compiler: &self.compiler, data_dir: &self.dir }
        }
        fn run_all(&self) {
            for _ in 0..20 {
                tick(&self.ctx()).unwrap();
            }
        }
        fn wf(&self, key: &str) -> i64 {
            self.db.conn().query_row("SELECT id FROM workflows WHERE builtin_key = ?1", [key], |r| r.get(0)).unwrap()
        }
        fn custom(&self, g: Value) -> i64 {
            let w = workflow::save(&self.db.conn(), None, "Test", "", &g).unwrap();
            let id = w["id"].as_i64().unwrap();
            workflow::set_enabled(&self.db.conn(), id, true).unwrap();
            id
        }
        fn steps(&self, run: i64) -> HashMap<String, (String, String)> {
            let c = self.db.conn();
            let mut st = c.prepare("SELECT node_id, status, message FROM workflow_steps WHERE run_id = ?1").unwrap();
            let v = st.query_map([run], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?)))).unwrap().collect::<Result<_, _>>().unwrap();
            v
        }
        fn run_status(&self, run: i64) -> (String, String) {
            self.db.conn().query_row("SELECT status, error FROM workflow_runs WHERE id = ?1", [run], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        }
        fn last_run(&self, wf: i64) -> i64 {
            self.db.conn().query_row("SELECT id FROM workflow_runs WHERE workflow_id = ?1 ORDER BY id DESC LIMIT 1", [wf], |r| r.get(0)).unwrap()
        }
        fn count(&self, sql: &str) -> i64 {
            self.db.conn().query_row(sql, [], |r| r.get(0)).unwrap()
        }
    }

    fn rand_id() -> u64 {
        let mut b = [0u8; 8];
        getrandom::getrandom(&mut b).unwrap();
        u64::from_le_bytes(b)
    }

    fn insert_email(t: &T, from: &str, subject: &str, body: &str) -> i64 {
        let mut c = t.db.conn();
        let parsed = crate::inbox::mime::Parsed { from_addr: from.into(), subject: subject.into(), text: body.into(), ..Default::default() };
        let inc = crate::inbox::Incoming { source: "import", account_id: None, external_id: String::new(), thread_id: String::new(), parsed, received_at: chrono::Utc::now() };
        crate::inbox::store(&mut c, inc, false).unwrap().unwrap().id
    }

    #[test]
    fn builtins_are_valid() {
        for (key, _, _, g) in workflow::builtins() {
            let gr: Graph = serde_json::from_value(g).unwrap();
            graph::validate(&gr).unwrap_or_else(|e| panic!("{key}: {e:?}"));
        }
    }

    #[test]
    fn email_pipeline_drafts_and_tasks_once() {
        let t = T::new();
        let wf = t.wf("email_pipeline");
        // vor dem Aktivieren: Ereignis wird verarbeitet, startet aber nichts
        insert_email(&t, "hr@muster.de", "Einladung zum Vorstellungsgespräch", "Wir laden Sie am 10.12.2026 um 14:00 Uhr ein.");
        t.run_all();
        assert_eq!(t.count("SELECT COUNT(*) FROM workflow_runs"), 0);
        workflow::set_enabled(&t.db.conn(), wf, true).unwrap();
        let e = insert_email(&t, "hr@muster.de", "Rückfrage zu Ihrer Bewerbung", "Bitte senden Sie uns Ihre Gehaltsvorstellung.");
        t.run_all();
        let run = t.last_run(wf);
        assert_eq!(t.run_status(run).0, "ok", "{:?}", t.steps(run));
        let s = t.steps(run);
        assert_eq!(s["draft"].0, "ok");
        assert_eq!(s["assign"].0, "skipped", "falscher Zweig wird übersprungen");
        let (drafts, status): (i64, String) = t.db.conn().query_row("SELECT COUNT(*), MAX(status) FROM email_drafts WHERE reply_to_email_id = ?1", [e], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((drafts, status.as_str()), (1, "draft"), "nur Entwurf, kein Versand");
        assert_eq!(t.count("SELECT COUNT(*) FROM tasks WHERE title LIKE 'Antwort an Muster GmbH%'"), 1);
        // Wiederaufnahme nach „Absturz“ mitten im Lauf: Schritte ab Entwurf neu ausführen → keine Doppelanlage
        t.db.conn().execute("DELETE FROM workflow_steps WHERE run_id = ?1 AND node_id IN ('draft','check')", [run]).unwrap();
        t.db.conn().execute("UPDATE workflow_runs SET status = 'queued' WHERE id = ?1", [run]).unwrap();
        t.run_all();
        assert_eq!(t.run_status(run).0, "ok");
        assert_eq!(t.count("SELECT COUNT(*) FROM email_drafts"), 1, "Entwurf nicht doppelt");
        assert_eq!(t.count("SELECT COUNT(*) FROM tasks"), 1, "Aufgabe nicht doppelt");
        assert_eq!(t.count("SELECT COUNT(*) FROM workflow_effects"), 2);
        // Ereignis nur einmal: erneutes Zuordnen startet nichts
        t.db.conn().execute("UPDATE workflow_events SET processed = 0 WHERE kind = 'email_received' AND ref_id = ?1", [e]).unwrap();
        t.run_all();
        assert_eq!(t.count("SELECT COUNT(*) FROM workflow_runs"), 1, "Doppelstart verhindert");
    }

    #[test]
    fn unassigned_email_takes_false_branch_and_alert_is_ignored() {
        let t = T::new();
        let wf = t.wf("email_pipeline");
        workflow::set_enabled(&t.db.conn(), wf, true).unwrap();
        insert_email(&t, "jobs@unbekannt.example", "Einladung zum Gespräch", "Wir laden Sie herzlich zu einem Vorstellungsgespräch ein.");
        insert_email(&t, "alert@indeed.com", "12 neue Jobs für Data Analyst", "Neue Jobs");
        t.run_all();
        assert_eq!(t.count("SELECT COUNT(*) FROM workflow_runs"), 1, "Job-Alert startet keinen Lauf");
        let s = t.steps(t.last_run(wf));
        assert_eq!((s["draft"].0.as_str(), s["assign"].0.as_str()), ("skipped", "ok"));
        assert!(s["has"].1.contains("nein"), "{}", s["has"].1);
    }

    #[test]
    fn approval_waits_and_branches() {
        let t = T::new();
        let wf = t.custom(json!({"nodes": [
            {"id": "t", "type": "trigger.manual"},
            {"id": "ok", "type": "approval.manual", "config": {"message": "Prüfen: {{company}}"}},
            {"id": "yes", "type": "action.set_status", "config": {"status": "interview"}},
            {"id": "no", "type": "action.create_task", "config": {"title": "Abgelehnt"}}
        ], "edges": [{"source": "t", "target": "ok"}, {"source": "ok", "target": "yes", "branch": "approved"}, {"source": "ok", "target": "no", "branch": "rejected"}]}));
        let run = workflow::run_manual(&t.db.conn(), wf, "application", Some(1)).unwrap();
        t.run_all();
        assert_eq!(t.run_status(run).0, "waiting");
        let ap = workflow::approvals(&t.db.conn()).unwrap();
        assert_eq!(ap[0]["message"], "Prüfen: Muster GmbH");
        assert!(decide(&t.db, run, "yes", true, "").is_err(), "nur Freigabe-Knoten");
        decide(&t.db, run, "ok", true, "passt").unwrap();
        t.run_all();
        assert_eq!(t.run_status(run).0, "ok");
        let (st, src): (String, String) = t.db.conn().query_row("SELECT a.status, h.source FROM applications a JOIN application_status_history h ON h.application_id = a.id WHERE a.id = 1 ORDER BY h.id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((st.as_str(), src.as_str()), ("interview", "workflow"), "Statuswechsel mit Historie");
        assert_eq!(t.steps(run)["no"].0, "skipped");
        // Ablehnen
        let run2 = workflow::run_manual(&t.db.conn(), wf, "application", Some(1)).unwrap();
        t.run_all();
        decide(&t.db, run2, "ok", false, "").unwrap();
        t.run_all();
        let s = t.steps(run2);
        assert_eq!((s["yes"].0.as_str(), s["no"].0.as_str()), ("skipped", "ok"));
    }

    #[test]
    fn cascade_between_workflows_is_limited() {
        let t = T::new();
        let ping = |from: &str, to: &str| json!({"nodes": [
            {"id": "t", "type": "trigger.status_changed", "config": {"to": from}},
            {"id": "s", "type": "action.set_status", "config": {"status": to}}
        ], "edges": [{"source": "t", "target": "s"}]});
        let a = t.custom(ping("screening", "interview"));
        let b = t.custom(ping("interview", "screening"));
        crate::db::applications::move_to(&mut t.db.conn(), 1, "screening", &[], "", "manual").unwrap();
        t.run_all();
        let runs = t.count("SELECT COUNT(*) FROM workflow_runs");
        assert!(runs <= MAX_DEPTH + 2, "Kaskade begrenzt ({runs} Läufe)");
        let stopped: String = t.db.conn().query_row("SELECT error FROM workflow_runs WHERE status = 'cancelled' ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        assert!(stopped.contains("Kaskade"), "{stopped}");
        assert!(t.count(&format!("SELECT COUNT(*) FROM workflow_runs WHERE workflow_id IN ({a},{b}) AND status = 'ok'")) >= 2);
        // Selbstauslösung: Workflow setzt den Status, auf den er selbst reagiert
        let t2 = T::new();
        let own = t2.custom(json!({"nodes": [
            {"id": "t", "type": "trigger.status_changed"},
            {"id": "s", "type": "action.set_status", "config": {"status": "interview"}}
        ], "edges": [{"source": "t", "target": "s"}]}));
        crate::db::applications::move_to(&mut t2.db.conn(), 1, "screening", &[], "", "manual").unwrap();
        t2.run_all();
        assert_eq!(t2.count(&format!("SELECT COUNT(*) FROM workflow_runs WHERE workflow_id = {own}")), 1, "keine Selbstauslösung");
    }

    #[test]
    fn interview_prep_and_tasks_relative_to_appointment() {
        let t = T::new();
        let wf = t.wf("interview_prep");
        workflow::set_enabled(&t.db.conn(), wf, true).unwrap();
        t.db.conn().execute("INSERT INTO appointments (application_id, title, kind, starts_at) VALUES (1, 'Interview Muster', 'interview', '2027-01-20T10:00')", []).unwrap();
        // Google-Fremdtermin löst nichts aus
        t.db.conn().execute("INSERT INTO appointments (title, kind, starts_at, source, read_only) VALUES ('Fremd', 'interview', '2027-01-21T10:00', 'google', 1)", []).unwrap();
        t.run_all();
        assert_eq!(t.count("SELECT COUNT(*) FROM workflow_runs"), 1);
        let run = t.last_run(wf);
        let s = t.steps(run);
        assert_eq!(t.run_status(run).0, "ok", "{s:?}");
        assert_eq!(s["research"].0, "ok", "{s:?}");
        assert_eq!(s["questions"].0, "ok", "{s:?}");
        assert!(s["pitch"].1.contains("Entwurf angelegt"), "{s:?}");
        assert!(t.count("SELECT COUNT(*) FROM interview_questions WHERE application_id = 1") >= 10);
        assert_eq!(t.count("SELECT COUNT(*) FROM interview_preps WHERE application_id = 1 AND pitch LIKE 'Mein Name ist%'"), 1);
        let (start, kind): (String, String) = t.db.conn().query_row("SELECT starts_at, kind FROM appointments WHERE title = 'Vorbereitung: Muster GmbH'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((start.as_str(), kind.as_str()), ("2027-01-19T10:00", "preparation"));
        let due: String = t.db.conn().query_row("SELECT due_on FROM tasks", [], |r| r.get(0)).unwrap();
        assert_eq!(due, "2027-01-19");
        assert_eq!(t.count("SELECT COUNT(*) FROM workflow_runs"), 1, "Vorbereitungstermin (kein Interview) startet keinen weiteren Lauf");
    }

    #[test]
    fn ai_step_waits_for_queue_result() {
        let t = T::new();
        let wf = t.custom(json!({"nodes": [
            {"id": "t", "type": "trigger.manual"}, {"id": "a", "type": "agent.job_analysis"}, {"id": "k", "type": "action.create_task", "config": {"title": "Analyse fertig"}}
        ], "edges": [{"source": "t", "target": "a"}, {"source": "a", "target": "k"}]}));
        let run = workflow::run_manual(&t.db.conn(), wf, "application", Some(1)).unwrap();
        // Wartenden KI-Schritt nachstellen (ohne Ollama): Auftrag in der Warteschlange
        t.db.conn().execute("INSERT INTO ai_jobs (agent, status, input, cache_key, provider, model) VALUES ('job_analyst', 'queued', '{}', 'k1', 'ollama', 'm')", []).unwrap();
        let job: i64 = t.db.conn().last_insert_rowid();
        t.db.conn().execute("INSERT INTO workflow_steps (run_id, node_id, node_type, status, output) VALUES (?1, 't', 'trigger.manual', 'ok', '{}')", [run]).unwrap();
        t.db.conn().execute("INSERT INTO workflow_steps (run_id, node_id, node_type, status, output, ai_job_id) VALUES (?1, 'a', 'agent.job_analysis', 'waiting', '{}', ?2)", params![run, job]).unwrap();
        t.db.conn().execute("UPDATE workflow_runs SET status = 'waiting' WHERE id = ?1", [run]).unwrap();
        t.run_all();
        assert_eq!(t.run_status(run).0, "waiting", "wartet, solange der Auftrag läuft");
        t.db.conn().execute("UPDATE ai_jobs SET status = 'done', output = ?2 WHERE id = ?1", params![job, json!({"must_have": ["SQL"], "nice_to_have": ["Python"]}).to_string()]).unwrap();
        t.run_all();
        assert_eq!(t.run_status(run).0, "ok");
        let s = t.steps(run);
        assert!(s["a"].1.contains("1 Muss-"), "{}", s["a"].1);
        assert_eq!(s["k"].0, "ok");
        // fehlgeschlagener Auftrag ⇒ Lauf mit Fehler
        let run2 = workflow::run_manual(&t.db.conn(), wf, "application", Some(1)).unwrap();
        t.db.conn().execute("INSERT INTO ai_jobs (agent, status, input, cache_key, provider, model, error) VALUES ('job_analyst', 'error', '{}', 'k2', 'ollama', 'm', 'Zeitüberschreitung')", []).unwrap();
        let j2 = t.db.conn().last_insert_rowid();
        t.db.conn().execute("INSERT INTO workflow_steps (run_id, node_id, node_type, status, output, ai_job_id) VALUES (?1, 'a', 'agent.job_analysis', 'waiting', '{}', ?2)", params![run2, j2]).unwrap();
        t.db.conn().execute("UPDATE workflow_runs SET status = 'waiting' WHERE id = ?1", [run2]).unwrap();
        t.run_all();
        let (st, err) = t.run_status(run2);
        assert_eq!(st, "error");
        assert!(err.contains("Zeitüberschreitung"), "{err}");
    }

    #[test]
    fn missing_subject_errors_and_cancel_and_recover() {
        let t = T::new();
        let wf = t.custom(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "s", "type": "action.set_status", "config": {"status": "offer"}}], "edges": [{"source": "t", "target": "s"}]}));
        let run = workflow::run_manual(&t.db.conn(), wf, "", None).unwrap();
        t.run_all();
        let (st, err) = t.run_status(run);
        assert_eq!(st, "error");
        assert!(err.contains("Kein Bezug"), "{err}");
        // Abbruch eines wartenden Laufs
        let wf2 = t.custom(json!({"nodes": [{"id": "t", "type": "trigger.manual"}, {"id": "ok", "type": "approval.manual"}], "edges": [{"source": "t", "target": "ok"}]}));
        let r2 = workflow::run_manual(&t.db.conn(), wf2, "", None).unwrap();
        t.run_all();
        cancel(&t.db, &t.ai, r2).unwrap();
        assert_eq!(t.run_status(r2).0, "cancelled");
        assert!(decide(&t.db, r2, "ok", true, "").is_err());
        assert!(cancel(&t.db, &t.ai, r2).is_err());
        // Wiederaufnahme: unterbrochener Schritt wird verworfen, Lauf neu eingereiht
        let r3 = workflow::run_manual(&t.db.conn(), wf2, "", None).unwrap();
        t.db.conn().execute("UPDATE workflow_runs SET status = 'running' WHERE id = ?1", [r3]).unwrap();
        t.db.conn().execute("INSERT INTO workflow_steps (run_id, node_id, node_type, status) VALUES (?1, 't', 'trigger.manual', 'running')", [r3]).unwrap();
        assert_eq!(recover(&t.db).unwrap(), 1);
        t.run_all();
        assert_eq!(t.run_status(r3).0, "waiting");
    }

    #[test]
    fn schedule_runs_once_per_day() {
        let t = T::new();
        let wf = t.wf("daily_briefing");
        workflow::set_enabled(&t.db.conn(), wf, true).unwrap();
        let day = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        assert_eq!(check_schedules(&t.db, day("2026-12-07 07:59")).unwrap(), 0, "vor 08:00");
        assert_eq!(check_schedules(&t.db, day("2026-12-05 09:00")).unwrap(), 0, "Samstag (nur Mo–Fr)");
        assert_eq!(check_schedules(&t.db, day("2026-12-07 08:00")).unwrap(), 1);
        assert_eq!(check_schedules(&t.db, day("2026-12-07 15:00")).unwrap(), 0, "nur einmal je Tag");
        assert_eq!(check_schedules(&t.db, day("2026-12-08 10:30")).unwrap(), 1, "verpasst ⇒ am selben Tag nachgeholt");
        t.run_all();
        let run = t.last_run(wf);
        let s = t.steps(run);
        assert_eq!(t.run_status(run).0, "ok", "{s:?}");
        assert!(s["mail"].0 == "skipped" && s["mail"].1.contains("Kein E-Mail-Konto"));
        let rep = workflow::latest_report(&t.db.conn()).unwrap().unwrap();
        assert!(rep["text"].as_str().unwrap().contains("gezählt"));
    }

    #[test]
    fn documents_generated_and_checked() {
        let t = T::new();
        let model = json!({"version": 1, "template": "builtin:x", "meta": {"language": "de"}, "settings": {}, "content": {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Sehr geehrte Damen und Herren, [Dein Name]"}]}]}});
        t.db.conn().execute("INSERT INTO documents (title, kind, is_master, model) VALUES ('Master', 'cover_letter', 1, ?1)", [model.to_string()]).unwrap();
        let wf = t.custom(json!({"nodes": [
            {"id": "t", "type": "trigger.manual"}, {"id": "d", "type": "action.generate_document", "config": {"kind": "cover_letter"}},
            {"id": "d2", "type": "action.generate_document", "config": {"kind": "cv"}, "continue_on_error": true},
            {"id": "q", "type": "action.qa_documents"}, {"id": "p", "type": "action.compile_pdf"}
        ], "edges": [{"source": "t", "target": "d"}, {"source": "d", "target": "d2"}, {"source": "d2", "target": "q"}, {"source": "q", "target": "p"}]}));
        let run = workflow::run_manual(&t.db.conn(), wf, "application", Some(1)).unwrap();
        t.run_all();
        let s = t.steps(run);
        assert_eq!(t.run_status(run).0, "ok", "{s:?}");
        assert!(s["d2"].0 == "error" && s["d2"].1.contains("Kein Master"), "fehlender Master ⇒ Fehler, Lauf geht weiter");
        let m: String = t.db.conn().query_row("SELECT model FROM documents WHERE application_id = 1", [], |r| r.get(0)).unwrap();
        let m: Value = serde_json::from_str(&m).unwrap();
        assert_eq!((m["meta"]["recipient"].as_str(), m["meta"]["subject"].as_str()), (Some("Muster GmbH"), Some("Bewerbung als Data Analyst")));
        assert!(s["q"].1.contains("kritisch"), "{}", s["q"].1);
        assert!(s["p"].0 == "skipped" && s["p"].1.contains("Document Studio"));
        // zweiter Lauf erzeugt keine weitere Kopie
        let run2 = workflow::run_manual(&t.db.conn(), wf, "application", Some(1)).unwrap();
        t.run_all();
        assert!(t.steps(run2)["d"].1.contains("vorhanden"));
        assert_eq!(t.count("SELECT COUNT(*) FROM documents WHERE application_id = 1"), 1);
    }

    #[test]
    fn compare_and_render() {
        assert!(compare("72.5", ">=", "60") && !compare("59", ">=", "60") && !compare("abc", ">", "1"));
        assert!(compare("true", "==", "ja") && compare("Invitation", "in", "rejection, invitation") && compare("3", "!=", "2"));
        let mut v = HashMap::new();
        v.insert("company".to_string(), "Muster GmbH".to_string());
        assert_eq!(render("Absenden an {{ company }} {{unbekannt}}", &v), "Absenden an Muster GmbH");
    }

    #[test]
    fn rate_limit_records_one_notice() {
        let t = T::new();
        let wf = t.wf("email_pipeline");
        workflow::set_enabled(&t.db.conn(), wf, true).unwrap();
        for i in 0..(MAX_RUNS_PER_HOUR + 5) {
            insert_email(&t, "x@unbekannt.example", &format!("Einladung {i}"), "Wir laden Sie zu einem Vorstellungsgespräch ein.");
        }
        dispatch_events(&t.db).unwrap();
        let limited = t.count("SELECT COUNT(*) FROM workflow_runs WHERE error LIKE 'Ratenlimit%'");
        assert_eq!(limited, 1);
        assert_eq!(t.count("SELECT COUNT(*) FROM workflow_runs WHERE status = 'queued'"), MAX_RUNS_PER_HOUR);
    }
}

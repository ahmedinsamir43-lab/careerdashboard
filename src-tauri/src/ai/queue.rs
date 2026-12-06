//! Persistente KI-Warteschlange (M3): ein einziger Worker arbeitet Aufträge sequenziell ab
//! (8 GB RAM). Priorität, globale Pause, Abbruch während des Streamings, Wiederholung bei
//! vorübergehenden Fehlern, Reparaturversuch bei Schemafehlern, Ergebnis-Cache, RAM-Prüfung.

use super::{agents, free_memory_mb, mode, ollama, paused, resolve_model, schema};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Zeitlimit je Inferenzversuch
/// Wartezeit ohne Ausgabe (Laden + Prompt) und Obergrenze je Auftrag; Zeitüberschreitungen werden nicht wiederholt.
pub const TIMEOUT: Duration = Duration::from_secs(240);
pub const MAX_DURATION: Duration = Duration::from_secs(20 * 60);
const MAX_INPUT: usize = 200_000;

#[derive(Serialize, Clone, Debug, Default)]
pub struct JobEvent {
    pub id: i64,
    pub agent: String,
    pub status: String,
    pub ref_type: String,
    pub ref_id: Option<i64>,
    pub message: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct TokenEvent {
    pub id: i64,
    pub chars: usize,
    pub tail: String,
}

pub enum Event {
    Job(JobEvent),
    Token(TokenEvent),
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Idle,
    Paused,
    Waiting(String),
    Processed(i64),
}

#[derive(Default)]
pub struct Queue {
    signal: Mutex<bool>,
    cv: Condvar,
    cancel: AtomicBool,
    current: Mutex<Option<i64>>,
    waiting: Mutex<String>,
}

pub struct EnqueueRequest {
    pub agent: String,
    pub input: Value,
    pub priority: i64,
    pub ref_type: String,
    pub ref_id: Option<i64>,
    /// Cache überspringen (z. B. „neuer Vorschlag“)
    pub fresh: bool,
}

fn fnv1a(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn cache_key(agent: &str, model: &str, input: &Value) -> String {
    // serde_json::Map ist sortiert → kanonische Darstellung
    fnv1a(&format!("{agent}\n{model}\n{input}"))
}

const COLS: &str = "id, agent, status, priority, ref_type, ref_id, input, output, error, cached, provider, model, attempts, tokens_in, tokens_out, duration_ms, cost_eur, created_at, started_at, finished_at";

fn row_to_json(r: &rusqlite::Row, with_input: bool) -> rusqlite::Result<Value> {
    let parse = |s: Option<String>| s.and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    let mut v = json!({
        "id": r.get::<_, i64>(0)?, "agent": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?, "priority": r.get::<_, i64>(3)?,
        "ref_type": r.get::<_, String>(4)?, "ref_id": r.get::<_, Option<i64>>(5)?, "output": parse(r.get(7)?), "error": r.get::<_, String>(8)?,
        "cached": r.get::<_, i64>(9)? == 1, "provider": r.get::<_, String>(10)?, "model": r.get::<_, String>(11)?, "attempts": r.get::<_, i64>(12)?,
        "tokens_in": r.get::<_, Option<i64>>(13)?, "tokens_out": r.get::<_, Option<i64>>(14)?, "duration_ms": r.get::<_, Option<i64>>(15)?,
        "cost_eur": r.get::<_, f64>(16)?, "created_at": r.get::<_, String>(17)?, "started_at": r.get::<_, Option<String>>(18)?, "finished_at": r.get::<_, Option<String>>(19)?,
    });
    if with_input {
        v["input"] = parse(r.get(6)?);
    }
    Ok(v)
}

pub fn get(db: &Db, id: i64) -> AppResult<Value> {
    db.conn()
        .query_row(&format!("SELECT {COLS} FROM ai_jobs WHERE id = ?1"), [id], |r| row_to_json(r, true))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("KI-Auftrag {id}")))
}

pub fn list(db: &Db, ref_type: Option<&str>, ref_id: Option<i64>, limit: i64) -> AppResult<Vec<Value>> {
    let conn = db.conn();
    let mut st = conn.prepare(&format!(
        "SELECT {COLS} FROM ai_jobs WHERE (?1 IS NULL OR ref_type = ?1) AND (?2 IS NULL OR ref_id = ?2)
         ORDER BY CASE status WHEN 'running' THEN 0 WHEN 'queued' THEN 1 ELSE 2 END, CASE WHEN status = 'queued' THEN priority END, id DESC LIMIT ?3"
    ))?;
    let rows = st.query_map(params![ref_type, ref_id, limit.clamp(1, 500)], |r| row_to_json(r, false))?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[derive(Serialize, Default)]
pub struct Stats {
    pub queued: i64,
    pub running: i64,
    pub done: i64,
    pub error: i64,
    pub cancelled: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub cost_eur: f64,
    pub cached: i64,
}

pub fn stats(db: &Db) -> AppResult<Stats> {
    let conn = db.conn();
    let mut s = Stats::default();
    let mut st = conn.prepare("SELECT status, COUNT(*) FROM ai_jobs GROUP BY status")?;
    for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (k, n) = row?;
        match k.as_str() {
            "queued" => s.queued = n,
            "running" => s.running = n,
            "done" => s.done = n,
            "error" => s.error = n,
            _ => s.cancelled = n,
        }
    }
    (s.tokens_in, s.tokens_out, s.cost_eur, s.cached) = conn.query_row(
        "SELECT COALESCE(SUM(tokens_in),0), COALESCE(SUM(tokens_out),0), COALESCE(SUM(cost_eur),0), COALESCE(SUM(cached),0) FROM ai_jobs",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(s)
}

impl Queue {
    pub fn notify(&self) {
        *self.signal.lock().unwrap() = true;
        self.cv.notify_all();
    }

    /// Wartet auf ein Signal (neuer Auftrag, Fortsetzen) oder bis zum Zeitlimit.
    pub fn wait(&self, dur: Duration) {
        let g = self.signal.lock().unwrap();
        let (mut g, _) = self.cv.wait_timeout_while(g, dur, |s| !*s).unwrap();
        *g = false;
    }

    pub fn current(&self) -> Option<i64> {
        *self.current.lock().unwrap()
    }

    pub fn waiting_reason(&self) -> String {
        self.waiting.lock().unwrap().clone()
    }

    /// Nach einem Neustart: unterbrochene Aufträge wieder einreihen.
    pub fn recover(&self, db: &Db) -> AppResult<usize> {
        Ok(db.conn().execute("UPDATE ai_jobs SET status = 'queued', started_at = NULL WHERE status = 'running'", [])?)
    }

    pub fn enqueue(&self, db: &Db, req: EnqueueRequest) -> AppResult<Value> {
        let info = agents::info(&req.agent).ok_or_else(|| AppError::Validation("Unbekannter Agent".into()))?;
        if let Some(p) = info.phase {
            return Err(AppError::Validation(format!("{} ist für Phase {p} geplant und noch nicht verfügbar", info.name)));
        }
        if !(1..=3).contains(&req.priority) {
            return Err(AppError::Validation("Priorität muss 1–3 sein".into()));
        }
        if !matches!(req.ref_type.as_str(), "" | "application" | "document" | "profile" | "job") {
            return Err(AppError::Validation("Ungültiger Bezug".into()));
        }
        let input_s = req.input.to_string();
        if input_s.len() > MAX_INPUT {
            return Err(AppError::Validation("Eingabe ist zu groß".into()));
        }
        agents::prepare(&req.agent, &req.input, 4000).map_err(AppError::Validation)?;
        let model = resolve_model(db)?;
        let key = cache_key(&req.agent, &model, &req.input);
        let id = {
            let conn = db.conn();
            // Identischer Auftrag bereits in Arbeit → diesen zurückgeben
            let pending: Option<i64> = conn
                .query_row("SELECT id FROM ai_jobs WHERE cache_key = ?1 AND status IN ('queued','running') ORDER BY id DESC LIMIT 1", [&key], |r| r.get(0))
                .optional()?;
            if let Some(id) = pending {
                id
            } else {
                let hit: Option<String> = if req.fresh {
                    None
                } else {
                    conn.query_row("SELECT output FROM ai_jobs WHERE cache_key = ?1 AND status = 'done' AND output IS NOT NULL ORDER BY id DESC LIMIT 1", [&key], |r| r.get(0))
                        .optional()?
                };
                match hit {
                    Some(out) => {
                        conn.execute(
                            "INSERT INTO ai_jobs (agent, status, priority, ref_type, ref_id, input, output, cache_key, cached, provider, model, tokens_in, tokens_out, duration_ms, started_at, finished_at)
                             VALUES (?1, 'done', ?2, ?3, ?4, ?5, ?6, ?7, 1, 'ollama', ?8, 0, 0, 0, strftime('%Y-%m-%dT%H:%M:%fZ','now'), strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                            params![req.agent, req.priority, req.ref_type, req.ref_id, input_s, out, key, model],
                        )?;
                    }
                    None => {
                        conn.execute(
                            "INSERT INTO ai_jobs (agent, priority, ref_type, ref_id, input, cache_key, provider, model) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ollama', ?7)",
                            params![req.agent, req.priority, req.ref_type, req.ref_id, input_s, key, model],
                        )?;
                    }
                }
                conn.last_insert_rowid()
            }
        };
        let job = get(db, id)?;
        if job["status"] == "done" {
            after_done(db, id, &req.agent, &job["output"]);
        }
        self.notify();
        Ok(job)
    }

    pub fn cancel(&self, db: &Db, id: i64) -> AppResult<()> {
        if self.current() == Some(id) {
            self.cancel.store(true, Ordering::SeqCst);
            return Ok(());
        }
        let n = db.conn().execute(
            "UPDATE ai_jobs SET status = 'cancelled', finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1 AND status IN ('queued','running')",
            [id],
        )?;
        if n == 0 {
            return Err(AppError::Validation("Auftrag ist bereits abgeschlossen".into()));
        }
        Ok(())
    }

    pub fn retry(&self, db: &Db, id: i64) -> AppResult<()> {
        let n = db.conn().execute(
            "UPDATE ai_jobs SET status = 'queued', error = '', attempts = 0, started_at = NULL, finished_at = NULL WHERE id = ?1 AND status IN ('error','cancelled')",
            [id],
        )?;
        if n == 0 {
            return Err(AppError::Validation("Nur fehlgeschlagene oder abgebrochene Aufträge können wiederholt werden".into()));
        }
        self.notify();
        Ok(())
    }

    /// Bearbeitet höchstens einen Auftrag. Hält die DB-Sperre nie während der Inferenz.
    pub fn process_next(&self, db: &Db, emit: &dyn Fn(Event)) -> Step {
        if paused(db) {
            return Step::Paused;
        }
        let next = db
            .conn()
            .query_row(
                "SELECT id, agent, input, model, ref_type, ref_id FROM ai_jobs WHERE status = 'queued' ORDER BY priority, id LIMIT 1",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, Option<i64>>(5)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((id, agent, input_s, model, ref_type, ref_id)) = next else {
            self.waiting.lock().unwrap().clear();
            return Step::Idle;
        };
        let m = mode(db);
        let free = free_memory_mb();
        if free < m.min_free_mb {
            let msg = format!("Warte auf freien Arbeitsspeicher: {free} MB frei, {} MB nötig (Modus {})", m.min_free_mb, m.label);
            *self.waiting.lock().unwrap() = msg.clone();
            return Step::Waiting(msg);
        }
        self.waiting.lock().unwrap().clear();
        let claimed = db
            .conn()
            .execute(
                "UPDATE ai_jobs SET status = 'running', attempts = attempts + 1, started_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1 AND status = 'queued'",
                [id],
            )
            .unwrap_or(0);
        if claimed == 0 {
            return Step::Idle;
        }
        self.cancel.store(false, Ordering::SeqCst);
        *self.current.lock().unwrap() = Some(id);
        let ev = |status: &str, message: String| JobEvent { id, agent: agent.clone(), status: status.into(), ref_type: ref_type.clone(), ref_id, message };
        emit(Event::Job(ev("running", format!("{} läuft ({}, {})", agents::info(&agent).map(|a| a.name).unwrap_or(&agent), model, m.label))));

        let res = self.execute(id, &agent, &input_s, &model, m, emit);
        *self.current.lock().unwrap() = None;
        let (status, message) = {
            let conn = db.conn();
            let r = match &res {
                Ok(o) => conn
                    .execute(
                        "UPDATE ai_jobs SET status = 'done', output = ?2, error = '', tokens_in = ?3, tokens_out = ?4, duration_ms = ?5, cost_eur = 0, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
                        params![id, o.output.to_string(), o.tokens_in, o.tokens_out, o.duration_ms],
                    )
                    .map(|_| ("done", format!("Fertig: {} Token ein, {} aus, {:.1} s", o.tokens_in, o.tokens_out, o.duration_ms as f64 / 1000.0))),
                Err(ollama::ChatError::Cancelled) => conn
                    .execute("UPDATE ai_jobs SET status = 'cancelled', finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1", [id])
                    .map(|_| ("cancelled", "Abgebrochen".to_string())),
                Err(ollama::ChatError::Transient(e) | ollama::ChatError::Fatal(e)) => conn
                    .execute("UPDATE ai_jobs SET status = 'error', error = ?2, finished_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1", params![id, e])
                    .map(|_| ("error", e.clone())),
            };
            r.unwrap_or_else(|e| ("error", e.to_string()))
        };
        if let Ok(o) = &res {
            after_done(db, id, &agent, &o.output);
        }
        emit(Event::Job(ev(status, message)));
        Step::Processed(id)
    }

    fn execute(&self, id: i64, agent: &str, input_s: &str, model: &str, m: &super::ModeCfg, emit: &dyn Fn(Event)) -> Result<Outcome, ollama::ChatError> {
        use ollama::ChatError;
        let input: Value = serde_json::from_str(input_s).map_err(|_| ChatError::Fatal("Eingabe ist kein gültiges JSON".into()))?;
        let prep = agents::prepare(agent, &input, m.num_ctx as usize * 2).map_err(ChatError::Fatal)?;
        let cpus = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4);
        let opts = ollama::ChatOptions {
            num_ctx: m.num_ctx,
            num_thread: m.num_thread.map(|t| t.min(cpus)),
            temperature: prep.temperature,
            num_predict: prep.num_predict,
            keep_alive: m.keep_alive,
            timeout: TIMEOUT,
            max_duration: MAX_DURATION,
        };
        let mut messages = prep.messages.clone();
        let (mut transient_left, mut repair_left) = (2, 1);
        let mut out = Outcome::default();
        let mut backoff = Duration::from_secs(2);
        loop {
            let (mut chars, mut tail, mut last) = (0usize, String::new(), Instant::now());
            let mut on_delta = |d: &str| {
                chars += d.chars().count();
                tail.push_str(d);
                if tail.len() > 600 {
                    let cut = tail.char_indices().map(|(i, _)| i).find(|&i| i >= tail.len() - 400).unwrap_or(0);
                    tail.drain(..cut);
                }
                if last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    emit(Event::Token(TokenEvent { id, chars, tail: tail.clone() }));
                }
            };
            match ollama::chat(model, &messages, Some(&prep.schema), &opts, &self.cancel, &mut on_delta) {
                Ok(r) => {
                    out.tokens_in += r.tokens_in.unwrap_or(0);
                    out.tokens_out += r.tokens_out.unwrap_or(0);
                    out.duration_ms += r.duration_ms as i64;
                    let problem = match schema::extract_json(&r.content) {
                        Some(v) => match schema::validate(&v, &prep.schema) {
                            Ok(()) => {
                                out.output = agents::postprocess(agent, &input, v);
                                return Ok(out);
                            }
                            Err(errs) => errs.into_iter().take(5).collect::<Vec<_>>().join("; "),
                        },
                        None => "Antwort enthält kein JSON".to_string(),
                    };
                    if repair_left == 0 {
                        return Err(ChatError::Fatal(format!("Antwort entspricht nicht dem Schema: {problem}")));
                    }
                    repair_left -= 1;
                    messages.push(json!({"role": "assistant", "content": r.content.chars().take(4000).collect::<String>()}));
                    messages.push(json!({"role": "user", "content": format!("Die Antwort ist ungültig ({problem}). Antworte erneut ausschließlich mit gültigem JSON gemäß Schema.")}));
                }
                Err(ChatError::Transient(e)) if transient_left > 0 => {
                    transient_left -= 1;
                    emit(Event::Job(JobEvent { id, agent: agent.into(), status: "running".into(), message: format!("Erneuter Versuch nach Fehler: {e}"), ..Default::default() }));
                    let t0 = Instant::now();
                    while t0.elapsed() < backoff {
                        if self.cancel.load(Ordering::SeqCst) {
                            return Err(ChatError::Cancelled);
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    backoff *= 2;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

#[derive(Default)]
struct Outcome {
    output: Value,
    tokens_in: i64,
    tokens_out: i64,
    duration_ms: i64,
}

/// Nachverarbeitung abgeschlossener Aufträge (z. B. KI-Teil des Matching-Berichts).
fn after_done(db: &Db, job_id: i64, agent: &str, output: &Value) {
    if agent == "profile_matcher" {
        let _ = crate::matching::apply_ai(&mut db.conn(), job_id, output);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex as M};

    /// Mini-Ollama: /api/version, /api/tags, /api/chat (Antworten aus einer Liste, gestreamt).
    pub fn mock_ollama(replies: Arc<M<Vec<(u16, String, u64)>>>, seen: Arc<M<Vec<Value>>>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let replies = replies.clone();
                let seen = seen.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut first = String::new();
                    r.read_line(&mut first).ok();
                    let mut len = 0usize;
                    loop {
                        let mut h = String::new();
                        if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                            break;
                        }
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                            len = v.trim().parse().unwrap_or(0);
                        }
                    }
                    let mut body = vec![0u8; len];
                    r.read_exact(&mut body).ok();
                    let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                    let head = |code: u16| format!("HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n");
                    match path.as_str() {
                        "/api/version" => {
                            let _ = write!(s, "{}{{\"version\":\"0.0-mock\"}}", head(200));
                        }
                        "/api/tags" => {
                            let _ = write!(s, "{}{{\"models\":[{{\"name\":\"qwen2.5:1.5b\",\"size\":986000000}}]}}", head(200));
                        }
                        "/api/chat" => {
                            seen.lock().unwrap().push(serde_json::from_slice(&body).unwrap_or(Value::Null));
                            let next = {
                                let mut q = replies.lock().unwrap();
                                if q.is_empty() { (200, "{}".to_string(), 0) } else { q.remove(0) }
                            };
                            let (code, content, delay) = next;
                            if code != 200 {
                                let _ = write!(s, "{}{{\"error\":\"mock\"}}", head(code));
                                return;
                            }
                            let _ = write!(s, "{}", head(200));
                            let chunks: Vec<String> = content.chars().collect::<Vec<_>>().chunks(8).map(|c| c.iter().collect()).collect();
                            for c in chunks {
                                let line = json!({"message": {"role": "assistant", "content": c}, "done": false});
                                if writeln!(s, "{line}").is_err() {
                                    return;
                                }
                                let _ = s.flush();
                                if delay > 0 {
                                    std::thread::sleep(Duration::from_millis(delay));
                                }
                            }
                            let _ = writeln!(s, "{}", json!({"message": {"role": "assistant", "content": ""}, "done": true, "prompt_eval_count": 120, "eval_count": 40}));
                        }
                        _ => {
                            let _ = write!(s, "{}{{}}", head(404));
                        }
                    }
                });
            }
        });
        addr
    }

    fn job_text() -> String {
        "Data Analyst (m/w/d) bei Muster GmbH in Bielefeld. Ihr Profil: SQL, Power BI und sehr gute Englischkenntnisse. Aufgaben: Reporting.".into()
    }

    fn valid_analysis() -> String {
        json!({"title": "Data Analyst", "company": "Muster GmbH", "location": "Bielefeld", "remote": "unknown", "tasks": ["Reporting"],
            "must_have": ["SQL", "Power BI"], "nice_to_have": [], "skills": ["SQL"], "languages": ["Englisch"]}).to_string()
    }

    fn req(agent: &str, input: Value) -> EnqueueRequest {
        EnqueueRequest { agent: agent.into(), input, priority: 2, ref_type: String::new(), ref_id: None, fresh: false }
    }

    /// Ein Test für alles, was den Mock-Server braucht (Umgebungsvariable ist prozessweit).
    #[test]
    fn queue_end_to_end_with_mock_ollama() {
        let replies = Arc::new(M::new(Vec::new()));
        let seen = Arc::new(M::new(Vec::new()));
        let addr = mock_ollama(replies.clone(), seen.clone());
        std::env::set_var("CAREER_OS_OLLAMA_ADDR", &addr);
        let db = Db::open_in_memory().unwrap();
        // Mindestspeicher für Tests aushebeln: Performance-Modus (600 MB)
        db.conn().execute("INSERT INTO settings (key, value) VALUES ('ai.mode', '\"performance\"')", []).unwrap();
        let q = Queue::default();
        let events = Arc::new(M::new(Vec::<String>::new()));
        let ev2 = events.clone();
        let emit = move |e: Event| {
            if let Event::Job(j) = e {
                ev2.lock().unwrap().push(format!("{}:{}", j.id, j.status));
            }
        };

        // 1) Schemafehler → Reparaturversuch → gültig; Nachprüfung entfernt Unbelegtes
        replies.lock().unwrap().extend([(200, "keine JSON-Antwort".to_string(), 0), (200, valid_analysis(), 0)]);
        let j = q.enqueue(&db, req("job_analyst", json!({"text": job_text()}))).unwrap();
        assert_eq!(j["status"], "queued");
        assert_eq!(j["model"], "qwen2.5:1.5b");
        assert_eq!(q.process_next(&db, &emit), Step::Processed(j["id"].as_i64().unwrap()));
        let done = get(&db, j["id"].as_i64().unwrap()).unwrap();
        assert_eq!(done["status"], "done", "{done}");
        assert_eq!(done["tokens_in"], 240);
        assert_eq!(done["output"]["must_have"], json!(["SQL", "Power BI"]));
        assert_eq!(done["cost_eur"], 0.0);
        let s = seen.lock().unwrap().clone();
        assert_eq!(s.len(), 2);
        assert!(s[0]["format"]["required"].is_array(), "Schema wird als format gesendet");
        assert_eq!(s[0]["options"]["num_ctx"], 8192);
        assert_eq!(s[1]["messages"].as_array().unwrap().len(), 4, "Reparatur-Nachricht angehängt");
        assert!(s[0]["messages"][1]["content"].as_str().unwrap().contains("<<<DATEN"));

        // 2) Cache: gleiche Eingabe → sofort fertig, kein Modellaufruf
        let c = q.enqueue(&db, req("job_analyst", json!({"text": job_text()}))).unwrap();
        assert_eq!(c["status"], "done");
        assert_eq!(c["cached"], true);
        assert_eq!(seen.lock().unwrap().len(), 2);
        assert_eq!(q.process_next(&db, &emit), Step::Idle);

        // 3) Vorübergehender Fehler (HTTP 503) → Wiederholung → Erfolg
        replies.lock().unwrap().extend([(503, String::new(), 0), (200, json!({"text": "Kurz.", "notes": ""}).to_string(), 0)]);
        let t = q.enqueue(&db, req("text_editor", json!({"action": "shorten", "text": "Das ist ein etwas zu langer Satz."}))).unwrap();
        q.process_next(&db, &emit);
        assert_eq!(get(&db, t["id"].as_i64().unwrap()).unwrap()["status"], "done");

        // 4) Pause hält die Warteschlange an; Priorität 1 vor 2
        db.conn().execute("INSERT INTO settings (key, value) VALUES ('ai.paused', 'true')", []).unwrap();
        let low = q.enqueue(&db, req("text_editor", json!({"action": "correct", "text": "Fehlr im Satz."}))).unwrap();
        let mut hi = req("text_editor", json!({"action": "correct", "text": "Noch ein Fehlr."}));
        hi.priority = 1;
        let high = q.enqueue(&db, hi).unwrap();
        assert_eq!(q.process_next(&db, &emit), Step::Paused);
        db.conn().execute("DELETE FROM settings WHERE key = 'ai.paused'", []).unwrap();
        replies.lock().unwrap().extend([(200, json!({"text": "Noch ein Fehler."}).to_string(), 0), (200, json!({"text": "Fehler im Satz."}).to_string(), 0)]);
        assert_eq!(q.process_next(&db, &emit), Step::Processed(high["id"].as_i64().unwrap()));
        assert_eq!(q.process_next(&db, &emit), Step::Processed(low["id"].as_i64().unwrap()));

        // 5) Abbruch während des Streamings
        replies.lock().unwrap().push((200, "x".repeat(400), 40));
        let slow = q.enqueue(&db, req("text_editor", json!({"action": "rephrase", "text": "Bitte langsam umformulieren."}))).unwrap();
        let sid = slow["id"].as_i64().unwrap();
        std::thread::scope(|sc| {
            sc.spawn(|| {
                let t0 = Instant::now();
                while q.current() != Some(sid) && t0.elapsed() < Duration::from_secs(5) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                std::thread::sleep(Duration::from_millis(200));
                q.cancel(&db, sid).unwrap();
            });
            q.process_next(&db, &emit);
        });
        assert_eq!(get(&db, sid).unwrap()["status"], "cancelled");

        // 6) Wiederholen, Abbruch eines wartenden Auftrags, Statistik, Wiederherstellung
        q.retry(&db, sid).unwrap();
        q.cancel(&db, sid).unwrap();
        assert_eq!(get(&db, sid).unwrap()["status"], "cancelled");
        assert!(q.retry(&db, j["id"].as_i64().unwrap()).is_err());
        db.conn().execute("UPDATE ai_jobs SET status = 'running' WHERE id = ?1", [sid]).unwrap();
        assert_eq!(q.recover(&db).unwrap(), 1);
        q.cancel(&db, sid).unwrap();
        let st = stats(&db).unwrap();
        assert_eq!(st.cached, 1);
        assert_eq!(st.cost_eur, 0.0);
        assert!(st.tokens_out > 0);
        assert!(list(&db, None, None, 50).unwrap().len() >= 6);
        assert!(events.lock().unwrap().iter().any(|e| e.ends_with(":cancelled")));

        // 7) Nicht verfügbarer Agent und ungültige Eingaben
        assert!(q.enqueue(&db, req("analytics", json!({}))).is_err(), "ohne Kennzahlen");
        assert!(q.enqueue(&db, req("unbekannt", json!({}))).is_err());
        assert!(q.enqueue(&db, req("research", json!({}))).is_err(), "ungültige Eingabe");
        assert!(q.enqueue(&db, req("text_editor", json!({"action": "hack", "text": "x"}))).is_err());

        // 8) Profil-Matching: Bericht erhält KI-Teil und Hybrid-Score
        crate::matching::tests::seed_application(&db);
        let report = crate::matching::analyze_application(&mut db.conn(), 1).unwrap();
        let input = crate::matching::ai_input(&db.conn(), &report).unwrap();
        let n = input["requirements"].as_array().unwrap().len();
        let assessments: Vec<Value> = (1..=n).map(|i| json!({"id": i, "status": "met", "evidence": "SQL"})).collect();
        replies.lock().unwrap().push((200, json!({"assessments": assessments, "overall": 70, "summary": "passt"}).to_string(), 0));
        let mut r = req("profile_matcher", input);
        r.ref_type = "application".into();
        r.ref_id = Some(1);
        let mj = q.enqueue(&db, r).unwrap();
        crate::matching::link_ai_job(&db.conn(), report.id, mj["id"].as_i64().unwrap()).unwrap();
        q.process_next(&db, &emit);
        let latest = crate::matching::latest(&db.conn(), "application", 1).unwrap().unwrap();
        assert!(latest["ai_score"].as_f64().is_some(), "{latest}");
        assert!(latest["hybrid_score"].as_f64().is_some());
        // 9) Ollama nicht erreichbar → klare Ablehnung, nichts wird eingereiht
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        std::env::set_var("CAREER_OS_OLLAMA_ADDR", &free);
        let before = list(&db, None, None, 500).unwrap().len();
        let err = q.enqueue(&db, req("job_analyst", json!({"text": job_text()}))).unwrap_err().to_string();
        assert!(err.contains("nicht erreichbar"), "{err}");
        assert_eq!(list(&db, None, None, 500).unwrap().len(), before);
        std::env::remove_var("CAREER_OS_OLLAMA_ADDR");
    }

    /// Qualitätstest mit echtem Modell (nicht im CI): `cargo test quality_real_model -- --ignored --nocapture`
    /// Voraussetzung: laufendes Ollama mit `qwen2.5:1.5b`. Gibt gemessene Werte aus; prüft Schema und Belegbarkeit.
    #[test]
    #[ignore]
    fn quality_real_model() {
        let db = Db::open_in_memory().unwrap();
        let q = Queue::default();
        let cases = [
            ("job_analyst", "DE", json!({"text": "Data Analyst (m/w/d) – Muster GmbH, Bielefeld, hybrid\nDeine Aufgaben\n- Aufbau von Reports und Dashboards\n- Datenaufbereitung mit SQL\nDein Profil\n- Abgeschlossenes Studium der Wirtschaftsinformatik oder vergleichbar\n- Sehr gute SQL-Kenntnisse, Power BI\n- Python ist von Vorteil\n- Sehr gute Deutsch- und gute Englischkenntnisse\nBewerbungsfrist: 31.01.2027"})),
            ("job_analyst", "EN", json!({"text": "Junior Business Analyst – Example Ltd, Berlin (remote possible)\nResponsibilities\n- Analyse processes and requirements\n- Create reports in Excel and Tableau\nRequirements\n- Degree in business informatics or similar\n- Strong SQL skills\n- Nice to have: Python\n- Fluent English"})),
            ("text_editor", "DE", json!({"action": "shorten", "text": "Im Rahmen meiner Tätigkeit als Werkstudent im Controlling war ich verantwortlich für die Erstellung von monatlichen Reports mit SQL und Power BI und habe dabei eng mit den Fachabteilungen zusammengearbeitet."})),
            ("text_editor", "EN", json!({"action": "translate_en", "text": "Ich habe Reports mit SQL und Power BI erstellt."})),
            ("cv_import", "DE", json!({"text": "Max Muster\nBerufserfahrung\n04/2023 – heute Werkstudent Controlling, Muster GmbH, Bielefeld\nAusbildung\n2019 – 2023 B.Sc. Wirtschaftsinformatik, FH Bielefeld\nKenntnisse: SQL, Power BI, Excel\nSprachen: Deutsch (Muttersprache), Englisch (C1)"})),
        ];
        let mut failed = 0;
        for (agent, lang, input) in cases {
            let j = q.enqueue(&db, req(agent, input)).expect("Ollama/Modell verfügbar?");
            let id = j["id"].as_i64().unwrap();
            q.process_next(&db, &|_| {});
            let r = get(&db, id).unwrap();
            let warnings = r["output"]["_warnings"].as_array().map(|a| a.len()).unwrap_or(0);
            println!("{agent} [{lang}] status={} model={} tokens={}→{} dauer={}ms warnungen={warnings}\n  {}", r["status"], r["model"], r["tokens_in"], r["tokens_out"], r["duration_ms"], r["output"]);
            if r["status"] != "done" {
                failed += 1;
                println!("  FEHLER: {}", r["error"]);
            }
        }
        assert_eq!(failed, 0, "{failed} Fälle ohne gültiges Ergebnis");
    }
}

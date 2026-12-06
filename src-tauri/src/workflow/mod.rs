//! Workflow Center (Phase 5): grafische, ausführbare Workflows. Katalog → `catalog`, Graph/Validierung →
//! `graph`, Ausführung → `engine`. Hier: Verwaltung (CRUD, Vorlagen W4, Läufe, Freigaben).

pub mod catalog;
pub mod engine;
pub mod graph;

use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Vordefinierte Workflows (W4). Standardmäßig deaktiviert; werden beim Start ergänzt, falls sie fehlen.
pub fn builtins() -> Vec<(&'static str, &'static str, &'static str, Value)> {
    vec![
        (
            "application_pipeline",
            "Neue Bewerbung → Unterlagen vorbereiten",
            "Anzeige → Matching → Analyse → Recherche → Lebenslauf/Anschreiben aus Muster → an Anzeige anpassen → Prüfung → Freigabe → PDF → Aufgabe „absenden“. Bei niedrigem Score nur eine Prüfaufgabe.",
            json!({"nodes": [
                {"id": "t", "type": "trigger.application_created", "x": 0, "y": 0},
                {"id": "match", "type": "action.match_rules", "x": 0, "y": 110, "continue_on_error": true},
                {"id": "fit", "type": "condition.compare", "label": "Score ≥ 50?", "x": 0, "y": 220, "config": {"field": "score", "op": ">=", "value": "50"}},
                {"id": "analyse", "type": "agent.job_analysis", "x": -160, "y": 330, "continue_on_error": true},
                {"id": "research", "type": "agent.research", "x": -160, "y": 440},
                {"id": "cv", "type": "action.generate_document", "label": "Lebenslauf erzeugen", "x": -160, "y": 550, "config": {"kind": "cv"}, "continue_on_error": true},
                {"id": "letter", "type": "action.generate_document", "label": "Anschreiben erzeugen", "x": -160, "y": 660, "config": {"kind": "cover_letter"}, "continue_on_error": true},
                {"id": "tailor", "type": "action.tailor_documents", "x": -160, "y": 770, "continue_on_error": true},
                {"id": "qa", "type": "action.qa_documents", "x": -160, "y": 880},
                {"id": "ok", "type": "approval.manual", "x": -160, "y": 990, "config": {"message": "Angepasste Unterlagen für {{company}} im Document Studio prüfen (Reiter „Anzeige“), QA-Hinweise klären, dann freigeben"}},
                {"id": "pdf", "type": "action.compile_pdf", "x": -160, "y": 1100, "continue_on_error": true},
                {"id": "send", "type": "action.create_task", "label": "Aufgabe: absenden", "x": -160, "y": 1210, "config": {"title": "Bewerbung bei {{company}} absenden ({{position}})", "due_days": 2, "priority": "1"}},
                {"id": "low", "type": "action.create_task", "label": "Aufgabe: Passung prüfen", "x": 200, "y": 330, "config": {"title": "Passt {{position}} bei {{company}}? Score {{score}} – prüfen", "due_days": 3, "priority": "3"}}
            ], "edges": [
                {"source": "t", "target": "match"}, {"source": "match", "target": "fit"},
                {"source": "fit", "target": "analyse", "branch": "true"}, {"source": "fit", "target": "low", "branch": "false"},
                {"source": "analyse", "target": "research"}, {"source": "research", "target": "cv"}, {"source": "cv", "target": "letter"},
                {"source": "letter", "target": "tailor"}, {"source": "tailor", "target": "qa"}, {"source": "qa", "target": "ok"},
                {"source": "ok", "target": "pdf", "branch": "approved"}, {"source": "pdf", "target": "send"}
            ]}),
        ),
        (
            "email_pipeline",
            "E-Mail → Zuordnung → Antwortentwurf",
            "Neue E-Mail → Klassifikation → zugeordnet? → Antwortentwurf (Versand nur nach Freigabe in der Inbox) → Prüfaufgabe; sonst Aufgabe „zuordnen“.",
            json!({"nodes": [
                {"id": "t", "type": "trigger.email_received", "x": 0, "y": 0, "config": {"categories": "invitation,request,offer"}},
                {"id": "cls", "type": "action.classify_email", "x": 0, "y": 110},
                {"id": "has", "type": "condition.compare", "label": "Bewerbung zugeordnet?", "x": 0, "y": 220, "config": {"field": "has_application", "op": "==", "value": "true"}},
                {"id": "draft", "type": "action.draft_reply", "x": -160, "y": 330, "config": {"intent": "auto"}},
                {"id": "check", "type": "action.create_task", "label": "Aufgabe: Entwurf prüfen", "x": -160, "y": 440, "config": {"title": "Antwort an {{company}} prüfen und freigeben", "due_days": 0, "priority": "1"}},
                {"id": "assign", "type": "action.create_task", "label": "Aufgabe: zuordnen", "x": 200, "y": 330, "config": {"title": "E-Mail „{{email.subject}}“ einer Bewerbung zuordnen", "due_days": 0, "priority": "2"}}
            ], "edges": [
                {"source": "t", "target": "cls"}, {"source": "cls", "target": "has"},
                {"source": "has", "target": "draft", "branch": "true"}, {"source": "has", "target": "assign", "branch": "false"},
                {"source": "draft", "target": "check"}
            ]}),
        ),
        (
            "interview_prep",
            "Interviewtermin → Vorbereitung",
            "Neuer Interviewtermin → Unternehmensrecherche → Interviewfragen → Selbstpräsentation (Interview Center) → Vorbereitungsblock am Vortag → Aufgabe.",
            json!({"nodes": [
                {"id": "t", "type": "trigger.appointment_created", "x": 0, "y": 0, "config": {"kind": "interview"}},
                {"id": "research", "type": "agent.research", "x": 0, "y": 110},
                {"id": "questions", "type": "agent.interview_questions", "x": 0, "y": 220},
                {"id": "pitch", "type": "agent.self_presentation", "x": 0, "y": 330},
                {"id": "block", "type": "action.create_appointment", "label": "Vorbereitungsblock", "x": 0, "y": 440, "config": {"title": "Vorbereitung: {{company}}", "kind": "preparation", "offset_hours": -24, "duration_minutes": 90}},
                {"id": "task", "type": "action.create_task", "label": "Aufgabe: vorbereiten", "x": 0, "y": 550, "config": {"title": "Interview {{company}} vorbereiten: Unternehmen, Fragen, Selbstpräsentation", "due_days": -1, "priority": "1"}}
            ], "edges": [
                {"source": "t", "target": "research"}, {"source": "research", "target": "questions"}, {"source": "questions", "target": "pitch"},
                {"source": "pitch", "target": "block"}, {"source": "block", "target": "task"}
            ]}),
        ),
        (
            "daily_briefing",
            "Daily Briefing",
            "Werktags 08:00 (bei geöffneter App): E-Mails abrufen (falls Konto verbunden) und Briefing aus Terminen, Aufgaben, neuen Stellen und offenen E-Mails erstellen.",
            json!({"nodes": [
                {"id": "t", "type": "trigger.schedule", "x": 0, "y": 0, "config": {"time": "08:00", "days": "weekdays"}},
                {"id": "mail", "type": "integration.mail_sync", "x": 0, "y": 110, "continue_on_error": true},
                {"id": "brief", "type": "action.report", "x": 0, "y": 220}
            ], "edges": [{"source": "t", "target": "mail"}, {"source": "mail", "target": "brief"}]}),
        ),
    ]
}

fn trigger_kind(g: &graph::Graph) -> String {
    g.nodes.iter().find(|n| n.kind.starts_with("trigger.")).map(|n| n.kind.clone()).unwrap_or_else(|| "trigger.manual".into())
}

pub fn ensure_builtins(conn: &Connection) -> AppResult<()> {
    for (key, name, desc, g) in builtins() {
        let gr: graph::Graph = serde_json::from_value(g.clone())?;
        conn.execute(
            "INSERT OR IGNORE INTO workflows (name, description, builtin_key, enabled, graph, trigger_kind) VALUES (?1, ?2, ?3, 0, ?4, ?5)",
            params![name, desc, key, g.to_string(), trigger_kind(&gr)],
        )?;
    }
    Ok(())
}

const WF_COLS: &str = "w.id, w.name, w.description, w.builtin_key, w.enabled, w.graph, w.trigger_kind, w.last_run_at, w.created_at, w.updated_at,
  (SELECT COUNT(*) FROM workflow_runs r WHERE r.workflow_id = w.id),
  (SELECT status FROM workflow_runs r WHERE r.workflow_id = w.id ORDER BY r.id DESC LIMIT 1),
  (SELECT COUNT(*) FROM workflow_runs r WHERE r.workflow_id = w.id AND r.status IN ('queued','running','waiting'))";

fn wf_row(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let gs: String = r.get(5)?;
    let g: Value = serde_json::from_str(&gs).unwrap_or(json!({"nodes": [], "edges": []}));
    let warnings = graph::parse(&gs).ok().and_then(|g| graph::validate(&g).ok()).map(|c| c.warnings).unwrap_or_default();
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "builtin_key": r.get::<_, Option<String>>(3)?,
        "enabled": r.get::<_, i64>(4)? == 1, "graph": g, "trigger_kind": r.get::<_, String>(6)?, "last_run_at": r.get::<_, Option<String>>(7)?,
        "created_at": r.get::<_, String>(8)?, "updated_at": r.get::<_, String>(9)?, "run_count": r.get::<_, i64>(10)?,
        "last_status": r.get::<_, Option<String>>(11)?, "active_runs": r.get::<_, i64>(12)?, "warnings": warnings,
    }))
}

pub fn list(conn: &Connection) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(&format!("SELECT {WF_COLS} FROM workflows w ORDER BY w.builtin_key IS NULL, w.id"))?;
    let v = st.query_map([], wf_row)?.collect::<Result<_, _>>()?;
    Ok(v)
}

pub fn get(conn: &Connection, id: i64) -> AppResult<Value> {
    conn.query_row(&format!("SELECT {WF_COLS} FROM workflows w WHERE w.id = ?1"), [id], wf_row).optional()?.ok_or_else(|| AppError::NotFound(format!("Workflow #{id}")))
}

/// Speichert einen Workflow (neu oder Änderung). Nur gültige Graphen werden gespeichert.
pub fn save(conn: &Connection, id: Option<i64>, name: &str, description: &str, g: &Value) -> AppResult<Value> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::Validation("Name fehlt oder ist zu lang (max. 120 Zeichen)".into()));
    }
    if description.chars().count() > 1000 {
        return Err(AppError::Validation("Beschreibung ist zu lang (max. 1000 Zeichen)".into()));
    }
    let gr: graph::Graph = serde_json::from_value(g.clone()).map_err(|e| AppError::Validation(format!("Ungültiges Workflow-Format: {e}")))?;
    graph::validate(&gr).map_err(|e| AppError::Validation(e.join(" · ")))?;
    let canon = serde_json::to_string(&gr)?;
    let tk = trigger_kind(&gr);
    let id = match id {
        Some(id) => {
            let n = conn.execute(
                "UPDATE workflows SET name = ?2, description = ?3, graph = ?4, trigger_kind = ?5, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
                params![id, name, description.trim(), canon, tk],
            )?;
            if n == 0 {
                return Err(AppError::NotFound(format!("Workflow #{id}")));
            }
            id
        }
        None => {
            conn.execute("INSERT INTO workflows (name, description, graph, trigger_kind) VALUES (?1, ?2, ?3, ?4)", params![name, description.trim(), canon, tk])?;
            conn.last_insert_rowid()
        }
    };
    get(conn, id)
}

pub fn set_enabled(conn: &Connection, id: i64, enabled: bool) -> AppResult<Value> {
    if enabled {
        let gs: String = conn.query_row("SELECT graph FROM workflows WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or_else(|| AppError::NotFound(format!("Workflow #{id}")))?;
        let g = graph::parse(&gs).map_err(AppError::Validation)?;
        graph::validate(&g).map_err(|e| AppError::Validation(e.join(" · ")))?;
    }
    conn.execute("UPDATE workflows SET enabled = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1", params![id, enabled as i64])?;
    get(conn, id)
}

pub fn delete(conn: &Connection, id: i64) -> AppResult<()> {
    let key: Option<Option<String>> = conn.query_row("SELECT builtin_key FROM workflows WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    match key {
        None => Err(AppError::NotFound(format!("Workflow #{id}"))),
        Some(Some(_)) => Err(AppError::Validation("Vordefinierte Workflows können nur deaktiviert oder zurückgesetzt werden".into())),
        Some(None) => {
            conn.execute("DELETE FROM workflows WHERE id = ?1", [id])?;
            Ok(())
        }
    }
}

pub fn duplicate(conn: &Connection, id: i64) -> AppResult<Value> {
    let (name, desc, g): (String, String, String) = conn.query_row("SELECT name, description, graph FROM workflows WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?.ok_or_else(|| AppError::NotFound(format!("Workflow #{id}")))?;
    let copy: String = format!("{name} (Kopie)").chars().take(120).collect();
    save(conn, None, &copy, &desc, &serde_json::from_str(&g)?)
}

/// Vordefinierten Workflow auf die Vorlage zurücksetzen (bleibt deaktiviert/aktiviert wie zuvor).
pub fn reset_builtin(conn: &Connection, id: i64) -> AppResult<Value> {
    let key: Option<String> = conn.query_row("SELECT builtin_key FROM workflows WHERE id = ?1", [id], |r| r.get(0)).optional()?.flatten();
    let Some((_, name, desc, g)) = key.and_then(|k| builtins().into_iter().find(|b| b.0 == k)) else {
        return Err(AppError::Validation("Kein vordefinierter Workflow".into()));
    };
    save(conn, Some(id), name, desc, &g)
}

const RUN_COLS: &str = "r.id, r.workflow_id, w.name, r.status, r.trigger, r.ref_type, r.ref_id, r.depth, r.current_node, r.error, r.created_at, r.started_at, r.finished_at,
  (SELECT COUNT(*) FROM workflow_steps s WHERE s.run_id = r.id AND s.status IN ('ok','skipped','error')),
  (SELECT COUNT(*) FROM workflow_steps s WHERE s.run_id = r.id AND s.status = 'waiting' AND s.node_type = 'approval.manual'),
  json_array_length(r.graph, '$.nodes')";

fn run_row(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "workflow_id": r.get::<_, i64>(1)?, "workflow": r.get::<_, String>(2)?, "status": r.get::<_, String>(3)?,
        "trigger": r.get::<_, String>(4)?, "ref_type": r.get::<_, String>(5)?, "ref_id": r.get::<_, Option<i64>>(6)?, "depth": r.get::<_, i64>(7)?,
        "current_node": r.get::<_, String>(8)?, "error": r.get::<_, String>(9)?, "created_at": r.get::<_, String>(10)?,
        "started_at": r.get::<_, Option<String>>(11)?, "finished_at": r.get::<_, Option<String>>(12)?, "steps_done": r.get::<_, i64>(13)?,
        "approval_pending": r.get::<_, i64>(14)? > 0, "steps_total": r.get::<_, i64>(15)?,
    }))
}

pub fn runs(conn: &Connection, workflow_id: Option<i64>, limit: i64) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(&format!(
        "SELECT {RUN_COLS} FROM workflow_runs r JOIN workflows w ON w.id = r.workflow_id WHERE (?1 IS NULL OR r.workflow_id = ?1) ORDER BY r.id DESC LIMIT ?2"
    ))?;
    let v = st.query_map(params![workflow_id, limit.clamp(1, 500)], run_row)?.collect::<Result<_, _>>()?;
    Ok(v)
}

/// Bezeichnung des auslösenden Objekts (für Monitor/Freigaben)
fn ref_label(conn: &Connection, ref_type: &str, id: Option<i64>) -> AppResult<String> {
    let Some(id) = id else { return Ok(String::new()) };
    let sql = match ref_type {
        "application" => "SELECT a.position || ' · ' || c.name FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1",
        "job" => "SELECT title || ' · ' || company FROM jobs WHERE id = ?1",
        "email" => "SELECT subject || ' (' || from_addr || ')' FROM emails WHERE id = ?1",
        "appointment" => "SELECT title || ' · ' || replace(starts_at, 'T', ' ') FROM appointments WHERE id = ?1",
        _ => return Ok(String::new()),
    };
    Ok(conn.query_row(sql, [id], |r| r.get::<_, String>(0)).optional()?.unwrap_or_else(|| format!("#{id} (gelöscht)")))
}

pub fn run_detail(conn: &Connection, id: i64) -> AppResult<Value> {
    let mut run = conn
        .query_row(&format!("SELECT {RUN_COLS} FROM workflow_runs r JOIN workflows w ON w.id = r.workflow_id WHERE r.id = ?1"), [id], run_row)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Lauf #{id}")))?;
    let (graph_s, payload): (String, String) = conn.query_row("SELECT graph, payload FROM workflow_runs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    run["graph"] = serde_json::from_str(&graph_s).unwrap_or(Value::Null);
    run["payload"] = serde_json::from_str(&payload).unwrap_or(Value::Null);
    run["ref_label"] = json!(ref_label(conn, run["ref_type"].as_str().unwrap_or(""), run["ref_id"].as_i64())?);
    let mut st = conn.prepare(
        "SELECT s.node_id, s.node_type, s.status, s.output, s.message, s.ai_job_id, s.attempts, s.started_at, s.finished_at, j.model, j.duration_ms, j.cost_eur, j.status
         FROM workflow_steps s LEFT JOIN ai_jobs j ON j.id = s.ai_job_id WHERE s.run_id = ?1 ORDER BY s.id",
    )?;
    let steps: Vec<Value> = st
        .query_map([id], |r| {
            Ok(json!({"node_id": r.get::<_, String>(0)?, "node_type": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?,
                "output": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or(Value::Null), "message": r.get::<_, String>(4)?,
                "ai_job_id": r.get::<_, Option<i64>>(5)?, "attempts": r.get::<_, i64>(6)?, "started_at": r.get::<_, String>(7)?, "finished_at": r.get::<_, Option<String>>(8)?,
                "model": r.get::<_, Option<String>>(9)?, "duration_ms": r.get::<_, Option<i64>>(10)?, "cost_eur": r.get::<_, Option<f64>>(11)?, "ai_status": r.get::<_, Option<String>>(12)?}))
        })?
        .collect::<Result<_, _>>()?;
    run["steps"] = json!(steps);
    let mut st = conn.prepare("SELECT node_id, entity, entity_id, created_at FROM workflow_effects WHERE run_id = ?1 ORDER BY id")?;
    let effects: Vec<Value> = st
        .query_map([id], |r| Ok(json!({"node_id": r.get::<_, String>(0)?, "entity": r.get::<_, String>(1)?, "entity_id": r.get::<_, i64>(2)?, "created_at": r.get::<_, String>(3)?})))?
        .collect::<Result<_, _>>()?;
    run["effects"] = json!(effects);
    Ok(run)
}

/// Offene Freigaben aller Läufe
pub fn approvals(conn: &Connection) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT s.run_id, s.node_id, s.output, s.started_at, w.name, r.ref_type, r.ref_id FROM workflow_steps s
         JOIN workflow_runs r ON r.id = s.run_id JOIN workflows w ON w.id = r.workflow_id
         WHERE s.status = 'waiting' AND s.node_type = 'approval.manual' AND r.status = 'waiting' ORDER BY s.id",
    )?;
    let rows: Vec<(Value, String, Option<i64>)> = st
        .query_map([], |r| {
            let out: Value = serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(json!({}));
            let rt: String = r.get(5)?;
            let rid: Option<i64> = r.get(6)?;
            let v = json!({"run_id": r.get::<_, i64>(0)?, "node_id": r.get::<_, String>(1)?, "message": out["message"], "since": r.get::<_, String>(3)?,
                "workflow": r.get::<_, String>(4)?, "ref_type": rt, "ref_id": rid});
            Ok((v, rt, rid))
        })?
        .collect::<Result<_, _>>()?;
    rows.into_iter()
        .map(|(mut v, rt, rid)| {
            v["ref_label"] = json!(ref_label(conn, &rt, rid)?);
            Ok(v)
        })
        .collect()
}

/// Manueller Start (auch für Workflows mit Ereignis-Auslöser, z. B. zum Testen mit einer Bewerbung).
pub fn run_manual(conn: &Connection, id: i64, ref_type: &str, ref_id: Option<i64>) -> AppResult<i64> {
    if !matches!(ref_type, "" | "application" | "job" | "email" | "appointment") {
        return Err(AppError::Validation("Ungültiger Bezug".into()));
    }
    if let Some(r) = ref_id {
        let table = match ref_type {
            "application" => "applications",
            "job" => "jobs",
            "email" => "emails",
            "appointment" => "appointments",
            _ => return Err(AppError::Validation("Bezugstyp fehlt".into())),
        };
        if conn.query_row(&format!("SELECT 1 FROM {table} WHERE id = ?1"), [r], |_| Ok(())).optional()?.is_none() {
            return Err(AppError::NotFound(format!("Bezug #{r}")));
        }
    }
    engine::start_run(conn, engine::StartReq { workflow_id: id, trigger: "manual", ref_type, ref_id: if ref_type.is_empty() { None } else { ref_id }, payload: json!({}), dedup: None, depth: 0 })?
        .ok_or_else(|| AppError::Internal("Lauf konnte nicht angelegt werden".into()))
}

pub fn stats(conn: &Connection) -> AppResult<Value> {
    Ok(conn.query_row(
        "SELECT (SELECT COUNT(*) FROM workflows WHERE enabled = 1), (SELECT COUNT(*) FROM workflow_runs WHERE status IN ('queued','running')),
                (SELECT COUNT(*) FROM workflow_runs WHERE status = 'waiting'),
                (SELECT COUNT(*) FROM workflow_steps s JOIN workflow_runs r ON r.id = s.run_id WHERE s.status = 'waiting' AND s.node_type = 'approval.manual' AND r.status = 'waiting'),
                (SELECT COUNT(*) FROM workflow_runs WHERE status = 'error' AND created_at >= strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 day'))",
        [],
        |r| Ok(json!({"enabled": r.get::<_, i64>(0)?, "running": r.get::<_, i64>(1)?, "waiting": r.get::<_, i64>(2)?, "approvals": r.get::<_, i64>(3)?, "errors_24h": r.get::<_, i64>(4)?})),
    )?)
}

/// Letztes Briefing (Ausgabe des Knotens „Bericht“) für Dashboard/Workflow Center
pub fn latest_report(conn: &Connection) -> AppResult<Option<Value>> {
    Ok(conn
        .query_row(
            "SELECT s.output, s.finished_at, w.name FROM workflow_steps s JOIN workflow_runs r ON r.id = s.run_id JOIN workflows w ON w.id = r.workflow_id
             WHERE s.node_type = 'action.report' AND s.status = 'ok' ORDER BY s.id DESC LIMIT 1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?)),
        )
        .optional()?
        .map(|(o, at, wf)| {
            let mut v: Value = serde_json::from_str(&o).unwrap_or(json!({}));
            v["finished_at"] = json!(at);
            v["workflow"] = json!(wf);
            v
        }))
}

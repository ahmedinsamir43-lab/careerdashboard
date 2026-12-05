//! Bewerbungs-Domäne: Anlegen mit Unternehmenszuordnung, Statuswechsel mit Historie,
//! Kanban-Reihenfolge und Archivierung. Alle Mehrschritt-Änderungen laufen in Transaktionen.

use super::entities::{self, query_json};
use crate::error::{validation, AppError, AppResult};
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, Transaction};
use serde_json::{Map, Value};

pub const STATUSES: &[&str] = &[
    "draft",
    "applied",
    "screening",
    "interview",
    "second_interview",
    "offer",
    "accepted",
    "rejected",
    "withdrawn",
];

pub const HISTORY_SOURCES: &[&str] = &["manual", "rule", "workflow", "import"];

fn check_status(s: &str) -> AppResult<()> {
    if STATUSES.contains(&s) {
        Ok(())
    } else {
        validation(format!("Unbekannter Status: {s}"))
    }
}

/// Findet ein Unternehmen (Groß-/Kleinschreibung ignoriert) oder legt es an.
pub fn ensure_company(tx: &Connection, name: &str) -> AppResult<i64> {
    let name = name.trim();
    if name.is_empty() {
        return validation("Unternehmensname fehlt");
    }
    if name.len() > 300 {
        return validation("Unternehmensname ist zu lang");
    }
    if let Some(id) = tx
        .query_row("SELECT id FROM companies WHERE lower(name) = lower(?1)", [name], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    tx.execute("INSERT INTO companies (name) VALUES (?1)", [name])?;
    Ok(tx.last_insert_rowid())
}

fn next_sort_order(tx: &Connection, status: &str) -> AppResult<f64> {
    Ok(tx.query_row(
        "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM applications WHERE status = ?1 AND archived = 0",
        [status],
        |r| r.get(0),
    )?)
}

fn record_history(
    tx: &Transaction,
    id: i64,
    from: Option<&str>,
    to: &str,
    source: &str,
    note: &str,
) -> AppResult<()> {
    if !HISTORY_SOURCES.contains(&source) {
        return validation(format!("Unbekannte Quelle: {source}"));
    }
    tx.execute(
        "INSERT INTO application_status_history (application_id, from_status, to_status, source, note)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (id, from, to, source, note),
    )?;
    // Bewerbungsdatum automatisch setzen, sobald die Bewerbung den Entwurf verlässt.
    if to != "draft" && to != "withdrawn" {
        tx.execute(
            "UPDATE applications SET applied_on = date('now','localtime') WHERE id = ?1 AND applied_on IS NULL",
            [id],
        )?;
    }
    Ok(())
}

/// Entfernt `company_name` aus den Daten und setzt stattdessen `company_id`.
fn resolve_company(tx: &Connection, data: &mut Map<String, Value>) -> AppResult<()> {
    if let Some(v) = data.remove("company_name") {
        let name = v.as_str().ok_or_else(|| AppError::Validation("company_name muss Text sein".into()))?;
        let id = ensure_company(tx, name)?;
        data.insert("company_id".into(), Value::from(id));
    }
    Ok(())
}

/// Unternehmen ohne Bewerbungen und ohne eigene Angaben entfernen, damit keine Leichen bleiben.
fn remove_orphan_company(tx: &Connection, company_id: i64) -> AppResult<()> {
    tx.execute(
        "DELETE FROM companies WHERE id = ?1
           AND NOT EXISTS (SELECT 1 FROM applications WHERE company_id = ?1)
           AND website = '' AND industry = '' AND description = '' AND notes = ''",
        [company_id],
    )?;
    Ok(())
}

pub fn create(conn: &mut Connection, mut data: Map<String, Value>) -> AppResult<Value> {
    let status = match data.remove("status") {
        Some(Value::String(s)) => s,
        None | Some(Value::Null) => "draft".to_string(),
        _ => return validation("status muss Text sein"),
    };
    check_status(&status)?;
    let source = match data.remove("history_source") {
        Some(Value::String(s)) => s,
        _ => "manual".to_string(),
    };
    let tx = conn.transaction()?;
    resolve_company(&tx, &mut data)?;
    if !data.contains_key("company_id") {
        return validation("Unternehmen fehlt");
    }
    let d = entities::def("application")?;
    let mut cols = Vec::new();
    let mut vals = Vec::new();
    for (k, v) in &data {
        let (name, ty) = d
            .columns
            .iter()
            .find(|(n, _)| *n == k.as_str())
            .ok_or_else(|| AppError::Validation(format!("Feld '{k}' ist nicht erlaubt")))?;
        cols.push(*name);
        vals.push(entities::to_sql(name, *ty, v)?);
    }
    cols.push("status");
    vals.push(SqlValue::Text(status.clone()));
    cols.push("sort_order");
    vals.push(SqlValue::Real(next_sort_order(&tx, &status)?));
    let sql = format!(
        "INSERT INTO applications ({}) VALUES ({})",
        cols.join(", "),
        vec!["?"; cols.len()].join(", ")
    );
    tx.execute(&sql, rusqlite::params_from_iter(vals.iter()))?;
    let id = tx.last_insert_rowid();
    record_history(&tx, id, None, &status, &source, "Bewerbung angelegt")?;
    tx.commit()?;
    get_detail(conn, id)
}

pub fn update(conn: &mut Connection, id: i64, mut data: Map<String, Value>) -> AppResult<Value> {
    if data.contains_key("status") || data.contains_key("archived") || data.contains_key("sort_order") {
        return validation("Status, Archivierung und Reihenfolge über die dafür vorgesehenen Aktionen ändern");
    }
    let tx = conn.transaction()?;
    let old_company: Option<i64> = tx
        .query_row("SELECT company_id FROM applications WHERE id = ?1", [id], |r| r.get(0))
        .optional()?;
    resolve_company(&tx, &mut data)?;
    entities::update(&tx, entities::def("application")?, id, &data)?;
    if let Some(old) = old_company {
        remove_orphan_company(&tx, old)?;
    }
    tx.commit()?;
    get_detail(conn, id)
}

/// Verschiebt eine Bewerbung (Kanban-Drop). `ordered_ids` ist die neue Reihenfolge der Zielspalte
/// inklusive der verschobenen Karte. Statuswechsel werden in der Historie protokolliert.
pub fn move_to(
    conn: &mut Connection,
    id: i64,
    status: &str,
    ordered_ids: &[i64],
    note: &str,
    source: &str,
) -> AppResult<Value> {
    check_status(status)?;
    if !ordered_ids.is_empty() && !ordered_ids.contains(&id) {
        return validation("Reihenfolge enthält die verschobene Bewerbung nicht");
    }
    let tx = conn.transaction()?;
    let current: String = tx
        .query_row("SELECT status FROM applications WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Bewerbung #{id}")))?;
    if current != status {
        tx.execute(
            "UPDATE applications SET status = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?2",
            (status, id),
        )?;
        record_history(&tx, id, Some(&current), status, source, note)?;
    }
    if ordered_ids.is_empty() {
        let order = next_sort_order(&tx, status)?;
        tx.execute("UPDATE applications SET sort_order = ?1 WHERE id = ?2", (order, id))?;
    } else {
        let mut stmt =
            tx.prepare("UPDATE applications SET sort_order = ?1 WHERE id = ?2 AND status = ?3")?;
        for (i, oid) in ordered_ids.iter().enumerate() {
            stmt.execute((i as f64, oid, status))?;
        }
    }
    tx.commit()?;
    get_detail(conn, id)
}

pub fn set_archived(conn: &Connection, id: i64, archived: bool) -> AppResult<Value> {
    let n = conn.execute(
        "UPDATE applications SET archived = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?2",
        (archived as i64, id),
    )?;
    if n == 0 {
        return Err(AppError::NotFound(format!("Bewerbung #{id}")));
    }
    get_detail(conn, id)
}

const OVERVIEW_SELECT: &str = "
SELECT a.id, a.company_id, c.name AS company_name, a.position, a.location, a.remote_type,
       a.employment_type, a.career_level, a.source, a.job_url, a.salary_min, a.salary_max,
       a.salary_currency, a.status, a.sort_order, a.priority, a.match_score, a.applied_on,
       a.deadline, a.contact_name, a.contact_email, a.archived, a.created_at, a.updated_at,
       length(a.job_description) > 0 AS has_job_description,
       (SELECT COUNT(*) FROM tasks t WHERE t.application_id = a.id AND t.done = 0) AS open_tasks,
       (SELECT COUNT(*) FROM tasks t WHERE t.application_id = a.id) AS total_tasks,
       (SELECT COUNT(*) FROM application_notes n WHERE n.application_id = a.id) AS notes_count,
       (SELECT COUNT(*) FROM documents d WHERE d.application_id = a.id) AS documents_count,
       (SELECT MIN(p.starts_at) FROM appointments p
         WHERE p.application_id = a.id AND p.starts_at >= strftime('%Y-%m-%dT%H:%M', 'now', 'localtime')) AS next_appointment,
       (SELECT MAX(h.changed_at) FROM application_status_history h WHERE h.application_id = a.id) AS status_changed_at
FROM applications a JOIN companies c ON c.id = a.company_id";

const OVERVIEW_BOOLS: &[&str] = &["archived", "has_job_description"];

pub fn overview(conn: &Connection, include_archived: bool) -> AppResult<Vec<Value>> {
    let sql = if include_archived {
        format!("{OVERVIEW_SELECT} ORDER BY a.sort_order, a.id")
    } else {
        format!("{OVERVIEW_SELECT} WHERE a.archived = 0 ORDER BY a.sort_order, a.id")
    };
    query_json(conn, &sql, &[], OVERVIEW_BOOLS)
}

/// Vollständige Bewerbung inkl. Stellenbeschreibung, Notizen-Text und Kennzahlen.
pub fn get_detail(conn: &Connection, id: i64) -> AppResult<Value> {
    let sql = format!("{OVERVIEW_SELECT} WHERE a.id = ?");
    let mut row = query_json(conn, &sql, &[SqlValue::Integer(id)], OVERVIEW_BOOLS)?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("Bewerbung #{id}")))?;
    let (desc, notes, phone): (String, String, String) = conn.query_row(
        "SELECT job_description, notes, contact_phone FROM applications WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if let Value::Object(m) = &mut row {
        m.insert("job_description".into(), Value::String(desc));
        m.insert("notes".into(), Value::String(notes));
        m.insert("contact_phone".into(), Value::String(phone));
    }
    Ok(row)
}

pub fn delete(conn: &mut Connection, id: i64) -> AppResult<()> {
    let tx = conn.transaction()?;
    let company_id: i64 = tx
        .query_row("SELECT company_id FROM applications WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Bewerbung #{id}")))?;
    tx.execute("DELETE FROM applications WHERE id = ?1", [id])?;
    remove_orphan_company(&tx, company_id)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use serde_json::json;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    fn history(conn: &Connection, id: i64) -> Vec<(Option<String>, String)> {
        let mut st = conn
            .prepare("SELECT from_status, to_status FROM application_status_history WHERE application_id = ? ORDER BY id")
            .unwrap();
        st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn create_resolves_company_case_insensitive() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let a = create(&mut conn, obj(json!({"company_name": "Arvato", "position": "Analyst"}))).unwrap();
        let b = create(&mut conn, obj(json!({"company_name": " arvato ", "position": "Consultant"}))).unwrap();
        assert_eq!(a["company_id"], b["company_id"]);
        assert_eq!(a["status"], "draft");
        assert_eq!(a["company_name"], "Arvato");
        assert!(a["applied_on"].is_null());
        let id = a["id"].as_i64().unwrap();
        assert_eq!(history(&conn, id), vec![(None, "draft".to_string())]);
    }

    #[test]
    fn create_requires_company_and_valid_status() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        assert!(create(&mut conn, obj(json!({"position": "X"}))).is_err());
        assert!(create(&mut conn, obj(json!({"company_name": "A", "position": "X", "status": "hired"}))).is_err());
        // Fehlgeschlagene Transaktion darf kein Unternehmen hinterlassen
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM companies", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn move_records_history_and_order() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let a = create(&mut conn, obj(json!({"company_name": "A", "position": "P1", "status": "applied"}))).unwrap();
        let b = create(&mut conn, obj(json!({"company_name": "B", "position": "P2"}))).unwrap();
        let (ida, idb) = (a["id"].as_i64().unwrap(), b["id"].as_i64().unwrap());
        assert!(a["applied_on"].is_string());
        // b vor a in Spalte "applied" einsortieren
        let moved = move_to(&mut conn, idb, "applied", &[idb, ida], "", "manual").unwrap();
        assert_eq!(moved["status"], "applied");
        assert!(moved["applied_on"].is_string());
        let list = overview(&conn, false).unwrap();
        let order: Vec<i64> = list
            .iter()
            .filter(|r| r["status"] == "applied")
            .map(|r| r["id"].as_i64().unwrap())
            .collect();
        assert_eq!(order, vec![idb, ida]);
        // Umsortieren ohne Statuswechsel erzeugt keinen Historieneintrag
        move_to(&mut conn, idb, "applied", &[ida, idb], "", "manual").unwrap();
        assert_eq!(history(&conn, idb).len(), 2);
        move_to(&mut conn, idb, "interview", &[idb], "Einladung erhalten", "manual").unwrap();
        assert_eq!(history(&conn, idb).last().unwrap(), &(Some("applied".into()), "interview".into()));
        assert!(move_to(&mut conn, idb, "nope", &[], "", "manual").is_err());
        assert!(move_to(&mut conn, idb, "offer", &[ida], "", "manual").is_err());
    }

    #[test]
    fn update_archive_delete() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let a = create(&mut conn, obj(json!({"company_name": "A", "position": "P1"}))).unwrap();
        let id = a["id"].as_i64().unwrap();
        let u = update(&mut conn, id, obj(json!({"company_name": "Neu GmbH", "match_score": 72.5}))).unwrap();
        assert_eq!(u["company_name"], "Neu GmbH");
        assert_eq!(u["match_score"], 72.5);
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM companies", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "altes leeres Unternehmen wird beim Wechsel entfernt");
        assert!(update(&mut conn, id, obj(json!({"status": "offer"}))).is_err());
        assert!(update(&mut conn, id, obj(json!({"match_score": 140}))).is_err());
        set_archived(&conn, id, true).unwrap();
        assert!(overview(&conn, false).unwrap().is_empty());
        assert_eq!(overview(&conn, true).unwrap().len(), 1);
        conn.execute("INSERT INTO tasks (application_id, title) VALUES (?1, 'x')", [id]).unwrap();
        delete(&mut conn, id).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "Aufgaben werden kaskadierend gelöscht");
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM companies", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "leeres Unternehmen wird entfernt");
    }

    #[test]
    fn overview_counts() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let a = create(&mut conn, obj(json!({"company_name": "A", "position": "P1", "job_description": "abc"}))).unwrap();
        let id = a["id"].as_i64().unwrap();
        conn.execute("INSERT INTO tasks (application_id, title) VALUES (?1, 'a'), (?1, 'b')", [id]).unwrap();
        conn.execute("UPDATE tasks SET done = 1 WHERE title = 'b'", []).unwrap();
        conn.execute(
            "INSERT INTO appointments (application_id, title, starts_at) VALUES (?1, 'Interview', '2999-01-01T10:00'), (?1, 'alt', '2000-01-01T10:00')",
            [id],
        )
        .unwrap();
        let d = get_detail(&conn, id).unwrap();
        assert_eq!(d["open_tasks"], 1);
        assert_eq!(d["total_tasks"], 2);
        assert_eq!(d["next_appointment"], "2999-01-01T10:00");
        assert_eq!(d["has_job_description"], true);
        assert_eq!(d["job_description"], "abc");
    }
}

//! Bewerbungs-Domäne: Anlegen mit Unternehmenszuordnung, Statuswechsel mit Historie,
//! Kanban-Reihenfolge und Archivierung. Alle Mehrschritt-Änderungen laufen in Transaktionen.

use chrono::Datelike;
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
    on: Option<&str>,
) -> AppResult<()> {
    if !HISTORY_SOURCES.contains(&source) {
        return validation(format!("Unbekannte Quelle: {source}"));
    }
    tx.execute(
        "INSERT INTO application_status_history (application_id, from_status, to_status, source, note, changed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, COALESCE(?6, strftime('%Y-%m-%dT%H:%M:%fZ','now')))",
        (id, from, to, source, note, on.map(day_stamp)),
    )?;
    // Bewerbungsdatum automatisch setzen, sobald die Bewerbung den Entwurf verlässt.
    if to != "draft" && to != "withdrawn" {
        tx.execute(
            "UPDATE applications SET applied_on = COALESCE(?2, date('now','localtime')) WHERE id = ?1 AND applied_on IS NULL",
            (id, on),
        )?;
    }
    Ok(())
}

/// Tagesdatum (YYYY-MM-DD) als Zeitstempel der Historie (Mittag UTC, damit es in jeder Zeitzone derselbe Tag bleibt).
fn day_stamp(d: &str) -> String {
    format!("{d}T12:00:00.000Z")
}

/// Vom Nutzer genanntes Datum eines Statuswechsels: gültig, ab 2000, nicht in der Zukunft.
pub fn check_day(d: &str) -> AppResult<String> {
    let day = chrono::NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").map_err(|_| AppError::Validation("Ungültiges Datum (JJJJ-MM-TT)".into()))?;
    let today = chrono::Local::now().date_naive();
    if day.year() < 2000 || day > today {
        return validation("Das Datum darf nicht in der Zukunft liegen");
    }
    Ok(day.format("%Y-%m-%d").to_string())
}

/// Datum eines Historieneintrags nachträglich setzen (z. B. „Datum unbekannt“ aus dem Excel-Import).
pub fn set_history_day(conn: &Connection, history_id: i64, day: &str) -> AppResult<()> {
    let day = check_day(day)?;
    let n = conn.execute(
        "UPDATE application_status_history
         SET changed_at = ?2,
             note = CASE WHEN note LIKE '%' || ?3 THEN substr(note, 1, length(note) - length(?3)) ELSE note END
         WHERE id = ?1",
        (history_id, day_stamp(&day), format!(" – {}", crate::excel::UNKNOWN_DATE)),
    )?;
    if n == 0 {
        return Err(AppError::NotFound(format!("Verlaufseintrag #{history_id}")));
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
    record_history(&tx, id, None, &status, &source, "Bewerbung angelegt", None)?;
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
    change_status(&tx, id, status, note, source, None)?;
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

/// Statuswechsel innerhalb einer Transaktion (mit Historie). Gibt die Historien-ID zurück, falls sich etwas ändert.
fn change_status(tx: &Transaction, id: i64, status: &str, note: &str, source: &str, on: Option<&str>) -> AppResult<Option<i64>> {
    let current: String = tx
        .query_row("SELECT status FROM applications WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Bewerbung #{id}")))?;
    if current == status {
        return Ok(None);
    }
    tx.execute(
        "UPDATE applications SET status = ?1, sort_order = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?3",
        (status, next_sort_order(tx, status)?, id),
    )?;
    record_history(tx, id, Some(&current), status, source, note, on)?;
    Ok(Some(tx.last_insert_rowid()))
}

/// Schnellbearbeitung: mehrere Bewerbungen auf einen Status setzen (eine Transaktion, je ein Historieneintrag).
/// `on`: Datum des Ereignisses (Telefonat, Einladung, Absage …), sonst jetzt.
/// Rückgabe: IDs der neuen Historieneinträge (für „Rückgängig“).
pub fn move_many(conn: &mut Connection, ids: &[i64], status: &str, note: &str, on: Option<&str>) -> AppResult<Vec<i64>> {
    check_status(status)?;
    let on = on.filter(|d| !d.trim().is_empty()).map(check_day).transpose()?;
    if ids.len() > 5000 {
        return validation("Zu viele Bewerbungen auf einmal");
    }
    let tx = conn.transaction()?;
    let mut hist = vec![];
    for id in ids {
        if let Some(h) = change_status(&tx, *id, status, note, "manual", on.as_deref())? {
            hist.push(h);
        }
    }
    tx.commit()?;
    Ok(hist)
}

/// Vermerk für ein nachgetragenes Gespräch vor einer Absage.
pub const INTERVIEW_ADDED: &str = "Gespräch nachgetragen";

/// „Absage nach Gespräch“ bzw. „… nach 2. Gespräch“ (`stage` = interview | second_interview):
/// Bei Absagen werden die fehlenden Gesprächsstufen vor der Absage nachgetragen (Status bleibt Absage),
/// sonst nacheinander gesetzt und dann abgesagt. `on` = Tag der genannten Stufe; ohne Datum (und für
/// davor fehlende Stufen) Vermerk „Datum unbekannt“ – zählt für Stufen, nicht für Prozesszeiten.
/// Bewerbungen, die die Stufe schon erreicht haben, bleiben unverändert.
pub fn reject_after_interview(conn: &mut Connection, ids: &[i64], stage: &str, on: Option<&str>) -> AppResult<Vec<i64>> {
    let target = match stage {
        "interview" => 3,
        "second_interview" => 4,
        _ => return validation("Unbekannte Gesprächsstufe"),
    };
    if ids.len() > 5000 {
        return validation("Zu viele Bewerbungen auf einmal");
    }
    let on = on.filter(|d| !d.trim().is_empty()).map(check_day).transpose()?;
    let tx = conn.transaction()?;
    let mut hist = vec![];
    for id in ids {
        let row: Option<(String, i64)> = tx
            .query_row(
                "SELECT a.status, COALESCE((SELECT MAX(CASE h.to_status WHEN 'interview' THEN 3 WHEN 'second_interview' THEN 4
                   WHEN 'offer' THEN 5 WHEN 'accepted' THEN 6 ELSE 0 END) FROM application_status_history h WHERE h.application_id = a.id), 0)
                 FROM applications a WHERE a.id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((status, reached)) = row else { return Err(AppError::NotFound(format!("Bewerbung #{id}"))) };
        if reached >= target {
            continue;
        }
        let missing: Vec<(&str, bool)> = [("interview", 3), ("second_interview", 4)]
            .into_iter()
            .filter(|(_, n)| *n > reached && *n <= target)
            .map(|(s, n)| (s, n == target))
            .collect();
        if status != "rejected" {
            for (s, is_target) in &missing {
                let d = if *is_target { on.as_deref() } else { None };
                if let Some(h) = change_status(&tx, *id, s, INTERVIEW_ADDED, "manual", d)? {
                    hist.push(h);
                }
            }
            if let Some(h) = change_status(&tx, *id, "rejected", INTERVIEW_ADDED, "manual", on.as_deref())? {
                hist.push(h);
            }
            continue;
        }
        let rej: Option<(String, Option<String>)> = tx
            .query_row(
                "SELECT changed_at, from_status FROM application_status_history
                 WHERE application_id = ?1 AND to_status = 'rejected' ORDER BY id DESC LIMIT 1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (rej_at, mut from) = rej.unwrap_or_else(|| (chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(), None));
        for (s, is_target) in &missing {
            let (at, note) = match (&on, is_target) {
                (Some(d), true) => (day_stamp(d), INTERVIEW_ADDED.to_string()),
                (Some(d), false) => (day_stamp(d), format!("{INTERVIEW_ADDED} – {}", crate::excel::UNKNOWN_DATE)),
                (None, _) => (rej_at.clone(), format!("{INTERVIEW_ADDED} – {}", crate::excel::UNKNOWN_DATE)),
            };
            tx.execute(
                "INSERT INTO application_status_history (application_id, from_status, to_status, changed_at, source, note)
                 VALUES (?1, ?2, ?3, ?4, 'manual', ?5)",
                (id, &from, s, at, note),
            )?;
            hist.push(tx.last_insert_rowid());
            from = Some(s.to_string());
        }
    }
    tx.commit()?;
    Ok(hist)
}

/// Macht Statuswechsel aus der Schnellbearbeitung rückgängig: nur manuelle, jeweils neueste Einträge
/// (die Liste führt das Frontend nur, solange die Ansicht offen ist). Der Historieneintrag wird entfernt, damit Auswertungen keinen
/// versehentlich gesetzten Status zählen.
pub fn undo_moves(conn: &mut Connection, history_ids: &[i64]) -> AppResult<usize> {
    // neueste zuerst, damit mehrere Schritte derselben Bewerbung nacheinander zurückgehen
    let mut ids = history_ids.to_vec();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    let tx = conn.transaction()?;
    let mut n = 0;
    for h in &ids {
        // nachgetragenes Gespräch: nur den Eintrag entfernen, Status bleibt
        let added = tx.execute(
            "DELETE FROM application_status_history WHERE id = ?1 AND source = 'manual' AND to_status IN ('interview','second_interview')
               AND note LIKE ?2 || '%'
               AND (SELECT status FROM applications a WHERE a.id = application_id) = 'rejected'",
            (h, INTERVIEW_ADDED),
        )?;
        if added > 0 {
            n += 1;
            continue;
        }
        let row: Option<(i64, Option<String>)> = tx
            .query_row(
                "SELECT h.application_id, h.from_status FROM application_status_history h
                 WHERE h.id = ?1 AND h.source = 'manual' AND h.from_status IS NOT NULL
                   AND h.id = (SELECT MAX(id) FROM application_status_history x WHERE x.application_id = h.application_id)",
                [h],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((app, Some(from))) = row else { continue };
        tx.execute("DELETE FROM application_status_history WHERE id = ?1", [h])?;
        tx.execute(
            "UPDATE applications SET status = ?1, sort_order = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?3",
            (&from, next_sort_order(&tx, &from)?, app),
        )?;
        n += 1;
    }
    tx.commit()?;
    Ok(n)
}

/// Übernahme einer bereits laufenden Bewerbung (Excel) mit datierter Historie. `steps` beginnt mit
/// dem Versand; Schritte ohne Datum erhalten das letzte bekannte Datum und den Vermerk „Datum unbekannt“.
pub fn import_with_history(tx: &Transaction, mut data: Map<String, Value>, steps: &[(&'static str, Option<String>)]) -> AppResult<i64> {
    let Some(last) = steps.last() else { return validation("Kein Status angegeben") };
    for (s, _) in steps {
        check_status(s)?;
    }
    resolve_company(tx, &mut data)?;
    if !data.contains_key("company_id") {
        return validation("Unternehmen fehlt");
    }
    let d = entities::def("application")?;
    let (mut cols, mut vals) = (vec![], vec![]);
    for (k, v) in &data {
        let (name, ty) = d.columns.iter().find(|(n, _)| *n == k.as_str()).ok_or_else(|| AppError::Validation(format!("Feld '{k}' ist nicht erlaubt")))?;
        cols.push(*name);
        vals.push(entities::to_sql(name, *ty, v)?);
    }
    cols.push("status");
    vals.push(SqlValue::Text(last.0.to_string()));
    cols.push("sort_order");
    vals.push(SqlValue::Real(next_sort_order(tx, last.0)?));
    tx.execute(&format!("INSERT INTO applications ({}) VALUES ({})", cols.join(", "), vec!["?"; cols.len()].join(", ")), rusqlite::params_from_iter(vals.iter()))?;
    let id = tx.last_insert_rowid();
    let now = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (mut from, mut known): (Option<&str>, Option<String>) = (None, None);
    for (status, date) in steps {
        let (at, note) = match date {
            Some(d) => {
                known = Some(d.clone());
                (d.clone(), "Aus Excel übernommen".to_string())
            }
            None => (known.clone().unwrap_or_else(|| now.clone()), format!("Aus Excel übernommen – {}", crate::excel::UNKNOWN_DATE)),
        };
        tx.execute(
            "INSERT INTO application_status_history (application_id, from_status, to_status, changed_at, source, note) VALUES (?1, ?2, ?3, ?4, 'import', ?5)",
            (id, from, status, format!("{at}T12:00:00.000Z"), note),
        )?;
        from = Some(status);
    }
    Ok(id)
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
       (SELECT MAX(h.changed_at) FROM application_status_history h WHERE h.application_id = a.id) AS status_changed_at,
       EXISTS (SELECT 1 FROM application_status_history h WHERE h.application_id = a.id
               AND h.to_status IN ('interview','second_interview','offer','accepted')) AS reached_interview,
       EXISTS (SELECT 1 FROM application_status_history h WHERE h.application_id = a.id
               AND h.to_status IN ('second_interview','offer','accepted')) AS reached_second_interview
FROM applications a JOIN companies c ON c.id = a.company_id";

const OVERVIEW_BOOLS: &[&str] = &["archived", "has_job_description", "reached_interview", "reached_second_interview"];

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

    #[test]
    fn quick_moves_for_many_and_undo() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let ids: Vec<i64> = (0..3)
            .map(|i| create(&mut conn, obj(json!({"company_name": format!("Firma {i}"), "position": "Analyst", "status": "applied"}))).unwrap()["id"].as_i64().unwrap())
            .collect();
        let h = move_many(&mut conn, &ids, "rejected", "Schnellbearbeitung", None).unwrap();
        assert_eq!(h.len(), 3);
        // unveränderte Einträge erzeugen keine Historie
        assert!(move_many(&mut conn, &ids[..1], "rejected", "", None).unwrap().is_empty());
        assert!(move_many(&mut conn, &ids, "unbekannt", "", None).is_err());
        assert_eq!(history(&conn, ids[0]).last().unwrap(), &(Some("applied".into()), "rejected".into()));
        // Rückgängig: Status zurück, Historieneintrag entfernt
        assert_eq!(undo_moves(&mut conn, &h[..2]).unwrap(), 2);
        let st: String = conn.query_row("SELECT status FROM applications WHERE id = ?1", [ids[0]], |r| r.get(0)).unwrap();
        assert_eq!(st, "applied");
        assert_eq!(history(&conn, ids[0]).len(), 1);
        // nicht mehr der neueste Eintrag → kein Rückgängig
        move_to(&mut conn, ids[2], "interview", &[], "", "manual").unwrap();
        assert_eq!(undo_moves(&mut conn, &h[2..]).unwrap(), 0);
        // doppeltes Rückgängig ist wirkungslos
        assert_eq!(undo_moves(&mut conn, &h[..1]).unwrap(), 0);
    }

    #[test]
    fn status_changes_with_own_date() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let id = create(&mut conn, obj(json!({"company_name": "Firma Datum", "position": "Analyst", "status": "draft"}))).unwrap()["id"].as_i64().unwrap();
        move_many(&mut conn, &[id], "applied", "", Some("2026-10-01")).unwrap();
        let h = move_many(&mut conn, &[id], "interview", "", Some("2026-10-20")).unwrap();
        let (applied_on, at): (String, String) = conn
            .query_row("SELECT a.applied_on, h.changed_at FROM applications a JOIN application_status_history h ON h.application_id = a.id WHERE h.id = ?1", [h[0]], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((applied_on.as_str(), at.as_str()), ("2026-10-01", "2026-10-20T12:00:00.000Z"));
        assert!(move_many(&mut conn, &[id], "rejected", "", Some("2999-01-01")).is_err(), "Zukunft");
        assert!(move_many(&mut conn, &[id], "rejected", "", Some("20.10.2026")).is_err(), "Format");
        // Rückgängig auch bei zurückdatiertem Eintrag
        assert_eq!(undo_moves(&mut conn, &h).unwrap(), 1);
        // Datum nachträglich setzen entfernt den Vermerk „Datum unbekannt“
        conn.execute("UPDATE application_status_history SET note = 'Aus Excel übernommen – Datum unbekannt' WHERE application_id = ?1", [id]).unwrap();
        let hid: i64 = conn.query_row("SELECT MAX(id) FROM application_status_history WHERE application_id = ?1", [id], |r| r.get(0)).unwrap();
        set_history_day(&conn, hid, "2026-10-05").unwrap();
        let (at, note): (String, String) = conn.query_row("SELECT changed_at, note FROM application_status_history WHERE id = ?1", [hid], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((at.as_str(), note.as_str()), ("2026-10-05T12:00:00.000Z", "Aus Excel übernommen"));
        assert!(set_history_day(&conn, 999_999, "2026-10-05").is_err());
    }

    #[test]
    fn rejection_after_interview_is_added_before_rejection() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let mk = |conn: &mut Connection, n: &str, st: &str| create(conn, obj(json!({"company_name": n, "position": "Analyst", "status": st}))).unwrap()["id"].as_i64().unwrap();
        let rej = mk(&mut conn, "Absage GmbH", "applied");
        move_many(&mut conn, &[rej], "rejected", "", Some("2026-11-10")).unwrap();
        let open = mk(&mut conn, "Offen GmbH", "applied");
        let h = reject_after_interview(&mut conn, &[rej, open], "interview", Some("2026-11-03")).unwrap();
        assert_eq!(h.len(), 3, "1 nachgetragen + 2 Wechsel");
        let st = |conn: &Connection, id: i64| conn.query_row("SELECT status FROM applications WHERE id = ?1", [id], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!((st(&conn, rej).as_str(), st(&conn, open).as_str()), ("rejected", "rejected"));
        let iv: (String, String) = conn.query_row("SELECT changed_at, note FROM application_status_history WHERE application_id = ?1 AND to_status = 'interview'", [rej], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(iv, ("2026-11-03T12:00:00.000Z".into(), INTERVIEW_ADDED.into()));
        // zweimal: nichts doppelt
        assert!(reject_after_interview(&mut conn, &[rej], "interview", None).unwrap().is_empty());
        // Übersicht kennzeichnet das Gespräch
        let ov = overview(&conn, true).unwrap();
        assert!(ov.iter().all(|a| a["reached_interview"] == true));
        // Analytics: Absage nach Gespräch
        let rep = crate::analytics::report(&conn, &crate::analytics::Period::new(None, None).unwrap()).unwrap();
        assert_eq!(rep["applications"]["rejected_after_invite"], 2);
        // Rückgängig: nachgetragenes Gespräch weg, Status bleibt Absage; die andere zurück auf Beworben
        assert_eq!(undo_moves(&mut conn, &h).unwrap(), 3);
        assert_eq!((st(&conn, rej).as_str(), st(&conn, open).as_str()), ("rejected", "applied"));
        // ohne Datum: Vermerk „Datum unbekannt“, Zeitpunkt der Absage
        reject_after_interview(&mut conn, &[rej], "interview", None).unwrap();
        let note: String = conn.query_row("SELECT note FROM application_status_history WHERE application_id = ?1 AND to_status = 'interview'", [rej], |r| r.get(0)).unwrap();
        assert!(note.ends_with(crate::excel::UNKNOWN_DATE));
        // Zweitgespräch: Gespräch vorhanden → nur 2. Gespräch nachgetragen (mit Datum), Status bleibt
        let h2 = reject_after_interview(&mut conn, &[rej], "second_interview", Some("2026-11-08")).unwrap();
        assert_eq!(h2.len(), 1);
        let steps: Vec<(String, String)> = conn
            .prepare("SELECT to_status, substr(changed_at,1,10) FROM application_status_history WHERE application_id = ?1 ORDER BY changed_at, id")
            .unwrap()
            .query_map([rej], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(steps.contains(&("second_interview".into(), "2026-11-08".into())), "{steps:?}");
        assert_eq!(st(&conn, rej), "rejected");
        // offene Bewerbung direkt „nach 2. Gespräch“: Gespräch, 2. Gespräch, Absage
        assert_eq!(reject_after_interview(&mut conn, &[open], "second_interview", None).unwrap().len(), 3);
        assert!(reject_after_interview(&mut conn, &[open], "fourth", None).is_err());
        let ov = overview(&conn, true).unwrap();
        assert!(ov.iter().all(|a| a["reached_second_interview"] == true));
        let rep = crate::analytics::report(&conn, &crate::analytics::Period::new(None, None).unwrap()).unwrap();
        assert_eq!(rep["applications"]["second_interviews"], 2);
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

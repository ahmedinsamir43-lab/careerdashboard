//! Generische, aber streng whitelisted CRUD-Schicht.
//!
//! Tabellen- und Spaltennamen stammen ausschließlich aus den statischen Definitionen unten;
//! vom Frontend kommen nur Werte, die als gebundene Parameter übergeben werden. Dadurch ist
//! SQL-Injection über Bezeichner ausgeschlossen, und jede Eingabe wird typgeprüft.

use crate::error::{validation, AppError, AppResult};
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params_from_iter, Connection};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Col {
    /// NOT-NULL-Text; `null` wird zu "".
    Text,
    /// Nullable Text (z. B. Statuswerte, deren Gültigkeit die DB per CHECK prüft).
    OptText,
    Int,
    Real,
    Bool,
    /// YYYY-MM-DD oder null.
    Date,
    /// ISO-8601 Datum mit Uhrzeit oder null.
    DateTime,
}

pub struct EntityDef {
    pub name: &'static str,
    pub table: &'static str,
    /// Schreibbare Spalten.
    pub columns: &'static [(&'static str, Col)],
    /// Nur lesbare Zusatzspalten (werden bei Bool-Konvertierung berücksichtigt).
    pub readonly_bool: &'static [&'static str],
    pub order_by: &'static str,
    /// Spalten, nach denen `list` filtern darf.
    pub filters: &'static [&'static str],
    pub insertable: bool,
    pub deletable: bool,
}

const MAX_TEXT: usize = 500_000;

use Col::*;

pub static ENTITIES: &[EntityDef] = &[
    EntityDef {
        name: "profile",
        table: "profile",
        columns: &[
            ("first_name", Text), ("last_name", Text), ("headline", Text), ("email", Text),
            ("phone", Text), ("street", Text), ("postal_code", Text), ("city", Text),
            ("country", Text), ("birth_date", Date), ("website", Text), ("linkedin", Text),
            ("github", Text), ("summary", Text), ("career_goals", Text), ("interests", Text),
            ("salary_min", Int), ("salary_max", Int), ("salary_currency", Text),
            ("preferred_regions", Text), ("remote_preference", Text),
        ],
        readonly_bool: &[],
        order_by: "id",
        filters: &[],
        insertable: false,
        deletable: false,
    },
    EntityDef {
        name: "education",
        table: "profile_education",
        columns: &[
            ("institution", Text), ("degree", Text), ("field", Text), ("location", Text),
            ("start_date", Date), ("end_date", Date), ("current", Bool), ("grade", Text),
            ("description", Text), ("sort_order", Int),
        ],
        readonly_bool: &[],
        order_by: "sort_order, start_date DESC, id",
        filters: &[],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "experience",
        table: "profile_experience",
        columns: &[
            ("company", Text), ("title", Text), ("location", Text), ("employment_type", Text),
            ("start_date", Date), ("end_date", Date), ("current", Bool), ("description", Text),
            ("problem", Text), ("task", Text), ("approach", Text), ("methods", Text),
            ("technologies", Text), ("result", Text), ("impact", Text), ("sort_order", Int),
        ],
        readonly_bool: &[],
        order_by: "sort_order, start_date DESC, id",
        filters: &[],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "project",
        table: "profile_projects",
        columns: &[
            ("name", Text), ("role", Text), ("context", Text), ("start_date", Date),
            ("end_date", Date), ("problem", Text), ("approach", Text), ("methods", Text),
            ("technologies", Text), ("result", Text), ("impact", Text), ("url", Text),
            ("sort_order", Int),
        ],
        readonly_bool: &[],
        order_by: "sort_order, start_date DESC, id",
        filters: &[],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "certificate",
        table: "profile_certificates",
        columns: &[
            ("name", Text), ("issuer", Text), ("issued_on", Date), ("expires_on", Date),
            ("url", Text), ("sort_order", Int),
        ],
        readonly_bool: &[],
        order_by: "sort_order, issued_on DESC, id",
        filters: &[],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "skill",
        table: "profile_skills",
        columns: &[
            ("name", Text), ("category", Text), ("level", Int), ("years", Real),
            ("keywords", Text), ("sort_order", Int),
        ],
        readonly_bool: &[],
        order_by: "category, sort_order, level DESC, name",
        filters: &["category"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "language",
        table: "profile_languages",
        columns: &[("language", Text), ("level", Text), ("sort_order", Int)],
        readonly_bool: &[],
        order_by: "sort_order, id",
        filters: &[],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "company",
        table: "companies",
        columns: &[
            ("name", Text), ("website", Text), ("industry", Text), ("size", Text),
            ("location", Text), ("description", Text), ("notes", Text),
        ],
        readonly_bool: &[],
        order_by: "name COLLATE NOCASE",
        filters: &[],
        insertable: true,
        deletable: true,
    },
    // Bewerbungen: Anlegen, Status, Reihenfolge und Archivierung laufen über eigene
    // Commands (Statushistorie, Unternehmenszuordnung). Hier nur die frei editierbaren Felder.
    EntityDef {
        name: "application",
        table: "applications",
        columns: &[
            ("company_id", Int), ("position", Text), ("location", Text), ("remote_type", Text),
            ("employment_type", Text), ("career_level", Text), ("source", Text), ("job_url", Text),
            ("job_description", Text), ("salary_min", Int), ("salary_max", Int),
            ("salary_currency", Text), ("priority", Int), ("match_score", Real),
            ("applied_on", Date), ("deadline", Date), ("contact_name", Text),
            ("contact_email", Text), ("contact_phone", Text), ("notes", Text),
        ],
        readonly_bool: &["archived"],
        order_by: "sort_order, id",
        filters: &["company_id", "status", "archived"],
        insertable: false,
        deletable: false,
    },
    EntityDef {
        name: "status_history",
        table: "application_status_history",
        columns: &[],
        readonly_bool: &[],
        order_by: "changed_at, id",
        filters: &["application_id"],
        insertable: false,
        deletable: false,
    },
    EntityDef {
        name: "note",
        table: "application_notes",
        columns: &[("application_id", Int), ("body", Text)],
        readonly_bool: &[],
        order_by: "created_at DESC, id DESC",
        filters: &["application_id"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "task",
        table: "tasks",
        columns: &[
            ("application_id", Int), ("title", Text), ("description", Text), ("due_on", Date),
            ("priority", Int), ("done", Bool),
        ],
        readonly_bool: &[],
        order_by: "done, due_on IS NULL, due_on, priority, id",
        filters: &["application_id", "done"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "appointment",
        table: "appointments",
        columns: &[
            ("application_id", Int), ("title", Text), ("kind", Text), ("starts_at", DateTime),
            ("ends_at", DateTime), ("location", Text), ("notes", Text), ("all_day", Bool),
            ("prep_minutes", Int), ("reminder_minutes", Int),
        ],
        readonly_bool: &["read_only"],
        order_by: "starts_at, id",
        filters: &["application_id", "kind"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "template",
        table: "templates",
        columns: &[
            ("name", Text), ("kind", Text), ("engine", Text), ("preamble", Text), ("mapping", Text), ("notes", Text),
        ],
        readonly_bool: &[],
        order_by: "name COLLATE NOCASE",
        filters: &["kind"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "document",
        table: "documents",
        columns: &[
            ("title", Text), ("kind", Text), ("application_id", Int), ("is_master", Bool), ("parent_id", Int),
            ("mode", Text), ("model", Text), ("latex_source", Text), ("trusted", Bool),
        ],
        readonly_bool: &["last_compile_ok"],
        order_by: "is_master DESC, updated_at DESC, id DESC",
        filters: &["application_id", "kind", "is_master"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "document_version",
        table: "document_versions",
        columns: &[("document_id", Int), ("label", Text), ("model", Text), ("latex", Text)],
        readonly_bool: &[],
        order_by: "created_at DESC, id DESC",
        filters: &["document_id"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "search_profile",
        table: "search_profiles",
        columns: &[
            ("name", Text),
            ("titles", Text),
            ("keywords", Text),
            ("regions", Text),
            ("radius_km", Int),
            ("remote", Text),
            ("salary_min", Int),
            ("industries", Text),
            ("career_level", Text),
            ("employment_types", Text),
            ("exclude_keywords", Text),
            ("exclude_companies", Text),
            ("sources", Text),
            ("schedule", Text),
            ("enabled", Bool),
        ],
        readonly_bool: &[],
        order_by: "name COLLATE NOCASE, id",
        filters: &["enabled"],
        insertable: true,
        deletable: true,
    },
    EntityDef {
        name: "watchlist",
        table: "company_watchlist",
        columns: &[
            ("name", Text),
            ("company_id", Int),
            ("ats", Text),
            ("ats_token", Text),
            ("careers_url", Text),
            ("notes", Text),
            ("enabled", Bool),
        ],
        readonly_bool: &[],
        order_by: "name COLLATE NOCASE, id",
        filters: &["enabled"],
        insertable: true,
        deletable: true,
    },
    // Stellen entstehen nur über Suchläufe/Importe (Rust); das Frontend ändert nur den Zustand.
    EntityDef {
        name: "job",
        table: "jobs",
        columns: &[("state", Text)],
        readonly_bool: &[],
        order_by: "score DESC, first_seen_at DESC, id DESC",
        filters: &["state", "source", "duplicate_of", "application_id"],
        insertable: false,
        deletable: true,
    },
    // Interviewfragen: Generierung in Rust (`interview::questions`); hier Bearbeiten/Ergänzen der Antworten.
    EntityDef {
        name: "interview_question",
        table: "interview_questions",
        columns: &[
            ("application_id", Int), ("category", Text), ("question", Text), ("situation", Text),
            ("task", Text), ("action", Text), ("result", Text), ("answer", Text),
            ("experience_id", Int), ("language", Text), ("sort_order", Int),
        ],
        readonly_bool: &[],
        order_by: "sort_order, id",
        filters: &["application_id", "category"],
        insertable: true,
        deletable: true,
    },
];

pub fn def(name: &str) -> AppResult<&'static EntityDef> {
    ENTITIES
        .iter()
        .find(|d| d.name == name)
        .ok_or_else(|| AppError::Validation(format!("Unbekannte Entität: {name}")))
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn is_datetime(s: &str) -> bool {
    s.len() >= 16
        && s.len() <= 40
        && is_date(&s[..10])
        && s.as_bytes()[10] == b'T'
        && s[11..].chars().all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | 'Z' | '+' | '-'))
}

/// Wandelt einen JSON-Wert typgeprüft in einen SQLite-Wert.
pub fn to_sql(col: &str, ty: Col, v: &Value) -> AppResult<SqlValue> {
    let bad = |what: &str| AppError::Validation(format!("Feld '{col}': {what} erwartet"));
    Ok(match (ty, v) {
        (Text, Value::Null) => SqlValue::Text(String::new()),
        (Text | OptText, Value::String(s)) => {
            if s.len() > MAX_TEXT {
                return validation(format!("Feld '{col}' ist zu lang"));
            }
            SqlValue::Text(s.clone())
        }
        (Text | OptText, _) if !v.is_null() => return Err(bad("Text")),
        (Int, Value::Number(n)) => SqlValue::Integer(
            n.as_i64()
                .or_else(|| n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9.0e15).map(|f| f as i64))
                .ok_or_else(|| bad("Ganzzahl"))?,
        ),
        (Int | Bool, Value::Bool(b)) => SqlValue::Integer(*b as i64),
        (Bool, Value::Number(n)) if n.as_i64() == Some(0) || n.as_i64() == Some(1) => {
            SqlValue::Integer(n.as_i64().unwrap())
        }
        (Real, Value::Number(n)) => SqlValue::Real(n.as_f64().ok_or_else(|| bad("Zahl"))?),
        (Date, Value::String(s)) if s.is_empty() => SqlValue::Null,
        (Date, Value::String(s)) if is_date(s) => SqlValue::Text(s.clone()),
        (Date, Value::String(_)) => return Err(bad("Datum (JJJJ-MM-TT)")),
        (DateTime, Value::String(s)) if s.is_empty() => SqlValue::Null,
        (DateTime, Value::String(s)) if is_datetime(s) => SqlValue::Text(s.clone()),
        (DateTime, Value::String(_)) => return Err(bad("Datum mit Uhrzeit (ISO 8601)")),
        (Bool, Value::Null) => SqlValue::Integer(0),
        (_, Value::Null) => SqlValue::Null,
        (Int, _) => return Err(bad("Ganzzahl")),
        (Real, _) => return Err(bad("Zahl")),
        (Bool, _) => return Err(bad("Wahrheitswert")),
        (Date | DateTime, _) => return Err(bad("Datum")),
        (Text | OptText, _) => unreachable!(),
    })
}

fn bool_cols(d: &EntityDef) -> Vec<&'static str> {
    d.columns
        .iter()
        .filter(|(_, t)| *t == Bool)
        .map(|(n, _)| *n)
        .chain(d.readonly_bool.iter().copied())
        .collect()
}

/// Liest alle Spalten einer Zeile als JSON-Objekt.
pub fn row_to_json(row: &rusqlite::Row, names: &[String], bools: &[&str]) -> rusqlite::Result<Value> {
    let mut obj = Map::with_capacity(names.len());
    for (i, name) in names.iter().enumerate() {
        let v = match row.get_ref(i)? {
            ValueRef::Null => Value::Null,
            ValueRef::Integer(n) if bools.contains(&name.as_str()) => Value::Bool(n != 0),
            ValueRef::Integer(n) => Value::from(n),
            ValueRef::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
            ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
            ValueRef::Blob(_) => Value::Null,
        };
        obj.insert(name.clone(), v);
    }
    Ok(Value::Object(obj))
}

/// Führt eine SELECT-Abfrage aus und liefert JSON-Objekte.
pub fn query_json(
    conn: &Connection,
    sql: &str,
    params: &[SqlValue],
    bools: &[&str],
) -> AppResult<Vec<Value>> {
    let mut stmt = conn.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().map(String::from).collect();
    let rows = stmt.query_map(params_from_iter(params.iter()), |r| row_to_json(r, &names, bools))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn list(conn: &Connection, d: &EntityDef, filter: Option<&Map<String, Value>>) -> AppResult<Vec<Value>> {
    let mut sql = format!("SELECT * FROM {}", d.table);
    let mut params = Vec::new();
    if let Some(f) = filter {
        let mut clauses = Vec::new();
        for (k, v) in f {
            let col = d
                .filters
                .iter()
                .find(|c| **c == k.as_str())
                .ok_or_else(|| AppError::Validation(format!("Filter '{k}' nicht erlaubt")))?;
            if v.is_null() {
                clauses.push(format!("{col} IS NULL"));
            } else {
                clauses.push(format!("{col} = ?"));
                params.push(match v {
                    Value::Bool(b) => SqlValue::Integer(*b as i64),
                    Value::Number(n) if n.is_i64() => SqlValue::Integer(n.as_i64().unwrap()),
                    Value::String(s) => SqlValue::Text(s.clone()),
                    _ => return validation(format!("Ungültiger Filterwert für '{k}'")),
                });
            }
        }
        if !clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&clauses.join(" AND "));
        }
    }
    sql.push_str(" ORDER BY ");
    sql.push_str(d.order_by);
    query_json(conn, &sql, &params, &bool_cols(d))
}

pub fn get(conn: &Connection, d: &EntityDef, id: i64) -> AppResult<Value> {
    let sql = format!("SELECT * FROM {} WHERE id = ?", d.table);
    query_json(conn, &sql, &[SqlValue::Integer(id)], &bool_cols(d))?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("{} #{id}", d.name)))
}

fn collect_values(d: &EntityDef, data: &Map<String, Value>) -> AppResult<Vec<(&'static str, SqlValue)>> {
    let mut out = Vec::new();
    for (k, v) in data {
        if k == "id" || k == "created_at" || k == "updated_at" {
            continue; // vom Server verwaltet
        }
        let (name, ty) = d
            .columns
            .iter()
            .find(|(n, _)| *n == k.as_str())
            .ok_or_else(|| AppError::Validation(format!("Feld '{k}' ist für {} nicht erlaubt", d.name)))?;
        out.push((*name, to_sql(name, *ty, v)?));
    }
    Ok(out)
}

pub fn insert(conn: &Connection, d: &EntityDef, data: &Map<String, Value>) -> AppResult<Value> {
    if !d.insertable {
        return validation(format!("{} kann nicht direkt angelegt werden", d.name));
    }
    let vals = collect_values(d, data)?;
    if vals.is_empty() {
        return validation("Keine Daten angegeben");
    }
    let cols: Vec<&str> = vals.iter().map(|(c, _)| *c).collect();
    let marks = vec!["?"; cols.len()].join(", ");
    let sql = format!("INSERT INTO {} ({}) VALUES ({marks})", d.table, cols.join(", "));
    conn.execute(&sql, params_from_iter(vals.iter().map(|(_, v)| v)))?;
    get(conn, d, conn.last_insert_rowid())
}

pub fn update(conn: &Connection, d: &EntityDef, id: i64, data: &Map<String, Value>) -> AppResult<Value> {
    let vals = collect_values(d, data)?;
    if !vals.is_empty() {
        let sets: Vec<String> = vals.iter().map(|(c, _)| format!("{c} = ?")).collect();
        let sql = format!(
            "UPDATE {} SET {}, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?",
            d.table,
            sets.join(", ")
        );
        let mut params: Vec<SqlValue> = vals.into_iter().map(|(_, v)| v).collect();
        params.push(SqlValue::Integer(id));
        let n = conn.execute(&sql, params_from_iter(params.iter()))?;
        if n == 0 {
            return Err(AppError::NotFound(format!("{} #{id}", d.name)));
        }
    }
    get(conn, d, id)
}

pub fn delete(conn: &Connection, d: &EntityDef, id: i64) -> AppResult<()> {
    if !d.deletable {
        return validation(format!("{} kann nicht gelöscht werden", d.name));
    }
    let n = conn.execute(&format!("DELETE FROM {} WHERE id = ?", d.table), [id])?;
    if n == 0 {
        return Err(AppError::NotFound(format!("{} #{id}", d.name)));
    }
    Ok(())
}

/// Setzt `sort_order` gemäß der übergebenen ID-Reihenfolge.
pub fn reorder(conn: &mut Connection, d: &EntityDef, ids: &[i64]) -> AppResult<()> {
    if !d.columns.iter().any(|(n, _)| *n == "sort_order") {
        return validation(format!("{} ist nicht sortierbar", d.name));
    }
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(&format!("UPDATE {} SET sort_order = ?1 WHERE id = ?2", d.table))?;
        for (i, id) in ids.iter().enumerate() {
            stmt.execute((i as i64, id))?;
        }
    }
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
    fn crud_roundtrip_with_type_validation() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let d = def("skill").unwrap();
        let s = insert(&conn, d, &obj(json!({"name": "SQL", "category": "technical", "level": 4}))).unwrap();
        assert_eq!(s["name"], "SQL");
        let id = s["id"].as_i64().unwrap();
        let s = update(&conn, d, id, &obj(json!({"level": 5, "years": 2.5}))).unwrap();
        assert_eq!(s["level"], 5);
        assert_eq!(s["years"], 2.5);
        assert!(update(&conn, d, id, &obj(json!({"level": "hoch"}))).is_err());
        // CHECK-Constraint der DB greift
        assert!(update(&conn, d, id, &obj(json!({"level": 9}))).is_err());
        delete(&conn, d, id).unwrap();
        assert!(get(&conn, d, id).is_err());
    }

    #[test]
    fn rejects_unknown_columns_and_filters() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let d = def("skill").unwrap();
        let err = insert(&conn, d, &obj(json!({"name": "x", "evil; DROP TABLE x": 1}))).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = list(&conn, d, Some(&obj(json!({"name": "x"})))).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        assert!(def("sqlite_master").is_err());
    }

    #[test]
    fn date_validation() {
        assert!(to_sql("d", Date, &json!("2026-01-31")).is_ok());
        assert!(matches!(to_sql("d", Date, &json!("")).unwrap(), SqlValue::Null));
        assert!(to_sql("d", Date, &json!("31.01.2026")).is_err());
        assert!(to_sql("d", DateTime, &json!("2026-01-31T10:30")).is_ok());
        assert!(to_sql("d", DateTime, &json!("2026-01-31T10:30:00.000Z")).is_ok());
        assert!(to_sql("d", DateTime, &json!("2026-01-31 10:30")).is_err());
    }

    #[test]
    fn bool_roundtrip_and_reorder() {
        let db = Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        let d = def("education").unwrap();
        let a = insert(&conn, d, &obj(json!({"institution": "A", "current": true}))).unwrap();
        let b = insert(&conn, d, &obj(json!({"institution": "B"}))).unwrap();
        assert_eq!(a["current"], true);
        assert_eq!(b["current"], false);
        reorder(&mut conn, d, &[b["id"].as_i64().unwrap(), a["id"].as_i64().unwrap()]).unwrap();
        let rows = list(&conn, d, None).unwrap();
        assert_eq!(rows[0]["institution"], "B");
    }

    #[test]
    fn profile_is_singleton() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        let d = def("profile").unwrap();
        assert!(insert(&conn, d, &obj(json!({"first_name": "X"}))).is_err());
        assert!(delete(&conn, d, 1).is_err());
        let p = update(&conn, d, 1, &obj(json!({"first_name": "Samir", "remote_preference": "hybrid"}))).unwrap();
        assert_eq!(p["first_name"], "Samir");
        assert!(update(&conn, d, 1, &obj(json!({"remote_preference": "mars"}))).is_err());
    }
}

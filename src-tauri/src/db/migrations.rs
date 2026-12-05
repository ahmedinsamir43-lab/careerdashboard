use crate::error::{AppError, AppResult};
use rusqlite::Connection;

/// Geordnete Liste aller Migrationen. Neue Migrationen nur anhängen, nie bestehende ändern.
pub const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "init", include_str!("../../migrations/0001_init.sql")),
    (2, "documents", include_str!("../../migrations/0002_documents.sql")),
    (3, "discovery", include_str!("../../migrations/0003_discovery.sql")),
    (4, "ai", include_str!("../../migrations/0004_ai.sql")),
    (5, "inbox_calendar", include_str!("../../migrations/0005_inbox_calendar.sql")),
];

pub fn migrate(conn: &mut Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
        );",
    )?;
    let current: i64 =
        conn.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))?;
    let latest = MIGRATIONS.last().map(|m| m.0).unwrap_or(0);
    if current > latest {
        return Err(AppError::Internal(format!(
            "Datenbankschema (v{current}) ist neuer als diese App-Version (v{latest}). Bitte App aktualisieren."
        )));
    }
    for (version, name, sql) in MIGRATIONS.iter().filter(|m| m.0 > current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute("INSERT INTO schema_migrations (version, name) VALUES (?1, ?2)", (version, name))?;
        tx.commit()?;
    }
    Ok(())
}

pub fn schema_version(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))?)
}

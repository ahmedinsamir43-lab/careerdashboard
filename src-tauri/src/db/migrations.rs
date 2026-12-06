use crate::error::{AppError, AppResult};
use rusqlite::Connection;

/// Geordnete Liste aller Migrationen. Neue Migrationen nur anhängen, nie bestehende ändern.
pub const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "init", include_str!("../../migrations/0001_init.sql")),
    (2, "documents", include_str!("../../migrations/0002_documents.sql")),
    (3, "discovery", include_str!("../../migrations/0003_discovery.sql")),
    (4, "ai", include_str!("../../migrations/0004_ai.sql")),
    (5, "inbox_calendar", include_str!("../../migrations/0005_inbox_calendar.sql")),
    (6, "imap", include_str!("../../migrations/0006_imap.sql")),
    (7, "workflows", include_str!("../../migrations/0007_workflows.sql")),
    (8, "interview", include_str!("../../migrations/0008_interview.sql")),
    (9, "analytics", include_str!("../../migrations/0009_analytics.sql")),
    (10, "bundles", include_str!("../../migrations/0010_bundles.sql")),
    (11, "attachment_kinds", include_str!("../../migrations/0011_attachment_kinds.sql")),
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
    if MIGRATIONS.iter().all(|m| m.0 <= current) {
        return Ok(());
    }
    // Verfahren nach SQLite-Doku („Making Other Kinds Of Table Schema Changes“): Fremdschlüssel während
    // der Migration aus (Tabellen-Neuaufbau löst sonst ON-DELETE-Aktionen aus), danach prüfen, dann wieder an.
    let fk_on: bool = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let res = (|| -> AppResult<()> {
        for (version, name, sql) in MIGRATIONS.iter().filter(|m| m.0 > current) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            let violations: i64 = tx.prepare("PRAGMA foreign_key_check")?.query_map([], |_| Ok(()))?.count() as i64;
            if violations > 0 {
                return Err(AppError::Internal(format!("Migration {version} ({name}) verletzt {violations} Fremdschlüssel – abgebrochen")));
            }
            tx.execute("INSERT INTO schema_migrations (version, name) VALUES (?1, ?2)", (version, name))?;
            tx.commit()?;
        }
        Ok(())
    })();
    if fk_on {
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    }
    res
}

/// Schemaversion einer bestehenden Datenbank, falls noch Migrationen ausstehen (Update der App).
/// `None` für neue/leere Datenbanken und aktuelle Schemata.
pub fn pending_update(conn: &Connection) -> Option<i64> {
    let current: i64 = conn.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0)).ok()?;
    let latest = MIGRATIONS.last().map(|m| m.0).unwrap_or(0);
    (current > 0 && current < latest).then_some(current)
}

pub fn schema_version(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Migration 0006 baut `emails`/`mail_accounts` neu auf – Verweise (Entwürfe, Termine, Sync-Läufe)
    /// und Daten müssen erhalten bleiben, Fremdschlüssel danach wieder aktiv sein.
    /// Update der App: bestehende Datenbank (Schema v7) wird vorher gesichert, Daten bleiben erhalten;
    /// ein neueres Schema als die App bricht ab, ohne etwas zu verändern.
    #[test]
    fn update_backs_up_and_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("careeros.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT '')").unwrap();
            for (v, n, sql) in MIGRATIONS.iter().filter(|m| m.0 <= 7) {
                conn.execute_batch(sql).unwrap();
                conn.execute("INSERT INTO schema_migrations (version, name) VALUES (?1, ?2)", (v, n)).unwrap();
            }
            conn.execute_batch("INSERT INTO companies (name) VALUES ('Alt GmbH'); INSERT INTO applications (company_id, position, status) VALUES (1, 'Analyst', 'interview');").unwrap();
        }
        let db = crate::db::Db::open(&path).unwrap();
        let latest = MIGRATIONS.last().unwrap().0;
        assert_eq!(schema_version(&db.conn()).unwrap(), latest);
        let pos: String = db.conn().query_row("SELECT position FROM applications WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(pos, "Analyst");
        let backups: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(backups.len(), 1);
        assert!(backups[0].file_name().unwrap().to_str().unwrap().starts_with("careeros-vor-update-v7-"));
        let old = Connection::open(&backups[0]).unwrap();
        assert_eq!(schema_version(&old).unwrap(), 7, "Sicherung ist der Stand vor dem Update");
        drop(db);
        // Erneuter Start ohne ausstehende Migration: keine weitere Sicherung
        let _db = crate::db::Db::open(&path).unwrap();
        assert_eq!(std::fs::read_dir(dir.path().join("backups")).unwrap().count(), 1);

        // Schema einer neueren App-Version: Abbruch, Datei unverändert
        let newer = dir.path().join("neuer.db");
        {
            let conn = Connection::open(&newer).unwrap();
            conn.execute_batch(&format!("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT ''); INSERT INTO schema_migrations VALUES ({}, 'zukunft', '');", latest + 1)).unwrap();
        }
        let err = crate::db::Db::open(&newer).err().expect("neueres Schema abgelehnt").to_string();
        assert!(err.contains("neuer als diese App-Version"), "{err}");
    }

    #[test]
    fn rebuild_keeps_references() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON; CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT '')").unwrap();
        for (v, n, sql) in MIGRATIONS.iter().filter(|m| m.0 <= 5) {
            conn.execute_batch(sql).unwrap();
            conn.execute("INSERT INTO schema_migrations (version, name) VALUES (?1, ?2)", (v, n)).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO companies (name) VALUES ('Muster GmbH');
             INSERT INTO applications (company_id, position, status) VALUES (1, 'Data Analyst', 'applied');
             INSERT INTO mail_accounts (provider, email) VALUES ('google', 'a@gmail.com');
             INSERT INTO emails (account_id, source, external_id, subject, received_at, application_id) VALUES (1, 'gmail', 'g1', 'Einladung', '2026-12-01T10:00:00Z', 1);
             INSERT INTO email_drafts (application_id, reply_to_email_id, to_addr, body) VALUES (1, 1, 'hr@muster.de', 'Hallo');
             INSERT INTO appointments (application_id, title, kind, starts_at, email_id) VALUES (1, 'Interview', 'interview', '2026-12-10T14:00', 1);
             INSERT INTO sync_runs (account_id, kind) VALUES (1, 'mail');",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        let fk: bool = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert!(fk, "Fremdschlüssel wieder aktiv");
        let refs: (Option<i64>, Option<i64>, Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT (SELECT reply_to_email_id FROM email_drafts), (SELECT email_id FROM appointments), (SELECT account_id FROM sync_runs), (SELECT application_id FROM emails)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(refs, (Some(1), Some(1), Some(1), Some(1)));
        conn.execute("INSERT INTO mail_accounts (provider, email, preset) VALUES ('imap', 'b@gmx.de', 'gmx')", []).unwrap();
        conn.execute("INSERT INTO emails (account_id, source, external_id, received_at) VALUES (2, 'imap', '1:5', '2026-12-01T10:00:00Z')", []).unwrap();
        assert!(conn.execute("INSERT INTO mail_accounts (provider, email, preset) VALUES ('imap', 'c@x.de', 'frei')", []).is_err(), "nur feste Vorgaben");
        // Verweise zeigen auf die neue Tabelle: Löschen der E-Mail setzt Entwurf/Termin auf NULL
        conn.execute("DELETE FROM emails WHERE id = 1", []).unwrap();
        let after: Option<i64> = conn.query_row("SELECT reply_to_email_id FROM email_drafts", [], |r| r.get(0)).unwrap();
        assert_eq!(after, None);
        assert!(conn.execute("INSERT INTO email_drafts (reply_to_email_id) VALUES (999)", []).is_err(), "Fremdschlüssel greifen");
    }
}

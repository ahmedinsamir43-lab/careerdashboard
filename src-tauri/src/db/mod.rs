pub mod applications;
pub mod documents;
pub mod entities;
pub mod migrations;

use crate::error::AppResult;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Eine einzelne SQLite-Verbindung hinter einem Mutex. Für eine Einzelplatz-Desktop-App
/// mit kurzen Transaktionen ist das ausreichend und spart RAM gegenüber einem Pool.
pub struct Db {
    conn: Mutex<Connection>,
    path: Mutex<Option<PathBuf>>,
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(path)?;
        Self::prepare(&mut conn)?;
        Ok(Self { conn: Mutex::new(conn), path: Mutex::new(Some(path.to_path_buf())) })
    }

    /// In-Memory-Datenbank für Tests.
    pub fn open_in_memory() -> AppResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        Self::prepare(&mut conn)?;
        Ok(Self { conn: Mutex::new(conn), path: Mutex::new(None) })
    }

    /// Wechselt auf eine andere Datenbankdatei (Demo-Modus). Die neue Datei wird vollständig
    /// geöffnet und migriert, bevor die alte Verbindung ersetzt (und damit geschlossen) wird.
    pub fn swap(&self, path: &Path) -> AppResult<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut next = Connection::open(path)?;
        Self::prepare(&mut next)?;
        let mut guard = self.conn();
        *guard = next;
        *self.path.lock().unwrap_or_else(|p| p.into_inner()) = Some(path.to_path_buf());
        Ok(())
    }

    fn prepare(conn: &mut Connection) -> AppResult<()> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA cache_size = -4000;",
        )?;
        migrations::migrate(conn)?;
        Ok(())
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        // Ein vergifteter Mutex (Panic in einem anderen Command) darf die App nicht blockieren;
        // SQLite-Transaktionen wurden in dem Fall bereits zurückgerollt.
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.path.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Konsistente Sicherung über `VACUUM INTO` (funktioniert auch im WAL-Modus).
    pub fn backup_to(&self, target: &Path) -> AppResult<()> {
        if target.exists() {
            return crate::error::validation("Zieldatei existiert bereits");
        }
        let target_str = target
            .to_str()
            .ok_or_else(|| crate::error::AppError::Validation("Ungültiger Pfad".into()))?;
        self.conn().execute("VACUUM INTO ?1", [target_str])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopen_is_idempotent_and_backup_works() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("careeros.db");
        {
            let db = Db::open(&path).unwrap();
            db.conn().execute("INSERT INTO companies (name) VALUES ('Arvato')", []).unwrap();
        }
        // Zweites Öffnen: Migrationen werden nicht erneut ausgeführt, Daten bleiben erhalten
        let db = Db::open(&path).unwrap();
        let n: i64 = db.conn().query_row("SELECT COUNT(*) FROM companies", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        assert_eq!(migrations::schema_version(&db.conn()).unwrap(), migrations::MIGRATIONS.last().unwrap().0);
        let backup = dir.path().join("backup.db");
        db.backup_to(&backup).unwrap();
        assert!(db.backup_to(&backup).is_err(), "vorhandene Datei wird nicht überschrieben");
        let copy = Connection::open(&backup).unwrap();
        let n: i64 = copy.query_row("SELECT COUNT(*) FROM companies", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("careeros.db");
        drop(Db::open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .execute("INSERT INTO schema_migrations (version, name) VALUES (999, 'future')", [])
            .unwrap();
        assert!(Db::open(&path).is_err());
    }
}

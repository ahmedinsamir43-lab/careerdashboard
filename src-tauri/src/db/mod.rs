pub mod applications;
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
    path: Option<PathBuf>,
}

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        let db = Self { conn: Mutex::new(conn), path: Some(path.to_path_buf()) };
        db.init()?;
        Ok(db)
    }

    /// In-Memory-Datenbank für Tests.
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn: Mutex::new(conn), path: None };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> AppResult<()> {
        let mut conn = self.conn();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA cache_size = -4000;",
        )?;
        migrations::migrate(&mut conn)?;
        Ok(())
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        // Ein vergifteter Mutex (Panic in einem anderen Command) darf die App nicht blockieren;
        // SQLite-Transaktionen wurden in dem Fall bereits zurückgerollt.
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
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

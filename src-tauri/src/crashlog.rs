//! Lokales Fehlerprotokoll (Phase 9): Abstürze (Panics) und Startfehler landen in
//! `<App-Daten>/logs/career-os.log`, damit sie unter Windows – ohne Konsole – nachvollziehbar sind.
//! Nur lokal, keine Übermittlung; Einträge enthalten Zeit, Version, Ort und eine gekürzte Meldung,
//! aber keine Dokument-/Bewerbungsinhalte. Rotation bei 512 KB (eine ältere Datei bleibt).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const MAX_BYTES: u64 = 512 * 1024;
const MAX_MSG: usize = 600;

static FILE: OnceLock<PathBuf> = OnceLock::new();

pub fn log_path(data_dir: &Path) -> PathBuf {
    data_dir.join("logs").join("career-os.log")
}

/// Panic-Hook setzen (zusätzlich zur Standardausgabe).
pub fn init(data_dir: &Path) {
    let _ = FILE.set(log_path(data_dir));
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(ohne Meldung)".into());
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        write("ABSTURZ", &format!("Thread {thread} · {at} · {msg}"));
        prev(info);
    }));
}

/// Eintrag anhängen; Fehler beim Schreiben werden ignoriert (Protokoll darf nie selbst abstürzen).
pub fn write(kind: &str, message: &str) {
    let Some(path) = FILE.get() else { return };
    let _ = append(path, kind, message);
}

fn append(path: &Path, kind: &str, message: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(path).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        std::fs::rename(path, path.with_extension("log.1"))?;
    }
    let mut msg: String = message.replace(['\r', '\n'], " ").chars().take(MAX_MSG).collect();
    if message.chars().count() > MAX_MSG {
        msg.push('…');
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{} [{kind}] v{} {}: {msg}", chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"), env!("CARGO_PKG_VERSION"), std::env::consts::OS)
}

/// Letzte Einträge für die Anzeige in den Einstellungen (neueste zuerst).
pub fn tail(data_dir: &Path, n: usize) -> Vec<String> {
    let text = std::fs::read_to_string(log_path(data_dir)).unwrap_or_default();
    text.lines().rev().take(n).map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_rotates_and_truncates() {
        let dir = tempfile::tempdir().unwrap();
        let p = log_path(dir.path());
        append(&p, "START", "Datenbank\nnicht lesbar").unwrap();
        let t = tail(dir.path(), 5);
        assert_eq!(t.len(), 1);
        assert!(t[0].contains("[START]") && t[0].contains("Datenbank nicht lesbar") && t[0].contains(env!("CARGO_PKG_VERSION")));
        append(&p, "ABSTURZ", &"x".repeat(5000)).unwrap();
        assert!(tail(dir.path(), 1)[0].ends_with('…') && tail(dir.path(), 1)[0].len() < 800);
        std::fs::write(&p, vec![b'a'; (MAX_BYTES + 10) as usize]).unwrap();
        append(&p, "START", "neu").unwrap();
        assert!(p.with_extension("log.1").exists());
        assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 1);
    }
}

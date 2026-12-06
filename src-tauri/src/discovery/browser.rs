//! Verwaltung des Playwright-Sidecars: höchstens ein Prozess, sequenzielle Anfragen, Beenden bei
//! Leerlauf. Node.js und playwright-core sind optional; ohne sie bleibt der Browsermodus
//! sichtbar deaktiviert. Die Installation läuft nur auf ausdrücklichen Klick mit festem Befehl.

use crate::error::{AppError, AppResult};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const SIDECAR_JS: &str = include_str!("../../sidecar/browser.mjs");
/// Feste, geprüfte Paketversion (keine freie Eingabe)
pub const PLAYWRIGHT_PKG: &str = "playwright-core@1.49.1";
pub const IDLE: Duration = Duration::from_secs(300);

struct Proc {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    next_id: u64,
}

#[derive(Default)]
pub struct Browser {
    proc: Mutex<Option<Proc>>,
    last_used: Mutex<Option<Instant>>,
}

#[derive(Serialize, Debug, Clone)]
pub struct BrowserStatus {
    pub node: Option<String>,
    pub playwright: bool,
    pub running: bool,
    pub channel: String,
    pub dir: String,
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("browser")
}

fn node_cmd() -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new("node");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

pub fn node_version() -> Option<String> {
    let out = node_cmd().arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn has_playwright(data_dir: &Path) -> bool {
    dir(data_dir).join("node_modules/playwright-core/package.json").exists() || std::env::var_os("CAREER_OS_PLAYWRIGHT_DEV").is_some()
}

/// Browserwahl: eigener Pfad (Einstellung) oder installierter Edge (Windows) bzw. Chrome.
pub fn channel(path_setting: &str) -> String {
    if !path_setting.trim().is_empty() {
        return format!("Pfad: {}", path_setting.trim());
    }
    if cfg!(windows) { "msedge".into() } else { "chrome".into() }
}

impl Browser {
    pub fn status(&self, data_dir: &Path, path_setting: &str) -> BrowserStatus {
        let running = self.proc.lock().unwrap().as_mut().is_some_and(|p| matches!(p.child.try_wait(), Ok(None)));
        BrowserStatus {
            node: node_version(),
            playwright: has_playwright(data_dir),
            running,
            channel: channel(path_setting),
            dir: dir(data_dir).display().to_string(),
        }
    }

    /// Installiert playwright-core (ohne Browser-Download) in das App-Datenverzeichnis.
    pub fn setup(data_dir: &Path) -> AppResult<String> {
        let d = dir(data_dir);
        std::fs::create_dir_all(&d)?;
        if node_version().is_none() {
            return Err(AppError::Validation("Node.js wurde nicht gefunden. Bitte Node.js LTS installieren (nodejs.org) und erneut versuchen.".into()));
        }
        let pkg = d.join("package.json");
        if !pkg.exists() {
            std::fs::write(&pkg, r#"{"name":"career-os-browser","private":true,"type":"module"}"#)?;
        }
        let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
        let mut c = Command::new(npm);
        c.args(["install", "--no-audit", "--no-fund", "--ignore-scripts", "--prefix"]).arg(&d).arg(PLAYWRIGHT_PKG).env("PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let out = c.stdin(Stdio::null()).output().map_err(|e| AppError::Internal(format!("npm konnte nicht gestartet werden: {e}")))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(AppError::Internal(format!("npm-Installation fehlgeschlagen: {}", err.lines().rev().take(5).collect::<Vec<_>>().join(" | "))));
        }
        Ok(PLAYWRIGHT_PKG.into())
    }

    fn spawn(data_dir: &Path, path_setting: &str) -> AppResult<Proc> {
        crate::demo::guard()?;
        let d = dir(data_dir);
        std::fs::create_dir_all(&d)?;
        let script = d.join("sidecar.mjs");
        // Skript stammt aus dem Programm selbst und wird bei jedem Start überschrieben
        std::fs::write(&script, SIDECAR_JS)?;
        let mut c = node_cmd();
        c.arg(&script).current_dir(&d).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        c.env_remove("NODE_OPTIONS");
        if !path_setting.trim().is_empty() {
            c.env("CAREER_OS_BROWSER_PATH", path_setting.trim());
        } else {
            c.env("CAREER_OS_BROWSER_CHANNEL", if cfg!(windows) { "msedge" } else { "chrome" });
        }
        let mut child = c.spawn().map_err(|e| AppError::Internal(format!("Browser-Sidecar konnte nicht gestartet werden: {e}")))?;
        let stdin = child.stdin.take().ok_or_else(|| AppError::Internal("stdin fehlt".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| AppError::Internal("stdout fehlt".into()))?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(l) = line else { break };
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        Ok(Proc { child, stdin, rx, next_id: 1 })
    }

    /// Sendet eine Anfrage und wartet auf die Antwort (sequenziell, Zeitlimit).
    pub fn request(&self, data_dir: &Path, path_setting: &str, mut cmd: Value, timeout: Duration) -> AppResult<Value> {
        if !has_playwright(data_dir) {
            return Err(AppError::Validation("Browser-Automatisierung ist nicht eingerichtet (Einstellungen → Browser einrichten)".into()));
        }
        let mut guard = self.proc.lock().unwrap();
        let alive = guard.as_mut().is_some_and(|p| matches!(p.child.try_wait(), Ok(None)));
        if !alive {
            *guard = Some(Self::spawn(data_dir, path_setting)?);
        }
        let p = guard.as_mut().unwrap();
        let id = p.next_id;
        p.next_id += 1;
        cmd["id"] = json!(id);
        writeln!(p.stdin, "{cmd}").and_then(|_| p.stdin.flush()).map_err(|e| AppError::Internal(format!("Sidecar nicht erreichbar: {e}")))?;
        *self.last_used.lock().unwrap() = Some(Instant::now());
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let _ = p.child.kill();
                *guard = None;
                return Err(AppError::Internal("Zeitüberschreitung im Browser".into()));
            }
            match p.rx.recv_timeout(left) {
                Ok(line) => {
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    if v["id"].as_u64() == Some(id) {
                        *self.last_used.lock().unwrap() = Some(Instant::now());
                        if v["ok"].as_bool() == Some(true) {
                            return Ok(v);
                        }
                        return Err(AppError::Internal(v["error"].as_str().unwrap_or("Browserfehler").to_string()));
                    }
                    if v["id"].as_u64() == Some(0) && v["ok"].as_bool() == Some(false) {
                        let _ = p.child.kill();
                        *guard = None;
                        return Err(AppError::Internal(v["error"].as_str().unwrap_or("Sidecar-Fehler").to_string()));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    *guard = None;
                    return Err(AppError::Internal("Browser-Sidecar wurde beendet".into()));
                }
            }
        }
    }

    pub fn close(&self) {
        if let Some(mut p) = self.proc.lock().unwrap().take() {
            let _ = writeln!(p.stdin, "{}", json!({"id": 0, "cmd": "close"}));
            drop(p.stdin);
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(3) {
                if matches!(p.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = p.child.kill();
        }
    }

    /// Beendet den Sidecar nach Leerlauf (Speicher freigeben).
    pub fn close_if_idle(&self) {
        let idle = self.last_used.lock().unwrap().is_some_and(|t| t.elapsed() > IDLE);
        if idle && self.proc.try_lock().is_ok_and(|g| g.is_some()) {
            self.close();
            *self.last_used.lock().unwrap() = None;
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Echter Sidecar-Test gegen eine lokale Datei. Läuft nur, wenn CAREER_OS_PLAYWRIGHT_DEV und
    /// CAREER_OS_BROWSER_TEST_PATH gesetzt sind (Entwicklungsumgebung mit Playwright + Chromium).
    #[test]
    fn sidecar_capture_local_page() {
        let (Some(_), Ok(browser_path)) = (std::env::var_os("CAREER_OS_PLAYWRIGHT_DEV"), std::env::var("CAREER_OS_BROWSER_TEST_PATH")) else {
            eprintln!("übersprungen: Playwright-Umgebung nicht konfiguriert");
            return;
        };
        let tmp = std::env::temp_dir().join(format!("careeros-browser-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let page = tmp.join("job.html");
        std::fs::write(&page, r#"<html><head><title>Job</title><script type="application/ld+json">{"@type":"JobPosting","title":"Analyst","hiringOrganization":{"name":"Firma"}}</script></head><body>Hallo</body></html>"#).unwrap();
        let b = Browser::default();
        // file:// nur im Test; die App ruft ausschließlich geprüfte http(s)-URLs auf
        let r = b.request(&tmp, &browser_path, json!({"cmd": "fetch", "url": format!("file://{}", page.display())}), Duration::from_secs(60)).unwrap();
        assert_eq!(r["title"], "Job");
        assert_eq!(r["blocked"], false);
        let jobs = crate::discovery::adapters::parse_jsonld(r["html"].as_str().unwrap(), "x", "watchlist");
        assert_eq!(jobs[0].company, "Firma");
        b.close();
        assert!(!b.status(&tmp, "").running);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

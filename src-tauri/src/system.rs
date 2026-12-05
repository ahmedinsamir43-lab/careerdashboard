//! Ressourcenmonitor, Umgebungsprüfung (First-Run) und Ollama-Verbindungsprüfung.
//!
//! Es werden ausschließlich fest definierte Programme (LaTeX-Compiler) mit `--version`
//! gestartet – nie vom Frontend übergebene Befehle.

use serde::Serialize;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sysinfo::{Disks, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

pub const OLLAMA_ADDR: &str = "127.0.0.1:11434";
const MIN_RAM_BYTES: u64 = 7 * 1024 * 1024 * 1024; // 8-GB-Geräte melden ~7,7 GB
const MIN_FREE_DISK_BYTES: u64 = 5 * 1024 * 1024 * 1024;

pub struct Monitor {
    /// `None`, falls das Betriebssystem keine Systeminformationen liefert.
    sys: Mutex<Option<System>>,
}

impl Default for Monitor {
    fn default() -> Self {
        let sys = System::new_with_specifics(RefreshKind::nothing()).ok();
        Self { sys: Mutex::new(sys) }
    }
}

#[derive(Serialize)]
pub struct SystemStats {
    pub total_memory: u64,
    pub used_memory: u64,
    pub available_memory: u64,
    pub cpu_usage: f32,
    pub cpu_count: usize,
    pub app_memory: u64,
    pub db_size: u64,
    pub disk_free: Option<u64>,
    pub disk_total: Option<u64>,
}

impl Monitor {
    pub fn stats(&self, data_dir: &Path, db_path: Option<&Path>) -> SystemStats {
        let mut guard = self.sys.lock().unwrap_or_else(|p| p.into_inner());
        let (disk_free, disk_total) = disk_for(data_dir);
        let db_size = db_path
            .map(|p| {
                let base = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                let wal = std::fs::metadata(p.with_extension("db-wal")).map(|m| m.len()).unwrap_or(0);
                base + wal
            })
            .unwrap_or(0);
        let Some(sys) = guard.as_mut() else {
            return SystemStats {
                total_memory: 0,
                used_memory: 0,
                available_memory: 0,
                cpu_usage: 0.0,
                cpu_count: 0,
                app_memory: 0,
                db_size,
                disk_free,
                disk_total,
            };
        };
        sys.refresh_memory();
        // CPU-Auslastung wird relativ zum vorherigen Aufruf berechnet (Polling-Intervall im Frontend).
        sys.refresh_cpu_usage();
        let pid = Pid::from_u32(std::process::id());
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing().with_memory());
        let app_memory = sys.process(pid).map(|p| p.memory()).unwrap_or(0);
        SystemStats {
            total_memory: sys.total_memory(),
            used_memory: sys.used_memory(),
            available_memory: sys.available_memory(),
            cpu_usage: sys.global_cpu_usage(),
            cpu_count: sys.cpus().len(),
            app_memory,
            db_size,
            disk_free,
            disk_total,
        }
    }
}

fn disk_for(path: &Path) -> (Option<u64>, Option<u64>) {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return (None, None);
    };
    disks
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| (Some(d.available_space()), Some(d.total_space())))
        .unwrap_or((None, None))
}

// ---------------------------------------------------------------------------------------------
// Ollama
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Default)]
pub struct OllamaStatus {
    pub reachable: bool,
    pub version: Option<String>,
    pub models: Vec<OllamaModel>,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct OllamaModel {
    pub name: String,
    pub size: u64,
}

/// Minimaler HTTP/1.0-GET gegen den lokalen Ollama-Server (nur Loopback, kein Redirect).
fn http_get_local(addr: &str, path: &str, timeout: Duration) -> Result<String, String> {
    let sock: SocketAddr = addr.parse().map_err(|_| "Ungültige Adresse".to_string())?;
    if !sock.ip().is_loopback() {
        return Err("Nur lokale Adressen erlaubt".into());
    }
    let mut stream = TcpStream::connect_timeout(&sock, timeout).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(timeout)).ok();
    stream.set_write_timeout(Some(timeout)).ok();
    write!(stream, "GET {path} HTTP/1.0\r\nHost: {addr}\r\nAccept: application/json\r\n\r\n").map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    stream.take(4 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("Ungültige HTTP-Antwort")?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return Err(head.lines().next().unwrap_or("HTTP-Fehler").to_string());
    }
    Ok(body.to_string())
}

/// Adresse des lokalen Ollama-Servers. `CAREER_OS_OLLAMA_ADDR` (nur Loopback) dient Tests mit Mock-Server.
pub fn ollama_addr() -> String {
    std::env::var("CAREER_OS_OLLAMA_ADDR")
        .ok()
        .filter(|a| a.parse::<SocketAddr>().is_ok_and(|s| s.ip().is_loopback()))
        .unwrap_or_else(|| OLLAMA_ADDR.to_string())
}

pub fn ollama_status() -> OllamaStatus {
    let t = Duration::from_millis(1500);
    let addr = ollama_addr();
    let version = match http_get_local(&addr, "/api/version", t) {
        Ok(body) => serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v["version"].as_str().map(String::from)),
        Err(e) => return OllamaStatus { error: Some(e), ..Default::default() },
    };
    let models = http_get_local(&addr, "/api/tags", t)
        .ok()
        .and_then(|b| serde_json::from_str::<serde_json::Value>(&b).ok())
        .and_then(|v| v["models"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| {
            Some(OllamaModel { name: m["name"].as_str()?.to_string(), size: m["size"].as_u64().unwrap_or(0) })
        })
        .collect();
    OllamaStatus { reachable: true, version, models, error: None }
}

// ---------------------------------------------------------------------------------------------
// Umgebungsprüfung
// ---------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct CheckItem {
    pub id: &'static str,
    pub label: &'static str,
    /// ok | warn | missing
    pub status: &'static str,
    pub detail: String,
    pub required: bool,
    pub help_url: Option<&'static str>,
}

#[derive(Serialize)]
pub struct EnvironmentReport {
    pub items: Vec<CheckItem>,
    pub os: String,
    pub app_version: &'static str,
    pub data_dir: String,
    pub db_path: Option<String>,
    pub schema_version: i64,
}

#[derive(Serialize, Clone)]
pub struct CompilerInfo {
    pub name: &'static str,
    pub path: String,
    pub version: String,
}

fn run_version(bin: &Path, timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    out.lines().next().map(|l| l.trim().to_string())
}

/// Sucht ein Programm im PATH und in typischen MiKTeX-/TeX-Live-Verzeichnissen.
pub fn find_program(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Programs\\MiKTeX\\miktex\\bin\\x64"));
        }
        for base in ["C:\\Program Files\\MiKTeX\\miktex\\bin\\x64", "C:\\texlive\\2025\\bin\\windows", "C:\\texlive\\2026\\bin\\windows"] {
            dirs.push(PathBuf::from(base));
        }
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

pub fn latex_compilers() -> Vec<CompilerInfo> {
    ["pdflatex", "xelatex", "lualatex"]
        .into_iter()
        .filter_map(|name| {
            let path = find_program(name)?;
            let version = run_version(&path, Duration::from_secs(8)).unwrap_or_else(|| "Version unbekannt".into());
            Some(CompilerInfo { name, path: path.display().to_string(), version })
        })
        .collect()
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1024f64.powi(3))
}

pub fn environment_report(
    data_dir: &Path,
    db_path: Option<&Path>,
    schema_version: i64,
    stats: &SystemStats,
) -> EnvironmentReport {
    let mut items = Vec::new();
    items.push(CheckItem {
        id: "sqlite",
        label: "SQLite-Datenbank",
        status: "ok",
        detail: format!("SQLite {} · Schema v{schema_version}", rusqlite::version()),
        required: true,
        help_url: None,
    });
    items.push(CheckItem {
        id: "ram",
        label: "Arbeitsspeicher",
        status: if stats.total_memory >= MIN_RAM_BYTES { "ok" } else { "warn" },
        detail: format!("{} gesamt · {} verfügbar", gb(stats.total_memory), gb(stats.available_memory)),
        required: false,
        help_url: None,
    });
    items.push(CheckItem {
        id: "disk",
        label: "Freier Speicherplatz",
        status: match stats.disk_free {
            Some(f) if f >= MIN_FREE_DISK_BYTES => "ok",
            Some(_) => "warn",
            None => "warn",
        },
        detail: stats.disk_free.map(|f| format!("{} frei", gb(f))).unwrap_or_else(|| "Nicht ermittelbar".into()),
        required: false,
        help_url: None,
    });
    let ollama = ollama_status();
    items.push(CheckItem {
        id: "ollama",
        label: "Ollama (lokale KI)",
        status: if ollama.reachable { "ok" } else { "missing" },
        detail: if ollama.reachable {
            format!("Version {} · {} Modell(e)", ollama.version.clone().unwrap_or_else(|| "?".into()), ollama.models.len())
        } else {
            "Nicht erreichbar unter 127.0.0.1:11434 – KI-Funktionen sind optional.".into()
        },
        required: false,
        help_url: Some("https://ollama.com/download"),
    });
    let recommended = ["qwen2.5:1.5b", "qwen2.5:0.5b", "qwen2.5:3b"];
    let has_model = ollama.models.iter().any(|m| recommended.iter().any(|r| m.name.starts_with(r)));
    items.push(CheckItem {
        id: "model",
        label: "Empfohlenes Modell (qwen2.5:1.5b)",
        status: if has_model { "ok" } else if ollama.reachable { "warn" } else { "missing" },
        detail: if has_model {
            "Gefunden".into()
        } else {
            "Installation per Terminal: ollama pull qwen2.5:1.5b".into()
        },
        required: false,
        help_url: Some("https://ollama.com/library/qwen2.5"),
    });
    let compilers = latex_compilers();
    items.push(CheckItem {
        id: "latex",
        label: "LaTeX-Compiler (MiKTeX)",
        status: if compilers.is_empty() { "missing" } else { "ok" },
        detail: if compilers.is_empty() {
            "Kein pdfLaTeX/XeLaTeX/LuaLaTeX gefunden – PDF-Export benötigt MiKTeX.".into()
        } else {
            compilers.iter().map(|c| c.name).collect::<Vec<_>>().join(", ")
                + " · "
                + &compilers[0].version
        },
        required: false,
        help_url: Some("https://miktex.org/download"),
    });
    EnvironmentReport {
        items,
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        app_version: env!("CARGO_PKG_VERSION"),
        data_dir: data_dir.display().to_string(),
        db_path: db_path.map(|p| p.display().to_string()),
        schema_version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_non_loopback() {
        assert!(http_get_local("8.8.8.8:80", "/", Duration::from_millis(10)).is_err());
    }

    #[test]
    fn stats_are_plausible() {
        let m = Monitor::default();
        let dir = std::env::temp_dir();
        let s = m.stats(&dir, None);
        assert!(s.total_memory > 0);
        assert!(s.app_memory > 0);
    }
}

//! Lokale LaTeX-Kompilierung.
//!
//! - Höchstens ein Compilerprozess gleichzeitig: ein neuer Auftrag bricht den laufenden ab.
//! - Isoliertes, temporäres Arbeitsverzeichnis je Lauf; nur validierte relative Dateinamen.
//! - Shell-Escape deaktiviert; unter TeX Live zusätzlich `openin_any/openout_any = p`
//!   (keine absoluten Pfade/Elternverzeichnisse beim Lesen und Schreiben).
//! - Timeout mit Prozessabbruch; Logs werden gekürzt zurückgegeben.

use crate::error::{validation, AppError, AppResult};
use crate::system::find_program;
use serde::Serialize;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const ENGINES: &[&str] = &["pdflatex", "xelatex", "lualatex"];
const MAX_LOG: usize = 60_000;
const MAX_SOURCE: usize = 2_000_000;

#[derive(Default)]
pub struct Compiler {
    run: Mutex<()>,
    current: Mutex<Option<Child>>,
    seq: AtomicU64,
}

#[derive(Serialize, Debug, Clone)]
pub struct CompileError {
    pub line: Option<u32>,
    pub message: String,
}

#[derive(Serialize, Debug)]
pub struct CompileResult {
    pub ok: bool,
    pub cancelled: bool,
    pub timed_out: bool,
    pub engine: String,
    pub duration_ms: u64,
    pub errors: Vec<CompileError>,
    pub log: String,
    pub pdf_size: u64,
}

/// Eine Datei des Kompilierverzeichnisses (z. B. Bewerbungsfoto, Projektdateien).
pub struct WorkFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// Prüft einen relativen Dateinamen (keine absoluten Pfade, kein `..`, nur unkritische Zeichen).
pub fn safe_relative_path(name: &str) -> AppResult<PathBuf> {
    if name.is_empty() || name.len() > 200 {
        return validation("Ungültiger Dateiname");
    }
    let p = Path::new(name);
    let mut out = PathBuf::new();
    let mut depth = 0;
    for c in p.components() {
        match c {
            Component::Normal(s) => {
                let s = s.to_str().ok_or_else(|| AppError::Validation("Ungültiger Dateiname".into()))?;
                if s.starts_with('.') || !s.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | ' ')) {
                    return validation(format!("Unzulässiger Dateiname: {name}"));
                }
                depth += 1;
                out.push(s);
            }
            _ => return validation(format!("Unzulässiger Pfad: {name}")),
        }
    }
    if depth == 0 || depth > 6 {
        return validation("Ungültige Verzeichnistiefe");
    }
    Ok(out)
}

/// Liest `file:line: message`- und `! message`-Fehler aus dem TeX-Log.
pub fn parse_errors(log: &str) -> Vec<CompileError> {
    let mut out: Vec<CompileError> = Vec::new();
    let lines: Vec<&str> = log.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if let Some(rest) = l.strip_prefix("./main.tex:").or_else(|| l.strip_prefix("main.tex:")) {
            if let Some((num, msg)) = rest.split_once(':') {
                if let Ok(n) = num.trim().parse() {
                    out.push(CompileError { line: Some(n), message: msg.trim().to_string() });
                    continue;
                }
            }
        }
        if let Some(msg) = l.strip_prefix("! ") {
            if out.iter().any(|e| e.message == msg.trim()) {
                continue;
            }
            let line = lines[i + 1..].iter().take(12).find_map(|x| x.strip_prefix("l.")).and_then(|x| {
                x.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok())
            });
            out.push(CompileError { line, message: msg.trim().to_string() });
        }
        if out.len() >= 20 {
            break;
        }
    }
    out
}

fn tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut start = s.len() - max;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("… (gekürzt)\n{}", &s[start..])
}

impl Compiler {
    /// Bricht einen laufenden Compilerprozess ab (falls vorhanden).
    pub fn cancel(&self) -> bool {
        let mut cur = self.current.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(mut child) = cur.take() {
            let _ = child.kill();
            let _ = child.wait();
            true
        } else {
            false
        }
    }

    /// Kompiliert `source` in einem eigenen Temp-Verzeichnis unter `work_root` und kopiert das PDF nach `pdf_out`.
    pub fn compile(
        &self,
        engine: &str,
        source: &str,
        files: Vec<WorkFile>,
        work_root: &Path,
        pdf_out: &Path,
        timeout: Duration,
    ) -> AppResult<CompileResult> {
        if !ENGINES.contains(&engine) {
            return validation(format!("Unbekannter Compiler: {engine}"));
        }
        if source.len() > MAX_SOURCE {
            return validation("Quelltext ist zu groß");
        }
        let bin = find_program(engine).ok_or_else(|| {
            AppError::Validation(format!("{engine} wurde nicht gefunden. Bitte MiKTeX installieren (https://miktex.org/download)."))
        })?;

        // Laufenden Auftrag abbrechen, dann exklusiv kompilieren (max. ein Prozess).
        self.cancel();
        let _guard = self.run.lock().unwrap_or_else(|p| p.into_inner());

        let job = self.seq.fetch_add(1, Ordering::SeqCst);
        let dir = work_root.join(format!("job-{}-{job}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        let result = self.run_in(&bin, engine, source, files, &dir, pdf_out, timeout);
        let _ = std::fs::remove_dir_all(&dir);
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn run_in(
        &self,
        bin: &Path,
        engine: &str,
        source: &str,
        files: Vec<WorkFile>,
        dir: &Path,
        pdf_out: &Path,
        timeout: Duration,
    ) -> AppResult<CompileResult> {
        for f in files {
            let rel = safe_relative_path(&f.name)?;
            if rel == Path::new("main.tex") {
                continue;
            }
            let target = dir.join(rel);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(target, f.data)?;
        }
        std::fs::write(dir.join("main.tex"), source)?;

        let miktex = bin.to_string_lossy().to_lowercase().contains("miktex");
        let mut cmd = Command::new(bin);
        cmd.current_dir(dir)
            .arg("-interaction=nonstopmode")
            .arg("-halt-on-error")
            .arg("-file-line-error")
            .arg(if miktex { "--disable-write18" } else { "-no-shell-escape" })
            .arg("main.tex")
            .env("openin_any", "p")
            .env("openout_any", "p")
            .env("shell_escape", "f")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let start = Instant::now();
        let child = cmd.spawn().map_err(|e| AppError::Internal(format!("{engine} konnte nicht gestartet werden: {e}")))?;
        *self.current.lock().unwrap_or_else(|p| p.into_inner()) = Some(child);

        let mut timed_out = false;
        let status = loop {
            {
                let mut cur = self.current.lock().unwrap_or_else(|p| p.into_inner());
                match cur.as_mut() {
                    None => break None, // durch `cancel` beendet
                    Some(c) => match c.try_wait()? {
                        Some(st) => {
                            cur.take();
                            break Some(st);
                        }
                        None if start.elapsed() > timeout => {
                            let _ = c.kill();
                            let _ = c.wait();
                            cur.take();
                            timed_out = true;
                            break None;
                        }
                        None => {}
                    },
                }
            }
            std::thread::sleep(Duration::from_millis(80));
        };

        let log = std::fs::read(dir.join("main.log")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let pdf = dir.join("main.pdf");
        let ok = status.map(|s| s.success()).unwrap_or(false) && pdf.is_file();
        let mut pdf_size = 0;
        if ok {
            if let Some(parent) = pdf_out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&pdf, pdf_out)?;
            pdf_size = std::fs::metadata(pdf_out)?.len();
        }
        let mut errors = parse_errors(&log);
        if timed_out {
            errors.insert(0, CompileError { line: None, message: format!("Zeitlimit von {} s überschritten – Kompilierung abgebrochen", timeout.as_secs()) });
        } else if !ok && status.is_some() && errors.is_empty() {
            errors.push(CompileError { line: None, message: "Kompilierung fehlgeschlagen (Details im Log)".into() });
        }
        Ok(CompileResult {
            ok,
            cancelled: status.is_none() && !timed_out,
            timed_out,
            engine: engine.to_string(),
            duration_ms: start.elapsed().as_millis() as u64,
            errors,
            log: tail(&log, MAX_LOG),
            pdf_size,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_paths() {
        for bad in ["../x.tex", "/etc/passwd", "a/../../b", ".hidden", "C:\\x", "a/b/c/d/e/f/g.tex", "x;rm.tex", ""] {
            assert!(safe_relative_path(bad).is_err(), "{bad}");
        }
        assert_eq!(safe_relative_path("img/foto.jpg").unwrap(), PathBuf::from("img/foto.jpg"));
        assert!(safe_relative_path("Kapitel 1.tex").is_ok());
    }

    #[test]
    fn parses_errors() {
        let log = "This is pdfTeX\n./main.tex:12: Undefined control sequence.\nl.12 \\foo\n! Emergency stop.\n<*> main.tex\n";
        let e = parse_errors(log);
        assert_eq!(e[0].line, Some(12));
        assert_eq!(e[0].message, "Undefined control sequence.");
        assert_eq!(e[1].message, "Emergency stop.");
    }

    fn have(engine: &str) -> bool {
        find_program(engine).is_some()
    }

    #[test]
    fn compiles_and_reports_errors() {
        if !have("pdflatex") {
            eprintln!("pdflatex nicht installiert – Test übersprungen");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let c = Compiler::default();
        let out = dir.path().join("out.pdf");
        let ok = c
            .compile("pdflatex", "\\documentclass{article}\\begin{document}Hallo Welt\\end{document}", vec![], dir.path(), &out, Duration::from_secs(60))
            .unwrap();
        assert!(ok.ok, "{:?}", ok.errors);
        assert!(out.is_file() && ok.pdf_size > 0);
        let bad = c
            .compile("pdflatex", "\\documentclass{article}\\begin{document}\\foo\\end{document}", vec![], dir.path(), &dir.path().join("bad.pdf"), Duration::from_secs(60))
            .unwrap();
        assert!(!bad.ok);
        assert!(bad.errors.iter().any(|e| e.message.contains("Undefined control sequence")));
        // Arbeitsverzeichnisse werden aufgeräumt
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().filter(|e| e.as_ref().unwrap().path().is_dir()).count(), 0);
    }

    #[test]
    fn shell_escape_and_absolute_reads_are_blocked() {
        if !have("pdflatex") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let c = Compiler::default();
        let marker = dir.path().join("pwned");
        let src = format!(
            "\\documentclass{{article}}\\begin{{document}}\\immediate\\write18{{touch {}}}\\input{{/etc/hostname}}\\end{{document}}",
            marker.display()
        );
        let r = c.compile("pdflatex", &src, vec![], dir.path(), &dir.path().join("x.pdf"), Duration::from_secs(60)).unwrap();
        assert!(!marker.exists(), "Shell-Escape darf nicht ausgeführt werden");
        assert!(!r.ok, "Lesen absoluter Pfade muss scheitern");
    }

    #[test]
    fn timeout_kills_process() {
        if !have("pdflatex") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let c = Compiler::default();
        let src = "\\documentclass{article}\\begin{document}\\def\\x{\\x}\\x\\end{document}";
        let r = c.compile("pdflatex", src, vec![], dir.path(), &dir.path().join("t.pdf"), Duration::from_secs(2)).unwrap();
        assert!(r.timed_out && !r.ok);
        assert!(r.duration_ms < 10_000);
    }
}

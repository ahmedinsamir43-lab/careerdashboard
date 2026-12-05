//! Optionale lokale Spracherkennung (V4) mit whisper.cpp (`whisper-cli`). Nichts verlässt den Rechner:
//! Die Aufnahme (16 kHz, mono, PCM16-WAV aus dem Frontend) wird nur als temporäre Datei im
//! App-Datenordner abgelegt, mit festen Argumenten transkribiert und sofort gelöscht.
//! Schutz für 8 GB RAM: nur ein Vorgang gleichzeitig, nicht während eine KI-Inferenz läuft,
//! Mindestmenge freien Arbeitsspeichers, Zeitlimit.

use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Max. Aufnahmegröße: 10 Minuten bei 16 kHz/16 Bit/mono ≈ 19,2 MB
pub const MAX_WAV_BYTES: usize = 20 * 1024 * 1024;
const MIN_FREE_RAM: u64 = 1024 * 1024 * 1024;
static BUSY: Mutex<()> = Mutex::new(());

#[derive(Serialize, Debug, Clone, Default)]
pub struct Status {
    pub available: bool,
    pub binary: Option<String>,
    pub model: Option<String>,
    pub models: Vec<String>,
    pub reason: String,
    pub tools_dir: String,
    pub models_dir: String,
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

pub fn tools_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("tools").join("whisper")
}

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models").join("whisper")
}

fn find_binary(data_dir: &Path) -> Option<PathBuf> {
    let local = tools_dir(data_dir).join(exe("whisper-cli"));
    if local.is_file() {
        return Some(local);
    }
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(exe("whisper-cli"))).find(|f| f.is_file()))
}

/// Modelle `ggml-*.bin`, bevorzugt base → small → tiny → übrige (Verhältnis Qualität/RAM)
fn find_models(data_dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(models_dir(data_dir)) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("ggml-") && n.ends_with(".bin")))
        .collect();
    let rank = |p: &PathBuf| {
        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        ["ggml-base", "ggml-small", "ggml-tiny"].iter().position(|k| n.starts_with(k)).unwrap_or(9)
    };
    v.sort_by_key(|p| (rank(p), p.clone()));
    v
}

pub fn status(data_dir: &Path) -> Status {
    let bin = find_binary(data_dir);
    let models = find_models(data_dir);
    let reason = match (&bin, models.is_empty()) {
        (None, _) => format!("whisper.cpp nicht gefunden – „{}“ in {} ablegen oder in den PATH aufnehmen", exe("whisper-cli"), tools_dir(data_dir).display()),
        (Some(_), true) => format!("Kein Sprachmodell gefunden – z. B. ggml-base.bin in {} ablegen", models_dir(data_dir).display()),
        _ => String::new(),
    };
    Status {
        available: reason.is_empty(),
        binary: bin.map(|b| b.display().to_string()),
        model: models.first().map(|m| m.file_name().unwrap_or_default().to_string_lossy().to_string()),
        models: models.iter().map(|m| m.file_name().unwrap_or_default().to_string_lossy().to_string()).collect(),
        reason,
        tools_dir: tools_dir(data_dir).display().to_string(),
        models_dir: models_dir(data_dir).display().to_string(),
    }
}

/// Prüft den WAV-Kopf: RIFF/WAVE, PCM, mono, 16 kHz, 16 Bit. Rückgabe: Dauer in Sekunden.
pub fn check_wav(b: &[u8]) -> AppResult<f64> {
    let bad = |m: &str| Err(AppError::Validation(format!("Aufnahme ungültig: {m}")));
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return bad("kein WAV");
    }
    if b.len() > MAX_WAV_BYTES {
        return bad("zu lang (max. 10 Minuten)");
    }
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    // Chunks durchlaufen (fmt, data)
    let (mut i, mut fmt_ok, mut data_len) = (12usize, false, 0usize);
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32_at(i + 4) as usize;
        if id == b"fmt " {
            if len < 16 || i + 8 + 16 > b.len() {
                return bad("fmt-Block fehlerhaft");
            }
            let (format, channels, rate, bits) = (u16_at(i + 8), u16_at(i + 10), u32_at(i + 12), u16_at(i + 22));
            if format != 1 || channels != 1 || rate != 16_000 || bits != 16 {
                return bad("erwartet PCM, mono, 16 kHz, 16 Bit");
            }
            fmt_ok = true;
        } else if id == b"data" {
            data_len = len.min(b.len() - (i + 8));
            break;
        }
        i += 8 + len + (len & 1);
    }
    if !fmt_ok || data_len == 0 {
        return bad("keine Audiodaten");
    }
    Ok(data_len as f64 / 32_000.0)
}

/// Temporäre Aufnahme, die beim Verlassen des Gültigkeitsbereichs gelöscht wird (auch bei Fehlern)
struct TempFile(PathBuf);

impl TempFile {
    fn create(dir: &Path, bytes: &[u8]) -> AppResult<Self> {
        let mut r = [0u8; 8];
        getrandom::getrandom(&mut r).map_err(|e| AppError::Internal(e.to_string()))?;
        let name: String = r.iter().map(|b| format!("{b:02x}")).collect();
        let path = dir.join(format!("rec-{name}.wav"));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
        let t = TempFile(path);
        std::io::Write::write_all(&mut f, bytes)?;
        Ok(t)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn available_ram() -> u64 {
    match sysinfo::System::new() {
        Ok(mut sys) => {
            sys.refresh_memory();
            sys.available_memory()
        }
        Err(_) => 0,
    }
}

/// whisper-Ausgabe bereinigen: Zeitstempel/Klammerhinweise ([Musik], (Stille)) entfernen
pub fn clean_transcript(s: &str) -> String {
    let ts = regex::Regex::new(r"^\s*\[\d\d:\d\d[:.\d]*\s*-->\s*\d\d:\d\d[:.\d]*\]\s*").unwrap();
    let marks = regex::Regex::new(r"\[[^\]]{0,40}\]|\([^)]{0,40}\)").unwrap();
    let lines: Vec<String> = s.lines().map(|l| marks.replace_all(&ts.replace(l, ""), "").trim().to_string()).filter(|l| !l.is_empty()).collect();
    lines.join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Transkribiert eine WAV-Aufnahme lokal. `ai_busy`: läuft gerade eine KI-Inferenz?
pub fn transcribe(data_dir: &Path, wav: &[u8], lang: &str, ai_busy: bool) -> AppResult<(String, f64)> {
    let lang = if lang == "en" { "en" } else { "de" };
    let seconds = check_wav(wav)?;
    let st = status(data_dir);
    if !st.available {
        return Err(AppError::Validation(st.reason));
    }
    if ai_busy {
        return Err(AppError::Validation("Eine KI-Auswertung läuft gerade – bitte kurz warten (keine parallele Verarbeitung bei 8 GB RAM)".into()));
    }
    let _guard = BUSY.try_lock().map_err(|_| AppError::Validation("Es läuft bereits eine Transkription".into()))?;
    let model = models_dir(data_dir).join(st.model.clone().unwrap_or_default());
    let model_size = std::fs::metadata(&model).map(|m| m.len()).unwrap_or(0);
    let need = MIN_FREE_RAM.max(model_size.saturating_mul(2));
    let free = available_ram();
    if free > 0 && free < need {
        return Err(AppError::Validation(format!(
            "Zu wenig freier Arbeitsspeicher ({:.1} GB frei, {:.1} GB nötig) – bitte Text eingeben oder Programme schließen",
            free as f64 / 1e9,
            need as f64 / 1e9
        )));
    }
    let tmp_dir = data_dir.join("tmp");
    std::fs::create_dir_all(&tmp_dir)?;
    let file = TempFile::create(&tmp_dir, wav)?;
    let threads = std::thread::available_parallelism().map(|n| n.get().clamp(1, 4)).unwrap_or(2);
    let mut cmd = Command::new(st.binary.as_deref().unwrap_or_default());
    cmd.args(["-m"]).arg(&model).args(["-f"]).arg(&file.0).args(["-l", lang, "-t", &threads.to_string(), "-nt", "-np"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| AppError::Internal(format!("whisper.cpp konnte nicht gestartet werden: {e}")))?;
    let mut stdout = child.stdout.take().ok_or_else(|| AppError::Internal("keine Ausgabe".into()))?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.by_ref().take(1024 * 1024).read_to_string(&mut out);
        out
    });
    let limit = Duration::from_secs_f64(60.0 + seconds * 4.0);
    let start = Instant::now();
    let status = loop {
        match child.try_wait()? {
            Some(s) => break s,
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppError::Internal("Transkription abgebrochen (Zeitlimit überschritten)".into()));
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let out = reader.join().unwrap_or_default();
    drop(file); // temporäre Aufnahme löschen
    if !status.success() {
        return Err(AppError::Internal(format!("whisper.cpp meldet Fehler (Code {})", status.code().unwrap_or(-1))));
    }
    let text = clean_transcript(&out);
    if text.is_empty() {
        return Err(AppError::Validation("Keine Sprache erkannt – bitte erneut aufnehmen oder Text eingeben".into()));
    }
    Ok((text.chars().take(20_000).collect(), seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn wav(samples: usize, rate: u32, channels: u16) -> Vec<u8> {
        let data = samples * 2 * channels as usize;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&((36 + data) as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2 * channels as u32).to_le_bytes());
        b.extend_from_slice(&(2 * channels).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data as u32).to_le_bytes());
        b.resize(44 + data, 0);
        b
    }

    #[test]
    fn wav_header_is_validated() {
        assert_eq!(check_wav(&wav(32_000, 16_000, 1)).unwrap(), 2.0);
        assert!(check_wav(&wav(100, 44_100, 1)).is_err());
        assert!(check_wav(&wav(100, 16_000, 2)).is_err());
        assert!(check_wav(b"RIFFxxxxWAVE").is_err());
        assert!(check_wav(&[0u8; 100]).is_err());
    }

    #[test]
    fn transcript_cleanup() {
        assert_eq!(clean_transcript("[00:00:00.000 --> 00:00:02.000]  Hallo zusammen.\n [Musik]\n(Stille) Ich bin  Alex.\n"), "Hallo zusammen. Ich bin Alex.");
    }

    #[cfg(unix)]
    #[test]
    fn transcribes_with_local_binary_and_deletes_recording() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let st = status(dir.path());
        assert!(!st.available && st.reason.contains("whisper.cpp nicht gefunden"));
        std::fs::create_dir_all(tools_dir(dir.path())).unwrap();
        let bin = tools_dir(dir.path()).join("whisper-cli");
        // Attrappe: prüft feste Argumente und gibt einen Text aus
        std::fs::write(&bin, "#!/bin/sh\ncase \"$*\" in *\"-l de\"*\"-nt\"*) echo ' Ich habe das Projekt geleitet.' ;; *) exit 3 ;; esac\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(status(dir.path()).reason.contains("Kein Sprachmodell"));
        std::fs::create_dir_all(models_dir(dir.path())).unwrap();
        std::fs::write(models_dir(dir.path()).join("ggml-tiny.bin"), b"x").unwrap();
        std::fs::write(models_dir(dir.path()).join("ggml-base.bin"), b"x").unwrap();
        let st = status(dir.path());
        assert!(st.available);
        assert_eq!(st.model.as_deref(), Some("ggml-base.bin"));
        let (text, secs) = transcribe(dir.path(), &wav(16_000, 16_000, 1), "de", false).unwrap();
        assert_eq!(text, "Ich habe das Projekt geleitet.");
        assert_eq!(secs, 1.0);
        assert_eq!(std::fs::read_dir(dir.path().join("tmp")).unwrap().count(), 0, "Aufnahme gelöscht");
        assert!(transcribe(dir.path(), &wav(16_000, 16_000, 1), "en", false).is_err(), "Fehlercode wird gemeldet");
        assert!(transcribe(dir.path(), &wav(16_000, 16_000, 1), "de", true).unwrap_err().to_string().contains("KI-Auswertung"));
    }
}

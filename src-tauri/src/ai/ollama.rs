//! Ollama-Provider (lokal, Loopback). Chat mit Streaming (NDJSON), strukturierte Ausgabe per
//! JSON-Schema (`format`), Token-Zählung aus der Antwort, Abbruch während des Streamings.

use crate::error::{AppError, AppResult};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, Serialize)]
pub struct ChatResult {
    pub content: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub duration_ms: u128,
}

#[derive(Debug, Clone)]
pub struct ChatOptions {
    pub num_ctx: u32,
    pub num_thread: Option<u32>,
    pub temperature: f32,
    pub num_predict: i32,
    pub keep_alive: &'static str,
    /// Höchste Wartezeit ohne jede Ausgabe (Modell laden, Prompt lesen, Stillstand)
    pub timeout: Duration,
    /// Obergrenze für die gesamte Generierung (langsame CPUs brauchen für lange Antworten Minuten)
    pub max_duration: Duration,
}

fn base() -> String {
    format!("http://{}", crate::system::ollama_addr())
}

fn agent(timeout: Duration) -> ureq::Agent {
    // Nur Loopback (siehe system::ollama_addr); keine Weiterleitungen
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).timeout_read(timeout).redirects(0).build()
}

/// Fehler, die einen erneuten Versuch rechtfertigen (Verbindung, Überlastung).
#[derive(Debug)]
pub enum ChatError {
    Transient(String),
    Fatal(String),
    Cancelled,
}

impl From<ChatError> for AppError {
    fn from(e: ChatError) -> Self {
        match e {
            ChatError::Transient(m) | ChatError::Fatal(m) => AppError::Internal(m),
            ChatError::Cancelled => AppError::Internal("Abgebrochen".into()),
        }
    }
}

fn stalled(opt: &ChatOptions) -> ChatError {
    ChatError::Fatal(format!("Ollama hat {} s lang nichts geliefert (Modell lädt nicht oder Rechner ist ausgelastet). Bitte Ollama neu starten und erneut versuchen.", opt.timeout.as_secs()))
}

/// Streaming-Chat. `on_delta` erhält Textstücke; `cancel` bricht ab (Verbindung wird geschlossen).
pub fn chat(model: &str, messages: &[Value], schema: Option<&Value>, opt: &ChatOptions, cancel: &AtomicBool, on_delta: &mut dyn FnMut(&str)) -> Result<ChatResult, ChatError> {
    let mut options = json!({ "num_ctx": opt.num_ctx, "temperature": opt.temperature, "num_predict": opt.num_predict });
    if let Some(t) = opt.num_thread {
        options["num_thread"] = json!(t);
    }
    let mut body = json!({ "model": model, "messages": messages, "stream": true, "options": options, "keep_alive": opt.keep_alive });
    if let Some(s) = schema {
        body["format"] = s.clone();
    }
    let t0 = Instant::now();
    let resp = match agent(opt.timeout).post(&format!("{}/api/chat", base())).set("Content-Type", "application/json").send_string(&body.to_string()) {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let msg = r.into_string().ok().and_then(|b| serde_json::from_str::<Value>(&b).ok()).and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_default();
            return Err(if code == 404 {
                ChatError::Fatal(format!("Modell „{model}“ nicht gefunden ({msg})"))
            } else if code >= 500 || code == 429 {
                ChatError::Transient(format!("Ollama HTTP {code}: {msg}"))
            } else {
                ChatError::Fatal(format!("Ollama HTTP {code}: {msg}"))
            });
        }
        Err(e) if e.to_string().contains("timed out") => return Err(stalled(opt)),
        Err(e) => return Err(ChatError::Transient(format!("Ollama nicht erreichbar: {e}"))),
    };
    let reader = BufReader::new(resp.into_reader().take(16 * 1024 * 1024));
    let mut out = ChatResult::default();
    for line in reader.lines() {
        if cancel.load(Ordering::SeqCst) {
            return Err(ChatError::Cancelled);
        }
        if t0.elapsed() > opt.max_duration {
            // Ein erneuter Versuch wäre genauso langsam – daher kein Transient
            return Err(ChatError::Fatal(format!(
                "Abgebrochen nach {} Minuten – das Modell rechnet auf diesem Rechner zu langsam. Tipp: kürzeren Text verwenden oder unter Einstellungen → Lokale KI den Modus „Performance“ wählen.",
                opt.max_duration.as_secs() / 60
            )));
        }
        let line = line.map_err(|e| if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) { stalled(opt) } else { ChatError::Transient(format!("Stream unterbrochen: {e}")) })?;
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(&line).map_err(|_| ChatError::Fatal("Ungültige Antwort von Ollama".into()))?;
        if let Some(e) = v["error"].as_str() {
            return Err(ChatError::Fatal(format!("Ollama: {e}")));
        }
        if let Some(d) = v["message"]["content"].as_str() {
            if !d.is_empty() {
                out.content.push_str(d);
                on_delta(d);
            }
        }
        if v["done"].as_bool() == Some(true) {
            out.tokens_in = v["prompt_eval_count"].as_i64();
            out.tokens_out = v["eval_count"].as_i64();
            break;
        }
    }
    out.duration_ms = t0.elapsed().as_millis();
    Ok(out)
}


/// Entlädt ein Modell sofort aus dem Arbeitsspeicher (Eco-Modus).
pub fn unload(model: &str) {
    let _ = agent(Duration::from_secs(5)).post(&format!("{}/api/generate", base())).send_string(&json!({"model": model, "keep_alive": 0}).to_string());
}

pub fn ensure_reachable() -> AppResult<Vec<String>> {
    let st = crate::system::ollama_status();
    if !st.reachable {
        return Err(AppError::Validation("Ollama ist nicht erreichbar. KI-Funktionen sind optional – bitte Ollama starten oder ohne KI fortfahren.".into()));
    }
    Ok(st.models.into_iter().map(|m| m.name).collect())
}

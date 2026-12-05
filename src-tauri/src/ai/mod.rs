//! KI-Schicht (Phase 3): lokaler Provider (Ollama), Agenten, persistente Warteschlange.
//! Alles optional – Kernfunktionen laufen ohne KI. Cloud-Provider sind deaktiviert (Budget 0 €).

pub mod agents;
pub mod letter;
pub mod ollama;
pub mod queue;
pub mod review;
pub mod schema;

use crate::db::Db;
use crate::discovery::runner::setting;
use crate::error::{AppError, AppResult};
use serde::Serialize;

/// Bevorzugtes Standardmodell (klein, 8-GB-tauglich), falls installiert.
pub const DEFAULT_MODEL: &str = "qwen2.5:1.5b";

#[derive(Serialize, Clone, Debug)]
pub struct ModeCfg {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub num_ctx: u32,
    pub num_thread: Option<u32>,
    pub keep_alive: &'static str,
    /// Mindestens frei verfügbarer Arbeitsspeicher vor dem Start einer Inferenz (MB)
    pub min_free_mb: u64,
}

pub const MODES: &[ModeCfg] = &[
    ModeCfg { key: "eco", label: "Eco", description: "Kleiner Kontext, 2 Threads, Modell wird nach jedem Auftrag entladen.", num_ctx: 2048, num_thread: Some(2), keep_alive: "0", min_free_mb: 1500 },
    ModeCfg { key: "balanced", label: "Balanced", description: "Standard: mittlerer Kontext, 4 Threads, Modell bleibt 2 Minuten geladen.", num_ctx: 4096, num_thread: Some(4), keep_alive: "2m", min_free_mb: 1000 },
    ModeCfg { key: "performance", label: "Performance", description: "Großer Kontext, alle Threads, Modell bleibt 10 Minuten geladen.", num_ctx: 8192, num_thread: None, keep_alive: "10m", min_free_mb: 600 },
];

pub fn mode(db: &Db) -> &'static ModeCfg {
    let k = setting(db, "ai.mode");
    MODES.iter().find(|m| m.key == k).unwrap_or(&MODES[1])
}

pub fn paused(db: &Db) -> bool {
    setting(db, "ai.paused") == "1"
}

/// Wählt das Modell: Einstellung (falls installiert) → Standardmodell → erstes installiertes.
pub fn pick_model(configured: &str, installed: &[String]) -> AppResult<String> {
    if installed.is_empty() {
        return Err(AppError::Validation(format!("Kein Ollama-Modell installiert. Empfohlen für 8 GB RAM: `ollama pull {DEFAULT_MODEL}`")));
    }
    let find = |n: &str| installed.iter().find(|m| *m == n || m.strip_suffix(":latest") == Some(n)).cloned();
    if !configured.is_empty() {
        if let Some(m) = find(configured) {
            return Ok(m);
        }
    }
    Ok(find(DEFAULT_MODEL).unwrap_or_else(|| installed[0].clone()))
}

pub fn resolve_model(db: &Db) -> AppResult<String> {
    let installed = ollama::ensure_reachable()?;
    pick_model(&setting(db, "ai.model"), &installed)
}

/// Frei verfügbarer Arbeitsspeicher in MB.
pub fn free_memory_mb() -> u64 {
    match sysinfo::System::new_with_specifics(sysinfo::RefreshKind::nothing()) {
        Ok(mut s) => {
            s.refresh_memory();
            s.available_memory() / 1024 / 1024
        }
        Err(_) => u64::MAX,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_selection() {
        assert!(pick_model("", &[]).is_err());
        let inst = vec!["llama3.2:3b".to_string(), "qwen2.5:1.5b".to_string()];
        assert_eq!(pick_model("", &inst).unwrap(), "qwen2.5:1.5b");
        assert_eq!(pick_model("llama3.2:3b", &inst).unwrap(), "llama3.2:3b");
        assert_eq!(pick_model("fehlt:7b", &inst).unwrap(), "qwen2.5:1.5b");
        assert_eq!(pick_model("", &["phi3:latest".to_string()]).unwrap(), "phi3:latest");
        assert_eq!(pick_model("phi3", &["phi3:latest".to_string()]).unwrap(), "phi3:latest");
    }
}

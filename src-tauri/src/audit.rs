//! Sicherheitsaudit als Test (Phase 8): prüft statisch die Grenzen, die SECURITY.md verspricht –
//! CSP, Fensterberechtigungen, Plugins, die IPC-Oberfläche und Regeln für das Frontend.
//! Schlägt fehl, sobald eine Änderung eine dieser Grenzen aufweicht.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn files(dir: &Path, ext: &[&str], out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, ext, out);
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| ext.contains(&x)) {
            out.push(p);
        }
    }
}

#[test]
fn csp_is_strict() {
    let conf: serde_json::Value = serde_json::from_str(&read("tauri.conf.json")).unwrap();
    let csp = conf["app"]["security"]["csp"].as_str().expect("CSP gesetzt");
    let dir = |name: &str| -> Vec<String> {
        csp.split(';')
            .map(str::trim)
            .find(|d| d.split_whitespace().next() == Some(name))
            .map(|d| d.split_whitespace().skip(1).map(String::from).collect())
            .unwrap_or_default()
    };
    assert_eq!(dir("default-src"), ["'self'"]);
    assert_eq!(dir("script-src"), ["'self'"], "keine Inline-Skripte, kein eval, keine fremden Quellen");
    assert_eq!(dir("object-src"), ["'none'"]);
    assert_eq!(dir("frame-ancestors"), ["'none'"]);
    assert_eq!(dir("form-action"), ["'none'"]);
    // Das Frontend spricht nur IPC – Netzwerkzugriffe laufen ausschließlich über Rust
    assert_eq!(dir("connect-src"), ["ipc:", "http://ipc.localhost"]);
    assert!(!csp.contains("unsafe-eval") && !csp.contains("http://*") && !csp.contains("https:"), "{csp}");
    assert!(conf["app"]["security"].get("dangerousDisableAssetCspModification").is_none());
    assert!(conf["app"]["windows"].as_array().unwrap().iter().all(|w| w.get("url").is_none()), "nur gebündeltes Frontend");
}

#[test]
fn window_has_only_core_permissions() {
    let mut caps = vec![];
    files(&Path::new(ROOT).join("capabilities"), &["json"], &mut caps);
    assert!(!caps.is_empty());
    for c in caps {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&c).unwrap()).unwrap();
        for p in v["permissions"].as_array().unwrap() {
            let id = p.as_str().or_else(|| p["identifier"].as_str()).unwrap_or_default();
            assert!(
                ["core:app:default", "core:event:default", "core:window:default"].contains(&id),
                "{}: Berechtigung {id} gibt dem Frontend direkten System-/Plugin-Zugriff",
                c.display()
            );
        }
        assert!(v.get("remote").is_none(), "keine Berechtigungen für entfernte Seiten");
    }
}

#[test]
fn no_frontend_plugins_for_fs_shell_http_sql() {
    let cargo = read("Cargo.toml");
    for p in ["tauri-plugin-shell", "tauri-plugin-fs", "tauri-plugin-http", "tauri-plugin-sql", "tauri-plugin-updater"] {
        assert!(!cargo.contains(p), "{p} würde dem Frontend System-/Netzwerkzugriff erlauben");
    }
    let pkg = read("../package.json");
    assert!(!pkg.contains("@tauri-apps/plugin-"), "Frontend nutzt keine Tauri-Plugins direkt");
}

/// Alle `#[tauri::command]`-Funktionen mit ihren Parametern (ohne State/AppHandle).
fn commands() -> Vec<(String, Vec<(String, String)>)> {
    let re = regex::Regex::new(r"#\[tauri::command\]\s*pub(?:\(crate\))? (?:async )?fn (\w+)\s*(?:<[^>]*>)?\(([^)]*)\)").unwrap();
    let mut src = vec![];
    files(&Path::new(ROOT).join("src"), &["rs"], &mut src);
    let mut out = vec![];
    for f in src {
        let s = std::fs::read_to_string(&f).unwrap();
        for m in re.captures_iter(&s) {
            let params = m[2]
                .split(',')
                .filter_map(|p| p.split_once(':'))
                .map(|(n, t)| (n.trim().to_string(), t.trim().to_string()))
                .filter(|(_, t)| !["State", "AppHandle", "Window", "WebviewWindow"].iter().any(|x| t.contains(x)))
                .collect();
            out.push((m[1].to_string(), params));
        }
    }
    out
}

#[test]
fn ipc_surface_is_registered_and_typed() {
    let cmds = commands();
    assert!(cmds.len() > 100, "Parser findet Commands ({})", cmds.len());
    let lib = read("src/lib.rs");
    let start = lib.find("generate_handler![").unwrap();
    let block = &lib[start..start + lib[start..].find("])").unwrap()];
    let registered: BTreeSet<String> = block
        .split([',', '[', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("//") && !s.contains('!'))
        .map(|s| s.rsplit("::").next().unwrap().to_string())
        .collect();
    let defined: BTreeSet<String> = cmds.iter().map(|(n, _)| n.clone()).collect();
    let dead: Vec<_> = defined.difference(&registered).collect();
    assert!(dead.is_empty(), "definiert, aber nicht registriert (toter Angriffspfad?): {dead:?}");
    assert_eq!(defined.len(), cmds.len(), "Command-Namen eindeutig");

    // Das Frontend übergibt nie Pfade, SQL oder Programmaufrufe
    let forbidden = regex::Regex::new(r"(?i)(^|_)(path|dir|directory|folder|sql|cmd|command|exe|program|args?|shell|script)($|_)").unwrap();
    for (name, params) in &cmds {
        for (p, ty) in params {
            assert!(!forbidden.is_match(p), "{name}({p}): Parametername deutet auf Pfad/SQL/Befehl");
            assert!(!ty.contains("PathBuf") && !ty.contains("&Path"), "{name}({p}: {ty})");
        }
    }
}

#[test]
fn external_urls_are_checked() {
    for bad in ["file:///C:/Windows/system32/calc.exe", "javascript:alert(1)", "ms-settings:", "\\\\server\\share", "data:text/html,x"] {
        assert!(crate::net::check_url(bad).is_err(), "{bad} darf nicht geöffnet werden");
    }
    assert!(crate::net::check_url("https://example.org/job").is_ok());
    let lib = read("src/commands/discovery.rs");
    let i = lib.find("fn open_external").unwrap();
    assert!(lib[i..].chars().take(300).collect::<String>().contains("check_url"), "open_external prüft die Adresse");
}

#[test]
fn settings_keys_cannot_bypass_dialogs_or_store_secrets() {
    // Schutzregeln aus settings_set; Geheimnisse liegen nie in der Einstellungstabelle
    let cmd = read("src/commands.rs");
    for guard in ["\"impact\"", "\"demo.\"", "\"discovery.portal_\""] {
        assert!(cmd.contains(guard), "settings_set schützt {guard}");
    }
    let mut src = vec![];
    files(&Path::new(ROOT).join("src"), &["rs"], &mut src);
    let ins = regex::Regex::new(r#"INSERT INTO settings \(key, value\) VALUES \('([^']+)'"#).unwrap();
    for f in src {
        let s = std::fs::read_to_string(&f).unwrap();
        for m in ins.captures_iter(&s) {
            let k = m[1].to_lowercase();
            assert!(!["password", "secret", "token", "api_key"].iter().any(|x| k.contains(x)), "{}: {k}", f.display());
        }
    }
}

#[test]
fn frontend_follows_ipc_rules() {
    let mut src = vec![];
    files(&Path::new(ROOT).join("../src"), &["ts", "tsx"], &mut src);
    assert!(src.len() > 40);
    let sql = regex::Regex::new(r"(?i)\b(SELECT\s+[\w*,\s]+\s+FROM|INSERT\s+INTO|DELETE\s+FROM|UPDATE\s+\w+\s+SET|DROP\s+TABLE|PRAGMA\s)").unwrap();
    for f in src {
        let name = f.to_string_lossy().replace('\\', "/");
        if name.ends_with(".test.ts") || name.ends_with(".test.tsx") {
            continue;
        }
        let s = std::fs::read_to_string(&f).unwrap();
        if !name.ends_with("src/lib/api/index.ts") {
            assert!(!s.contains("@tauri-apps/api"), "{name}: IPC nur über src/lib/api");
        }
        assert!(!sql.is_match(&s), "{name}: SQL im Frontend");
        for bad in ["dangerouslySetInnerHTML", ".innerHTML", "eval(", "new Function(", "document.write("] {
            assert!(!s.contains(bad), "{name}: {bad}");
        }
    }
}

#[test]
fn release_version_is_consistent_and_msi_compatible() {
    let pkg: serde_json::Value = serde_json::from_str(&read("../package.json")).unwrap();
    let conf: serde_json::Value = serde_json::from_str(&read("tauri.conf.json")).unwrap();
    let v = env!("CARGO_PKG_VERSION");
    assert_eq!(pkg["version"].as_str(), Some(v), "package.json");
    assert_eq!(conf["version"].as_str(), Some(v), "tauri.conf.json");
    // MSI (WiX): nur Ziffern, major/minor ≤ 255, patch ≤ 65535
    let parts: Vec<u32> = v.split('.').map(|p| p.parse().expect("numerische Version")).collect();
    assert!(parts.len() == 3 && parts[0] <= 255 && parts[1] <= 255 && parts[2] <= 65535, "{v}");
    // CHANGELOG nennt die aktuelle Version
    assert!(read("../CHANGELOG.md").contains(&format!("## {v}")), "CHANGELOG.md ohne Abschnitt {v}");
    // Installer: Daten bleiben bei Update/Deinstallation (App-Daten liegen außerhalb des Installationsordners)
    let bundle = &conf["bundle"];
    assert_eq!(bundle["active"], true);
    assert!(bundle["targets"].as_array().is_some_and(|t| t.iter().any(|x| x == "nsis")) || bundle["targets"] == "all", "{bundle}");
}

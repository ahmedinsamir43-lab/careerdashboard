# Tests

| Ebene | Befehl | Inhalt |
|---|---|---|
| Rust-Unit/Integration | `cd src-tauri && cargo test` | Migration, Whitelist-CRUD inkl. Injection-/Typablehnung, Datumsvalidierung, Profil-Singleton, Bewerbung anlegen/verschieben/archivieren/löschen, Statushistorie, Kanban-Reihenfolge, Unternehmensbereinigung, Übersichtszähler, Ressourcenmonitor, Loopback-Zwang |
| Lint | `cd src-tauri && cargo clippy --all-targets` | ohne Warnungen |
| TS-Typecheck | `npm run typecheck` | strict |
| Frontend-Unit | `npm test` | KPI-Berechnung (Funnel, Quoten, Rückmeldezeit, Wochen, Erinnerungen), Filter/Sortierung/Gruppierung |
| UI-E2E (Browser-Vorschau) | `npm run dev`, dann `node e2e/preview-ui.cjs` (benötigt Playwright + Chromium) | Anlegen, Drag-and-drop zwischen Spalten, Aufgaben/Termine, Verlauf, Dashboard, Persistenz nach Reload, keine Konsolenfehler |
| Desktop-E2E (Linux, Xvfb) | `npx tauri build --no-bundle`, dann `tauri-driver &` und `node e2e/desktop.mjs` (benötigt `cargo install tauri-driver`, `webkit2gtk-driver`) | Echte App: Onboarding, Bewerbung anlegen, Statuswechsel per IPC; danach DB-Inhalt prüfen |

Ergebnisse des letzten Laufs: siehe `PROGRESS.md`.

## Noch nicht verifiziert
- Start und Installer **unter Windows** (Build-Umgebung war Linux). Der Workflow `.github/workflows/windows-build.yml` baut und testet auf `windows-latest`.
- MiKTeX-Erkennung unter Windows (Pfade in `system.rs` sind auf Standardinstallationen ausgelegt).

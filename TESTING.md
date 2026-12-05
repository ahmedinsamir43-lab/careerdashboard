# Tests

| Ebene | Befehl | Inhalt |
|---|---|---|
| Rust-Unit/Integration | `cd src-tauri && cargo test` | Compiler (Erfolg/Fehler/Timeout/Shell-Escape-/Lesesperre), ZIP-Slip/-Bomben, Assets, Migration, Whitelist-CRUD inkl. Injection-/Typablehnung, Datumsvalidierung, Profil-Singleton, Bewerbung anlegen/verschieben/archivieren/löschen, Statushistorie, Kanban-Reihenfolge, Unternehmensbereinigung, Übersichtszähler, Ressourcenmonitor, Loopback-Zwang |
| Lint | `cd src-tauri && cargo clippy --all-targets` | ohne Warnungen |
| TS-Typecheck | `npm run typecheck` | strict |
| Frontend-Unit | `npm test` | KPI-Berechnung, Filter/Sortierung; LaTeX-Generator/Parser (Escaping, Round-Trip, Präambel-Override, moderncv-Mapping), Dateinamen, CV aus Profil; Kompilierung der Vorlagen, falls pdflatex installiert |
| UI-E2E (Browser-Vorschau) | `npm run dev`, dann `node e2e/preview-ui.cjs` (benötigt Playwright + Chromium) | Anlegen, Drag-and-drop zwischen Spalten, Aufgaben/Termine, Verlauf, Dashboard, Persistenz nach Reload, keine Konsolenfehler |
| Document-Studio-E2E (Browser) | `npm run dev`, dann `node e2e/documents-ui.cjs` | CV aus Profil, Toolbar, Stationen, Struktur, Suchen/Ersetzen, Seitenaufteilung, Versionen/Diff, Source↔Visuell, Kopfdaten, Persistenz |
| Document-Studio-E2E (Desktop) | `npx tauri build --debug --no-bundle`, `xvfb-run tauri-driver &`, `CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-documents.mjs` | Echte Kompilierung (pdflatex), PDF.js unter CSP, Auto-Save beim Verlassen |
| Desktop-E2E (Linux, Xvfb) | `npx tauri build --no-bundle`, dann `tauri-driver &` und `node e2e/desktop.mjs` (benötigt `cargo install tauri-driver`, `webkit2gtk-driver`) | Echte App: Onboarding, Bewerbung anlegen, Statuswechsel per IPC; danach DB-Inhalt prüfen |

Ergebnisse des letzten Laufs: siehe `PROGRESS.md`.

## Noch nicht verifiziert
- Start und Installer **unter Windows** (Build-Umgebung war Linux). Der Workflow `.github/workflows/windows-build.yml` baut und testet auf `windows-latest`.
- MiKTeX-Erkennung unter Windows (Pfade in `system.rs` sind auf Standardinstallationen ausgelegt).

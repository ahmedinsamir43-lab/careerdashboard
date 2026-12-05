# Tests

| Ebene | Befehl | Inhalt |
|---|---|---|
| Rust-Unit/Integration | `cd src-tauri && cargo test` | KI-Warteschlange gegen Mock-Ollama (Streaming, Schema-Reparatur, Cache, 503-Retry, Pause/Priorität, Abbruch im Stream, Wiederaufnahme, Ollama offline), Agenten (Injection-Marker, Belegprüfung), Schema-Validator, Modellwahl, Matching (Anforderungen Muss/Kann, Matrix, Score, Hybrid, Berichte), DOCX-Text, CV-Übernahme (Transaktion, Dubletten); Discovery-Adapter mit Fixtures (BA, ATS, JSON-LD, RSS/Atom, Job-Alerts, MCP), Normalisierung/Dedupe, Score/Vorfilter, Läufe/Zeitplan, SSRF-/robots-Regeln; Compiler (Erfolg/Fehler/Timeout/Shell-Escape-/Lesesperre), ZIP-Slip/-Bomben, Assets, Migration, Whitelist-CRUD inkl. Injection-/Typablehnung, Datumsvalidierung, Profil-Singleton, Bewerbung anlegen/verschieben/archivieren/löschen, Statushistorie, Kanban-Reihenfolge, Unternehmensbereinigung, Übersichtszähler, Ressourcenmonitor, Loopback-Zwang |
| Lint | `cd src-tauri && cargo clippy --all-targets` | ohne Warnungen |
| TS-Typecheck | `npm run typecheck` | strict |
| Frontend-Unit | `npm test` | KI-Patch (Wortdiff, sichere Einfügeinhalte), TEX→Text; KPI-Berechnung, Filter/Sortierung; LaTeX-Generator/Parser (Escaping, Round-Trip, Präambel-Override, moderncv-Mapping), Dateinamen, CV aus Profil; Kompilierung der Vorlagen, falls pdflatex installiert |
| UI-E2E (Browser-Vorschau) | `npm run dev`, dann `node e2e/preview-ui.cjs` (benötigt Playwright + Chromium) | Anlegen, Drag-and-drop zwischen Spalten, Aufgaben/Termine, Verlauf, Dashboard, Persistenz nach Reload, keine Konsolenfehler |
| Document-Studio-E2E (Browser) | `npm run dev`, dann `node e2e/documents-ui.cjs` | CV aus Profil, Toolbar, Stationen, Struktur, Suchen/Ersetzen, Seitenaufteilung, Versionen/Diff, Source↔Visuell, Kopfdaten, Persistenz |
| Document-Studio-E2E (Desktop) | `npx tauri build --debug --no-bundle`, `xvfb-run tauri-driver &`, `CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-documents.mjs` | Echte Kompilierung (pdflatex), PDF.js unter CSP, Auto-Save beim Verlassen |
| Job-Discovery-E2E (Desktop) | wie oben, `node e2e/desktop-discovery.mjs` (frisches App-Datenverzeichnis) | Suchprofil, MCP-/Job-Alert-/manueller Import, Dubletten, Score-Erklärung, Übernahme, Suchlauf mit Fehlerstatus in der Historie |
| KI-E2E (Desktop) | `node e2e/mock-ollama.mjs &`, `CAREER_OS_OLLAMA_ADDR=127.0.0.1:11500 xvfb-run tauri-driver &`, `node e2e/desktop-ai.mjs` (frisches App-Datenverzeichnis) | Lebenslauf-Import mit Belegprüfung, Job Analyst, Matching + KI-Einschätzung (Hybrid), Dokument-Assistent (Patch übernehmen), Warteschlange mit Messwerten, Modus Eco. Prüft Abläufe, **nicht** die Modellqualität |
| KI-Qualität (echtes Modell) | `cd src-tauri && cargo test quality_real_model -- --ignored --nocapture` (Ollama + `qwen2.5:1.5b`) | DE/EN-Fälle für Job Analyst, Kürzen, Übersetzen, Lebenslauf-Import; gibt gemessene Token/Laufzeit/Warnungen aus |
| Inbox/Kalender-E2E (Desktop) | `MOCK_GOOGLE_PORT=11600 node e2e/mock-google.mjs &`, `CAREER_OS_GOOGLE_MOCK=127.0.0.1:11600 xvfb-run tauri-driver &`, `node e2e/desktop-inbox.mjs` (frisches App-Datenverzeichnis) | E-Mail einfügen → Klassifikation/Zuordnung/Statusvorschlag → übernehmen; Termin aus E-Mail, Konfliktwarnung; Entwurf mit Platzhaltersperre, Freigabe nur mit Häkchen, ohne Konto kein Versand; OAuth (PKCE S256, Scopes), Secret nicht in DB; eingeschränkte Suche ohne Job-Alerts; Abruf, Zuordnung, Anhang-Metadaten; Versand (In-Reply-To, nur einmal); Kalenderabgleich (fremder Termin schreibgeschützt, eigener hochgeladen), Ansichten, Sync-Verlauf, Trennen mit Widerruf. Prüft die App gegen eine Attrappe, **nicht** Googles Dienst |
| Schlüsselspeicher (echt) | unter Windows: `cd src-tauri && cargo test keyring_roundtrip_real -- --ignored` | Schreiben/Lesen/Löschen im Windows-Anmeldeinformationsspeicher |
| Browser-Sidecar | `CAREER_OS_PLAYWRIGHT_DEV=1 CAREER_OS_BROWSER_TEST_PATH=<chrome> cargo test sidecar` | Echter Playwright-Sidecar rendert lokale Seite, JSON-LD-Extraktion, Prozessende |
| Desktop-E2E (Linux, Xvfb) | `npx tauri build --no-bundle`, dann `tauri-driver &` und `node e2e/desktop.mjs` (benötigt `cargo install tauri-driver`, `webkit2gtk-driver`) | Echte App: Onboarding, Bewerbung anlegen, Statuswechsel per IPC; danach DB-Inhalt prüfen |

Ergebnisse des letzten Laufs: siehe `PROGRESS.md`.

## Noch nicht verifiziert
- KI-Qualität mit echtem `qwen2.5:1.5b` (DE/EN): im Container weder Ollama noch Modell-Download verfügbar; nur Mock-Antworten getestet. Grenzen kleiner Modelle (Extraktionslücken, Übersetzungsqualität) sind daher noch nicht gemessen.
- Start und Installer **unter Windows** (Build-Umgebung war Linux). Der Workflow `.github/workflows/windows-build.yml` baut und testet auf `windows-latest`.
- Job-Quellen live (BA-API, Greenhouse, Lever, Personio, SmartRecruiters, Feeds): Netzwerkzugriff im Entwicklungscontainer gesperrt – nur mit Fixtures getestet.
- Assistierter Modus mit Edge unter Windows.
- Google-Anbindung mit echtem Konto (Zustimmungsseite, Token-Ablauf im Modus „Testing“ nach 7 Tagen laut Google-Doku), Windows-Anmeldeinformationsspeicher (im Linux-Container nicht verfügbar), `mailto:` unter Windows.
- MiKTeX-Erkennung unter Windows (Pfade in `system.rs` sind auf Standardinstallationen ausgelegt).

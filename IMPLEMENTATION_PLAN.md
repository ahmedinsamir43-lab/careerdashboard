# Implementierungsplan

Status: ✅ erledigt & getestet · 🟡 teilweise · ⬜ offen. Spezifikations-IDs siehe `SPEC.md`.

## Phase 0 – Environment & Architektur ✅
- ✅ Umgebung geprüft (Node 22, Rust 1.97, Tauri CLI 2.13; Repo leer; keine Designreferenz/Vorlagen vorhanden)
- ✅ Stack- und Versionswahl, Architektur (`ARCHITECTURE.md`), Regeln (`CLAUDE.md`), Spezifikation (`SPEC.md`)
- ✅ Umgebungsprüfung als Funktion der App (X2): SQLite, RAM, Speicher, Ollama, Modell, LaTeX-Compiler

## Phase 1 – Grundgerüst, Tracker, Profil 🟡
- ✅ Tauri-2-Projekt, CSP, minimale Capabilities, Icons, NSIS/MSI-Konfiguration
- ✅ SQLite: Migration 0001, Whitelist-CRUD, Transaktionen, Backups (`VACUUM INTO`)
- ✅ App-Shell: Navigation (U4), Ressourcenmonitor, KI-Status, Benachrichtigungen (U5), Dark/Light, Schriftgröße
- ✅ Kanban (A2/A3): Drag-and-drop inkl. Tastatur, Statushistorie, Suche, Filter, Sortierung, Archiv, Listenansicht
- ✅ Karten (A4) – ohne Dokumente/Nachrichten (folgen mit Phase 2/4)
- ✅ Detailansicht (A5): Überblick, Stellenanzeige, Aufgaben, Termine, Notizen, Verlauf
- ✅ Dashboard (A1): Zahlen, Funnel, Quoten, Rückmeldezeit, Matching-Ø, Wochenverlauf, Termine, Aufgaben, KI-Kosten
- ✅ Master-Profil (P1, P3): Personendaten, Ausbildung, Erfahrung mit Experience Library, Projekte, Zertifikate, Skills, Sprachen
- ✅ First-Run-Assistent, Einstellungen (Theme, Schrift, Systemprüfung, Backup)
- ✅ Unternehmensinformationen in der Detailansicht (A5); ⬜ eigene Unternehmensübersicht
- ⬜ Datenexport/-import (JSON), Wiederherstellung aus Backup in der UI, Datenlöschung
- ✅ Windows-NSIS-Installer per Cross-Compile (mingw) gebaut · ⬜ Start/Installation **unter Windows** verifizieren (siehe `TESTING.md`)

## Phase 2 – Document Studio (D1–D13) ⬜
1. Dokumentenmodell + Tabellen `documents`, `document_versions`, `templates` (Migration 0002)
2. Tiptap-Editor auf paginierten A4-Seiten, Toolbar, Undo/Redo, Auto-Save, Suchen/Ersetzen, Zoom
3. Abschnitts-/Stationsoperationen, Foto
4. Deterministischer LaTeX-Generator + Snapshot-Tests; Standard-CV/Anschreiben-Vorlage
5. Rust-Compiler-Runner (eine Instanz, Timeout, Abbruch, Logs, kein Shell-Escape, Temp-Isolation)
6. PDF.js-Vorschau, Split-View, letzte erfolgreiche Version
7. LaTeX-Vorlagenimport mit Makro-Mapping, CodeMirror-Source-Editor, ZIP-Import (ZIP-Slip-Schutz)
8. Versionshistorie, Diff, Restore, Dateinamenschema, Export
9. Dokumente an Bewerbungskarte/Detailansicht

## Phase 3 – KI, Matching, Ressourcen (M, P4–P7, K) ⬜
Provider-Abstraktion (Ollama), Modellerkennung, Streaming, JSON-Schema-Validierung · persistente Job-Queue, sequenzieller Worker ·
regelbasiertes Matching (Gewichte editierbar) + semantische Ergänzung · Agenten-Definitionen · KI-Patches im Editor ·
Eco/Balanced/Performance · Budget-/Kostenkontrolle · Lebenslauf-Import · Qualitätstests DE/EN mit qwen2.5:1.5b.

## Phase 4 – Job Discovery, Gmail, Kalender (J, I) ⬜
Quick-Apply-Import (URL mit SSRF-Schutz, PDF, DOCX, TXT) · Suchprofile, RSS/öffentliche APIs, Dubletten · OAuth PKCE + Keyring ·
Gmail-Sync/Klassifikation/Entwürfe · Kalenderansichten, ICS, Konfliktprüfung, Google-Kalender.

## Phase 5 – Workflow Center (W) ⬜ · Phase 6 – Interview Center (V) ⬜ · Phase 7 – Analytics, Kosten, Portfolio, EN-UI (B, K, O) ⬜
## Phase 8 – Funktions-, Sicherheits-, Performance-, Integrationstests ⬜ · Phase 9 – Installer & Release (X) ⬜

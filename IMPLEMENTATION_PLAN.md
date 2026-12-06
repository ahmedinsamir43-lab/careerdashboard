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

## Phase 2 – Document Studio (D1–D13) ✅ (Windows/MiKTeX ⬜)
1. ✅ Migration 0002 (`documents`, `document_versions`, `templates`, `document_assets`), Whitelist-Einträge
2. ✅ Tiptap-Editor auf A4-Seiten mit dynamischer Seitenaufteilung (Annäherung, gekennzeichnet), Word-ähnliche Toolbar, Undo/Redo, Auto-Save, Suchen/Ersetzen, Zoom
3. ✅ Stationen/Abschnitte einfügen, verschieben, duplizieren, löschen; Tabellen, Bilder, Links, Einzüge, Seitenumbrüche, Foto
4. ✅ Deterministischer LaTeX-Generator + Round-Trip-Tests; Vorlagen „Lebenslauf – Klassisch“, „Anschreiben – Klassisch“ (mit pdflatex kompiliert getestet)
5. ✅ Rust-Compiler-Runner (eine Instanz, Timeout, Abbruch, Logs/Fehlerzeilen, kein Shell-Escape, `openin/openout_any=p`, Temp-Isolation)
6. ✅ PDF.js-Vorschau (lazy, unter App-CSP), Modi Visuell / Visuell + PDF / LaTeX / PDF, letzte erfolgreiche Version, Doppelklick PDF → Editorstelle
7. ✅ Vorlagenimport (.tex) mit Makro-Mapping-Vorschlag (inkl. moderncv), unbekannte Makros als Roh-LaTeX erhalten; CodeMirror mit Highlighting, Autovervollständigung, Fehlerzeilen, Datei-Explorer; ZIP-Import (ZIP-Slip/-Bomben-Schutz, Freigabe vor Kompilierung)
8. ✅ Versionen mit Diff/Restore, automatische Version bei Export; PDF-/LaTeX-(ZIP-)Export über nativen Dialog; Dateinamenschema
9. ✅ Dokumente in Bewerbungsdetail (Kopie vom Master, Empfänger/Betreff aus Bewerbung) und Zähler auf Karten
- ✅ KI-Assistent im Dokument (D12, Phase 3) · ⬜ MiKTeX unter Windows verifizieren

## Phase 3 – KI, Matching, Ressourcen (M, P4–P7, K) ✅ (Qualität mit echtem Modell ⬜)
1. ✅ Migration 0004 (`ai_jobs`, `match_reports`); Ollama-Provider (nur Loopback): Modellerkennung/-auswahl, Streaming (NDJSON), JSON-Schema als `format`, Token-/Laufzeitmessung, Abbruch
2. ✅ Persistente Warteschlange, ein Worker: Priorität, Pause/Fortsetzen, Abbruch, Timeout 300 s, Retries (Verbindung/5xx), Schema-Reparaturversuch, Cache, RAM-Prüfung je Modus, Wiederaufnahme nach Neustart, Events
3. ✅ Agenten: Job Analyst, Profile Matching, Dokument-Assistent, Lebenslauf-Import (übrige sichtbar mit Phase); Daten-Delimiter gegen Prompt-Injection, Schema-Prüfung, Belegprüfung gegen Quelle/Profil
4. ✅ Regelbasiertes Matching (P4–P7): Anforderungen (Muss/Kann), Kategorien mit editierbaren Gewichten, Kompetenzmatrix mit Belegen, Keywords, Lücken, Vorschläge; KI-Ergänzung je Anforderung, Hybrid 60/40
5. ✅ UI: Einstellungen (Modell, Eco/Balanced/Performance, Pause, Budget 0 €, Cloud deaktiviert, Gewichte), Workflow Center (KI-Warteschlange mit Live-Ausgabe), Matching-Reiter, Job Analyst, KI-Panel im Document Studio (Patch mit Wortdiff, annehmen/verwerfen), Lebenslauf-Import (PDF/DOCX/TEX/TXT → Vorschau → bestätigte Übernahme)
- ⬜ Qualitätstests DE/EN mit echtem `qwen2.5:1.5b` (im Container kein Ollama/Modell-Download möglich; Test vorbereitet: `cargo test quality_real_model -- --ignored --nocapture`)
- ⬜ KI-Matching im Job-Discovery-Feed (bisher regelbasierter Feed-Score; Matching-Reiter für Bewerbungen) · ⬜ weitere Provider (Cloud bleibt bei 0 € gesperrt)

## Job Discovery (vorgezogen aus Phase 4) ✅
1. ✅ Migration 0003 (`job_sources`, `search_profiles`, `company_watchlist`, `jobs`, `search_runs`), Whitelist
2. ✅ SSRF-sicherer Client, robots.txt, Quellenregister mit Zulässigkeit (Portale nur Import/assistiert)
3. ✅ Adapter: BA-Jobsuche-API, Greenhouse, Lever, Personio (XML), SmartRecruiters, schema.org-JobPosting, Detailseiten-Links, RSS/Atom, Job-Alert-E-Mails (.eml, QP/Base64), Indeed-MCP-Export – Fixture-Tests
4. ✅ Normalisierung, Dedupe, bekannte/abgelaufene/beworbene Stellen, regelbasierter Vorfilter + Score + Skill-Lücken
5. ✅ Läufe (sequenziell, Cache, Abbruch, Events), Zeitplan, Laufhistorie, Benachrichtigungen
6. ✅ Playwright-Sidecar (assistierter Modus, Rendering von JS-Karriereseiten), Einrichtung per festem npm-Befehl
7. ✅ UI: Feed, Detail mit Score-Erklärung, Suchprofile (DE/EN-Titel), Watchlist, Quellen, Import, assistierte Suche; Workflow Center mit Suchmonitor; Übernahme als Bewerbungsentwurf + Dokumente aus Master
- ⬜ Live-Verifikation der BA-/ATS-Endpunkte (im Entwicklungscontainer blockiert) · ⬜ native OS-Benachrichtigungen · ⬜ PDF/DOCX-Import von Stellenanzeigen

## Phase 4 – Gmail, Kalender (I) ✅ (echtes Google-Konto/Windows-Keyring ⬜)
1. ✅ Migration 0005 (`mail_accounts`, `emails`, `email_drafts`, `sync_runs`; Termine mit Quelle, ganztägig, Vorbereitung, Erinnerung, Google-ID, schreibgeschützt)
2. ✅ OAuth 2.0 Desktop (PKCE S256, `state`, Loopback 127.0.0.1, 5 min, abbrechbar), Tokens + Client-Secret im OS-Schlüsselspeicher (`keyring`), Refresh mit Sperre, Widerruf beim Trennen, Host-Allowlist
3. ✅ Gmail: eingeschränkte Suche (Bewerbungsbegriffe + Firmen/Domains, ohne Job-Alerts), MIME-Parser (RFC 2047, Charsets, Anhänge nur Metadaten), Versand nur freigegebener Entwürfe (RFC 5322, Header-Injection-Schutz)
4. ✅ Inbox-Logik: Klassifikation DE/EN mit Begründung, Zuordnung (Kontakt/Domain/Firmenname, mehrdeutig = keine), Statusvorschläge, Auto-Status nur per Regel (≥ 80 %, eindeutig, über `move_to`), Terminerkennung, Entwürfe aus Vorlagen + optional KI-Überarbeitung, Freigabe-Workflow, mailto-Alternative, Sync-Historie
5. ✅ Kalender: Monat/Woche/Tag/Liste, Termine/Aufgaben/Fristen, Vorbereitungsblöcke, Konfliktprüfung (inkl. Vorbereitung), ICS-Import/-Export, Google-Abgleich (eigene hochladen, fremde 60 Tage schreibgeschützt, Löschungen beidseitig), In-App-Erinnerungen
6. ✅ UI: Inbox (Filter, Detail, Vorschläge, Termine, Entwürfe), Kalender, Einstellungen → Integrationen (Einrichtung, Grenzen, Regeln, Intervall), Reiter „E-Mails“ je Bewerbung; Job-Alert-Import standardmäßig ausgeblendet
- ⬜ Test mit echtem Google-Konto und Windows-Anmeldeinformationsspeicher (`cargo test keyring_roundtrip_real -- --ignored` unter Windows) · ⬜ Anhänge herunterladen · ⬜ native OS-Benachrichtigungen

## Portal-Suche (Nutzerentscheidung) ✅ (gegen echte Portale nicht verifiziert ⬜)
1. ✅ `discovery/portals.rs`: Einwilligung (Zeitstempel, nur per eigenem Command), Such-URLs, Parser StepStone/Indeed/LinkedIn (DOM via `dom_query`, eingebettete Daten, JSON-LD, Link-Fallback), Host-Allowlist für Treffer-Links
2. ✅ Selbstbeschränkung: ≤ 2 Ergebnisseiten je Portal und Lauf, 10–20 s Abstand, 30-min-Cache, keine Detailseiten, flüchtiges Profil, User-Agent unverändert; Sperre (403/429/999, Login-Wand, Captcha) ⇒ 24 h Pause
3. ✅ Sidecar: `fetch` mit `wait`/`settle`/`light` (keine Bilder/Medien/Schriften), Seitentext für die Sperr-Erkennung
4. ✅ UI: Einwilligungsdialog mit Risiken, Portale im Suchprofil, Pause-Anzeige; Desktop-E2E mit echtem Chromium gegen Portal-Attrappe

## GMX (IMAP/SMTP) ✅ (gegen echte GMX-Server nicht verifiziert ⬜)
Nutzerwunsch 2026-12-05: Hauptkonto GMX.
1. ✅ Migration 0006 (`provider` 'imap', Vorgabe, UIDVALIDITY/letzte UID; `emails.source` 'imap'); Migrationslauf FK-sicher
2. ✅ `mail/`: TLS-Verbindung (rustls), IMAP-Client (AUTHENTICATE PLAIN, EXAMINE, UID SEARCH mit Literalen, UID FETCH BODY.PEEK), SMTP (STARTTLS-Pflicht), feste Vorgaben GMX/gmx.com/WEB.DE
3. ✅ Abruf (eingeschränkte Suche, Job-Alerts übersprungen, inkrementell, ≤ 200), Versand über das Konto der beantworteten E-Mail, `mail_sync` über alle Konten mit Fehlern je Konto
4. ✅ UI: Karte „E-Mail-Konto: GMX / WEB.DE“, Inbox/Entwürfe/Bewerbung kontoübergreifend, Sync-Verlauf mit Konto; Desktop-E2E gegen IMAP/SMTP-Attrappe

## Phase 5 – Workflow Center (W) ✅
1. ✅ Migration 0007 (Workflows, Läufe, Schritte, Effekte, Ereignis-Outbox per Trigger); Katalog, Graph-Validierung, Engine mit Wiederaufnahme und Schutzmechanismen; 17 Commands
2. ✅ Vorlagen W4 (deaktiviert ausgeliefert); geplante Knoten gesperrt und übersprungen (seit Phase 7 alle Knoten ausführbar)
3. ✅ UI: Liste, React-Flow-Editor mit Live-Validierung, Lauf-Monitor, Freigaben, Daily Briefing; Desktop-E2E

## Phase 6 – Interview Center (V) ✅ (echte Websites, whisper.cpp unter Windows und Agenten mit echtem Ollama nicht verifiziert ⬜)
1. ✅ Migration 0008 (Recherchen, eigene Quellen, Fragen, Vorbereitung, Simulator-Sitzungen/Antworten); 19 Commands
2. ✅ V1 Recherche: Website (robots.txt, ≤ 8 Seiten, gedrosselt), Wikipedia (nur Firmenname), eigene Quellen; nur wörtliche Zitate mit Quelle/Datum; optional KI-Zusammenfassung mit Belegprüfung
3. ✅ V2 Fragen/STAR/Selbstpräsentation/Motivation/Rückfragen deterministisch aus Anzeige, Matching, Profil und Recherche (DE/EN), Sprechzeit-Schätzung
4. ✅ V3 Simulator DE/EN mit Rückfragen, regelbasierter Analyse, optional Interview Coach (KI), Abschlussauswertung
5. ✅ V4 Sprachaufnahme im WebView → 16-kHz-WAV → lokales whisper.cpp (RAM-/KI-Sperre, Timeout, Temp-Datei gelöscht)
6. ✅ Workflow-Knoten Recherche, Interviewfragen, Selbstpräsentation ausführbar; UI + Desktop-E2E

## Phase 7 – Analytics, Kosten, Portfolio, EN-UI (B, K, O) ✅ (Anschreiben-Agent mit echtem Ollama nicht verifiziert ⬜)
1. ✅ Migration 0009 (`activity_log`); B1 Auswertungen in Rust je Zeitraum, B2 Business Impact (manuelle Referenzzeiten ohne Vorgaben, gemessene aktive Zeit), B3 Herkunft je Wert (gemessen/manuell/berechnet/simuliert)
2. ✅ K4 Kosten je Monat/Agent/Modell, Budget 0 € mit gemessener Ausgabe; Dashboard ohne Platzhalter
3. ✅ O1 Demo-Modus (eigene DB per Umschaltung zur Laufzeit, fiktive Daten, externe Abrufe/Versand/Konten gesperrt), O2 Projektpräsentation mit Live-Werten, O3 Sprache DE/EN (Teilbereiche, sichtbar gekennzeichnet)
4. ✅ Agent Cover Letter (Belegprüfung: Zahlen, fehlende Anforderungen) + Workflow-Knoten `agent.cover_letter`; Einfügen nur per Klick im Document Studio
5. ✅ Bewerbungsmappe (Nutzerwunsch 2026-12-05): Migration 0010, PDF-Anlagen (Zeugnisse), Zusammenfügen von Anschreiben/Lebenslauf/Anlagen zu einer PDF mit Lesezeichen
6. Verschoben auf Phase 8: Agenten Quality Assurance und Analytics; vollständige EN-Übersetzung aller Bereiche
## Phase 8 – Funktions-, Sicherheits-, Performance-, Integrationstests ✅
1. ✅ Unterlagen nach Muster an die Anzeige anpassen (Nutzerwunsch 2026-12-05): `tailor.rs`, Reiter „Anzeige“, Ein-Klick in der Bewerbung, Workflow-Baustein
2. ✅ Agenten Quality Assurance (Reiter „Prüfen“, Workflow-Knoten `agent.quality_assurance`) und Analytics (KI-Bericht); Regelprüfung als Modul `qa.rs`
3. ✅ vollständige EN-Übersetzung der Oberfläche (Rust-Meldungen bleiben Deutsch) · 4. ✅ Sicherheitsaudit, Performance- und Integrationstest als `cargo test`, EN-Desktop-Test

## Phase 9 – Installer & Release (X) ✅ (Installation auf echtem Windows nicht verifiziert ⬜)
1. ✅ Einzelinstanz, lokales Fehlerprotokoll (Panics, Startfehler), Startfehler-Dialog ohne Datenänderung, Sicherung vor Schema-Update
2. ✅ Version 0.9.0 einheitlich (Audit-Test inkl. MSI-Format und CHANGELOG), „Über CAREER OS“ in den Einstellungen
3. ✅ Release-Workflow: Tag `v*` → Versionsprüfung, Tests, NSIS + MSI, `SHA256SUMS.txt`, Release-Entwurf mit CHANGELOG-Abschnitt
4. ✅ Eigene LaTeX-Muster (Nutzerwunsch): `.tex`/ZIP-Import als Master, KOMA-Brief und Kenntniszeilen in `tailor.rs`, fiktive Testmuster gleicher Struktur
5. ⬜ Signierter Installer (Zertifikat nötig) · ⬜ Installation/Update/Deinstallation auf echtem Windows 10/11 prüfen

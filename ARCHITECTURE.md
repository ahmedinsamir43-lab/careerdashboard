# Architektur

## Überblick

```
┌──────────────────────────── WebView (React 19 + TS) ───────────────────────────┐
│ features/  dashboard · applications · profile · documents · discovery ·        │
│            inbox · calendar · interview · workflows (Editor: React Flow, lazy) · settings  │
│            analytics · portfolio (Projektpräsentation) · documents/Bundles (Mappe)  │
│ lib/domain  KPIs, Status, Filter, Formatierung   (rein, getestet mit Vitest)   │
│ lib/i18n    t("Deutscher Text") → EN-Wörterbuch, Fallback Deutsch            │
│ lib/api     Backend-Schnittstelle ── Tauri invoke ──┐                          │
│             (Browser-Vorschau: localStorage-Impl.)  │                          │
└─────────────────────────────────────────────────────┼──────────────────────────┘
                                                      │ IPC (nur App-Commands)
┌──────────────────────────── Rust (Tauri 2) ─────────▼──────────────────────────┐
│ commands.rs   dünne, validierende Command-Schicht                              │
│ db/           SQLite (rusqlite, bundled) · Migrationen · Whitelist-CRUD ·      │
│               applications.rs (Transaktionen, Statushistorie)                  │
│ system.rs     Ressourcenmonitor (sysinfo) · Umgebungsprüfung · Ollama-Probe    │
│ latex.rs      Compiler-Runner (eine Instanz, Timeout, kein Shell-Escape)       │
│ net.rs        SSRF-sicherer HTTP-Client (ureq, DNS-Filter) · robots.txt         │
│ discovery/    sources (Register + Zulässigkeit) · adapters (BA, ATS, JSON-LD,   │
│               RSS, Job-Alerts, MCP-Export) · portals (Opt-in) · matching · runner │
│               Zeitplan) · browser (Playwright-Sidecar, Node, optional)         │
│ ai/           Ollama-Provider · Agenten · Warteschlange · matching.rs          │
│ google/       OAuth PKCE · Schlüsselspeicher · Gmail · Kalender-Abgleich       │
│ inbox/        MIME · Klassifikation · Zuordnung · Entwürfe · Sync-Läufe        │
│ calendar.rs   Ereignisse · Konflikte · ICS                                     │
│ interview/    research (Zitate + Quellen) · questions · coach (Simulator) ·   │
│               speech (whisper.cpp, optional)                                   │
│ workflow/     catalog (Knotentypen) · graph (Validierung) · engine (Läufe,     │
│               Ereignis-Outbox, Freigaben, Schutzmechanismen) · Vorlagen        │
│ analytics.rs  Auswertungen je Zeitraum · Impact · Kosten · Zeitmessung         │
│ demo.rs       Demo-DB (Umschaltung zur Laufzeit) · Sperre externer Aktionen    │
│ bundle.rs     PDF-Anlagen · Bewerbungsmappe (lopdf: Zusammenfügen, Lesezeichen)│
└────────────────────────────────────────────────────────────────────────────────┘
        │ SQLite-Datei: %APPDATA%\de.careeros.app\careeros.db (WAL)
        │ Backups:      …\backups\careeros-YYYYMMDD-HHMMSS.db
        │ Demo-Modus:   …\careeros-demo.db + demo.flag · PDFs in …\pdf-demo
```

## Entscheidungen (ADR-Kurzform)

| # | Entscheidung | Begründung | Alternative verworfen |
|---|---|---|---|
| 1 | **Tauri 2 + Rust** statt Electron | ~10× weniger RAM, kleiner Installer, WebView2 ist auf Windows 10/11 vorhanden | Electron (Chromium-Bundle, RAM) |
| 2 | **SQLite in Rust (rusqlite, bundled)** statt `tauri-plugin-sql` | Frontend sendet kein SQL; Validierung, Transaktionen, Migrationen zentral; SQLite-Version im Binary fixiert | Plugin mit SQL aus dem Frontend (Injection-/Missbrauchsfläche) |
| 3 | **Whitelist-CRUD** (`db/entities.rs`) + Spezial-Commands für Domänenlogik | Wenig Boilerplate bei vielen Profil-Tabellen, trotzdem typgeprüft; Bezeichner nie aus Eingaben | Ein Command je Tabelle × CRUD (≈60 Commands) |
| 4 | **Eine Verbindung hinter Mutex**, WAL, `busy_timeout` | Einzelplatz, kurze Transaktionen; minimaler RAM | Connection-Pool |
| 5 | **Reine Domänenlogik in TS** (`lib/domain`) für KPIs/Filter | Sofortige UI-Berechnung, testbar ohne Tauri; Datenmengen persönlicher Nutzung sind klein | KPI-SQL in Rust (später für Workflows/Reports ggf. gespiegelt) |
| 6 | **Statushistorie als eigene Tabelle**, Funnel = höchste erreichte Stufe | Ehrliche Quoten auch bei übersprungenen Stufen und späteren Absagen | Nur aktueller Status (verliert Informationen) |
| 7 | **Kein Router, Zustand per zustand**, Seiten lazy geladen | Wenige Top-Level-Seiten; kleiner Start-Footprint | react-router |
| 8 | **Radix-Primitives + eigene shadcn-artige Komponenten** (`components/ui.tsx`) | Barrierefreiheit (Dialog, Menü, Tooltip) ohne schweres UI-Framework | MUI/Ant (Gewicht, Look) |
| 9 | **Ollama-Probe ohne HTTP-Bibliothek**, nur Loopback | Keine zusätzliche Abhängigkeit in Phase 1; SSRF ausgeschlossen | reqwest (Phase 3 nutzt das vorhandene `ureq` blockierend im Worker-Thread) |
| 10 | **Browser-Vorschau-Backend** (localStorage) | UI-Entwicklung/E2E im Browser ohne Desktop-Build; klar als Vorschau gekennzeichnet | Mock-Daten im UI (verboten) |
| 11 | **NSIS (currentUser) + MSI** | Installation ohne Adminrechte; Daten in `%APPDATA%` bleiben bei Update/Deinstallation | Nur MSI |
| 12 | **Job Discovery: Zulässigkeit je Quelle im Code** (`Access::Automated/ImportOnly/Import`) | Portale mit Automatisierungsverbot technisch ausgeschlossen statt per Konvention | Generischer Scraper für alle Portale |
| 13 | **Playwright als optionaler Node-Sidecar** (JSON-Zeilen über stdin/stdout, installierter Edge/Chrome, `playwright-core` ohne Browser-Download) | Nur bei Bedarf, ein Prozess, kein Chromium im Installer (8 GB RAM, Größe) | Browser im Installer bündeln; KI-Browsersteuerung |
| 14 | **Indeed-MCP nur als Import** | Connector funktioniert in Claude; Auth/AGB für eigenständige Apps ungeprüft, keine Abhängigkeit von Drittanbieter-Verfügbarkeit | Direkter MCP-Client in der App |
| 15 | **Score nur über bewertbare Kriterien** | Fehlende Angaben (Teildaten aus Job-Alerts) senken den Score nicht künstlich; Erklärung je Komponente | Fehlendes = 0 Punkte |
| 16 | **KI-Warteschlange in SQLite + genau ein Worker-Thread** (Condvar, Status je Auftrag, Cache per Hash aus Agent+Modell+Eingabe) | Sequenzielle Inferenz (8 GB), überlebt Neustarts, nachvollziehbare Messwerte | In-Memory-Queue; parallele Inferenz |
| 17 | **Strukturierte Ausgabe dreifach abgesichert**: Ollama `format` = JSON-Schema → eigener Schema-Validator → Belegprüfung (Wörter müssen in Anzeige/Profil/Lebenslauf vorkommen; neue Zahlen werden markiert) | Kleine Modelle halluzinieren; Unbelegtes wird verworfen bzw. herabgestuft statt übernommen | Freitext-Antworten; Vertrauen auf das Modell |
| 18 | **Agenten ohne Werkzeuge**, externe Inhalte in `<<<DATEN … DATEN>>>` (Marker im Inhalt neutralisiert) | Prompt-Injection kann keine Aktion auslösen; Ergebnisse sind nur Vorschläge | Tool-Calling-Agenten |
| 19 | **Hybrid-Score 60/40**, KI-Teil aus Einzelbewertungen (gleiche Gewichtung wie Regeln) | Erklärbar und reproduzierbar; Gesamturteil des Modells nur Information | Modell-Gesamtzahl als Score |
| 20 | **Lebenslauf-Import über KI mit Vorschau** (Text lokal: PDF.js, DOCX in Rust, TEX/TXT) | Lebensläufe sind zu heterogen für Regeln; Übernahme nur nach Bestätigung, transaktional, Dubletten (Skills/Sprachen) übersprungen | Regelparser mit falscher Sicherheit |
| 21 | **Google nur per Desktop-OAuth (PKCE, Loopback 127.0.0.1)** mit eigenem Client des Nutzers | Kein Server, keine Kosten, kein geteiltes Client-Secret; Nutzer behält Kontrolle (Testnutzer im eigenen Projekt) | Eigener Backend-Proxy; App-Passwörter/IMAP |
| 22 | **Tokens und Client-Secret nur im OS-Schlüsselspeicher** (`keyring`, Dienst `career-os`), in SQLite nur Konto/Status | Geheimnisse nie in DB, Backups oder Frontend; Trennen widerruft bei Google und löscht lokal | Verschlüsselte Spalte (Schlüsselverwaltung ungelöst) |
| 23 | **Feste Host-Allowlist** (`Endpoints`): nur Google-Hosts bzw. Loopback-Attrappe (`CAREER_OS_GOOGLE_MOCK`, nur 127.0.0.1); keine Weiterleitungen; in der Attrappe In-Memory-Schlüsselspeicher | Bearer-Token kann nicht an fremde Hosts gelangen; E2E ohne echten Dienst | Freie Basis-URL |
| 24 | **Eingeschränkte Gmail-Suche** (Bewerbungsbegriffe + Firmen/Domains eigener Bewerbungen, ohne Gesendet/Werbung/Soziales, ≤ 200 je Abruf), **keine Job-Alerts** (Nutzerentscheidung) | Datensparsamkeit trotz `gmail.readonly`; Stellen kommen aus Job Discovery, nicht aus Alert-Mails | Ganzes Postfach synchronisieren |
| 25 | **Deterministische Klassifikation/Zuordnung**, KI nur zum Überarbeiten von Entwürfen | Funktioniert ohne Ollama, Begründungen sichtbar; mehrdeutige Zuordnung bleibt offen statt falsch | KI-Klassifikation |
| 26 | **Freigabe-Zustandsautomat für Versand** (draft → approved → sent/failed; Änderung hebt Freigabe auf; Platzhalter sperren; Backend prüft erneut) | „Kein Versand ohne ausdrückliche Freigabe“ technisch erzwungen, nicht nur in der UI | Senden-Knopf ohne Zwischenschritt |
| 27 | **Kalender lokal führend**, Google-Abgleich: eigene Termine hochladen (markiert per `extendedProperties.private.careerOsId`), fremde 60 Tage schreibgeschützt; beim Trennen werden nur fremde Kopien entfernt | Ohne Konto vollständig nutzbar; keine Fremdtermine verändert | Zwei-Wege-Sync aller Termine |
| 28 | **Hintergrundaufgaben nur bei sichtbarem Fenster** (Abgleich-Intervall, Erinnerungen, Zähler; 60-s-Takt im Frontend) | 8-GB-Regel; Verhalten bei geschlossener App ehrlich: nichts läuft | Windows-Dienst/Autostart |
| 29 | **Opt-in-Portalsuche** (StepStone/Indeed/LinkedIn) über den vorhandenen Sidecar; Parsing in Rust (`dom_query`), Einwilligung nur per eigenem Command, Sperre ⇒ 24 h Pause | Nutzerentscheidung trotz AGB; Risiko begrenzt und transparent, Parser ohne Browser testbar; keine Umgehung/Tarnung | Python-Scraper; Stealth-Plugins; Login mit Nutzerkonto |
| 30 | **GMX/WEB.DE über eigenen schlanken IMAP4rev1-/SMTP-Client** (`mail/`, rustls + webpki-roots, ring wie `ureq`); feste Anbieter-Vorgaben statt freier Hosts; IMAP nur `EXAMINE` + `BODY.PEEK` (schreibgeschützt), UIDVALIDITY/letzte UID für inkrementellen Abruf; SMTP mit STARTTLS-Pflicht; Passwort nur im OS-Schlüsselspeicher | GMX bietet Fremdprogrammen kein OAuth; minimaler, prüfbarer Befehlsumfang (Literale statt Anführungszeichen-Escaping ⇒ keine Befehlsinjektion), keine zusätzliche C-Abhängigkeit für den Windows-Build | Crates `imap`/`lettre` (größer, native-tls/OpenSSL bzw. Schreibbefehle); POP3; freie Serverangabe |
| 32 | **Workflow-Engine in Rust mit Ereignis-Outbox**: SQLite-Trigger schreiben Ereignisse (Bewerbung, Statuswechsel, Stelle, E-Mail, eigener Termin) in `workflow_events` – unabhängig vom Codepfad, in derselben Transaktion; ein Hintergrundthread ordnet zu, prüft Zeitpläne und führt Läufe nacheinander aus; Graph-Momentaufnahme je Lauf, Schritte eindeutig je (Lauf, Knoten), KI-Knoten warten auf die bestehende KI-Warteschlange | Kein Codepfad kann Auslöser vergessen; Wiederaufnahme nach Neustart; 8-GB-Regel (ein Lauf, eine KI-Inferenz) | Ereignisse im Frontend; eigene KI-Ausführung je Workflow |
| 33 | **Schutz vor Endlosschleifen/Doppelaktionen**: nur azyklische Graphen (Kahn), Kettentiefe ≤ 3 über `origin_run`, keine Selbstauslösung, ≤ 30 automatische Läufe je Workflow/Stunde, `UNIQUE(workflow_id, dedup_key)` je Ereignis/Tag, `workflow_effects` (Anlage + Eintrag in einer Transaktion) | Wiederholte Ausführung nach Absturz legt nichts doppelt an; Workflows können sich nicht gegenseitig endlos anstoßen | Schrittzähler zur Laufzeit; Schleifen mit Abbruchbedingung |
| 34 | **React Flow (@xyflow/react, MIT) für den Editor**, lazy geladen; Palette und Formulare aus dem Rust-Katalog, Live-Validierung über `workflow_validate`, Verbindungen zusätzlich über den Inspektor (tastaturbedienbar) | Ausgereifter Graph-Editor (Zoom, Minimap, Handles je Zweig); eine Quelle der Wahrheit für Knotentypen | Eigenes SVG-Canvas; Rete.js |
| 31 | **Migrationen FK-sicher**: `PRAGMA foreign_keys=OFF` während der Migration, danach `foreign_key_check` je Migration, dann wieder an | Tabellen-Neuaufbau (SQLite-12-Schritte-Verfahren, z. B. für geänderte CHECK-Constraints) ohne Kaskadenlöschung referenzierender Zeilen | `ALTER TABLE` (kann CHECK nicht ändern) |
| 35 | **Recherche nur als wörtliche Zitate mit Quelle** (Website mit robots.txt, Wikipedia-REST mit Firmenname, eigene Quellen); Volltexte werden nicht gespeichert, letzte 5 Läufe je Firma | Nichts erfinden (V1), nachprüfbar, Datenschutz | Freie KI-Zusammenfassung ohne Belege, Suchmaschinen-Scraping |
| 36 | **Interview-Vorbereitung deterministisch**, KI nur optional und geprüft (Research: Belegverweise; Coach: keine neuen Zahlen) | Läuft ohne Ollama, reproduzierbar; Analyse als Heuristik gekennzeichnet | KI-generierte Fragen/Bewertung als Standard |
| 38 | **Analytics in Rust mit Herkunft je Wert** (gemessen/manuell/berechnet/simuliert); Zeitraum als Datumsgrenzen; Impact nur mit vom Nutzer eingetragenen Referenzzeiten (keine Vorgaben) | B3: nichts schätzen oder erfinden; eine Berechnung für Dashboard, Analytics und Präsentation | Kennzahlen im Frontend; Standard-Referenzzeiten |
| 39 | **Zeitmessung als aktive Sekunden je Bereich** (`activity_log`, Tag × Bereich), nur bei sichtbarem, fokussiertem Fenster mit Eingabe ≤ 60 s, gesammelt alle 60 s, abschaltbar und löschbar | Messbar ohne Tracking externer Programme; 8-GB-Regel (kein Dauer-Polling im Hintergrund) | Ereignisprotokoll je Klick; Messung ohne Aktivitätsprüfung |
| 40 | **Demo-Modus = zweite Datenbankdatei**, Umschaltung durch Austausch der Verbindung (`Db::swap`) zur Laufzeit; `demo::guard()` in allen Netz-/Konto-/Sidecar-Pfaden; Umschalten nur ohne laufende KI/Suche/Workflows | Echte Daten können nicht vermischt oder versehentlich versendet werden; Präsentation ohne Neustart | Demo-Flag je Datensatz; Neustart mit anderem Pfad |
| 41 | **i18n mit deutschem Text als Schlüssel** (`t("…")`), EN-Wörterbuch, Fallback Deutsch, Teilumfang sichtbar gekennzeichnet; Test prüft Vollständigkeit und Platzhalter | Kein Bruch bestehender Texte, schrittweise Umstellung, nie technische Schlüssel in der UI | i18next mit Schlüssel-IDs (großer Umbau) |
| 42 | **Anschreiben-Agent mit Satzprüfung**: Eingabe nur Fakten F…/Recherche R…; Nachprüfung entfernt Sätze mit fremden Zahlen oder Begriffen nicht erfüllter Anforderungen (frisches regelbasiertes Matching) und zeigt sie an; Übernahme nur per Klick | Kleine Modelle erfinden Qualifikationen und Zahlen | Freitext-Generierung ohne Prüfung |
| 43 | **Bewerbungsmappe mit `lopdf` (MIT, reines Rust)**: Anlagen als BLOB in SQLite, Daten vom Dateiauswahldialog (keine Pfade vom Frontend), neuer Seitenbaum/Katalog (Quell-Kataloge mit Aktionen/Formularen entfallen), geerbte Seitenattribute übernommen, Lesezeichen je Teil, Limits (20 MB/Datei, 80 MB/Mappe, 200 Seiten/Datei), Parser-Panics abgefangen | Ein Werkzeug für Prüfen und Zusammenfügen ohne externe Programme; keine aktiven Inhalte aus Fremd-PDFs | qpdf/Ghostscript als externes Programm; Zusammenfügen in JS (pdf-lib) |
| 46 | **Oberflächensprache nur im Frontend**: deutscher Text ist der Schlüssel, Übersetzungen je Bereich in `src/lib/i18n/en/*.ts`, `tc()` für mehrdeutige Wörter; Rust-Meldungen bleiben Deutsch und sind im UI mit `data-i18n="core"` markiert | Kein Text kann „fehlen“ (Fallback Deutsch), Tests finden jede fehlende Übersetzung statisch; Rust-Kern bleibt unverändert | Schlüssel-IDs (`app.save`), Übersetzung auch im Rust-Kern (Meldungscodes) – später möglich |
| 45 | **Prüf- und Berichtsagenten nur mit überprüfbaren Bezügen**: QA-Hinweise brauchen ein wörtliches Zitat aus dem Dokument, Analytics-Aussagen Verweise auf Kennzahlen M1… und nur deren (gerundete) Zahlen; Regelprüfung (`qa.rs`) läuft immer ohne KI | Kleine lokale Modelle halluzinieren Fundstellen und Zahlen; Nachprüfung ist deterministisch testbar | Freitext-Feedback ohne Belegpflicht |
| 44 | **Anpassung an die Anzeige in Rust, regelbasiert** (`tailor.rs`): ein Lauf über Modell-JSON bzw. LaTeX meldet alle möglichen Änderungen mit stabiler ID und wendet nur ausgewählte an (Vorschau = gleicher Lauf ohne Auswahl); nur Umordnen, Platzhalter füllen und Profil-Skills ergänzen; Workflow passt nur unbearbeitete Kopien an | Muster der Nutzerin/des Nutzers bleibt erhalten, keine erfundenen Inhalte, auch ohne Ollama; derselbe Code für UI und Workflow | KI-Umschreiben des ganzen Dokuments; Anpassung im Frontend (nicht im Workflow nutzbar) |
| 37 | **Transkription mit lokalem whisper.cpp als externem Programm** (feste Argumente, WAV im Frontend erzeugt, Sperre bei laufender KI/zu wenig RAM) | Kein Cloud-Dienst, kein zusätzlicher Modell-Runtime im Prozess, 8-GB-Regel | Web Speech API (Cloud), whisper in Rust eingebettet |
| 47 | **Eigenes LaTeX-Muster = konkrete frühere Bewerbung**: Musterfirma aus Empfänger/Anrede und alte Position aus dem Betreff erkennen; Datum (Schreibweise des Musters), Betreff, Empfänger (Firma, Ansprechpartner, Ort – Straße wird gemeldet), Anrede „Liebes …-Team“ und Musterfirma im Text vorausgewählt ersetzen; Absätze werden nicht umgeschrieben, nur gemeldet. Kenntniszeilen `\item \textbf{Label:} …` klammerbewusst sortieren/ergänzen, Sprachen/Interessen ausgenommen | Muster der Nutzerin/des Nutzers sind fertige Bewerbungen ohne Platzhalter; Kopfdaten sind sicher ableitbar, Inhalte nicht | Platzhalterpflicht im Muster; KI-Neuschreiben des Briefes |
| 48 | **Betrieb**: Einzelinstanz (Plugin, unter Windows Mutex), Panic-Hook + Startfehler ins lokale Protokoll, Startfehler-Dialog bei zerstörtem Fenster mit `prevent_exit`, `VACUUM INTO`-Sicherung vor Schemamigration (3 behalten); Bibliothek nur `rlib` | Windows ohne Konsole braucht nachvollziehbare Fehler; zwei Prozesse auf einer SQLite-Datei und Migrationen ohne Rückweg sind die größten Datenrisiken; MinGW scheitert an >65k DLL-Exporten | Telemetrie/Crash-Upload; Sicherung nur auf Wunsch |

## Geplante Bausteine (ab Phase 2)

- **Document Studio:** Dokumentenmodell (JSON, versioniert in SQLite) → Tiptap-Editor auf A4-Seiten → deterministischer LaTeX-Generator
  (Template-Mapping, unbekannte Makros als „Raw-Blöcke“ erhalten) → Rust-Compiler-Runner (eine Instanz, Timeout, `-no-shell-escape`,
  isoliertes Temp-Verzeichnis) → PDF.js-Vorschau der echten Ausgabe.
- **KI (umgesetzt):** `ai/ollama.rs` (Provider) → `ai/agents.rs` (Prompt, Schema, Nachprüfung) → `ai/queue.rs` (Warteschlange, Worker, Events `ai-job`/`ai-token`) → `matching.rs` (Regeln, Berichte, Hybrid). Cloud-Provider nur als gesperrte Einträge (Budget 0 €).
- **Job Discovery (umgesetzt):** Adapter liefern `JobPosting` → Vorfilter → `upsert_postings` (Transaktion; bekannt/Dublette per Fingerabdruck Firma+Titel+Ort bzw. Titelähnlichkeit; vollständigere Fassung wird kanonisch; Abgleich mit Bewerbungen) → Score. Läufe in Hintergrundthread, Fortschritt per Tauri-Event, Zeitplan-Thread (5 min) nur bei laufender App.
- **Workflows (umgesetzt):** Graph als JSON (`workflows.graph`) → `workflow::graph::validate` → Lauf (`workflow_runs`, Momentaufnahme) → `engine::execute` (topologisch, ODER-Verknüpfung über Zweige, Freigabe-/KI-Wartezustände) → Ereignis `workflow-changed`. Visuelle Dokumente werden nicht in Rust nach LaTeX übersetzt (TS-Generator) – der PDF-Knoten überspringt sie mit Hinweis.
- **Integrationen (umgesetzt):** `google/oauth.rs` (PKCE, Loopback) → `google/mod.rs` (Schlüsselspeicher, Refresh, Allowlist) → `google/gmail.rs` / `google/calendar.rs`; `inbox/` speichert, klassifiziert, ordnet zu und protokolliert Läufe in `sync_runs`; Ereignis `inbox-changed`.

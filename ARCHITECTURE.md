# Architektur

## Überblick

```
┌──────────────────────────── WebView (React 19 + TS) ───────────────────────────┐
│ features/  dashboard · applications · profile · documents · discovery ·        │
│            workflows (Suchmonitor) · settings                                  │
│ lib/domain  KPIs, Status, Filter, Formatierung   (rein, getestet mit Vitest)   │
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
│               RSS, Job-Alerts, MCP-Export) · matching · runner (Läufe, Cache,   │
│               Zeitplan) · browser (Playwright-Sidecar, Node, optional)         │
│ später:       ai/ (Provider, Queue) · sync/ (OAuth)                            │
└────────────────────────────────────────────────────────────────────────────────┘
        │ SQLite-Datei: %APPDATA%\de.careeros.app\careeros.db (WAL)
        │ Backups:      …\backups\careeros-YYYYMMDD-HHMMSS.db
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
| 9 | **Ollama-Probe ohne HTTP-Bibliothek**, nur Loopback | Keine zusätzliche Abhängigkeit in Phase 1; SSRF ausgeschlossen | reqwest (kommt mit Phase 3 für Streaming) |
| 10 | **Browser-Vorschau-Backend** (localStorage) | UI-Entwicklung/E2E im Browser ohne Desktop-Build; klar als Vorschau gekennzeichnet | Mock-Daten im UI (verboten) |
| 11 | **NSIS (currentUser) + MSI** | Installation ohne Adminrechte; Daten in `%APPDATA%` bleiben bei Update/Deinstallation | Nur MSI |
| 12 | **Job Discovery: Zulässigkeit je Quelle im Code** (`Access::Automated/ImportOnly/Import`) | Portale mit Automatisierungsverbot technisch ausgeschlossen statt per Konvention | Generischer Scraper für alle Portale |
| 13 | **Playwright als optionaler Node-Sidecar** (JSON-Zeilen über stdin/stdout, installierter Edge/Chrome, `playwright-core` ohne Browser-Download) | Nur bei Bedarf, ein Prozess, kein Chromium im Installer (8 GB RAM, Größe) | Browser im Installer bündeln; KI-Browsersteuerung |
| 14 | **Indeed-MCP nur als Import** | Connector funktioniert in Claude; Auth/AGB für eigenständige Apps ungeprüft, keine Abhängigkeit von Drittanbieter-Verfügbarkeit | Direkter MCP-Client in der App |
| 15 | **Score nur über bewertbare Kriterien** | Fehlende Angaben (Teildaten aus Job-Alerts) senken den Score nicht künstlich; Erklärung je Komponente | Fehlendes = 0 Punkte |

## Geplante Bausteine (ab Phase 2)

- **Document Studio:** Dokumentenmodell (JSON, versioniert in SQLite) → Tiptap-Editor auf A4-Seiten → deterministischer LaTeX-Generator
  (Template-Mapping, unbekannte Makros als „Raw-Blöcke“ erhalten) → Rust-Compiler-Runner (eine Instanz, Timeout, `-no-shell-escape`,
  isoliertes Temp-Verzeichnis) → PDF.js-Vorschau der echten Ausgabe.
- **KI:** Provider-Trait (Ollama zuerst, Cloud optional/budgetgesperrt), persistente Job-Queue in SQLite, sequenzieller Worker,
  JSON-Schema-Validierung der Antworten, Agenten als Konfiguration (Prompt, Schemas, erlaubte Tools).
- **Job Discovery (umgesetzt):** Adapter liefern `JobPosting` → Vorfilter → `upsert_postings` (Transaktion; bekannt/Dublette per Fingerabdruck Firma+Titel+Ort bzw. Titelähnlichkeit; vollständigere Fassung wird kanonisch; Abgleich mit Bewerbungen) → Score. Läufe in Hintergrundthread, Fortschritt per Tauri-Event, Zeitplan-Thread (5 min) nur bei laufender App.
- **Workflows:** Graph (React Flow) als JSON; Engine in Rust auf der Job-Queue, idempotente externe Aktionen (Dedup-Schlüssel), Schrittlimit gegen Endlosschleifen.
- **Integrationen:** OAuth 2.0 PKCE mit Loopback-Redirect, Tokens im Windows Credential Manager (`keyring`).

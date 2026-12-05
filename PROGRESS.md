# Fortschritt

## Stand 2026-12-05 – Phase 0 ✅, Phase 1 weitgehend ✅

### Umgesetzt
- Tauri-2-Desktop-App (Rust + React 19 + Vite 8 + Tailwind 4), SQLite-Schema v1 mit Migrationen, Whitelist-CRUD, Transaktionen, Backups.
- Kanban-Bewerbungsmanagement mit Drag-and-drop, Statushistorie, Suche/Filter/Sortierung, Archiv, Listenansicht, Detailansicht
  (Überblick inkl. Unternehmensinfos, Stellenanzeige, Aufgaben, Termine, Notizen, Verlauf).
- Dashboard mit gemessenen KPIs (Funnel, Quoten, Ø Rückmeldezeit, Wochenverlauf, Statusverteilung, Termine, Aufgaben, KI-Kosten 0 €).
- Master-Profil inkl. Experience Library; Skills mit Niveau und Matching-Keywords.
- First-Run-Assistent, Systemprüfung, Ressourcenmonitor, KI-Status (Ollama-Probe), Benachrichtigungen, Dark/Light, Schriftgröße.
- Windows-Installer (NSIS, 2,1 MB) per Cross-Compile; GitHub-Workflow für nativen Windows-Build (MSVC, NSIS + MSI).

### Testergebnisse (letzter Lauf, Linux-Container)
| Prüfung | Ergebnis |
|---|---|
| `cargo test` | 14/14 bestanden |
| `cargo clippy --all-targets` | keine Warnungen |
| `npm run typecheck` | fehlerfrei |
| `npm test` (Vitest) | 10/10 bestanden |
| `npm run build` | erfolgreich (Seiten lazy geladen) |
| Browser-E2E (`e2e/preview-ui.cjs`) | Anlegen, Drag-and-drop, Aufgaben, Termine, Verlauf, Persistenz nach Reload – keine Konsolenfehler |
| Desktop-E2E (`e2e/desktop.mjs`, echte App unter Xvfb/WebKitGTK) | Onboarding, Anlegen, Statuswechsel über IPC; SQLite enthält Bewerbungen, Historie `draft → interview`, automatisches Bewerbungsdatum |
| Windows-Build (x86_64-pc-windows-gnu, NSIS) | Build erfolgreich; Importe nur System-DLLs + mitgelieferte `WebView2Loader.dll` |

### Gefundene und behobene Fehler
- `freezePrototype` ließ das Fenster leer (Bibliothek schreibt `valueOf`) → deaktiviert, dokumentiert in `SECURITY.md`.
- Beim Unternehmenswechsel blieb ein leeres Unternehmen zurück → Bereinigung in `applications::update`.
- Unsichtbare, aber fokussierbare Speichern-Leiste und Toasts über Speichern-Knöpfen → Leiste nur bei Änderungen, Toasts unten links.
- Enter auf Kanban-Karte startete Drag statt Öffnen → Drag per Leertaste, Enter öffnet.

### Nicht verifiziert
- **Installation und Start unter Windows** (keine Windows-Umgebung verfügbar). Der Installer ist unsigniert (SmartScreen-Hinweis, siehe README).
- MiKTeX-Erkennung unter Windows (unter Linux mit TeX Live getestet).
- Keine Designreferenz `design-reference.png` und keine LaTeX-Vorlagen im Repository → Gestaltung nach Farbvorgaben der Spezifikation; Vorlagen werden in Phase 2 benötigt.

### Nächste Schritte
1. Installer unter Windows testen (oder Workflow *Windows build* ausführen, sobald er auf dem Standard-Branch liegt).
2. `design-reference.png` und eigene LaTeX-Vorlagen ins Repository legen.
3. Phase 2: Document Studio (siehe `IMPLEMENTATION_PLAN.md`).

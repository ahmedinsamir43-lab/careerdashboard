# CAREER OS

Persönliches, local-first KI-Karriere-Betriebssystem für Windows: Bewerbungsmanagement (Kanban), Master-Profil,
Dashboard – und in den nächsten Phasen Document Studio (WYSIWYG → LaTeX → PDF), lokale KI-Agenten, Workflows, Inbox und Kalender.

> **Stand:** Phase 0 und Phase 1 umgesetzt (siehe `PROGRESS.md`). Ausgegraute Navigationspunkte sind noch nicht implementiert.

## Funktionen (aktueller Stand)
- **Applications:** Kanban (Entwurf → … → Zusage/Absage/Zurückgezogen) mit Drag-and-drop (Maus und Tastatur), Listenansicht,
  Suche, Filter, Sortierung, Archiv, Detailansicht mit Stellenanzeige, Aufgaben, Terminen, Notizen und Statusverlauf.
- **Dashboard:** Funnel, Einladungs-/Angebotsquote, Ø Rückmeldezeit, Wochenverlauf, Termine, Aufgaben – ausschließlich aus eigenen Daten berechnet.
- **My Profile:** Personendaten, Ausbildung, Berufserfahrung mit Experience Library, Projekte, Zertifikate, Skills, Sprachen.
- **Settings:** Dark/Light, Schriftgröße, Systemprüfung (SQLite, RAM, Speicher, Ollama, Modell, LaTeX), Datenbank-Backup.
- **Shell:** Ressourcenmonitor (RAM/CPU/App/DB/Speicher), KI-Verbindungsstatus, Benachrichtigungen (fällige Aufgaben, Termine, Fristen).

## Installation (Windows)
1. Installer `CAREER OS_x.y.z_x64-setup.exe` ausführen (Installation ohne Adminrechte, Startmenü-Eintrag und Desktop-Verknüpfung).
2. **SmartScreen:** Der Installer ist nicht code-signiert. Windows zeigt daher „Der Computer wurde durch Windows geschützt“ →
   *Weitere Informationen* → *Trotzdem ausführen*. Prüfe vorher, dass die Datei aus deinem eigenen Build stammt.
3. Daten liegen in `%APPDATA%\de.careeros.app\` und bleiben bei Updates erhalten. Beim Deinstallieren werden sie nur gelöscht,
   wenn die entsprechende Option angehakt wird.

Optionale Komponenten (die App startet ohne sie):
- **Ollama** (lokale KI): https://ollama.com/download, danach `ollama pull qwen2.5:1.5b`
- **MiKTeX** (PDF-Export ab Phase 2): https://miktex.org/download

## Aus dem Quellcode bauen
Voraussetzungen: Node.js ≥ 20, Rust (stable), unter Windows die [Tauri-Voraussetzungen](https://v2.tauri.app/start/prerequisites/)
(Microsoft C++ Build Tools, WebView2 – unter Windows 10/11 vorinstalliert).

```bash
npm install
npm run app:dev      # Desktop-App im Entwicklungsmodus
npm run app:build    # Installer: src-tauri/target/release/bundle/{nsis,msi}
```

Cross-Compile unter Linux (so wurde der erste Installer erstellt, Toolchain `x86_64-pc-windows-gnu`):

```bash
sudo apt install nsis mingw-w64 && rustup target add x86_64-pc-windows-gnu
npx tauri build --target x86_64-pc-windows-gnu --bundles nsis
```

Alternativ baut der GitHub-Workflow **Windows build** (manuell startbar unter *Actions*) Installer als Artefakt.

`npm run dev` startet nur die Browser-Vorschau mit localStorage-Daten (Entwicklung/UI-Tests, gelb markiert).

## Dokumentation
`SPEC.md` Spezifikation · `ARCHITECTURE.md` Architektur · `IMPLEMENTATION_PLAN.md` Plan · `PROGRESS.md` Fortschritt ·
`TESTING.md` Tests · `SECURITY.md` Sicherheit · `CLAUDE.md` Entwicklungsregeln

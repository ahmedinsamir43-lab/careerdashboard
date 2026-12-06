# CLAUDE.md – Entwicklungsregeln CAREER OS

Spezifikation: `SPEC.md` · Architektur: `ARCHITECTURE.md` · Plan: `IMPLEMENTATION_PLAN.md` · Stand: `PROGRESS.md`.

## Befehle
- `npm run dev` – Browser-Vorschau (localStorage-Backend, nur Entwicklung)
- `npm run app:dev` – Desktop-App (Tauri + Vite)
- `npm run typecheck` · `npm test` · `npm run build`
- `cd src-tauri && cargo test && cargo clippy --all-targets`
- `npm run app:build` – Installer (unter Windows: NSIS + MSI)

## Regeln
- Keine Platzhalter, die Funktion vortäuschen. Nicht fertige Bereiche sind sichtbar deaktiviert mit Phasenangabe.
- Keine erfundenen Daten, Kennzahlen, Testergebnisse oder Qualifikationen. Werte sind gemessen, geschätzt oder simuliert – immer gekennzeichnet.
- Deterministische Logik vor KI. Kernfunktionen müssen ohne Ollama, MiKTeX und Konten laufen.
- Kein Versand (E-Mail, Bewerbung) ohne ausdrückliche Freigabe in der UI.
- Persistenz und sicherheitsrelevante Operationen (DB, Dateien, Prozesse, Netzwerk, Schlüssel) nur in Rust. Das Frontend sendet nie SQL, Pfade außerhalb der App-Daten oder Befehle.
- Neue Tabellen/Spalten nur per neuer Migration in `src-tauri/migrations/` (+ Eintrag in `db/migrations.rs`); bestehende Migrationen nie ändern.
- Neue schreibbare Spalten in der Whitelist `db/entities.rs` eintragen; Typvalidierung dort, Constraints zusätzlich in SQL.
- Mehrschritt-Änderungen in Transaktionen. Statuswechsel immer über `applications::move_to` (Historie).
- 8 GB RAM: Lazy Loading, sequenzielle KI-Inferenz, max. ein Compilerprozess, Polling nur bei sichtbarem Fenster.
- UI-Texte Deutsch; Farben/Tokens aus `src/index.css`, keine Hardcodes außer Statusfarben in `domain/status.ts`.
- Nach jedem Arbeitspaket: Typecheck, Tests, Build, Clippy; Fortschritt in `PROGRESS.md`. Dokumentation kompakt halten.
- Keine API-Schlüssel im Repo oder Frontend; später Windows Credential Manager (`keyring`).

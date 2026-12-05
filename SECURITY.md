# Sicherheit

## Umgesetzt (Phase 1–2)
| Bereich | Maßnahme |
|---|---|
| IPC-Fläche | Nur eigene Commands; keine fs-/shell-/http-Plugins; Capability `default` erlaubt nur `core:app/event/window:default` |
| CSP | `default-src 'self'`, kein Inline-Script, `connect-src ipc:` only, `object-src 'none'`, `frame-ancestors 'none'` |
| SQL-Injection | Frontend sendet nie SQL. Tabellen-/Spaltennamen ausschließlich aus statischer Whitelist (`db/entities.rs`), Werte als gebundene Parameter, Typ- und Formatprüfung (Datum, Zahl, Länge ≤ 500 kB), zusätzlich CHECK-Constraints |
| Integrität | Fremdschlüssel aktiv, kaskadierendes Löschen abhängiger Daten, Transaktionen für Mehrschritt-Änderungen, Migrationsversion wird gegen App-Version geprüft (kein Start mit neuerem Schema) |
| Prozesse | Nur fest definierte Programme (`pdflatex`/`xelatex`/`lualatex --version`) mit Timeout und ohne Konsolenfenster; keine Argumente aus Eingaben |
| Netzwerk | Einzige Verbindung: Ollama-Probe auf `127.0.0.1:11434` (Loopback erzwungen, Antwort auf 4 MB begrenzt, Timeout) |
| XSS | React-Escaping, kein `dangerouslySetInnerHTML`; externe Links mit `rel="noreferrer noopener"`, nur http(s)-URLs werden gespeichert |
| LaTeX-Compiler | Feste Programme (pdf/xe/lualatex), `-no-shell-escape` bzw. MiKTeX `--disable-write18`, Umgebung `openin_any=p`, `openout_any=p`, `shell_escape=f`; je Lauf eigenes Temp-Verzeichnis (danach gelöscht), Timeout + Kill, Abbruch, max. ein Prozess; Dateinamen nur sichere relative Pfade |
| Importe | ZIP: nur sichere relative Pfade (ZIP-Slip), ≤ 300 Dateien, ≤ 15 MB je Datei, ≤ 60 MB gesamt (tatsächlich gelesene Bytes, ZIP-Bomben); importierte Projekte/Vorlagen werden erst nach Freigabe kompiliert; Bilder per Magic Bytes geprüft (PNG/JPEG) |
| Dateidialoge | Speicher-/Öffnen-Pfade wählt nur der native Dialog in Rust; das Frontend übergibt keine Pfade, die Dialog-Permission ist nicht freigegeben |
| Datenschutz | Keine Telemetrie, keine externe Übermittlung; Daten nur im lokalen App-Datenverzeichnis; Backups lokal |

## Geplant (mit den jeweiligen Phasen)
- Zugangsdaten/OAuth-Tokens im Windows Credential Manager (`keyring`), nie in SQLite/Frontend.
- URL-Import: nur http(s), Auflösung + Blockade privater/Loopback-Adressen (SSRF), Größen- und Zeitlimits, kein Redirect auf private Ziele.
- KI/Prompt-Injection: externe Inhalte als Daten markiert, Agenten ohne Systembefehle, nur whitelisted Tools, JSON-Schema-Validierung, externe Aktionen nur nach Freigabe.
- Datenlöschung und verschlüsselbarer Backup-Export.

## Bekannte Grenzen
- Die SQLite-Datenbank ist nicht verschlüsselt; Schutz beruht auf dem Windows-Benutzerkonto (ggf. BitLocker nutzen).
- Der Installer ist nicht signiert (SmartScreen-Warnung); Integrität nur über eigene Builds/Checksummen prüfbar.
- `freezePrototype` ist deaktiviert: eine Abhängigkeit überschreibt `valueOf` auf Objekten, die App bliebe sonst leer (im Test nachgewiesen).
- `style-src 'unsafe-inline'` ist für dynamische Inline-Styles (Statusfarben, Radix-Positionierung) nötig.

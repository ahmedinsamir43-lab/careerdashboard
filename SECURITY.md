# Sicherheit

## Umgesetzt (Phase 1–3, Job Discovery)
| Bereich | Maßnahme |
|---|---|
| IPC-Fläche | Nur eigene Commands; keine fs-/shell-/http-Plugins; Capability `default` erlaubt nur `core:app/event/window:default` |
| CSP | `default-src 'self'`, kein Inline-Script, `connect-src ipc:` only, `object-src 'none'`, `frame-ancestors 'none'` |
| SQL-Injection | Frontend sendet nie SQL. Tabellen-/Spaltennamen ausschließlich aus statischer Whitelist (`db/entities.rs`), Werte als gebundene Parameter, Typ- und Formatprüfung (Datum, Zahl, Länge ≤ 500 kB), zusätzlich CHECK-Constraints |
| Integrität | Fremdschlüssel aktiv, kaskadierendes Löschen abhängiger Daten, Transaktionen für Mehrschritt-Änderungen, Migrationsversion wird gegen App-Version geprüft (kein Start mit neuerem Schema) |
| Prozesse | Nur fest definierte Programme (`pdflatex`/`xelatex`/`lualatex --version`) mit Timeout und ohne Konsolenfenster; keine Argumente aus Eingaben |
| Netzwerk | Ollama-Probe nur Loopback. Job Discovery (`net.rs`): nur http(s), Ports 80/443, keine Zugangsdaten in URLs, DNS-Auflösung gefiltert (privat/Loopback/Link-Local/CGNAT/ULA/IPv4-mapped gesperrt, auch bei Weiterleitungen, max. 5), Antwort ≤ 6 MB, Timeouts, keine Cookies, generischer User-Agent ohne Personendaten |
| Quellen/AGB | Zulässigkeit je Quelle im Code: Portale mit Automatisierungsverbot werden nie automatisch abgerufen (auch nicht per URL-Import); Karriereseiten nur bei erlaubender robots.txt (401/403 = gesperrt); 403/429/Captcha → „blockiert“, keine Wiederholung; Höflichkeitspause, 30-min-Cache |
| Browser-Sidecar | Optional; fester Node-Befehl, Skript aus dem Programm, temporäres leeres Profil (keine Logins/Cookies), Downloads aus, Pop-ups geschlossen, ein Browser, Leerlauf-Ende; keine Klicks/Formulare/Uploads; Installation nur per Klick mit fester Paketversion und `--ignore-scripts` |
| Importe (Jobs) | Externe Inhalte sind Daten: HTML → Text ohne Rendering, Längenlimits, URLs geprüft; Übernahme erzeugt nur einen Entwurf (kein Versand) |
| XSS | React-Escaping, kein `dangerouslySetInnerHTML`; externe Links mit `rel="noreferrer noopener"`, nur http(s)-URLs werden gespeichert |
| LaTeX-Compiler | Feste Programme (pdf/xe/lualatex), `-no-shell-escape` bzw. MiKTeX `--disable-write18`, Umgebung `openin_any=p`, `openout_any=p`, `shell_escape=f`; je Lauf eigenes Temp-Verzeichnis (danach gelöscht), Timeout + Kill, Abbruch, max. ein Prozess; Dateinamen nur sichere relative Pfade |
| Importe | ZIP: nur sichere relative Pfade (ZIP-Slip), ≤ 300 Dateien, ≤ 15 MB je Datei, ≤ 60 MB gesamt (tatsächlich gelesene Bytes, ZIP-Bomben); importierte Projekte/Vorlagen werden erst nach Freigabe kompiliert; Bilder per Magic Bytes geprüft (PNG/JPEG) |
| Dateidialoge | Speicher-/Öffnen-Pfade wählt nur der native Dialog in Rust; das Frontend übergibt keine Pfade, die Dialog-Permission ist nicht freigegeben |
| KI / Prompt-Injection | Nur lokales Ollama über Loopback (Testadresse `CAREER_OS_OLLAMA_ADDR` ebenfalls nur Loopback), keine Weiterleitungen, Antwort ≤ 16 MB, Timeout; Agenten haben keine Werkzeuge; externe Inhalte als markierte Daten (Marker im Inhalt neutralisiert); Antwort muss JSON-Schema erfüllen; Belegprüfung entfernt unbelegte Angaben; KI-Text wird im Editor nur als ProseMirror-Text (nie als HTML) und nur nach Bestätigung eingefügt |
| Kosten | Budget 0 €: nur lokaler Provider aktiv, Cloud-Provider gesperrt; Kosten je Auftrag gemessen (0 €) |
| Lebenslauf-Import | Datei wird lokal gelesen (PDF.js im WebView, DOCX in Rust mit Größenlimits 10 MB/20 MB entpackt, nur `word/document.xml`); Übernahme erst nach Vorschau, in einer Transaktion über die Whitelist |
| Datenschutz | Keine Telemetrie, keine externe Übermittlung; Daten nur im lokalen App-Datenverzeichnis; Backups lokal |

## Geplant (mit den jeweiligen Phasen)
- Zugangsdaten/OAuth-Tokens im Windows Credential Manager (`keyring`), nie in SQLite/Frontend.
- Agenten mit Werkzeugen (Phase 5): nur whitelisted Tools, externe Aktionen nur nach Freigabe.
- Datenlöschung und verschlüsselbarer Backup-Export.

## Bekannte Grenzen
- Die SQLite-Datenbank ist nicht verschlüsselt; Schutz beruht auf dem Windows-Benutzerkonto (ggf. BitLocker nutzen).
- Der Installer ist nicht signiert (SmartScreen-Warnung); Integrität nur über eigene Builds/Checksummen prüfbar.
- `freezePrototype` ist deaktiviert: eine Abhängigkeit überschreibt `valueOf` auf Objekten, die App bliebe sonst leer (im Test nachgewiesen).
- `style-src 'unsafe-inline'` ist für dynamische Inline-Styles (Statusfarben, Radix-Positionierung) nötig.

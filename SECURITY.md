# Sicherheit

## Umgesetzt (Phase 1–6, Job Discovery)
| Bereich | Maßnahme |
|---|---|
| IPC-Fläche | Nur eigene Commands; keine fs-/shell-/http-Plugins; Capability `default` erlaubt nur `core:app/event/window:default` |
| CSP | `default-src 'self'`, kein Inline-Script, `connect-src ipc:` only, `object-src 'none'`, `frame-ancestors 'none'` |
| SQL-Injection | Frontend sendet nie SQL. Tabellen-/Spaltennamen ausschließlich aus statischer Whitelist (`db/entities.rs`), Werte als gebundene Parameter, Typ- und Formatprüfung (Datum, Zahl, Länge ≤ 500 kB), zusätzlich CHECK-Constraints |
| Integrität | Fremdschlüssel aktiv, kaskadierendes Löschen abhängiger Daten, Transaktionen für Mehrschritt-Änderungen, Migrationsversion wird gegen App-Version geprüft (kein Start mit neuerem Schema) |
| Prozesse | Nur fest definierte Programme (`pdflatex`/`xelatex`/`lualatex --version`) mit Timeout und ohne Konsolenfenster; keine Argumente aus Eingaben |
| Netzwerk | Ollama-Probe nur Loopback. Job Discovery (`net.rs`): nur http(s), Ports 80/443, keine Zugangsdaten in URLs, DNS-Auflösung gefiltert (privat/Loopback/Link-Local/CGNAT/ULA/IPv4-mapped gesperrt, auch bei Weiterleitungen, max. 5), Antwort ≤ 6 MB, Timeouts, keine Cookies, generischer User-Agent ohne Personendaten |
| Quellen/AGB | Zulässigkeit je Quelle im Code: Portale mit Automatisierungsverbot werden nie automatisch abgerufen (auch nicht per URL-Import); Karriereseiten nur bei erlaubender robots.txt (401/403 = gesperrt); 403/429/Captcha → „blockiert“, keine Wiederholung; Höflichkeitspause, 30-min-Cache |
| Portalsuche (Opt-in) | Standardmäßig aus; Einschalten nur über `discovery_portal_consent` mit bestätigten Risiken (Zeitstempel), `settings_set` für `discovery.portal_*` gesperrt; nur öffentliche Ergebnislisten, keine Logins/Cookies, User-Agent unverändert, ≤ 2 Seiten je Portal und Lauf, 10–20 s Abstand, keine Detailseiten; Treffer-Links nur auf Portal-Hosts (https), `javascript:`/fremde Hosts verworfen; Sperre ⇒ Abbruch und 24 h Pause; Testattrappe nur Loopback (`CAREER_OS_PORTAL_MOCK`). Verstößt gegen die AGB der Portale – dokumentierte Nutzerentscheidung |
| Browser-Sidecar | Optional; fester Node-Befehl, Skript aus dem Programm, temporäres leeres Profil (keine Logins/Cookies), Downloads aus, Pop-ups geschlossen, ein Browser, Leerlauf-Ende; keine Klicks/Formulare/Uploads; Installation nur per Klick mit fester Paketversion und `--ignore-scripts` |
| Importe (Jobs) | Externe Inhalte sind Daten: HTML → Text ohne Rendering, Längenlimits, URLs geprüft; Übernahme erzeugt nur einen Entwurf (kein Versand) |
| XSS | React-Escaping, kein `dangerouslySetInnerHTML`; externe Links mit `rel="noreferrer noopener"`, nur http(s)-URLs werden gespeichert |
| LaTeX-Compiler | Feste Programme (pdf/xe/lualatex), `-no-shell-escape` bzw. MiKTeX `--disable-write18`, Umgebung `openin_any=p`, `openout_any=p`, `shell_escape=f`; je Lauf eigenes Temp-Verzeichnis (danach gelöscht), Timeout + Kill, Abbruch, max. ein Prozess; Dateinamen nur sichere relative Pfade |
| Importe | ZIP: nur sichere relative Pfade (ZIP-Slip), ≤ 300 Dateien, ≤ 15 MB je Datei, ≤ 60 MB gesamt (tatsächlich gelesene Bytes, ZIP-Bomben); importierte Projekte/Vorlagen werden erst nach Freigabe kompiliert; Bilder per Magic Bytes geprüft (PNG/JPEG) |
| Dateidialoge | Speicher-/Öffnen-Pfade wählt nur der native Dialog in Rust; das Frontend übergibt keine Pfade, die Dialog-Permission ist nicht freigegeben |
| KI / Prompt-Injection | Nur lokales Ollama über Loopback (Testadresse `CAREER_OS_OLLAMA_ADDR` ebenfalls nur Loopback), keine Weiterleitungen, Antwort ≤ 16 MB, Timeout; Agenten haben keine Werkzeuge; externe Inhalte als markierte Daten (Marker im Inhalt neutralisiert); Antwort muss JSON-Schema erfüllen; Belegprüfung entfernt unbelegte Angaben; KI-Text wird im Editor nur als ProseMirror-Text (nie als HTML) und nur nach Bestätigung eingefügt |
| Kosten | Budget 0 €: nur lokaler Provider aktiv, Cloud-Provider gesperrt; Kosten je Auftrag gemessen (0 €) |
| Lebenslauf-Import | Datei wird lokal gelesen (PDF.js im WebView, DOCX in Rust mit Größenlimits 10 MB/20 MB entpackt, nur `word/document.xml`); Übernahme erst nach Vorschau, in einer Transaktion über die Whitelist |
| Google OAuth | Desktop-Ablauf mit PKCE (S256) und zufälligem `state`, Rückleitung nur an 127.0.0.1 (zufälliger Port, 5 min, abbrechbar, nur ein Ablauf gleichzeitig); Scopes minimal (`gmail.readonly`, `gmail.send`, `calendar.events`); Client-Secret und Tokens nur im OS-Schlüsselspeicher (`keyring`), nie in SQLite, Backups, Logs oder Frontend; Trennen widerruft bei Google |
| Google-Netzwerk | Feste Host-Allowlist (`accounts.google.com`, `oauth2.googleapis.com`, `gmail.googleapis.com`, `www.googleapis.com`), keine Weiterleitungen, Timeouts; Testattrappe nur über Loopback (`CAREER_OS_GOOGLE_MOCK`); Nachrichten-IDs nur alphanumerisch; Token-Refresh einmalig bei 401, `invalid_grant` → „neu verbinden“ |
| GMX/WEB.DE (IMAP/SMTP) | Nur feste Anbieter-Hosts (`imap.gmx.net`, `mail.gmx.net`, `imap.web.de`, `smtp.web.de`, gmx.com), TLS mit Zertifikatsprüfung (rustls, webpki-roots), SMTP nur mit STARTTLS (sonst Abbruch); Passwort nur im OS-Schlüsselspeicher, Anmeldung erst geprüft, dann gespeichert; IMAP schreibgeschützt (`EXAMINE`, `BODY.PEEK`, kein STORE/EXPUNGE), Suchbegriffe mit Sonderzeichen als Literal (keine Befehlsinjektion), Antwortgrößen begrenzt (64 KB Zeile, 3 MB je Antwort, Teilabruf 1,5 MB), 30-s-Timeouts; Klartext-Attrappe nur Loopback (`CAREER_OS_IMAP_MOCK`/`CAREER_OS_SMTP_MOCK`) |
| E-Mail-Inhalte | Externe Daten: nur als Text angezeigt (`<pre>`, kein HTML-Rendering, keine Remote-Bilder), Anhänge nicht geladen (nur Name/Typ/Größe), Längenlimits; KI erhält Mailinhalt nur als markierte Daten und liefert nur einen Vorschlag |
| Versand | Nur freigegebene Entwürfe (Zustand im Backend geprüft, Änderung hebt Freigabe auf, Platzhalter sperren), Empfänger validiert, Header-Injection (CR/LF) abgewiesen, einzeln per Klick; kein automatischer Versand; Alternative `mailto:` öffnet nur das Mailprogramm |
| Automatik | Statusänderung aus E-Mails nur bei aktivierter Regel, Erkennung ≥ 80 % und eindeutiger Zuordnung, über `move_to` mit Quelle „rule“ (Historie); Abgleich nur bei sichtbarem Fenster |
| Workflows | Kein Versand: Antwort-Knoten legen nur Entwürfe an (Versand weiterhin nur freigegeben in der Inbox); Statuswechsel über `move_to` (Quelle „workflow“, Historie); nur gültige, azyklische Graphen werden gespeichert (Größe ≤ 40 Knoten/100 Kanten, Einstellungen gegen Katalog geprüft); Kettentiefe ≤ 3, keine Selbstauslösung, ≤ 30 automatische Läufe/Stunde je Workflow, Dedup je Ereignis, Effekte transaktional (keine Doppelanlage bei Wiederaufnahme); Platzhalter nur aus fester Variablenliste, keine Ausdrücke/Code; Google-Fremdtermine lösen nichts aus; Vorlagen standardmäßig deaktiviert |
| Interview-Recherche | Abruf über `net.rs` (SSRF-Filter), robots.txt beachtet (401/403 = gesperrt), ≤ 8 Seiten, 1,2 s Pause; an Wikipedia geht nur der Firmenname (keine Personendaten); Inhalte nur als Text-Zitate gespeichert, Links nur http(s); KI erhält Zitate als markierte Daten, unbelegte Punkte werden verworfen; Testattrappe nur Loopback (`CAREER_OS_RESEARCH_MOCK`) |
| Sprachaufnahme | Nur nach Klick (Mikrofonfreigabe des WebView), Audio bleibt lokal: WAV ≤ 20 MB, Header geprüft, Temp-Datei mit Zufallsnamen (`create_new`) wird nach der Transkription gelöscht; whisper.cpp nur aus App-Verzeichnis/PATH mit festen Argumenten, Timeout + Kill, ein Prozess, nicht während KI-Aufträgen |
| Datenschutz | Keine Telemetrie, keine externe Übermittlung; Daten nur im lokalen App-Datenverzeichnis; Backups lokal |

## Geplant (mit den jeweiligen Phasen)
- Agenten mit Werkzeugen: weiterhin keine; Workflows rufen nur fest implementierte Knoten auf.
- Datenlöschung und verschlüsselbarer Backup-Export.

## Bekannte Grenzen
- Die SQLite-Datenbank ist nicht verschlüsselt; Schutz beruht auf dem Windows-Benutzerkonto (ggf. BitLocker nutzen).
- Der Installer ist nicht signiert (SmartScreen-Warnung); Integrität nur über eigene Builds/Checksummen prüfbar.
- `freezePrototype` ist deaktiviert: eine Abhängigkeit überschreibt `valueOf` auf Objekten, die App bliebe sonst leer (im Test nachgewiesen).
- `style-src 'unsafe-inline'` ist für dynamische Inline-Styles (Statusfarben, Radix-Positionierung) nötig.

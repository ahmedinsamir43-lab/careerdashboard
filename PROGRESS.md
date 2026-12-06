# Fortschritt

## Stand 2026-12-06 – Version 0.9.0 · Phasen 0–10 ✅
Nicht live verifiziert: Installation unter Windows, echte Job-Quellen, Portale, Google-/GMX-Konten, Websites, whisper.cpp und Agentenqualität mit echtem Ollama (siehe jeweilige Phase).

### Phase 10 – Schwerpunkt Bewerbungstracking (Nutzerwunsch)
Nutzerentscheidung: Anschreiben und Lebenslauf erstellt der Nutzer künftig extern. CAREER OS soll Bewerbungen tracken, Unterlagen zusammenfügen und auswerten, Datenquelle ist die eigene Excel-Übersicht.
- Schlanker Modus (Standard, Einstellung `ui.modules`): Navigation Dashboard / Bewerbungen / Bewerbungsmappen / Analytics / Einstellungen. Erweiterte Karten in Analytics und Einstellungen sind ausgeblendet, Document Studio zeigt nur Mappen. Nichts wurde entfernt; „Alle Module“ stellt den vorherigen Zustand her.
- `excel.rs`: xlsx per zip + quick-xml, ohne neue Abhängigkeit.
  - Gelesen werden alle Blätter (Auswahl in der Vorschau; ausgeblendete anfangs aus, Blätter ohne Kopfzeile mit Grund deaktiviert), Shared Strings, Datumsformate und Füllfarben samt Designfarben mit Tönung. Dieselbe Bewerbung auf zwei Blättern wird gemeldet und nur einmal angelegt.
  - Kopfzeile über Spaltennamen; Zeilenfarbe → Ton über HSL.
  - Status aus Statustext, Farbe und den Spalten Telefonat/Gespräch.
  - Die Historie wird mit den Excel-Daten geschrieben (`applications::import_with_history`, Quelle `import`).
  - Schritte ohne Datum sind als „Datum unbekannt“ vermerkt und zählen nicht in Prozesszeiten.
  - Gehalt nur als Jahresangabe, sonst bleibt der Text in den Notizen.
  - Dubletten über Unternehmen + Stelle + Datum.
  - Der Dateipfad wird nur über den Rust-Dialog gesetzt (Schlüssel `excel.*` sind für das Frontend gesperrt).
- Schnellbearbeitung (`QuickView`, Standardansicht):
  - Tasten O/T/G/A, ↑/↓, Leertaste, Enter, Strg+Z.
  - `applications::move_many` schreibt in einer Transaktion je Wechsel eine Historie.
  - Wechsel können ein eigenes Datum bekommen (Feld „Datum“; Tag der Einladung oder Absage; nicht in der Zukunft).
  - „Absage nach Gespräch / nach 2. Gespräch“ (Tasten N/M, `reject_after_interview`): fehlende Gesprächsstufen werden vor der Absage nachgetragen, Status bleibt; Datum aus dem Feld, sonst „Datum unbekannt“. Status „2. Gespräch“ per Taste 2, Filter „Nur Absagen“, Übersicht mit `reached_interview` / `reached_second_interview`.
  - `undo_moves` nimmt nur die eigenen, jeweils neuesten manuellen Wechsel zurück; die Liste existiert nur, solange die Ansicht offen ist.
- Verlauf je Bewerbung: Das Datum jedes Schritts ist änderbar (`status_history_set_date`); dabei entfällt der Vermerk „Datum unbekannt“. Analytics nimmt das Bewerbungsdatum vor dem Zeitpunkt des Statuswechsels.
- Analytics: `timeline` je Versandmonat (verschickt, Einladung ≥ Screening, Absage, offen), dazu `invited`, `invite_rate`, `open`, `interviews`, `second_interviews` und Absagen `rejected_direct` / `rejected_after_invite` (lila + Absage = nach Gespräch). Zeitraum-Regler unter dem Monatsverlauf (Griffe, verschiebbares Fenster, Tastatur ←/→): setzt den Zeitraum der ganzen Seite; der Verlauf selbst kommt immer über alle Monate. Die Farben wurden mit dem Palettenvalidator geprüft (CVD).
- Migration 0011: Anlagenarten `cover_letter` und `cv`. Der Mappenvorschlag bevorzugt eigene PDFs (bewerbungsbezogen vor allgemein), die Art wird aus dem Dateinamen vorgeschlagen.
- Tests:
  - `cargo test` 175/175 (+4 zuschaltbar) · Clippy sauber · Vitest 63/63 · Typecheck/Build OK.
  - Neu `e2e/desktop-excel.mjs` 37/37 mit den fiktiven Dateien `tests/fixtures/excel/bewerbungsstatus.xlsx` und `mehrere_blaetter.xlsx`: Blattauswahl, Zeitraum-Regler, schlanker Standard, Vorschau, Übernahme, Historie, Wiederholung ohne Dubletten, Datei unverändert, Tasten, Mehrfachauswahl, Rückgängig, eigenes Datum, Datum nachtragen, Kacheln, Verlauf.
  - Neu `e2e/preview-slim.cjs` (Browser).
  - Die bestehenden Desktop-E2E schalten vorab auf „Alle Module“ (`e2e/full-mode.mjs`); Haupttest und Analytics-E2E erneut bestanden.
- Nicht verifiziert: die echte Excel-Datei des Nutzers (nur nach Screenshots nachgebaut); Windows.

- Betrieb: Einzelinstanz (zweiter Start holt das Fenster nach vorn), lokales Fehlerprotokoll `logs/career-os.log` (Panics, Startfehler; Rotation 512 KB), Startfehler-Dialog mit Datenordner und Protokollpfad – Daten bleiben unverändert, Sicherung `backups/…-vor-update-v{alt}-….db` vor jeder Schemamigration (3 behalten).
- Release: Version 0.9.0 in allen Manifesten (Audit-Test: Gleichstand, MSI-Format, CHANGELOG-Abschnitt); `CHANGELOG.md`; Workflow *Windows build*: Tag `v*` → Versionsprüfung, Tests, NSIS + MSI, `SHA256SUMS.txt`, Release-Entwurf. Einstellungen → „Über CAREER OS“ (Version, Protokoll, Sicherungen).
- Behoben (durch Cross-Build gefunden): Bibliothek wurde zusätzlich als DLL gebaut, MinGW-Linker scheiterte an > 65 535 Exporten → nur `rlib`. Installer 5,1 MB, Importe nur System-DLLs + `WebView2Loader.dll`.
- Lebenslauf-Import ohne KI (`cvparse.rs`, Befehl `cv_parse_latex`): `.tex` → Profiltext, Stationen (`\textbf{Firma} \hfill Ort \\ \textit{Rolle} \hfill Zeitraum` + Stichpunkte, auch moderncv `\cventry`), Ausbildung (Abschluss/Fach/Note), Projekte (→ `profile_projects`), Kenntnisse je Kategorie, Sprachen nur mit genanntem Niveau; Hobbys/unbekannte Abschnitte als Hinweis. Am echten Nutzer-Lebenslauf lokal geprüft (nicht im Repo). KI-Zeitlimit: 240 s ohne Ausgabe bzw. 20 min gesamt, ohne Wiederholung (vorher 300 s gesamt × 3 Versuche).
- Behoben (erster Lauf auf `windows-latest`): LaTeX-Quellen mit Windows-Zeilenenden (CRLF) – Anpassung arbeitet intern mit LF und stellt CRLF wieder her (Test); Testmuster per `.gitattributes` mit LF; Debug-Zeitbudgets unter Windows ×3.
- Eigene Vorlagen (Nutzerwunsch): LaTeX-CV im `article`-Layout mit Foto und KOMA-Brief `scrlttr2` (Du-Form) sind konkrete frühere Bewerbungen ohne Platzhalter. Neu in `tailor.rs`: Datum in der Schreibweise des Musters, Betreff „Bewerbung als …“, Empfängerblock (Straße/PLZ zum Ergänzen gemeldet), Anrede „Liebes …-Team,“, Firmenname der Musterbewerbung im Text (vorausgewählt) mit Hinweis auf stellenbezogene Absätze; Kenntniszeilen `\item \textbf{Systeme:} SAP (SD, MM), …` klammerbewusst sortiert/ergänzt, Sprachen/Interessen unverändert; Stichpunkte lesbar in der Vorschau. Import einer einzelnen `.tex` oder eines ZIP als Master mit erkannter Art; im Studio Art und Master-Schalter.
- KI-Anschreiben je Stelle für LaTeX-Briefe (vorher im Studio ausgeblendet): Agent erhält Anredeform (Du/Sie, aus dem eigenen Brief erkannt) und den bisherigen Brieftext als markiertes Stilmuster – Zahlen/Inhalte daraus gelten nicht als Beleg; „Brieftext ersetzen“ tauscht nur den Text zwischen `\\opening` und `\\closing`, Version „Vor KI-Brieftext“ vorher.
- Mit den echten Dateien lokal geprüft (nicht eingecheckt): alle Kopfänderungen korrekt, Kenntnisse/Stichpunkte sortiert, beide Dateien kompilieren mit pdflatex und bleiben einseitig. Eingecheckt sind nur fiktive Muster gleicher Struktur.
- Tests: `cargo test` 161/161 (+3 zuschaltbar) · Clippy sauber · Vitest 57/57 · Typecheck/Build OK · alle 13 Desktop-E2E (neu `desktop-release.mjs` 11/11, `desktop-tailor.mjs` + LaTeX-Brief mit KI-Brieftext) und beide Browser-E2E bestanden · Windows-Cross-Build (NSIS) erfolgreich.
- Nicht verifiziert: Installation, Update, Deinstallation und Einzelinstanz auf echtem Windows; Release-Teil des Workflows (noch kein Tag gesetzt); Installer unsigniert.

### Phase 8 – EN-Oberfläche, Sicherheits-, Performance- und Integrationstests
- EN: alle Bereiche übersetzt (≈ 2 000 Texte in 6 Bereichsdateien `src/lib/i18n/en/*.ts`); `tc(kontext, text)` für Wörter mit mehreren Bedeutungen („Wiederholen“ = Redo/Retry, „Fehler“ = Errors/Error); Konstanten werden zur Renderzeit übersetzt; Datums-/Zahlenformate nach Sprache. Deutsch bleiben Inhalte und Meldungen des Rust-Kerns (Regelprüfung, Anpassungsvorschläge, Workflow-Vorlagen, Systemprüfung), im UI mit `data-i18n="core"` markiert.
- `audit.rs`: CSP, Berechtigungen, Plugins, IPC-Oberfläche (alle Commands registriert, keine Pfad-/SQL-/Befehlsparameter), Link-Öffnen, Einstellungen ohne Geheimnisse, Frontend ohne SQL/`innerHTML`/direkte IPC – bei jedem `cargo test`.
- `perf.rs` (gemessen, Debug-Build im Container, Median aus 3): 2 000 Bewerbungen/5 000 E-Mails/6 000 Jobs – Kanban 44 ms, Analytics 55 ms, Dashboard 25 ms, Inbox 8 ms, Job-Feed 12 ms, Regelprüfung 14 ms, E-Mail-Zuordnung 17 ms, Matching 12 ms, Anpassungsvorschau 135 ms.
- `integration.rs`: Bewerbung durch alle Module ohne Ollama/MiKTeX/Konten bis Löschen mit Integritätsprüfung.
- Durch die Tests gefunden und behoben: Wortsuche kompilierte je Begriff eine Unicode-Regex (Regelprüfung 1,5 s → 14 ms, Matching 450 → 12 ms; E-Mail-Zuordnung je Bewerbung); Kurzformen fremder Firmennamen („Beispielwerk“ statt „Beispielwerk AG“) wurden im Anschreiben nicht gemeldet; Profil-Kenntnisse wurden nur in Komma-Listen ergänzt, nicht in Aufzählungen; Einstellungsseite war wegen des Onboarding-Dialogs nicht mehr lazy; Kostentabelle zeigte rohe Agenten-Kennungen.
- Tests: `cargo test` 152/152 (+2 zuschaltbar) · Clippy sauber · Vitest 55/55 · Typecheck/Build OK · alle 12 Desktop-E2E (inkl. neu `desktop-en.mjs`, Portale) und beide Browser-E2E bestanden.
- Nicht verifiziert: englische Texte nicht muttersprachlich gegengelesen; Rust-Meldungen nur Deutsch.

### Phase 8 – Agenten Quality Assurance und Analytics
- `qa.rs`: Regelprüfung je Dokument (Platzhalter inkl. `{{…}}`, Firma/Position, Firmennamen anderer Bewerbungen, Briefdatum > 14 Tage, Länge, doppelte Wörter, PDF-Stand; LaTeX ohne Präambel/Kommentare/Optionen). Workflow-Knoten „Unterlagen prüfen“ nutzt sie; Document Studio → Reiter „Prüfen“.
- Agent Quality Assurance (`ai/review.rs`): Lektorat (Rechtschreibung, Stil, Bezug zur Stelle, unbelegte Behauptungen); Hinweise ohne wörtliches Zitat werden verworfen, Vorschläge mit unbelegten Zahlen geleert; Zitat per Klick im Editor markiert; Workflow-Knoten `agent.quality_assurance`.
- Agent Analytics: Bericht nur aus nummerierten Kennzahlen M1…; Aussagen ohne gültigen Verweis oder mit Zahlen, die (auch gerundet) nicht in den verwiesenen Kennzahlen stehen, werden entfernt; Hinweis bei kleiner Fallzahl und im Demo-Modus. Karte „KI-Bericht“ in Analytics.
- Behoben (durch Tests gefunden): Reiterleiste mit horizontalem Scrollen war in WebKit nicht klickbar (KI-E2E) → Reiter brechen um.
- Tests: `cargo test` 141/141 (+2 zuschaltbar) · Clippy sauber · Vitest 54/54 · `e2e/desktop-tailor.mjs` 39/39 (inkl. Prüfung, Lektorat, Bericht gegen Mock-Ollama); Haupttest, Dokumente, Discovery, KI, Inbox, GMX, Workflows, Interview, Analytics, Browser-Vorschau und Document-Studio-Browsertest bestanden (Portale nicht erneut).
- Nicht verifiziert: Qualität beider Agenten mit echtem Ollama (nur Abläufe und Nachprüfung gegen feste Testantworten).

### Phase 8 – Unterlagen nach Muster an die Anzeige anpassen (Nutzerwunsch)
- `tailor.rs`: Master-Lebenslauf/-Anschreiben sind das Muster; die Kopie je Bewerbung wird regelbasiert angepasst – Platzhalter (`{{Firma}}`, `[Position]`, `{{Ort}}`, `{{Ansprechpartner}}`, `{{Anrede}}`, `{{Quelle}}`, `{{Branche}}`, `{{Datum}}`; LaTeX maskiert), Briefdatum, Stichpunkte je Station und Kenntnislisten nach Bezug zur Anzeige (Stationen bleiben chronologisch), in der Anzeige geforderte Profil-Skills ergänzen. Firmen-/Positionsnamen früherer Bewerbungen im Anschreiben nur gemeldet (nicht vorausgewählt). Keine neuen Inhalte; Begriffe ohne Beleg werden nur gemeldet.
- Vor jeder Übernahme Version „Vor Anpassung an die Anzeige“ (Transaktion). Bereits bearbeitete Kopien verändert nur, wer im Reiter „Anzeige“ selbst übernimmt.
- UI: Bewerbung → Dokumente → „Aus Muster erstellen & anpassen“ (ein Klick); Document Studio → Reiter „Anzeige“ (Änderungen mit Vorher/Nachher abwählbar, Abdeckung der Anzeigenbegriffe: im Dokument / nur im Profil / nicht belegt). Workflow-Baustein `action.tailor_documents`, in der Vorlage „Neue Bewerbung“ nach dem Erzeugen (bestehende Installationen: Vorlage zurücksetzen).
- Tests: `cargo test` 136/136 (+2 zuschaltbar) · Clippy sauber · Vitest 54/54 · Build OK · `e2e/desktop-tailor.mjs` 26/26; Workflows-, Dokumente- und Analytics-E2E weiterhin bestanden.
- Nicht verifiziert: mit echten eigenen Vorlagen der Nutzerin/des Nutzers (nur fiktive Muster getestet); Anrede ohne Geschlechtsangabe („Guten Tag …“) – gewünschte Form selbst wählen.

### Phase 7 – Analytics, Kosten, Portfolio, EN-UI, Bewerbungsmappe
- Analytics (`analytics.rs`, Migration 0009): Funnel, Quoten, Prozesszeiten (Ø/Median/n), Branchen, Positionen (ohne Genderzusätze gruppiert), Quellen, Matching-Bänder, Skill-Gaps, Automatisierungsgrad, Kosten – je Zeitraum in Rust berechnet. Jeder Wert trägt seine Herkunft (gemessen/manuell/berechnet/simuliert).
- Business Impact: aktive Zeit je Bereich (nur sichtbares, fokussiertes Fenster mit Eingabe in der letzten Minute; abschaltbar, löschbar); Referenzzeiten je Einheit trägt die Nutzerin/der Nutzer selbst ein – ohne Referenz keine Ersparnis. Nutzen × Stundensatz, Betriebskosten, Kosten je Bewerbung.
- Kosten: je Monat/Agent/Modell aus `ai_jobs`; Budget-Anzeige nutzt jetzt die gemessene Monatsausgabe. Dashboard zeigt gemessene Kosten, Workflows, Automatisierungsgrad und Zeitersparnis statt Phasenhinweisen.
- Demo-Modus: getrennte `careeros-demo.db`, Umschalten zur Laufzeit (Verbindungstausch, kein Neustart), fiktive Daten mit „(Demo)“, eigene PDF-Ablage; Netzabrufe, IMAP/SMTP, Google, Recherche und Browser-Sidecar gesperrt. Projektpräsentation (9 Abschnitte, Live-Werte, echtes Workflow-Diagramm aus den Vorlagen).
- EN-Oberfläche: `t()` mit deutschem Text als Schlüssel, Fallback Deutsch; übersetzte Bereiche werden in den Einstellungen genannt; Datums-/Zahlenformate folgen der Sprache. Test prüft Vollständigkeit und Platzhalter.
- Agent Cover Letter: Fakten F1…/Recherche R1… mit Verweisen; Sätze mit unbelegten Zahlen oder Begriffen nicht erfüllter Anforderungen werden entfernt und angezeigt. Panel im Document Studio (Einfügen nur per Klick), Workflow-Knoten `agent.cover_letter` freigeschaltet.
- Bewerbungsmappe (Nutzerwunsch, Migration 0010, `bundle.rs`): PDF-Anlagen (≤ 20 MB, keine passwortgeschützten, Parser-Fehler abgefangen) und Mappen aus Dokumenten + Anlagen; Vorschlag Anschreiben → Lebenslauf (sonst Master) → Zeugnisse; Zusammenfügen mit `lopdf` inkl. Lesezeichen je Teil und geerbter Seitenressourcen; Warnung bei nach der Kompilierung geänderten Dokumenten; Vorschau (PDF.js) und Export per Speichern-Dialog.
- Behoben (durch Tests gefunden): Demo-Datenbank ohne Workflow-Vorlagen; Matching wertete ein einzelnes Wort („Data“) in einem Zertifikat als Beleg für „Azure Data Factory“; Reiter der Bewerbungsdetails liefen über den Rand („Verlauf“ unerreichbar); Vorschau-E2E nutzte das alte Terminformular.
- Tests: `cargo test` 131/131 (+2 zuschaltbar) · Clippy sauber · Vitest 54/54 · Typecheck/Build OK (Analytics 6,6 kB gz, Präsentation 5,4 kB gz) · `e2e/desktop-analytics.mjs` 52/52; alle übrigen Desktop-E2E (Haupttest, Dokumente, Discovery, KI, Inbox, GMX, Portale, Workflows, Interview) und die Browser-Tests (Vorschau, Document Studio) bestanden.
- Nicht verifiziert: Anschreiben-Agent mit echtem Ollama (Qualität), Zeitmessung im Dauerbetrieb unter Windows, PDF-Zusammenfügen mit realen Zeugnis-Scans und PDF/A-Dateien aus Fremdsoftware (nur selbst erzeugte PDFs getestet), Speichern-Dialog unter Windows.
- Verschoben auf Phase 8: Agenten Quality Assurance und Analytics, vollständige EN-Übersetzung.

### Phase 6 – Interview Center
- V1 Recherche (`interview/research.rs`): eigene Website (robots.txt, ≤ 8 Seiten, 1,2 s Pause), Wikipedia (nur Firmenname, Begriffsklärungen übersprungen), eigene Quellen; gespeichert werden nur wörtliche Sätze mit Quellenverweis und Abrufdatum, Abschnitte per Stichwort. Optional Agent „Research“: Punkte ohne gültige/passende Belege oder mit neuen Zahlen werden entfernt.
- V2 (`questions.rs`): Fragen fachlich/persönlich/situativ/Motivation/Rückfragen aus Muss-/Kann-Anforderungen, Lücken des Matching-Berichts, Profil und Recherche; STAR-Vorschläge wörtlich aus Profilerfahrungen; Neuerzeugung behält bearbeitete/geübte Fragen. Selbstpräsentation DE/EN und Motivation als Entwurf mit `[Platzhalter: …]`, Sprechzeit geschätzt (130 Wörter/Min.).
- V3 Simulator (`coach.rs`): Ablauf Einstieg → Kategorien im Wechsel → Rückfragen, höchstens eine Nachfrage je Frage; Analyse als „Heuristik (regelbasiert)“ (STAR, Länge, Zahlen, ich/wir, Füllwörter, Schlüsselwörter), optional Agent „Interview Coach“ (Aussagen mit fremden Zahlen verworfen); Abschluss mit Stärken/Verbesserungen, Fragen als geübt markiert.
- V4 (`speech.rs`, `audio.ts`): Aufnahme → 16-kHz-Mono-WAV → whisper.cpp (`tools/whisper`, Modelle `models/whisper`), nur bei freiem RAM und ohne laufende KI, feste Argumente, Timeout, Temp-Datei gelöscht; ohne whisper deaktiviert mit Hinweis.
- Workflow-Knoten Recherche/Interviewfragen/Selbstpräsentation ausführbar (Vorlage „Interviewvorbereitung“ vollständig); nur noch 1 von 30 Knoten gesperrt (KI-Anschreiben, Phase 7). Einstieg über Navigation oder „Interview vorbereiten“ in der Bewerbung.
- Behoben (durch Tests gefunden): Wikipedia wählte Begriffsklärungsseiten; Bindestrich-Wörter verhinderten Schlüsselwort-Treffer; persönliche Fragen standen zu früh im Ablauf.
- Tests: `cargo test` 121/121 (+2 zuschaltbar) · Clippy sauber · Vitest 51/51 · Typecheck/Build OK (Interview Center lazy, 12,9 kB gz) · `e2e/desktop-interview.mjs` 40/40 gegen Recherche-Attrappe; alle übrigen Desktop-E2E (Haupttest, Dokumente, Discovery, KI, Inbox, GMX, Portale, Workflows) weiterhin bestanden.
- Nicht verifiziert: echte Unternehmensseiten und Wikipedia (kein Netz im Container), whisper.cpp und Mikrofon unter Windows (Transkription nur mit Ersatzprogramm getestet), Agenten mit echtem Ollama.

### Phase 5 – Workflow Center
- Engine in Rust: Ereignis-Outbox per SQLite-Trigger, Zeitpläne (verpasste Läufe am selben Tag nachgeholt), persistente Läufe mit Graph-Momentaufnahme, Wiederaufnahme nach Neustart, Abbruch, Freigabe-Knoten, KI-Knoten über die bestehende Warteschlange, „bei Fehler fortfahren“.
- Schutz: azyklische Graphen, Kettentiefe ≤ 3, keine Selbstauslösung, Ratenlimit, Dedup je Ereignis, transaktionale Effekte; E-Mails nur als Entwurf, Status über `move_to`.
- 30 Knotentypen (W2/W3), davon 4 gesperrt bis Phase 6/7; 4 Vorlagen (W4), standardmäßig aus. UI: Liste, React-Flow-Editor (Palette, Drag-and-drop, Zweige, Inspektor, Live-Validierung), Monitor (Schritte, Modell, Laufzeit, Kosten, Zwischenergebnisse, Effekte), Freigaben, Daily Briefing, Navigationshinweis.
- Behoben (durch Tests gefunden): KI-Fehlstatus hieß `error`, nicht `failed` (Lauf wäre hängen geblieben); Pflichtfelder mit Vorgabe galten als fehlend; Prüfhinweise im Editor nur ohne Auswahl sichtbar.
- Tests: `cargo test` 107/107 (+2 zuschaltbar, davon 16 Workflow) · Clippy sauber · Vitest 46/46 · Typecheck/Build OK (Editor lazy, 84 kB gz) · `e2e/desktop-workflows.mjs` 24/24; alle übrigen Desktop-E2E (Haupttest, Dokumente, Discovery, KI, Inbox, GMX, Portale) weiterhin bestanden.
- Nicht verifiziert: KI-Knoten mit echtem Ollama (nur Warteschlangen-Zustände nachgestellt); Zeitplan über Tage im Dauerbetrieb.

### GMX / WEB.DE (Nutzerwunsch: Hauptkonto GMX)
- Eigener IMAP-/SMTP-Client (rustls): nur feste Anbieter-Vorgaben, IMAP schreibgeschützt (`EXAMINE`, `BODY.PEEK`), eingeschränkte Suche wie Gmail, Job-Alerts übersprungen, inkrementell per UID; Versand freigegebener Entwürfe per SMTP (STARTTLS-Pflicht) über das Konto der beantworteten E-Mail; Passwort nur im Schlüsselspeicher.
- Migration 0006 baut `mail_accounts`/`emails` neu (CHECK-Constraints); Migrationslauf dafür FK-sicher gemacht (Test: Verweise bleiben erhalten). Google-Abfragen auf `provider = 'google'` eingeschränkt.
- Tests: `cargo test` 91/91 (+2 zuschaltbar) · Clippy sauber · Vitest 40/40 · Typecheck/Build OK · `e2e/desktop-gmx.mjs` gegen IMAP/SMTP-Attrappe 29/29, 2 Läufe stabil · `desktop-inbox.mjs` (Google) weiterhin 31/31.
- Nicht verifiziert: echte GMX-Server (Hosts laut Anbieter-Hilfe, TLS, Anwendungspasswort, Suchverhalten) – im Container kein Zugriff.

### Portalsuche (Opt-in, Nutzerentscheidung)
- StepStone, Indeed, LinkedIn: öffentliche Ergebnisliste über den Sidecar, Parser in Rust (DOM, eingebettete Daten, JSON-LD, Link-Fallback), Einwilligung mit Risikohinweis, ≤ 2 Seiten je Portal/Lauf, 10–20 s Abstand, Cache, Sperre ⇒ 24 h Pause, keine Umgehung.
- Tests: `cargo test` 86/86 (+2 zuschaltbar) · Clippy sauber · Vitest 40/40 · Build OK · `e2e/desktop-portals.mjs` mit echtem Chromium gegen Portal-Attrappe 21/21, 3 Läufe stabil; `desktop-discovery.mjs` weiterhin bestanden.
- Behoben: Deadlock in `discovery_sources` (DB-Sperre doppelt angefordert) – vom E2E gefunden; veralteter Hinweis im Bewerbungsformular.
- Nicht verifiziert: echte Portalseiten (Struktur, Sperrverhalten) – im Container kein Zugriff; Parser können bei Layoutänderungen ausfallen (wird als Fehler gemeldet).

### Phase 4 – Inbox & Kalender
- Optionale Google-Anbindung: Desktop-OAuth (PKCE S256, Loopback, 5 min, abbrechbar), eigener Client des Nutzers, Tokens/Secret im OS-Schlüsselspeicher, Refresh, Widerruf beim Trennen, Host-Allowlist.
- Inbox: Einfügen/.eml-Import ohne Konto, Gmail-Abruf mit eingeschränkter Suche (keine Job-Alerts – Nutzerentscheidung), MIME-Parser, regelbasierte Klassifikation DE/EN mit Begründung,
  Zuordnung (Kontakt/Domain/Firma, mehrdeutig = offen), Statusvorschläge, Auto-Status nur per Regel (≥ 80 %, eindeutig, Historie), Terminerkennung, Sync-Historie, Zähler in der Navigation.
- Antworten: regelbasierte Vorlagen (Zusagen, anderer Termin, Antworten, Danke/Feedback, Absagen, Nachfassen), optional KI-Überarbeitung (Agent „E-Mail-Assistent“, Vorschlag),
  Freigabe mit Häkchen, Platzhaltersperre, Versand über Gmail nur freigegeben (im Backend geprüft) oder „Im Mailprogramm öffnen“ (mailto).
- Kalender: Monat/Woche/Tag/Liste, Termine/Aufgaben/Fristen, Vorbereitungsblöcke, Konfliktprüfung, ICS-Import/-Export, Google-Abgleich (eigene hochladen, fremde schreibgeschützt), In-App-Erinnerungen;
  Hintergrundabgleich nur bei sichtbarem Fenster. Reiter „E-Mails“ in der Bewerbung; manueller Job-Alert-Import standardmäßig ausgeblendet (Einstellung).
- Tests: `cargo test` 79/79 (+2 zuschaltbar: Modellqualität, echter Schlüsselspeicher) · Clippy sauber · Vitest 40/40 · Typecheck/Build OK (Inbox/Kalender lazy) ·
  Desktop-E2E `e2e/desktop-inbox.mjs` gegen Google-Attrappe 31/31 Prüfungen, 2 Läufe stabil; `desktop-discovery.mjs` und `desktop-ai.mjs` weiterhin bestanden.
- Behoben: Zeitspannen „14 - 15 Uhr“ wurden nicht als Uhrzeit erkannt; veraltete Hinweise „folgt in Phase 3“ (Dashboard, Job Discovery).
- Nicht verifiziert: echtes Google-Konto (Zustimmung, Token-Ablauf „Testing“ nach 7 Tagen laut Doku), Windows-Anmeldeinformationsspeicher (im Container nicht verfügbar), `mailto:` unter Windows.

### Phase 3 – KI, Matching, Ressourcen
- Ollama-Provider (Loopback, Streaming, JSON-Schema-Ausgabe, Token/Laufzeit gemessen), Modellwahl (Standard `qwen2.5:1.5b`, falls installiert), Eco/Balanced/Performance (Standard Balanced).
- Persistente KI-Warteschlange mit einem Worker: Priorität, Pause, Abbruch während des Streamings, Retries, Schema-Reparatur, Cache, RAM-Schwelle je Modus, Wiederaufnahme nach Neustart.
- Agenten Job Analyst, Profile Matching, Dokument-Assistent (D12), Lebenslauf-Import (P2); Belegprüfung entfernt unbelegte Angaben, neue Zahlen werden markiert.
- Regelbasiertes Matching (P4–P7) mit editierbaren Gewichten, Kompetenzmatrix, Keywords, Lücken, Vorschlägen; KI-Einschätzung je Anforderung; Hybrid 60/40; `match_score` der Bewerbung wird aktualisiert.
- UI: Matching-Reiter, Job Analyst, KI-Panel im Editor (Wortdiff, Übernehmen/Verwerfen/Neu, Strg+Z), Lebenslauf-Import mit Vorschau, KI-Warteschlange im Workflow Center, KI-Einstellungen + Gewichte, KI-Status in der Kopfzeile.
- Tests: `cargo test` 54/54 (+1 zuschaltbarer Qualitätstest) · Clippy sauber · Vitest 35/35 · Build OK · Desktop-E2E `e2e/desktop-ai.mjs` mit Mock-Ollama bestanden (2 Läufe stabil); `desktop-discovery.mjs` weiterhin bestanden.
- Nicht verifiziert: Antwortqualität echter Modelle (DE/EN) – kein Ollama/Modell im Container; RAM-Verhalten mit geladenem Modell unter Windows.

### Job Discovery + Suchmonitor
- Source-Adapter mit Zulässigkeit je Quelle: automatisch BA-Jobsuche-API, ATS (Greenhouse, Lever, Personio, SmartRecruiters), Karriereseiten (schema.org JobPosting, robots.txt), RSS/Atom;
  Indeed/StepStone/LinkedIn/XING/stellenanzeigen.de nur über Job-Alert-E-Mails, Indeed-MCP-Export, URL/Text oder assistierten Browsermodus.
- Indeed-MCP geprüft: in Claude Code nutzbar (DE-Suche, Markdown-Ausgabe); Doku nicht erreichbar, Auth/AGB für die eigenständige App ungeprüft → nur Import.
- Pipeline: Normalisierung, quellenübergreifende Dubletten (vollständigere Fassung kanonisch), bekannte/abgelaufene/bereits beworbene Stellen, Vorfilter, erklärbarer Score + Skill-Lücken.
- Suchprofile (DE/EN-Titel aus Master-Profil), Watchlist, Feed (Favoriten, Ausblenden, Filter), Übernahme als Bewerbungsentwurf + Dokumente aus Master; Zeitplan (nur bei offener App), Benachrichtigungen in der App.
- Playwright-Sidecar (optional, Node + `playwright-core`, Edge/Chrome, ein Browser, Leerlauf-Ende); Workflow Center mit Suchmonitor (Fortschritt, Quellenstatus, Historie, Abbruch).
- Tests: `cargo test` 42/42 (+ Sidecar-Test mit echtem Chromium) · Clippy sauber · Vitest 30/30 · Build OK · Desktop-E2E `e2e/desktop-discovery.mjs` bestanden
  (3 Importwege, Dublette „auch Indeed“, Score-Erklärung, Übernahme → Bewerbung mit Historie `import`, Suchlauf-Fehler in Historie) · Browser-Vorschau ohne Konsolenfehler.
- Nicht verifiziert: echte Abrufe (Netzwerk im Container gesperrt; Parser nur mit Fixtures nach dokumentierten Formaten), assistierter Modus mit Edge unter Windows, native OS-Benachrichtigungen (nur In-App).

### Phase 2 – Document Studio
- Visueller A4-Editor (Tiptap) mit Toolbar, Stationen, Abschnittsoperationen, Tabellen, Bildern, Foto, Suchen/Ersetzen, Zoom, Seitenaufteilung.
- Deterministischer LaTeX-Generator + Parser (Round-Trip stabil, unbekannte Makros bleiben erhalten), 2 eingebaute Vorlagen, Vorlagenimport mit Mapping.
- Rust-Kompilierung (pdf/xe/lualatex, ein Prozess, Timeout/Abbruch, Shell-Escape aus), PDF.js-Vorschau, CodeMirror-Source-Modus, ZIP-Projekte.
- Versionen mit Diff/Restore, Export PDF/LaTeX(ZIP) mit Dateinamenschema, Dokumente je Bewerbung.
- Tests: `cargo test` 24/24 · Vitest 26/26 (u. a. echte pdflatex-Kompilierung beider Vorlagen) · Browser-E2E `e2e/documents-ui.cjs` ·
  Desktop-E2E `e2e/desktop-documents.mjs`: echte App kompiliert mit pdflatex, PDF.js rendert unter CSP (Textebene vorhanden), SQLite `last_compile_ok=1`, Temp-Verzeichnis leer.
- Behoben: letzte Änderung ging beim schnellen Verlassen verloren (Auto-Save wird jetzt beim Schließen geschrieben); Menüs nahmen dem Editor den Fokus.
- Nicht verifiziert: MiKTeX unter Windows; nativer Datei-Dialog (Export/Import) nur manuell testbar; Doppelklick PDF → Editor nicht automatisiert getestet.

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
1. Installer unter Windows testen (Installer als Artefakt aus Workflow *Windows build*, läuft bei jedem Push auf `claude/`-Zweige).
2. `design-reference.png` und eigene LaTeX-Vorlagen ins Repository legen.
3. Job-Quellen in echter Umgebung prüfen (BA-API, ein ATS, ein Feed).
4. Ollama + `qwen2.5:1.5b` installieren und `cargo test quality_real_model -- --ignored --nocapture` ausführen (Qualität DE/EN messen).
5. Google-Client anlegen (README) und Verbindung mit echtem Konto testen; unter Windows `cargo test keyring_roundtrip_real -- --ignored`.
6. GMX-Konto verbinden (README: „POP3/IMAP Abruf“ erlauben, ggf. Anwendungspasswort) und ersten Abruf/Versand mit echtem Konto prüfen.
7. Installer unter Windows 10/11 installieren, Update über 0.9.0 und Deinstallation prüfen; danach Tag `v0.9.0` setzen (Release-Entwurf).
8. Eigene Vorlagen in der App: Lebenslauf- und Anschreiben-`.tex` über „LaTeX-Datei / Projekt“ importieren, Foto hochladen, freigeben, dann bei einer Bewerbung „Aus Muster erstellen & anpassen“.

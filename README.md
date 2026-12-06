# CAREER OS

Persönliches, local-first KI-Karriere-Betriebssystem für Windows: Bewerbungsmanagement (Kanban), Master-Profil, Dashboard,
Document Studio (WYSIWYG → LaTeX → PDF), Job Discovery, Profil-Matching und lokale KI-Agenten, Inbox und Kalender mit optionaler Gmail-/GMX-/Google-Kalender-Anbindung, ein grafisches Workflow Center, ein Interview Center, Analytics mit Business Impact, Bewerbungsmappe als PDF sowie Demo-Modus und Projektpräsentation.

> **Stand:** Version 0.9.0, Phasen 0–9 umgesetzt (siehe `PROGRESS.md`, Änderungen in `CHANGELOG.md`). Unter Windows noch nicht auf einem echten Rechner installiert getestet.

## Funktionen (aktueller Stand)
**Standard ist der schlanke Modus** (Einstellungen → Funktionsumfang): Dashboard, Bewerbungen, Bewerbungsmappen, Analytics, Einstellungen. Alle übrigen Module bleiben über „Alle Module“ erreichbar.
- **Excel übernehmen:** Bewerbungsübersicht (.xlsx) einlesen, Blätter (Reiter) wählbar – Spalten über die Überschriften (Stelle, Unternehmen, Ort, Bewerbungsdatum, Telefonisches Erstgespräch, Ansprechpartner, Portal, Gehaltsangabe, Datum Vorstellungsgespräch, Weitere Infos, Status), Status aus Statustext und Zeilenfarbe (rot = Absage, lila = Gespräch). Vorschau vor der Übernahme, Statushistorie mit Datum aus der Datei, erneutes Einlesen ohne Dubletten. Die Datei wird nur gelesen.
- **Schnellbearbeitung:** Bewerbungen der Reihe nach durchgehen; Status per Taste (O offen, T Telefonat, G Gespräch, A Absage) oder Klick, Mehrfachauswahl mit Leertaste, Filter nach Alter, eigenes Datum für den Wechsel (z. B. Tag der Einladung), Rückgängig (Strg+Z). Im Verlauf jeder Bewerbung ist das Datum jedes Schritts änderbar.
- **Bewerbungsmappe mit eigenen PDFs:** fertiges Anschreiben und Lebenslauf (z. B. mit Claude erstellt) als PDF hochladen; der Vorschlag ordnet Anschreiben → Lebenslauf → Zeugnisse.
- **Applications:** Kanban (Entwurf → … → Zusage/Absage/Zurückgezogen) mit Drag-and-drop (Maus und Tastatur), Listenansicht,
  Suche, Filter, Sortierung, Archiv, Detailansicht mit Stellenanzeige, Aufgaben, Terminen, Notizen und Statusverlauf.
- **Dashboard:** Funnel, Einladungs-/Angebotsquote, Ø Rückmeldezeit, Wochenverlauf, Termine, Aufgaben, gemessene KI-Kosten, Workflows, Automatisierungsgrad und Zeitersparnis – ausschließlich aus eigenen Daten berechnet.
- **Document Studio:** Lebenslauf/Anschreiben visuell bearbeiten, lokal mit LaTeX kompilieren; KI-Anschreiben-Entwurf aus belegten Profilangaben (unbelegte Sätze werden entfernt); **Bewerbungsmappe:** Anschreiben, Lebenslauf und Zeugnisse (PDF) in beliebiger Reihenfolge zu einer PDF mit Lesezeichen zusammenfügen. **An Anzeige anpassen:** Master-Lebenslauf und -Anschreiben dienen als Muster; Platzhalter wie `{{Firma}}`, `{{Position}}`, `{{Ansprechpartner}}`, `{{Anrede}}` werden je Bewerbung gefüllt, Stichpunkte und Kenntnisse nach der Anzeige geordnet – ohne erfundene Inhalte. **Eigene LaTeX-Muster:** „LaTeX-Datei / Projekt (.tex, ZIP)“ importiert eine frühere Bewerbung als Master (Art wird erkannt, Foto per „Bild hochladen“ oder im ZIP). Beim Anschreiben (auch KOMA `scrlttr2`) werden Datum, Betreff, Empfänger, Anrede („Liebes …-Team,“) und der Firmenname der Musterbewerbung umgestellt; stellenbezogene Absätze schreibt der KI-Anschreiben-Entwurf (Reiter „KI“, Du-/Sie-Form und Stil wie im eigenen Brief) – „Brieftext ersetzen“ tauscht nur den Text zwischen Anrede und Grußformel.
- **Analytics:** verschickt / Einladungen / Absagen / offen, Monatsverlauf nach Versandmonat, Funnel, Quoten, Prozesszeiten, Branchen, Positionen, Quellen, Matching-Bänder, Skill-Gaps, Automatisierung; Business Impact (eigene Referenzzeiten vs. gemessene aktive Zeit, Stundensatz, Betriebskosten); Kosten je Monat/Agent/Modell. Jeder Wert ist als gemessen, manuell, berechnet oder simuliert gekennzeichnet.
- **Portfolio:** Demo-Modus mit fiktiven Daten in eigener Datenbank (externe Aktionen gesperrt) und interaktive Projektpräsentation.
- **My Profile:** Personendaten, Ausbildung, Berufserfahrung mit Experience Library, Projekte, Zertifikate, Skills, Sprachen; Lebenslauf-Import (PDF/DOCX/TEX/TXT, mit lokaler KI, Vorschau vor Übernahme).
- **Matching:** regelbasierte Kompetenzmatrix je Bewerbung (ohne KI), editierbare Gewichte, optional KI-Einschätzung mit Belegprüfung (Hybrid 60/40) – kein „ATS-Score“.
- **Lokale KI (optional, 0 €):** Ollama mit sequenzieller Warteschlange (Workflow Center), Job Analyst, Dokument-Assistent im Editor als annehm-/verwerfbare Vorschläge, Modi Eco/Balanced/Performance.
- **Portalsuche (Opt-in):** liest auf Wunsch öffentliche Ergebnislisten von StepStone, Indeed und LinkedIn (ohne Login, gedrosselt, Pause bei Sperre). Verstößt gegen deren Nutzungsbedingungen – standardmäßig aus, Aktivierung nur mit Risikobestätigung; benötigt die Browser-Einrichtung (Node.js + playwright-core).
- **Inbox:** E-Mails einfügen/.eml importieren oder (optional) aus Gmail bzw. GMX/WEB.DE abrufen; regelbasierte Klassifikation mit Begründung, Zuordnung zur Bewerbung, Statusvorschläge (automatisch nur per Regel), erkannte Termine, Antwortentwürfe mit Freigabe vor dem Versand, Sync-Verlauf.
- **Calendar:** Monat/Woche/Tag/Liste mit Interviews, Fristen, Aufgaben, Vorbereitungszeiten, Konfliktprüfung, Erinnerungen, ICS-Import/-Export, optional Google-Kalender-Abgleich.
- **Interview Center:** quellenbasierte Unternehmensrecherche (nur Zitate mit Link und Datum), Fragen mit STAR-Antworten, Selbstpräsentation DE/EN mit Sprechzeit, Motivation, Rückfragen, Simulator DE/EN mit Nachfragen und regelbasierter Auswertung; optional lokale Sprachaufnahme (whisper.cpp) und KI-Coach.
- **Workflow Center:** grafischer Editor (Auslöser, KI-Agenten, Bedingungen, Freigaben, Integrationen, Aktionen), vier Vorlagen (Bewerbung vorbereiten, E-Mail → Antwortentwurf, Interviewvorbereitung, Daily Briefing), Lauf-Monitoring mit Schritten/Zwischenergebnissen, Freigaben; läuft lokal und nur bei geöffneter App, versendet nichts selbst.
- **Settings:** Dark/Light, Schriftgröße, Sprache Deutsch/Englisch (gesamte Oberfläche; Dokumente, E-Mails, KI-Ergebnisse und Meldungen des App-Kerns behalten ihre Sprache), Demo-Modus, Systemprüfung (SQLite, RAM, Speicher, Ollama, Modell, LaTeX), Datenbank-Backup, „Über CAREER OS“ (Version, lokales Fehlerprotokoll, Sicherungen).
- **Shell:** Ressourcenmonitor (RAM/CPU/App/DB/Speicher), KI-Verbindungsstatus, Benachrichtigungen (fällige Aufgaben, Termine, Fristen).

## Installation (Windows)
1. Installer `CAREER OS_x.y.z_x64-setup.exe` ausführen (Installation ohne Adminrechte, Startmenü-Eintrag und Desktop-Verknüpfung).
2. **SmartScreen:** Der Installer ist nicht code-signiert. Windows zeigt daher „Der Computer wurde durch Windows geschützt“ →
   *Weitere Informationen* → *Trotzdem ausführen*. Prüfe vorher, dass die Datei aus deinem eigenen Build stammt.
3. Daten liegen in `%APPDATA%\de.careeros.app\` und bleiben bei Updates erhalten. Beim Deinstallieren werden sie nur gelöscht,
   wenn die entsprechende Option angehakt wird.
4. **Prüfsumme** (Release-Downloads): `Get-FileHash '.\CAREER OS_0.9.0_x64-setup.exe'` in PowerShell muss mit `SHA256SUMS.txt` übereinstimmen.

**Updates:** neuen Installer über die alte Version installieren. Vor einer Änderung des Datenbankschemas legt die App automatisch
`backups\careeros-vor-update-v…-….db` an (die drei neuesten bleiben). **Probleme:** Startet die App nicht, zeigt sie den Grund und den
Datenordner an; Details stehen in `logs\career-os.log` (nur lokal) bzw. unter *Settings → Über CAREER OS*. Die App läuft nur einmal –
ein zweiter Start holt das vorhandene Fenster nach vorn.

Optionale Komponenten (die App startet ohne sie):
- **Ollama** (lokale KI): https://ollama.com/download, danach `ollama pull qwen2.5:1.5b` – ohne Ollama bleiben Matching (regelbasiert) und alle Kernfunktionen nutzbar
- **MiKTeX** (PDF-Export ab Phase 2): https://miktex.org/download
- **whisper.cpp** (Spracheingabe im Interview-Simulator): `whisper-cli.exe` nach `%APPDATA%\de.careeros.app\tools\whisper\` (oder in den PATH), ein Modell `ggml-base.bin`/`ggml-small.bin`/`ggml-tiny.bin` nach `…\models\whisper\` – ohne whisper bleibt die Texteingabe

## Gmail & Google Kalender verbinden (optional, kostenlos)
Ohne Konto funktioniert alles lokal (E-Mails einfügen/.eml, Termine lokal, ICS, Antworten über „Im Mailprogramm öffnen“).
1. [Google Cloud Console](https://console.cloud.google.com/): Projekt anlegen, **Gmail API** und **Google Calendar API** aktivieren.
2. OAuth-Zustimmungsbildschirm: „Extern“, eigene Adresse als Testnutzer eintragen.
3. Anmeldedaten → OAuth-Client-ID → Typ **Desktop-App**; Client-ID und -Secret in *Settings → Integrationen* eintragen
   (gespeichert im Windows-Anmeldeinformationsspeicher, nicht in der Datenbank).
4. „Mit Google verbinden“ → Anmeldung im Browser, Rückleitung an `127.0.0.1`.

Berechtigungen: `gmail.readonly` (nur bewerbungsbezogene Suche, keine Job-Alerts, max. 200 je Abruf), `gmail.send` (nur freigegebene Entwürfe),
`calendar.events` (eigene Termine hochladen, fremde 60 Tage schreibgeschützt). Grenzen: Im Modus „Testing“ läuft der Zugriff laut Google nach
7 Tagen ab (dann neu verbinden); Anhänge werden nicht heruntergeladen. **Bei geschlossener App** findet kein Abruf und keine Erinnerung statt –
Termine im Google Kalender erinnern weiter über Google. Trennen widerruft den Zugriff und entfernt die Google-Kopien fremder Termine; lokale Daten bleiben.

## GMX / WEB.DE verbinden (optional, kostenlos)
1. Im Webmail: Einstellungen → **POP3/IMAP Abruf** → Zugriff über externe Programme erlauben.
2. Mit Zwei-Faktor-Anmeldung ein **Anwendungspasswort** erstellen.
3. *Settings → E-Mail-Konto: GMX / WEB.DE*: Adresse und Passwort eintragen → „Verbinden & prüfen“ (Passwort im Windows-Anmeldeinformationsspeicher).

Abruf per IMAP nur lesend (nichts wird als gelesen markiert, verschoben oder gelöscht), gleiche eingeschränkte Suche wie bei Gmail, keine Job-Alerts;
Versand freigegebener Antworten per SMTP (STARTTLS). Kein Kalenderzugriff. Gegen die echten GMX-Server noch nicht live geprüft.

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

Alternativ baut der GitHub-Workflow **Windows build** bei jedem Push auf einen `claude/`-Zweig (oder manuell unter *Actions*) die Installer als Artefakt `career-os-windows`.
**Release:** Version in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` und `CHANGELOG.md` anheben (ein Test prüft den Gleichstand), dann Tag `vX.Y.Z` pushen → Installer + `SHA256SUMS.txt` als Release-Entwurf.

`npm run dev` startet nur die Browser-Vorschau mit localStorage-Daten (Entwicklung/UI-Tests, gelb markiert).

## Dokumentation
`SPEC.md` Spezifikation · `ARCHITECTURE.md` Architektur · `IMPLEMENTATION_PLAN.md` Plan · `PROGRESS.md` Fortschritt ·
`TESTING.md` Tests · `SECURITY.md` Sicherheit · `CLAUDE.md` Entwicklungsregeln

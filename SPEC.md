# CAREER OS – Projektspezifikation

Persönliches, local-first KI-Karriere-Betriebssystem als installierbare Windows-Desktop-App.
Zweck: End-to-End-Automatisierung des eigenen Bewerbungsprozesses und Portfolio-Projekt
(Wirtschaftsingenieurwesen · Digitalisierung · Prozessoptimierung · KI).

Alle Punkte sind verbindliche Abnahmekriterien. IDs werden in `IMPLEMENTATION_PLAN.md` referenziert.

## 1 Rahmenbedingungen (R)

| ID | Anforderung |
|----|-------------|
| R1 | Zielhardware: Windows-Laptop, 8 GB RAM (Huawei MateBook 14) |
| R2 | Local-first; Kernfunktionen offline; persistente Speicherung |
| R3 | Keine verpflichtenden API-, Hosting- oder Cloud-Kosten |
| R4 | Installierbare EXE (optional MSI), Desktop-Verknüpfung, Startmenü, Deinstallation, Datenerhalt bei Updates |
| R5 | Keine dauerhaft laufenden unnötigen Server, kein Docker |
| R6 | Ressourcenschonend, modular, wartbar |
| R7 | Keine funktionslosen Platzhalter, keine vorgetäuschten Ergebnisse; nicht verifizierte Funktionen kennzeichnen |
| R8 | Kern startet ohne Ollama, MiKTeX und externe Konten |

Stack: Tauri 2, Rust, React, TypeScript, Vite, Tailwind CSS, shadcn/ui-Stil (Radix), Lucide, SQLite mit Migrationen,
Tiptap/ProseMirror, CodeMirror, PDF.js, MiKTeX, dnd-kit, Recharts, React Flow, Ollama, Gmail/Google Calendar (OAuth).

## 2 UI/UX (U)

- U1 Designreferenz `design-reference.png` (JobJam-Screenshot) für Navigation, Kanban, Karten, Filter, Abstände.
- U2 Premium Dark Mode, Apple-inspirierte Typografie, dezentes Glassmorphism, Bento-KPI-Grid, dezente Animationen; optional Light Mode.
- U3 Farben: Hintergrund `#080C16`, Navigation `#131925`, Spalten `#1B2432`, Karten `#111725`, Primär `#3478F6`, Text `#F1F5F9`, Sekundärtext `#94A3B8`, KI `#8B5CF6`. Radius 12–16 px. Keine fremden Logos.
- U4 Navigation: Dashboard · Applications · Job Discovery · My Profile · Document Studio · Inbox · Interview Center · Calendar · Workflow Center · Analytics · Settings.
- U5 Benachrichtigungen, KI-Verbindungsstatus, Ressourcenmonitor in der Shell.

## 3 Dashboard & Application Tracker (A)

- A1 Dashboard: Bewerbungszahlen, Funnel, Einladungs-/Angebotsquote, Rückmeldezeiten, Matching-Scores, Termine, Aufgaben, Zeitersparnis, Automatisierungsgrad, Workflow-Status, KI-Kosten.
- A2 Kanban: Entwurf → Beworben → Screening → Interview → Zweitgespräch → Angebot → Zusage / Absage / Zurückgezogen.
- A3 Drag-and-drop, persistente Statushistorie, Suche, Filter, Sortierung, Archivierung, Listenansicht.
- A4 Karte: Unternehmen, Stelle, Standort, Matching, Fortschritt, Datum, Termine, Dokumente, offene Aufgaben, Nachrichten.
- A5 Detailansicht: Stellenanzeige, Matching, Unternehmensinfos, Dokumente, Interviews, E-Mails, Aufgaben, Notizen, Verlauf.

## 4 Quick Apply & Job Discovery (J)

- J1 Import Stellenanzeige per URL, PDF, DOCX, TXT, E-Mail, Text.
- J2 Strukturierte Extraktion: Unternehmen, Stelle, Standort/Region, Aufgaben, Muss-/Kann-Anforderungen, Kompetenzen, Erfahrung, Sprache, Gehalt, Fristen, Ansprechpartner, Keywords.
- J3 Workflow: Anzeige → Analyse → Matching → Recherche → CV/Anschreiben → visuelle Bearbeitung → Freigabe → PDF → Tracking.
- J4 Job Discovery: Suchprofile (DE/EN-Titel aus Master-Profil, Regionen, Radius, Gehalt, Branche, Karrierestufe, Remote/Hybrid, Ausschlüsse, Quellen, Zeitplan), Watchlist, Feed mit Favoriten/Ausblenden, quellenübergreifende Dubletten, Erkennung bekannter/abgelaufener/bereits beworbener Stellen, Benachrichtigungen.
- J5 Modulare Source-Adapter mit Zulässigkeitsregel je Quelle: **automatisch** nur offizielle Schnittstellen (Jobsuche-API der Bundesagentur, ATS-APIs Greenhouse/Lever/Personio/SmartRecruiters), Feeds und Karriereseiten mit erlaubender robots.txt; **Import/assistiert** für Portale mit Automatisierungsverbot (Indeed, StepStone, LinkedIn, XING, stellenanzeigen.de): Job-Alert-E-Mails, MCP-Connector-Export, URL/Text, assistierter Browsermodus (Nutzer navigiert, App liest nur die geöffnete Seite). Keine Umgehung von Captchas, Zugriffsbeschränkungen oder Bot-Schutz; blockierte Abrufe werden gemeldet, nicht wiederholt.
- J5a (Nutzerentscheidung 2026-12-05, umgesetzt) Optionales automatisches Auslesen öffentlicher Suchergebnisse von StepStone/Indeed/LinkedIn ohne Login über den vorhandenen Browser-Sidecar: standardmäßig aus, ausdrücklicher Risikohinweis (AGB-Verstoß, Risiko trägt der Nutzer), gedrosselt, Abbruch bei Captcha/Sperre ohne Umgehung.
- J6 Niemals Versand ohne ausdrückliche Freigabe; keine automatische Bewerbung, keine Formularbefüllung, kein Dokumentenupload.
- J7 Pipeline: Extraktion (Titel, Unternehmen, Ort, Aufgaben, Anforderungen, Gehalt, Datum, Original-URL) → Normalisierung → Dedupe → regelbasierter Vorfilter → erklärbarer Score + Skill-Lücken (Profil-Matching mit optionaler KI für Bewerbungen, Phase 3) → Feed → Übernahme als Bewerbungsentwurf (+ Dokumente aus Master).
- J8 Ressourcen: sequenzielle Läufe, höchstens ein Browser (Playwright-Sidecar, optional, Leerlauf-Ende), Antwort-Cache, Höflichkeitspause, SQLite. Indeed-MCP: in Claude nutzbar, für eigenständige Apps Authentifizierung/Nutzungsbedingungen ungeprüft → nur Import, keine Abhängigkeit.

## 5 Master-Profil & Matching (P)

- P1 Profil: Personendaten, Ausbildung, Erfahrung, Projekte, Zertifikate, Skills, Sprachen, Interessen, Gehalt, Ziele.
- P2 Import bestehender PDF/DOCX/LaTeX-Lebensläufe.
- P3 Experience Library: Problem, Aufgabe, Vorgehen, Methoden, Technologien, Ergebnis, messbarer Nutzen.
- P4 Hybride Matching-Engine (Regeln + semantische KI); Regeln funktionieren ohne KI. Hybrid = 60 % Regeln + 40 % KI (KI-Teil aus Einzelbewertungen mit geprüften Belegen; Gesamturteil des Modells nur informativ).
- P5 Gewichtung (editierbar): Fachkompetenz 30 %, Erfahrung 25 %, Technik 20 %, Ausbildung 10 %, Soft Skills 10 %, Sonstiges 5 %.
- P6 Kompetenzmatrix, Skill-Gaps, Keywords, Pflichtanforderungen, Begründungen, Verbesserungsvorschläge.
- P7 Profil-Matching ≠ Dokumenten-Matching; keine erfundenen Qualifikationen; kein „echter ATS-Score“.

## 6 Document Studio – höchste Priorität (D)

- D1 WYSIWYG direkt auf DIN-A4-Seite (wie Word): anklicken, markieren, überschreiben, formatieren – ohne LaTeX.
- D2 Modi: Visual (Standard), Visual + PDF-Vorschau, LaTeX-Source, exakte PDF-Vorschau.
- D3 Überschriften, Absätze, Listen, Tabellen, Bilder, Links; Schrift/-größe, fett, kursiv, unterstrichen, Blocksatz; Ränder, Einzüge, Abstände, Seitenumbrüche; dynamische Seitenaufteilung; Undo/Redo, Auto-Save, Suchen/Ersetzen, Zoom; Stationen/Abschnitte hinzufügen/löschen/verschieben/duplizieren; Foto; Word-ähnliche Toolbar.
- D4 Strukturiertes Dokumentenmodell → deterministisch gültiges LaTeX; Bearbeitung ohne KI.
- D5 Import eigener LaTeX-Vorlagen mit Erhalt der Gestaltung; Mapping Komponente ↔ Template; unbekannte Makros nie stillschweigend entfernen; Source-Editor als Fallback.
- D6 Optional: Textbereiche im echten PDF anklickbar → Quelle aktualisieren → neu kompilieren (kein Overlay).
- D7 Echte lokale Kompilierung (MiKTeX; pdfLaTeX/XeLaTeX/LuaLaTeX); PDF.js zeigt exportiertes PDF.
- D8 Verzögerte Auto-/manuelle Kompilierung, Logs, Fehler, Timeout, Abbruch, letzte erfolgreiche Version, max. ein Compilerprozess.
- D9 CodeMirror-LaTeX: Highlighting, Datei-Explorer, Autovervollständigung, Split View, ZIP-Import.
- D10 Dokumenttypen (CV, Anschreiben, Motivationsschreiben, Projektprofile), Master-Vorlagen, Kopien je Bewerbung, Versionshistorie mit Diff/Restore, PDF- und LaTeX-Export, Dateinamen wie `Lebenslauf_Arvato_Samir_Ahmedin.pdf`.
- D11 Layout: DIN A4, LaTeX-Typografie, bündige Aufzählungen, Blocksatz, saubere Umbrüche, ATS-freundliche Textstruktur.
- D12 KI im Dokument (umformulieren, kürzen, übersetzen, korrigieren, stellenbezogen optimieren, Layout) als prüfbare Patches (annehmen/ablehnen); keine ungefragten Überschreibungen; keine erfundenen Erfahrungen.
- D13 Visuell ≈ PDF; Abweichungen kennzeichnen; kompiliertes PDF ist verbindlich.
- D14 Bewerbungsmappe (Nutzerwunsch): Anschreiben, Lebenslauf und PDF-Anlagen (Zeugnisse, Zertifikate) in frei wählbarer Reihenfolge zu einer PDF mit Lesezeichen zusammenfügen; Vorschlag je Bewerbung; nur kompilierte Dokumente; Export per Speichern-Dialog. ✅ Phase 7
- D15 Anpassung an die Anzeige (Nutzerwunsch): Master-Dokumente sind das Muster; Kopie je Bewerbung regelbasiert anpassen (Platzhalter, Datum, Reihenfolge von Stichpunkten/Kenntnissen, belegte Profil-Skills ergänzen), jede Änderung abwählbar, Version vorher; nichts Erfundenes, unbelegte Begriffe nur melden; auch als Workflow-Baustein. ✅ Phase 8

## 7 Inbox & Kalender (I)

- I1 Optionale Gmail/Google-Calendar-Integration per Desktop-OAuth (PKCE, Loopback), minimale Scopes.
- I2 Inbox: Erkennung/Zuordnung, Klassifikation (Einladung, Absage, Bestätigung, Rückfrage, Terminangebot), Anhänge, Antwortentwürfe, Follow-ups, Statusvorschläge bzw. Auto-Übernahme nur per aktivierter Regel, Sync-Historie, manuelle/automatische Synchronisierung, Versand nur nach Freigabe.
- I3 Kalender: Monat/Woche/Tag/Liste; Interviews, Fristen, Aufgaben, Erinnerungen, Vorbereitungszeiten; Terminerkennung aus E-Mails; Konfliktprüfung; lokaler Kalender; ICS-Import/-Export.
- I4 Manuelle Alternativen ohne Konto; OAuth-Einrichtung und Limits dokumentieren; Verhalten bei geschlossener App transparent.
- I5 (Nutzerentscheidung 2026-12-05) Job-Alert-E-Mails sind **kein** Weg der Stellensuche: die Gmail-Suche fragt keine Alerts ab, kein automatischer Alert-Import. Der manuelle Alert-Import bleibt erhalten, ist aber standardmäßig ausgeblendet (`discovery.show_alert_import`).
- I7 (Nutzerwunsch 2026-12-05, umgesetzt) GMX/WEB.DE als E-Mail-Konto über IMAP (nur lesend, gleiche eingeschränkte Suche, keine Job-Alerts) und SMTP (nur freigegebene Entwürfe); Anmeldung mit Konto- bzw. Anwendungspasswort (Passwort im OS-Schlüsselspeicher), feste Serververgaben, kein Kalender.
- I6 Statusänderung aus E-Mails automatisch nur bei aktivierter Regel, Erkennung ≥ 80 % und eindeutiger Zuordnung (≥ 0,8); sonst nur Vorschlag. Entwürfe: Entwurf → Freigabe (Häkchen) → Versand; jede Änderung hebt die Freigabe auf, Platzhalter `[…]` sperren die Freigabe.

## 8 Interview Center (V)

- V1 Quellenbasierte Unternehmensrecherche (Geschäftsmodell, Produkte, Branche, Werte, Strategie, Aktuelles) mit Quellenlinks und Datum; nichts erfinden.
- V2 Fragen (fachlich, persönlich, situativ), STAR-Antworten, Selbstpräsentation, Motivation, Rückfragen.
- V3 Interaktiver Simulator DE/EN mit Rückfragen, Analyse, Verbesserungen, Abschlussauswertung.
- V4 Optional lokale Sprachaufnahme/Transkription bei ausreichenden Ressourcen.
- Stand Phase 6: V1–V4 umgesetzt. Recherche speichert nur wörtliche Zitate mit Quelle/Abrufdatum (Website mit robots.txt, optional Wikipedia – nur der Firmenname wird übertragen –, eigene Quellen); Fragen, STAR-Vorschläge, Selbstpräsentation und Analyse sind regelbasiert („Heuristik“), KI (Research, Interview Coach) optional und gegen Belege geprüft; Transkription mit lokalem whisper.cpp, falls installiert.

## 9 Multi-Agenten-System (M)

- M1 Agenten: Job Analyst, Profile Matching, Research, CV Optimizer, Cover Letter, Document Layout, Quality Assurance, Email, Interview Coach, Scheduling, Analytics, Supervisor.
- Stand Phase 8: Quality Assurance (Lektorat mit wörtlichem Zitat je Hinweis, Regelprüfung ohne KI im Reiter „Prüfen“) und Analytics ausführbar; CV Optimizer/Document Layout/Scheduling/Supervisor sind durch Regeln (Anpassung an die Anzeige, Vorlagen, Termin-Konfliktprüfung, Workflow Center) abgedeckt.
- M2 Je Agent: Systemprompt, Aufgaben, Ein-/Ausgabeschema, Werkzeuge, begrenzte Berechtigungen, Ausführungshistorie.
- M3 Gemeinsames lokales Ollama-Modell; sequenzielle Inferenz als Standard; persistente Warteschlange mit Priorität, Pause, Fortsetzen, Abbruch; Timeouts, begrenzte Retries, Caching, Zwischenergebnisse; kleine Kontexte; Parallelität nur bei Ressourcen.
- M4 Provider-Abstraktion: Ollama, optional Gemini, Claude, OpenAI, externe Ollama-kompatible Server.
- M5 Modelle: qwen2.5:1.5b (optional 0.5b/3b nach Test); Erkennung, Verbindungsprüfung, Auswahl, Streaming, JSON-Schema-Validierung, Fehlerbehandlung.
- M6 Regeln statt KI, wo deterministisch möglich; echte Qualitätstests DE/EN; Grenzen kleiner Modelle dokumentieren.

## 10 Workflow Center (W)

- W1 Grafischer, ausführbarer Node-Editor (wie n8n): Trigger, Agenten, Bedingungen, Datenverarbeitung, Freigaben, Integrationen, Aktionen; Drag-and-drop, Zoom, Verbindungen, Validierung.
- W2 Trigger: neue Bewerbung, Stellenanzeige, E-Mail, Termin, Statusänderung, Zeitplan, manuell.
- W3 Aktionen: Analyse, Matching, Recherche, Dokumentengenerierung, QA, LaTeX-Kompilierung, E-Mail-Klassifizierung, Antwortentwurf, Statusänderung, Aufgabe, Termin, Bericht.
- W4 Vordefiniert: (1) Anzeige → … → Tracker, (2) E-Mail → Zuordnung → Klassifikation → Vorschlag → Entwurf → Prüfung, (3) Interviewtermin → Recherche → Fragen → Selbstpräsentation → Vorbereitung, (4) Daily Briefing.
- W6 Suchmonitor (umgesetzt mit Job Discovery): Quellenstatus, Fortschritt, Treffer, Fehler, Laufhistorie, Abbruch, Zeitpläne.
- W5 Monitoring (Status, Schritt, Agent, Modell, Laufzeit, Kosten, Logs, Zwischenergebnisse, Historie); persistente Ausführung, Wiederaufnahme nach Neustart, Fehlerbehandlung, Schutz vor Endlosschleifen und doppelten externen Aktionen.
- Stand Phase 7: W1–W5 umgesetzt, alle Knoten ausführbar (KI-Anschreiben seit Phase 7: Entwurf als KI-Ergebnis, Einfügen nur im Document Studio); visuelle Dokumente kompiliert weiterhin das Document Studio (PDF-Knoten nur für LaTeX-Dokumente).

## 11 Analytics & Business Impact (B)

- B1 Funnel, Erfolgsquoten, Rückmeldezeiten, Branchen, Stellen, Matching, Skill-Gaps, Prozesszeiten, automatisierte Aufgaben, Kosten.
- B2 Business Impact: Referenzzeiten (manuell) vs. gemessene Zeiten, Zeitersparnis h/%, Automatisierungsgrad, Nutzen × Stundensatz, Betriebskosten, Kosten je Bewerbung.
- B3 Gemessene, geschätzte und simulierte Werte unterscheiden; nichts erfinden.
- Stand Phase 7: B1–B3 umgesetzt. Zeitmessung = aktive Zeit je Bereich (sichtbar, fokussiert, Eingabe ≤ 60 s), abschaltbar; Referenzzeiten ohne Vorgabewerte (ohne Referenz keine Ersparnis). Analytics-Agent ✅ Phase 8: Textbericht nur aus Kennzahlen M1…, jede Aussage mit Verweis, unbelegte Zahlen entfernt.

## 12 Ressourcen & Kosten (K)

- K1 API-Budget Standard 0 €; Cloud-KI aus; keine kostenpflichtigen Fallbacks; Blockade nicht sicher kostenloser Aufrufe bei 0 €; externe Übermittlung nur nach Aktivierung.
- K2 Systemmonitor: RAM, CPU, App-Speicher, Modell, Warteschlange, Workflows, DB, Compiler, Speicherplatz.
- K3 Eco/Balanced/Performance (Standard Balanced); gemeinsame Ressourcensteuerung; Lazy Loading; begrenzte Caches; Temp-Bereinigung; Verzögerung bei RAM-Knappheit; UI bleibt bedienbar.
- K4 Anfragen, Laufzeiten, Tokens, geschätzte/tatsächliche Kosten, Restbudget anzeigen.
- Stand Phase 7: K1–K4 umgesetzt (Kosten je Monat/Agent/Modell aus den KI-Aufträgen gemessen; lokal 0 €).

## 13 Daten & Sicherheit (S)

- S1 SQLite für alle Domänenobjekte (Profile … Einstellungen); Migrationen, Indizes, Transaktionen, Validierung, Backups, Import/Export, Wiederherstellung.
- S2 Restriktive Tauri-Capabilities und CSP; Zugangsdaten im Windows Credential Manager; keine Schlüssel im Frontend/Repo.
- S3 Schutz vor SQL-Injection, XSS, SSRF, Path Traversal, ZIP-Slip/-Bomben, Prompt-Injection; externe Inhalte = unvertrauenswürdig.
- S4 Keine beliebigen Systembefehle durch Agenten/Frontend; LaTeX ohne Shell-Escape, isolierte Arbeitsverzeichnisse; keine Auto-Kompilierung unvertrauenswürdiger Projekte.
- S5 Keine ungefragte Übermittlung persönlicher Daten; Datenlöschung; sicherer Backup-Export; Restrisiken dokumentieren.

## 14 Portfolio-Modus & Einstellungen (O)

- O1 Demo-Modus mit fiktiven Daten, eigener DB, deaktivierten produktiven externen Aktionen.
- O2 Interaktive Projektpräsentation (Problem, Architektur, Workflow-/Agentendiagramme, Stack, Impact, Datenschutz, Ressourcen, Lessons Learned).
- O3 Einstellungen: DE/EN, Theme, Schriftgröße, Provider, Modell, Performance, Budget, Compiler, Vorlagen, Integrationen, Benachrichtigungen, Backups, Demo-Modus.
- Stand Phase 8: O1–O3 umgesetzt. EN-Oberfläche für alle Bereiche (≈ 2 000 Texte, je Bereich eine Datei unter `src/lib/i18n/en/`, kontextabhängige Übersetzungen über `tc()`). Deutsch bleiben Inhalte (Dokumente, E-Mails, KI-Ausgaben) und Meldungen/Bausteinnamen aus dem Rust-Kern (im UI mit `data-i18n="core"` markiert).

## 15 Installation (X)

- X1 NSIS-EXE (optional MSI), Icon, Desktop-Verknüpfung, Startmenü, Deinstallation, Datenerhalt bei Updates.
- X2 First-Run-Assistent prüft SQLite, Ollama, Modelle, LaTeX, RAM, Speicher; erklärt Fehlendes mit offiziellen Links; installiert nichts ohne Zustimmung.
- X3 SmartScreen-Hinweise bei unsigniertem Installer dokumentieren.

## 16 Phasen

0 Environment & Architektur · 1 Tauri, UI, SQLite, Dashboard, Kanban, Profil · 2 Document Studio · 3 Ollama, Matching, Agenten, Ressourcen ·
4 Job Discovery, Gmail, Kalender · 5 Workflows · 6 Interview Center · 7 Analytics, Kosten, Portfolio · 8 Tests · 9 Installer & Release.
Früh nutzbar: Bewerbungsmanager + visuelles Document Studio.

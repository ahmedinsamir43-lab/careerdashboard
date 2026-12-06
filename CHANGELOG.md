# Änderungen

Format: eine Version je Abschnitt, neueste oben. Versionen folgen `MAJOR.MINOR.PATCH` (für den MSI-Installer nur Ziffern).

## 0.9.0 – 2026-12-05 (erste Testversion für Windows)

**Neu**
- Schlanker Modus als Standard: nur Bewerbungen tracken, Unterlagen zusammenfügen, auswerten. Alle Module lassen sich unter Einstellungen → Funktionsumfang wieder einblenden.
- Excel-Übersicht übernehmen (.xlsx): Die Blätter (Reiter) sind in der Vorschau wählbar. Spalten werden an den Überschriften erkannt, der Status ergibt sich aus Statustext und Zeilenfarbe (rot = Absage, lila = Einladung/Gespräch). Vor der Übernahme gibt es eine Vorschau. Erneutes Einlesen legt nichts doppelt an. Die Datei wird nie verändert.
- Schnellbearbeitung für viele Bewerbungen: Status per Taste O/T/G/2/A (2 = Zweitgespräch). „Absage nach Gespräch“ (N) und „Absage nach 2. Gespräch“ (M) tragen fehlende Gespräche vor einer Absage nach, auch für falsch eingetragene Excel-Zeilen; dazu ein Filter „Nur Absagen“. Mehrfachauswahl, Altersfilter, Rückgängig mit Strg+Z. Statuswechsel lassen sich mit eigenem Datum speichern (Tag des Telefonats, der Einladung oder der Absage). Im Verlauf ist das Datum jedes Schritts nachträglich änderbar.
- Analytics: Kacheln für verschickt, Einladungen (davon mit Gespräch bzw. 2. Gespräch), Absagen (direkt bzw. nach Telefonat/Gespräch) und offen sowie ein Monatsverlauf nach Versandmonat. Mit dem Regler darunter grenzt du den Zeitraum der ganzen Seite ein, indem du die Griffe ziehst oder das Fenster verschiebst. Lila markierte Zeilen mit Absage zählen als Gespräch mit anschließender Absage.
- Bewerbungsmappe: eigene PDFs mit den Arten „Anschreiben“ und „Lebenslauf“; die Art wird aus dem Dateinamen vorgeschlagen.
- Bewerbungen im Kanban mit Statushistorie, Aufgaben, Terminen und Matching (regelbasiert, ohne KI).
- Master-Profil und Document Studio: Lebenslauf und Anschreiben visuell oder als LaTeX-Projekt, lokale Kompilierung (MiKTeX/TeX Live), Versionen, Bewerbungsmappe als PDF.
- „Aus Muster erstellen & anpassen“: Kopien der Master-Dokumente je Bewerbung, regelbasiert an die Anzeige angepasst. Eigene LaTeX-Muster (auch KOMA-Brief `scrlttr2`) lassen sich als `.tex` oder ZIP importieren. Datum, Betreff, Empfänger, Anrede und der Firmenname der Musterbewerbung werden umgestellt, Stichpunkte und Kenntnisse nach Bezug zur Anzeige sortiert.
- KI-Anschreiben je Stelle auch für eigene LaTeX-Briefe: Der Entwurf übernimmt Anredeform (Du/Sie) und Stil des eigenen Musters (nicht dessen Inhalte) und ersetzt per Klick nur den Brieftext zwischen Anrede und Grußformel; vorher wird eine Version gespeichert.
- Job Discovery (Bundesagentur, ATS, Feeds, optional Portale), Postfach (GMX/IMAP, Gmail), Kalender, Workflows, Interview-Vorbereitung, Analytics, Demo-Modus, englische Oberfläche.
- Lokale KI über Ollama (optional): Anschreiben-Entwurf, Lektorat und Bericht. Jede Ausgabe wird gegen Belege geprüft.
- Lebenslauf-Import aus einer `.tex`-Datei ohne KI: Profil, Stationen mit Stichpunkten, Ausbildung mit Note, Projekte, Kenntnisse und Sprachen werden in Sekunden regelbasiert gelesen; Vorschau vor der Übernahme.

**Betrieb (Phase 9)**
- Nur eine laufende Instanz; ein zweiter Start holt das vorhandene Fenster nach vorn.
- Fehlerprotokoll `logs/career-os.log` im Datenordner, nur lokal; die letzten Einträge stehen unter Einstellungen → „Über CAREER OS“.
- Verständlicher Hinweis, wenn der Start scheitert; die Daten bleiben dabei unverändert.
- Vor jedem Datenbank-Update wird automatisch eine Sicherung `backups/…-vor-update-v…` angelegt; die drei neuesten bleiben erhalten.
- Release-Workflow: Ein Versions-Tag baut die Installer (NSIS und MSI) samt `SHA256SUMS.txt` als Entwurf.

**Bekannt**
- Die Installer sind nicht signiert: Windows SmartScreen zeigt beim ersten Start einen Hinweis („Weitere Informationen → Trotzdem ausführen“).
- Ollama und MiKTeX werden nicht mitinstalliert (siehe README).
- KI-Aufträge brechen ab, wenn Ollama 4 Minuten nichts liefert oder ein Auftrag länger als 20 Minuten dauert; Zeitüberschreitungen werden nicht mehr automatisch wiederholt.

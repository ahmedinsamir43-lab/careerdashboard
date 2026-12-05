//! Knotenkatalog des Workflow Centers (W1–W3): Trigger, Agenten, Bedingungen, Datenverarbeitung,
//! Freigaben, Integrationen, Aktionen. Das Frontend baut Palette und Einstellungsformulare daraus.
//! Knoten mit `phase` sind sichtbar, aber noch nicht ausführbar (werden im Lauf als „übersprungen“ markiert).

use serde::Serialize;

#[derive(Serialize, Debug)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    /// text | textarea | number | select | multiselect | time | bool
    pub kind: &'static str,
    pub options: &'static [(&'static str, &'static str)],
    pub required: bool,
    pub default: &'static str,
    pub help: &'static str,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

const fn f(key: &'static str, label: &'static str, kind: &'static str) -> Field {
    Field { key, label, kind, options: &[], required: false, default: "", help: "", min: None, max: None }
}

#[derive(Serialize, Debug)]
pub struct NodeType {
    pub key: &'static str,
    /// trigger | agent | condition | data | approval | integration | action
    pub category: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// None = ausführbar; Some(n) = geplant für Phase n
    pub phase: Option<u8>,
    pub fields: &'static [Field],
    /// Ausgänge: "" (Standard) oder benannte Zweige
    pub outputs: &'static [&'static str],
    /// Benötigter Bezug (application | job | email | appointment) – sonst Fehler im Lauf
    pub needs: &'static str,
    /// Läuft über die KI-Warteschlange (sequenziell, wartet auf Ergebnis)
    pub uses_ai: bool,
}

pub const STATUSES: &[(&str, &str)] = &[
    ("draft", "Entwurf"),
    ("applied", "Beworben"),
    ("screening", "Vorauswahl"),
    ("interview", "Interview"),
    ("second_interview", "Zweitgespräch"),
    ("offer", "Angebot"),
    ("accepted", "Zusage"),
    ("rejected", "Absage"),
    ("withdrawn", "Zurückgezogen"),
];

pub const MAIL_CATEGORIES: &[(&str, &str)] = &[
    ("invitation", "Einladung"),
    ("request", "Rückfrage"),
    ("rejection", "Absage"),
    ("confirmation", "Eingangsbestätigung"),
    ("offer", "Angebot"),
    ("other", "Sonstige"),
];

const APPT_KINDS: &[(&str, &str)] = &[("", "alle"), ("interview", "Interview"), ("deadline", "Frist"), ("preparation", "Vorbereitung"), ("reminder", "Erinnerung"), ("other", "Sonstiges")];
const APPT_KINDS_NEW: &[(&str, &str)] = &[("preparation", "Vorbereitung"), ("reminder", "Erinnerung"), ("interview", "Interview"), ("deadline", "Frist"), ("other", "Sonstiges")];

/// Variablen für Bedingungen (Wert aus dem Laufkontext)
pub const CONDITION_FIELDS: &[(&str, &str)] = &[
    ("score", "Matching-Score (letzter Wert)"),
    ("has_application", "Bewerbung zugeordnet (ja/nein)"),
    ("application.status", "Bewerbungsstatus"),
    ("application.priority", "Priorität der Bewerbung (1–3)"),
    ("email.category", "E-Mail-Kategorie"),
    ("email.confidence", "Erkennungssicherheit E-Mail (%)"),
    ("job.score", "Score der Stelle"),
    ("appointment.kind", "Terminart"),
    ("ai.fit", "KI-Matching: Gesamteinschätzung"),
    ("qa.issues", "Anzahl QA-Hinweise"),
];

const OPS: &[(&str, &str)] = &[(">=", "≥"), ("<=", "≤"), (">", ">"), ("<", "<"), ("==", "="), ("!=", "≠"), ("in", "ist einer von (Komma)")];

const INTENTS: &[(&str, &str)] = &[
    ("auto", "passend zur Kategorie"),
    ("accept", "Zusagen"),
    ("reschedule", "Anderen Termin vorschlagen"),
    ("reply", "Antworten"),
    ("thanks", "Danke / Feedback erbitten"),
    ("decline", "Absagen / zurückziehen"),
    ("followup", "Nachfassen"),
];

const DOC_KINDS: &[(&str, &str)] = &[("cv", "Lebenslauf"), ("cover_letter", "Anschreiben"), ("motivation", "Motivationsschreiben"), ("project_profile", "Projektprofil")];

pub const VARIABLES_HELP: &str = "Variablen: {{company}}, {{position}}, {{status}}, {{score}}, {{date}}, {{email.subject}}, {{job.title}}, {{job.company}}, {{appointment.title}}, {{appointment.start}}";

pub const NODES: &[NodeType] = &[
    // ------------------------------------------------------------------ Trigger (W2)
    NodeType { key: "trigger.manual", category: "trigger", name: "Manuell", description: "Start per Klick – optional mit einer Bewerbung als Bezug.", phase: None, fields: &[], outputs: &[""], needs: "", uses_ai: false },
    NodeType { key: "trigger.application_created", category: "trigger", name: "Neue Bewerbung", description: "Startet, wenn eine Bewerbung angelegt wird (manuell, aus Job Discovery oder Import).", phase: None, fields: &[], outputs: &[""], needs: "", uses_ai: false },
    NodeType {
        key: "trigger.job_found", category: "trigger", name: "Neue Stellenanzeige", description: "Startet für neue Treffer aus Job Discovery ab einem Mindest-Score.", phase: None,
        fields: &[Field { default: "60", min: Some(0.0), max: Some(100.0), help: "Treffer darunter werden ignoriert.", ..f("min_score", "Mindest-Score", "number") }],
        outputs: &[""], needs: "", uses_ai: false,
    },
    NodeType {
        key: "trigger.email_received", category: "trigger", name: "Neue E-Mail", description: "Startet für neu abgerufene oder importierte E-Mails der gewählten Kategorien.", phase: None,
        fields: &[Field { options: MAIL_CATEGORIES, default: "invitation,request,rejection,offer", required: true, ..f("categories", "Kategorien", "multiselect") }],
        outputs: &[""], needs: "", uses_ai: false,
    },
    NodeType {
        key: "trigger.appointment_created", category: "trigger", name: "Neuer Termin", description: "Startet, wenn ein eigener Termin angelegt wird (nicht für fremde Google-Termine).", phase: None,
        fields: &[Field { options: APPT_KINDS, default: "interview", ..f("kind", "Terminart", "select") }],
        outputs: &[""], needs: "", uses_ai: false,
    },
    NodeType {
        key: "trigger.status_changed", category: "trigger", name: "Statusänderung", description: "Startet, wenn eine Bewerbung in den gewählten Status wechselt.", phase: None,
        fields: &[Field { options: STATUSES, help: "Leer = jeder Statuswechsel.", ..f("to", "Neuer Status", "multiselect") }],
        outputs: &[""], needs: "", uses_ai: false,
    },
    NodeType {
        key: "trigger.schedule", category: "trigger", name: "Zeitplan", description: "Startet täglich bzw. an gewählten Tagen – nur bei geöffneter App; verpasste Zeitpunkte werden am selben Tag nachgeholt.", phase: None,
        fields: &[
            Field { default: "08:00", required: true, ..f("time", "Uhrzeit", "time") },
            Field { options: &[("daily", "täglich"), ("weekdays", "Mo–Fr"), ("mon", "montags"), ("fri", "freitags")], default: "weekdays", required: true, ..f("days", "Tage", "select") },
        ],
        outputs: &[""], needs: "", uses_ai: false,
    },
    // ------------------------------------------------------------------ Agenten (lokale KI)
    NodeType { key: "agent.job_analysis", category: "agent", name: "Stellenanalyse (KI)", description: "Job Analyst extrahiert Aufgaben, Muss-/Kann-Anforderungen, Skills aus der Anzeige. Wartet auf die lokale KI-Warteschlange.", phase: None, fields: &[], outputs: &[""], needs: "application|job", uses_ai: true },
    NodeType { key: "agent.profile_matching", category: "agent", name: "Profil-Matching (KI)", description: "Regelbericht plus semantische Einschätzung je Anforderung mit Belegen aus dem Profil (Hybrid-Score).", phase: None, fields: &[], outputs: &[""], needs: "application|job", uses_ai: true },
    NodeType { key: "agent.email_reply", category: "agent", name: "Antwort überarbeiten (KI)", description: "E-Mail-Assistent überarbeitet den zuletzt erzeugten Antwortentwurf als Vorschlag. Kein Versand.", phase: None, fields: &[], outputs: &[""], needs: "email", uses_ai: true },
    NodeType {
        key: "agent.research", category: "agent", name: "Unternehmensrecherche",
        description: "Ruft die Unternehmenswebsite (robots.txt, max. 8 Seiten, gedrosselt) und optional Wikipedia ab und ordnet wörtliche Zitate mit Quelle und Datum zu. Eine Recherche der letzten 24 Stunden wird wiederverwendet. Ergebnis im Interview Center.",
        phase: None,
        fields: &[Field { options: &[("web_wiki", "Website + Wikipedia + eigene Quellen"), ("web", "Website + eigene Quellen")], default: "web_wiki", required: true, help: "An Wikipedia wird nur der Unternehmensname übertragen.", ..f("sources", "Quellen", "select") }],
        outputs: &[""], needs: "application", uses_ai: false,
    },
    NodeType { key: "agent.interview_questions", category: "agent", name: "Interviewfragen", description: "Erzeugt fachliche, persönliche, situative und Motivationsfragen sowie Rückfragen aus Anzeige, Matching, Profil und Recherche – STAR-Vorschläge wörtlich aus den Profilerfahrungen. Bearbeitete Fragen bleiben erhalten.", phase: None, fields: &[Field { options: &[("de", "Deutsch"), ("en", "Englisch")], default: "de", required: true, ..f("language", "Sprache", "select") }], outputs: &[""], needs: "application", uses_ai: false },
    NodeType { key: "agent.self_presentation", category: "agent", name: "Selbstpräsentation", description: "Legt einen Entwurf der Selbstpräsentation (Deutsch und Englisch) aus dem Profil an, sofern noch keiner gespeichert ist; fehlende Angaben bleiben als [Platzhalter] markiert.", phase: None, fields: &[], outputs: &[""], needs: "application", uses_ai: false },
    NodeType { key: "agent.cover_letter", category: "agent", name: "Anschreiben schreiben (KI)", description: "Cover-Letter-Agent schreibt einen Entwurf aus belegten Profilfakten und Recherche; Sätze mit unbelegten Zahlen oder nicht erfüllten Anforderungen werden entfernt. Wird nicht automatisch ins Dokument übernommen.", phase: None, fields: &[Field { options: &[("de", "Deutsch"), ("en", "Englisch")], default: "de", required: true, ..f("language", "Sprache", "select") }], outputs: &[""], needs: "application", uses_ai: true },
    // ------------------------------------------------------------------ Bedingungen & Daten
    NodeType {
        key: "condition.compare", category: "condition", name: "Bedingung", description: "Verzweigt nach einem Wert aus dem Lauf (deterministisch).", phase: None,
        fields: &[
            Field { options: CONDITION_FIELDS, required: true, default: "score", ..f("field", "Wert", "select") },
            Field { options: OPS, required: true, default: ">=", ..f("op", "Vergleich", "select") },
            Field { required: true, default: "60", help: "Zahl, Text oder Liste (bei „ist einer von“). Ja/Nein als true/false.", ..f("value", "Vergleichswert", "text") },
        ],
        outputs: &["true", "false"], needs: "", uses_ai: false,
    },
    NodeType {
        key: "data.text", category: "data", name: "Text bilden", description: "Erzeugt einen Text aus Variablen (z. B. für Aufgaben oder Berichte).", phase: None,
        fields: &[Field { required: true, help: VARIABLES_HELP, ..f("template", "Vorlage", "textarea") }],
        outputs: &[""], needs: "", uses_ai: false,
    },
    NodeType { key: "data.take_over_job", category: "data", name: "Stelle übernehmen", description: "Legt aus einer Stellenanzeige eine Bewerbung (Entwurf) an bzw. nutzt die vorhandene.", phase: None, fields: &[], outputs: &[""], needs: "job", uses_ai: false },
    // ------------------------------------------------------------------ Freigabe
    NodeType {
        key: "approval.manual", category: "approval", name: "Freigabe", description: "Hält den Lauf an, bis du im Workflow Center freigibst oder ablehnst.", phase: None,
        fields: &[Field { required: true, default: "Bitte prüfen und freigeben", ..f("message", "Hinweis für die Freigabe", "text") }],
        outputs: &["approved", "rejected"], needs: "", uses_ai: false,
    },
    // ------------------------------------------------------------------ Integrationen
    NodeType { key: "integration.mail_sync", category: "integration", name: "E-Mails abrufen", description: "Ruft verbundene Konten ab (Gmail, GMX/WEB.DE) – eingeschränkte Suche, nur lesend. Ohne Konto: übersprungen.", phase: None, fields: &[], outputs: &[""], needs: "", uses_ai: false },
    NodeType { key: "integration.calendar_sync", category: "integration", name: "Google Kalender abgleichen", description: "Eigene Termine hochladen, fremde schreibgeschützt übernehmen. Ohne Google-Konto: übersprungen.", phase: None, fields: &[], outputs: &[""], needs: "", uses_ai: false },
    // ------------------------------------------------------------------ Aktionen (W3)
    NodeType { key: "action.match_rules", category: "action", name: "Matching (Regeln)", description: "Deterministischer Abgleich Anzeige ↔ Profil; aktualisiert den Score der Bewerbung.", phase: None, fields: &[], outputs: &[""], needs: "application|job", uses_ai: false },
    NodeType { key: "action.classify_email", category: "action", name: "E-Mail klassifizieren", description: "Regelbasierte Kategorie, Sicherheit und Begründung (manuell gesetzte Kategorien bleiben).", phase: None, fields: &[], outputs: &[""], needs: "email", uses_ai: false },
    NodeType {
        key: "action.draft_reply", category: "action", name: "Antwortentwurf", description: "Erstellt einen Antwortentwurf aus Vorlagen. Versand nur nach Freigabe in der Inbox – nie automatisch.", phase: None,
        fields: &[Field { options: INTENTS, default: "auto", required: true, ..f("intent", "Art der Antwort", "select") }],
        outputs: &[""], needs: "email|application", uses_ai: false,
    },
    NodeType {
        key: "action.set_status", category: "action", name: "Status setzen", description: "Ändert den Bewerbungsstatus (Historie mit Quelle „Workflow“).", phase: None,
        fields: &[Field { options: STATUSES, required: true, default: "applied", ..f("status", "Neuer Status", "select") }],
        outputs: &[""], needs: "application", uses_ai: false,
    },
    NodeType {
        key: "action.create_task", category: "action", name: "Aufgabe anlegen", description: "Legt eine Aufgabe an (bei Bezug zur Bewerbung verknüpft).", phase: None,
        fields: &[
            Field { required: true, default: "Unterlagen für {{company}} prüfen", help: VARIABLES_HELP, ..f("title", "Titel", "text") },
            Field { default: "1", min: Some(-30.0), max: Some(365.0), help: "Relativ zu heute; bei Terminen relativ zum Termin (negativ = davor).", ..f("due_days", "Fällig in Tagen", "number") },
            Field { options: &[("1", "hoch"), ("2", "normal"), ("3", "niedrig")], default: "2", ..f("priority", "Priorität", "select") },
        ],
        outputs: &[""], needs: "", uses_ai: false,
    },
    NodeType {
        key: "action.create_appointment", category: "action", name: "Termin anlegen", description: "Legt einen lokalen Termin an, z. B. einen Vorbereitungsblock vor einem Interview.", phase: None,
        fields: &[
            Field { required: true, default: "Vorbereitung: {{company}}", help: VARIABLES_HELP, ..f("title", "Titel", "text") },
            Field { options: APPT_KINDS_NEW, default: "preparation", required: true, ..f("kind", "Art", "select") },
            Field { default: "-24", min: Some(-720.0), max: Some(720.0), help: "Bei Termin-Auslöser relativ zum Termin, sonst relativ zu jetzt.", ..f("offset_hours", "Beginn (Stunden)", "number") },
            Field { default: "60", min: Some(5.0), max: Some(600.0), ..f("duration_minutes", "Dauer (Minuten)", "number") },
        ],
        outputs: &[""], needs: "", uses_ai: false,
    },
    NodeType {
        key: "action.generate_document", category: "action", name: "Dokument erzeugen", description: "Erstellt eine bewerbungsbezogene Kopie des Master-Dokuments (Empfänger/Betreff übernommen). Bestehende Kopie wird wiederverwendet.", phase: None,
        fields: &[Field { options: DOC_KINDS, default: "cover_letter", required: true, ..f("kind", "Dokument", "select") }],
        outputs: &[""], needs: "application", uses_ai: false,
    },
    NodeType { key: "agent.quality_assurance", category: "agent", name: "Unterlagen lektorieren (KI)", description: "Quality-Assurance-Agent prüft Anschreiben bzw. Lebenslauf der Bewerbung auf Sprache, Stil, Bezug zur Stelle und unbelegte Behauptungen. Jeder Hinweis zitiert das Dokument wörtlich, sonst wird er verworfen. Ändert nichts am Dokument.", phase: None, fields: &[Field { options: &[("cover_letter", "Anschreiben"), ("cv", "Lebenslauf")], default: "cover_letter", required: true, ..f("kind", "Dokument", "select") }], outputs: &[""], needs: "application", uses_ai: true },
    NodeType { key: "action.tailor_documents", category: "action", name: "An Anzeige anpassen", description: "Passt unbearbeitete Unterlagen der Bewerbung nach deinem Muster an die Anzeige an: Platzhalter ({{Firma}}, [Position] …), Briefdatum, Stichpunkte und Kenntnisse nach Bezug zur Anzeige, fehlende Profil-Skills ergänzen. Nichts Erfundenes; vorher wird eine Version gesichert.", phase: None, fields: &[], outputs: &[""], needs: "application", uses_ai: false },
    NodeType { key: "action.qa_documents", category: "action", name: "Unterlagen prüfen (QA)", description: "Regelprüfung der Bewerbungsunterlagen: Platzhalter, Firma/Position im Anschreiben, Kontaktdaten, PDF-Stand.", phase: None, fields: &[], outputs: &[""], needs: "application", uses_ai: false },
    NodeType { key: "action.compile_pdf", category: "action", name: "PDF kompilieren", description: "Kompiliert LaTeX-Projekte der Bewerbung (MiKTeX, ein Compiler gleichzeitig). Visuelle Dokumente: PDF im Document Studio erzeugen.", phase: None, fields: &[], outputs: &[""], needs: "application", uses_ai: false },
    NodeType { key: "action.report", category: "action", name: "Bericht / Daily Briefing", description: "Fasst Termine, fällige Aufgaben, neue Stellen, offene E-Mails und Vorschläge zusammen (gezählt aus der Datenbank).", phase: None, fields: &[], outputs: &[""], needs: "", uses_ai: false },
];

pub fn node(key: &str) -> Option<&'static NodeType> {
    NODES.iter().find(|n| n.key == key)
}

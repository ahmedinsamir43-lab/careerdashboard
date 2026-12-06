//! Fragen, STAR-Antworten und Selbstpräsentation (V2) – deterministisch aus Anzeige, Matching-Bericht,
//! Profil und Recherche. STAR-Vorschläge werden wörtlich aus den Erfahrungen des Profils übernommen;
//! fehlende Angaben bleiben als `[Platzhalter …]` sichtbar. Nichts wird erfunden.

use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;

pub const CATEGORIES: &[&str] = &["personal", "motivation", "technical", "situational", "reverse"];
const MAX_REQ_QUESTIONS: usize = 6;
const MAX_GAP_QUESTIONS: usize = 3;
/// Sprechgeschwindigkeit für die Zeitschätzung (Wörter je Minute, ruhiges Vortragstempo)
pub const WPM: f64 = 130.0;

#[derive(Debug, Clone, Default)]
pub struct Exp {
    pub id: i64,
    pub title: String,
    pub company: String,
    pub start: String,
    pub current: bool,
    pub description: String,
    pub problem: String,
    pub task: String,
    pub approach: String,
    pub methods: String,
    pub technologies: String,
    pub result: String,
    pub impact: String,
}

impl Exp {
    fn text(&self) -> String {
        [&self.title, &self.description, &self.problem, &self.task, &self.approach, &self.methods, &self.technologies, &self.result, &self.impact]
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn has_star(&self) -> bool {
        !(self.problem.trim().is_empty() && self.task.trim().is_empty() && self.approach.trim().is_empty() && self.result.trim().is_empty())
    }
}

/// Recherche-Zitat: (Abschnitt, wörtlicher Satz, Quellentitel)
pub type Quote = (String, String, String);

#[derive(Debug, Clone, Default)]
pub struct Ctx {
    pub company: String,
    pub position: String,
    pub name: String,
    pub headline: String,
    pub requirements: Vec<(String, bool)>,
    /// Pflichtanforderungen ohne Beleg laut letztem Matching-Bericht
    pub gaps: Vec<String>,
    /// Anforderungen mit Beleg laut letztem Matching-Bericht
    pub met: Vec<String>,
    pub skills: Vec<String>,
    pub experiences: Vec<Exp>,
    pub research: Vec<Quote>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct GenQuestion {
    pub category: String,
    pub question: String,
    pub hint: String,
    pub situation: String,
    pub task: String,
    pub action: String,
    pub result: String,
    pub experience_id: Option<i64>,
}

fn re(p: &str) -> regex::Regex {
    regex::Regex::new(p).unwrap()
}

fn join_nonempty(parts: &[&str], sep: &str) -> String {
    parts.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(sep)
}

fn words(s: &str) -> HashSet<String> {
    const STOP: &[&str] = &["und", "oder", "sowie", "eine", "einer", "einen", "mit", "für", "von", "der", "die", "das", "den", "dem", "des", "ihre", "ihren", "sie", "wir", "the", "and", "with", "for", "your", "you", "erfahrung", "kenntnisse", "experience", "knowledge", "sehr", "gute", "guten", "gutes", "idealerweise"];
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#')
        .filter(|w| w.chars().count() >= 3 && !STOP.contains(w))
        .map(String::from)
        .collect()
}

// ----------------------------------------------------------------------------- Laden

pub fn load_experiences(conn: &Connection) -> AppResult<Vec<Exp>> {
    let mut st = conn.prepare(
        "SELECT id, title, company, COALESCE(start_date,''), current, description, problem, task, approach, methods, technologies, result, impact
         FROM profile_experience ORDER BY current DESC, sort_order, COALESCE(start_date,'') DESC, id",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Exp {
            id: r.get(0)?,
            title: r.get(1)?,
            company: r.get(2)?,
            start: r.get(3)?,
            current: r.get::<_, i64>(4)? == 1,
            description: r.get(5)?,
            problem: r.get(6)?,
            task: r.get(7)?,
            approach: r.get(8)?,
            methods: r.get(9)?,
            technologies: r.get(10)?,
            result: r.get(11)?,
            impact: r.get(12)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Neueste Recherche eines Unternehmens als Zitatliste (Abschnitt, Satz, Quelle)
pub fn load_research_quotes(conn: &Connection, company_id: i64) -> AppResult<Vec<Quote>> {
    let row: Option<(String, String)> = conn
        .query_row("SELECT sections, sources FROM company_research WHERE company_id = ?1 ORDER BY id DESC LIMIT 1", [company_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let Some((sections, sources)) = row else { return Ok(Vec::new()) };
    let sections: Value = serde_json::from_str(&sections).unwrap_or(Value::Null);
    let sources: Value = serde_json::from_str(&sources).unwrap_or(Value::Null);
    let mut out = Vec::new();
    for (k, _, _) in super::research::SECTIONS {
        for it in sections[*k].as_array().into_iter().flatten() {
            let title = it["source"].as_u64().and_then(|i| sources.get(i as usize)).map(|s| {
                let t = s["title"].as_str().unwrap_or("");
                if t.is_empty() { s["url"].as_str().unwrap_or("").to_string() } else { t.to_string() }
            });
            out.push(((*k).to_string(), it["text"].as_str().unwrap_or("").to_string(), title.unwrap_or_default()));
        }
    }
    Ok(out)
}

pub fn load_ctx(conn: &Connection, application_id: i64) -> AppResult<Ctx> {
    let (company_id, company, position, job_text): (i64, String, String, String) = conn
        .query_row(
            "SELECT a.company_id, c.name, a.position, a.job_description FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1",
            [application_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound("Bewerbung nicht gefunden".into()))?;
    let (first, last, headline): (String, String, String) = conn
        .query_row("SELECT first_name, last_name, headline FROM profile WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .unwrap_or_default();
    let mut ctx = Ctx {
        company,
        position,
        name: join_nonempty(&[&first, &last], " "),
        headline,
        requirements: crate::matching::extract_requirements(&job_text),
        experiences: load_experiences(conn)?,
        research: load_research_quotes(conn, company_id)?,
        ..Default::default()
    };
    let mut st = conn.prepare("SELECT name FROM profile_skills ORDER BY level DESC, sort_order, id")?;
    ctx.skills = st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    if let Some(rep) = crate::matching::latest(conn, "application", application_id)? {
        for r in rep["report"]["requirements"].as_array().into_iter().flatten() {
            let text = r["text"].as_str().unwrap_or("").to_string();
            match (r["status"].as_str(), r["must"].as_bool()) {
                (Some("missing"), Some(true)) => ctx.gaps.push(text),
                (Some("met"), _) => ctx.met.push(text),
                _ => {}
            }
        }
    }
    Ok(ctx)
}

// ----------------------------------------------------------------------------- Erzeugung

/// STAR-Vorschlag aus einer Profilerfahrung (wörtlich): Situation, Aufgabe, Vorgehen, Ergebnis
pub fn star_from(e: &Exp) -> (String, String, String, String) {
    let situation = if e.problem.trim().is_empty() { e.description.trim().to_string() } else { e.problem.trim().to_string() };
    (situation, e.task.trim().to_string(), join_nonempty(&[&e.approach, &e.methods], "\n"), join_nonempty(&[&e.result, &e.impact], "\n"))
}

/// Erfahrung mit der größten Wortüberschneidung zum Text (mind. ein gemeinsames Wort)
pub fn best_experience<'a>(exps: &'a [Exp], text: &str) -> Option<&'a Exp> {
    let w = words(text);
    exps.iter()
        .filter(|e| e.has_star())
        .map(|e| (words(&e.text()).intersection(&w).count(), e))
        .filter(|(n, _)| *n > 0)
        .max_by_key(|(n, e)| (*n, -(e.id)))
        .map(|(_, e)| e)
}

fn is_soft(req: &str) -> bool {
    re(r"(?i)team|kommunikat|selbstständig|selbständig|eigenverantwort|belastbar|organisationstalent|zuverlässig|flexib|kundenorient|überzeugungs|durchsetzung|konflikt|führung|leadership|communication|ownership|stakeholder|proaktiv|hands-on|lernbereit|empath").is_match(req)
}

fn q(category: &str, question: String, hint: String) -> GenQuestion {
    GenQuestion { category: category.into(), question: question.chars().take(500).collect(), hint, ..Default::default() }
}

fn with_star(mut g: GenQuestion, e: Option<&Exp>, en: bool) -> GenQuestion {
    if let Some(e) = e {
        (g.situation, g.task, g.action, g.result) = star_from(e);
        g.experience_id = Some(e.id);
        let from = join_nonempty(&[&e.title, &e.company], " – ");
        let note = if en { format!("STAR draft from profile entry “{from}” (verbatim, please adapt)") } else { format!("STAR-Vorschlag aus Profil „{from}“ (wörtlich übernommen, bitte anpassen)") };
        g.hint = join_nonempty(&[&g.hint, &note], " · ");
    }
    g
}

/// Erzeugt den Fragenkatalog für eine Bewerbung (Deutsch oder Englisch).
pub fn generate(ctx: &Ctx, lang: &str) -> Vec<GenQuestion> {
    let en = lang == "en";
    let company = if ctx.company.trim().is_empty() { if en { "the company" } else { "das Unternehmen" }.to_string() } else { ctx.company.trim().to_string() };
    let position = ctx.position.trim();
    let mut out: Vec<GenQuestion> = Vec::new();
    let quotes = ctx.research.len();
    let research_hint = if quotes > 0 {
        if en { format!("{quotes} sourced research findings available (tab Research)") } else { format!("{quotes} belegte Rechercheergebnisse verfügbar (Tab „Recherche“)") }
    } else if en {
        "No research yet – run the company research first".into()
    } else {
        "Noch keine Recherche – zuerst die Unternehmensrecherche starten".into()
    };

    // Persönlich
    let pitch_hint = if en { "Use your self-presentation (1–2 minutes)" } else { "Selbstpräsentation als Grundlage (1–2 Minuten)" };
    if en {
        out.push(q("personal", "Tell us a little about yourself.".into(), pitch_hint.into()));
        out.push(q("personal", "What are your greatest strengths – can you give an example?".into(), String::new()));
        out.push(q("personal", "Where do you see room for development?".into(), "Name a real point and what you are doing about it".into()));
        out.push(q("personal", "Why are you looking for a new position?".into(), "Stay positive, focus on what you are moving towards".into()));
    } else {
        out.push(q("personal", "Erzählen Sie uns etwas über sich.".into(), pitch_hint.into()));
        out.push(q("personal", "Was sind Ihre größten Stärken – mit einem Beispiel?".into(), String::new()));
        out.push(q("personal", "Wo sehen Sie bei sich Entwicklungspotenzial?".into(), "Echten Punkt nennen und zeigen, was Sie daran tun".into()));
        out.push(q("personal", "Warum möchten Sie sich beruflich verändern?".into(), "Positiv formulieren, auf das Ziel statt auf das Alte schauen".into()));
    }

    // Motivation
    if en {
        out.push(q("motivation", format!("Why do you want to work for {company}?"), research_hint.clone()));
        if !position.is_empty() {
            out.push(q("motivation", format!("What interests you about the position as {position}?"), String::new()));
        }
        out.push(q("motivation", format!("What do you know about {company}?"), research_hint));
        out.push(q("motivation", "Where do you see yourself in three to five years?".into(), String::new()));
    } else {
        out.push(q("motivation", format!("Warum möchten Sie bei {company} arbeiten?"), research_hint.clone()));
        if !position.is_empty() {
            out.push(q("motivation", format!("Was reizt Sie an der Position als {position}?"), String::new()));
        }
        out.push(q("motivation", format!("Was wissen Sie über {company}?"), research_hint));
        out.push(q("motivation", "Wo sehen Sie sich in drei bis fünf Jahren?".into(), String::new()));
    }

    // Anforderungen der Anzeige (Pflicht zuerst)
    let mut reqs: Vec<&(String, bool)> = ctx.requirements.iter().collect();
    reqs.sort_by_key(|(_, must)| !*must);
    for (text, must) in reqs.into_iter().take(MAX_REQ_QUESTIONS) {
        let kind = match (*must, en) {
            (true, false) => "Pflichtanforderung laut Anzeige",
            (false, false) => "Wunschanforderung laut Anzeige",
            (true, true) => "Required according to the job ad",
            (false, true) => "Preferred according to the job ad",
        };
        let g = if is_soft(text) {
            let question = if en { format!("The job ad mentions “{text}”. Describe a situation in which you demonstrated this.") } else { format!("In der Anzeige steht „{text}“. Beschreiben Sie eine Situation, in der Sie das gezeigt haben.") };
            q("situational", question, kind.into())
        } else {
            let question = if en { format!("The job ad mentions “{text}”. What experience do you have with this?") } else { format!("In der Anzeige steht „{text}“. Welche Erfahrung bringen Sie dafür mit?") };
            q("technical", question, kind.into())
        };
        out.push(with_star(g, best_experience(&ctx.experiences, text), en));
    }
    // Lücken laut Matching
    for gap in ctx.gaps.iter().take(MAX_GAP_QUESTIONS) {
        let (question, hint) = if en {
            (format!("Your profile shows no evidence for “{gap}”. How would you close this gap?"), "Gap according to matching – answer honestly, show your learning path")
        } else {
            (format!("Zu „{gap}“ ist in Ihrem Profil nichts belegt. Wie würden Sie diese Lücke schließen?"), "Lücke laut Matching – ehrlich antworten, Lernweg zeigen")
        };
        out.push(q("technical", question, hint.into()));
    }

    // Situativ (STAR) – Erfahrungen der Reihe nach zuordnen
    let generic: &[&str] = if en {
        &[
            "Describe a situation in which you had to solve a problem under time pressure.",
            "Tell us about a conflict in a team and how you resolved it.",
            "Describe a mistake you made and what you learned from it.",
            "Tell us about a success you are proud of.",
        ]
    } else {
        &[
            "Beschreiben Sie eine Situation, in der Sie unter Zeitdruck ein Problem lösen mussten.",
            "Erzählen Sie von einem Konflikt im Team und wie Sie ihn gelöst haben.",
            "Beschreiben Sie einen Fehler, aus dem Sie gelernt haben.",
            "Erzählen Sie von einem Erfolg, auf den Sie stolz sind.",
        ]
    };
    let star_exps: Vec<&Exp> = ctx.experiences.iter().filter(|e| e.has_star()).collect();
    let star_hint = if en { "Answer with STAR: situation, task, action, result" } else { "Mit STAR antworten: Situation, Aufgabe, Vorgehen, Ergebnis" };
    for (i, text) in generic.iter().enumerate() {
        // Erfolgsfrage bevorzugt mit einer Erfahrung, die ein Ergebnis enthält
        let e = if i == 3 { star_exps.iter().find(|e| !e.result.trim().is_empty()).copied() } else { star_exps.get(i % star_exps.len().max(1)).copied() };
        // Konflikt-/Fehlerfragen nicht automatisch befüllen (eigene Beispiele nötig)
        let e = if i == 1 || i == 2 { None } else { e };
        out.push(with_star(q("situational", (*text).into(), star_hint.into()), e, en));
    }

    // Rückfragen an das Unternehmen
    let reverse: &[&str] = if en {
        &[
            "What does onboarding look like in the first weeks?",
            "How will you measure after six months that I am successful in this role?",
            "How is the team structured and who would I work with most closely?",
            "What are the next steps in the process?",
        ]
    } else {
        &[
            "Wie sieht die Einarbeitung in den ersten Wochen aus?",
            "Woran würden Sie nach sechs Monaten erkennen, dass ich in der Rolle erfolgreich bin?",
            "Wie ist das Team aufgebaut und mit wem arbeite ich am engsten zusammen?",
            "Wie sind die nächsten Schritte im Prozess?",
        ]
    };
    for r in reverse {
        out.push(q("reverse", (*r).into(), String::new()));
    }
    for (sec, text, src) in ctx.research.iter().filter(|(s, t, _)| matches!(s.as_str(), "strategy" | "news") && t.chars().count() <= 200).take(2) {
        let question = if en { format!("I read: “{text}” – what does this mean for the team?") } else { format!("Ich habe gelesen: „{text}“ – was bedeutet das für das Team?") };
        let label = if sec == "news" { if en { "News" } else { "Aktuelles" } } else if en { "Strategy" } else { "Strategie" };
        let hint = if en { format!("{label}, source: {src}") } else { format!("{label}, Quelle: {src}") };
        out.push(q("reverse", question, hint));
    }
    out
}

// ----------------------------------------------------------------------------- Selbstpräsentation

/// Erster Satz (wörtlich); ohne Satzzeichen am Ende wird ein Punkt ergänzt
fn first_sentence(s: &str) -> String {
    let t = s.trim();
    let end = t.find(['.', '!', '?', '\n']).map(|i| i + 1).unwrap_or(t.len());
    let mut out = t[..end].trim().to_string();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// Selbstpräsentation in vier Teilen (Person, Erfahrung, Passung, Motivation). Fehlende Angaben werden
/// als `[Platzhalter …]` markiert, damit nichts erfunden wird.
pub fn pitch(ctx: &Ctx, lang: &str) -> String {
    let en = lang == "en";
    let ph = |de: &str, e: &str| if en { format!("[Placeholder: {e}]") } else { format!("[Platzhalter: {de}]") };
    let mut parts: Vec<String> = Vec::new();

    // 1. Person
    let name = if ctx.name.is_empty() { ph("Name", "name") } else { ctx.name.clone() };
    let intro = match (ctx.headline.trim(), en) {
        ("", false) => format!("Mein Name ist {name}, {}.", ph("aktuelle Rolle in einem Satz", "current role in one sentence")),
        ("", true) => format!("My name is {name}, {}.", ph("aktuelle Rolle in einem Satz", "current role in one sentence")),
        (h, false) => format!("Mein Name ist {name} – {h}."),
        (h, true) => format!("My name is {name} – {h}."),
    };
    parts.push(intro);

    // 2. Erfahrung
    let mut exp = String::new();
    if let Some(e) = ctx.experiences.first() {
        let since = e.start.get(..4).filter(|y| e.current && y.chars().all(|c| c.is_ascii_digit()));
        exp = match (e.current, en, since) {
            (true, false, Some(y)) => format!("Seit {y} arbeite ich als {} bei {}.", e.title, e.company),
            (true, false, None) => format!("Derzeit arbeite ich als {} bei {}.", e.title, e.company),
            (true, true, Some(y)) => format!("Since {y} I have been working as {} at {}.", e.title, e.company),
            (true, true, None) => format!("I currently work as {} at {}.", e.title, e.company),
            (false, false, _) => format!("Zuletzt war ich als {} bei {} tätig.", e.title, e.company),
            (false, true, _) => format!("Most recently I worked as {} at {}.", e.title, e.company),
        };
        let before: Vec<String> = ctx.experiences.iter().skip(1).take(2).map(|e| if en { format!("{} at {}", e.title, e.company) } else { format!("{} bei {}", e.title, e.company) }).collect();
        if !before.is_empty() {
            exp.push_str(&if en { format!(" Before that: {}.", before.join("; ")) } else { format!(" Davor: {}.", before.join("; ")) });
        }
        match ctx.experiences.iter().find(|e| !e.result.trim().is_empty()) {
            Some(e) => exp.push_str(&if en { format!(" A result I am proud of: {}", first_sentence(&e.result)) } else { format!(" Ein Ergebnis, auf das ich stolz bin: {}", first_sentence(&e.result)) }),
            None => exp.push_str(&format!(" {}", ph("konkretes Ergebnis, möglichst mit Zahl", "concrete result, ideally with a number"))),
        }
    } else {
        exp.push_str(&ph("wichtigste berufliche Stationen", "key career steps"));
    }
    parts.push(exp);

    // 3. Passung
    let mut fit: Vec<String> = ctx.met.iter().take(3).cloned().collect();
    if fit.is_empty() {
        let req_words = words(&ctx.requirements.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" "));
        fit = ctx.skills.iter().filter(|s| words(s).iter().any(|w| req_words.contains(w))).take(3).cloned().collect();
    }
    let pos = if ctx.position.trim().is_empty() { if en { "this position" } else { "diese Position" }.to_string() } else { ctx.position.trim().to_string() };
    parts.push(if fit.is_empty() {
        if en { format!("For the role of {pos} I bring {}.", ph("2–3 Anforderungen der Stelle, die Sie belegen können", "2–3 requirements of the role you can prove")) } else { format!("Für die Position als {pos} bringe ich {} mit.", ph("2–3 Anforderungen der Stelle, die Sie belegen können", "2–3 requirements of the role you can prove")) }
    } else if en {
        format!("For the role of {pos} I bring in particular: {}.", fit.join(", "))
    } else {
        format!("Für die Position als {pos} bringe ich insbesondere mit: {}.", fit.join(", "))
    });

    // 4. Motivation
    let company = if ctx.company.trim().is_empty() { if en { "your company" } else { "Ihrem Unternehmen" }.to_string() } else { ctx.company.trim().to_string() };
    parts.push(if en {
        format!("What attracts me to {company} is {}.", ph("konkreter Bezug, z. B. aus der Recherche", "a concrete reason, e.g. from your research"))
    } else {
        format!("An {company} reizt mich {}.", ph("konkreter Bezug, z. B. aus der Recherche", "konkreter Bezug"))
    });
    parts.join("\n\n")
}

/// Motivations-Entwurf: Platzhalter + belegte Bezugspunkte aus der Recherche (wörtlich, mit Quelle)
pub fn motivation_draft(ctx: &Ctx) -> String {
    let company = if ctx.company.trim().is_empty() { "das Unternehmen" } else { ctx.company.trim() };
    let mut s = format!("Warum {company}? [Platzhalter: Ihre persönliche Begründung in 2–3 Sätzen]\n");
    let hooks: Vec<&Quote> = ctx.research.iter().filter(|(k, _, _)| matches!(k.as_str(), "values" | "strategy" | "products" | "news")).take(4).collect();
    if hooks.is_empty() {
        s.push_str("\n[Platzhalter: Bezugspunkte – zuerst die Unternehmensrecherche starten]");
    } else {
        s.push_str("\nBezugspunkte aus der Recherche (wörtlich):\n");
        for (_, t, src) in hooks {
            s.push_str(&format!("- „{t}“ ({src})\n"));
        }
    }
    s
}

/// Geschätzte Sprechdauer in Sekunden (130 Wörter/Minute); Platzhalter zählen nicht.
pub fn speaking_seconds(text: &str) -> f64 {
    let clean = re(r"\[[^\]]*\]").replace_all(text, " ");
    (clean.split_whitespace().count() as f64 / WPM * 60.0).round()
}

// ----------------------------------------------------------------------------- Speichern

/// Erzeugt die Fragen neu: unveränderte Regel-Fragen werden ersetzt, bearbeitete, geübte und eigene
/// Fragen bleiben erhalten; bereits vorhandene Fragetexte werden nicht doppelt angelegt.
pub fn regenerate(conn: &mut Connection, application_id: i64, lang: &str) -> AppResult<Value> {
    if !matches!(lang, "de" | "en") {
        return Err(AppError::Validation("Sprache muss de oder en sein".into()));
    }
    let ctx = load_ctx(conn, application_id)?;
    let generated = generate(&ctx, lang);
    let tx = conn.transaction()?;
    let removed = tx.execute(
        "DELETE FROM interview_questions WHERE application_id = ?1 AND language = ?2 AND source = 'rule' AND practiced = 0 AND updated_at = created_at",
        params![application_id, lang],
    )?;
    let norm = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let mut existing: HashSet<String> = {
        let mut st = tx.prepare("SELECT question FROM interview_questions WHERE application_id = ?1")?;
        let rows = st.query_map([application_id], |r| r.get::<_, String>(0))?;
        rows.filter_map(Result::ok).map(|q| norm(&q)).collect()
    };
    let mut added = 0;
    let mut counter = [0i64; 5];
    for g in &generated {
        let ci = CATEGORIES.iter().position(|c| *c == g.category).unwrap_or(0);
        counter[ci] += 1;
        if !existing.insert(norm(&g.question)) {
            continue;
        }
        tx.execute(
            "INSERT INTO interview_questions (application_id, category, question, hint, situation, task, action, result, experience_id, source, language, sort_order)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'rule', ?10, ?11)",
            params![application_id, g.category, g.question, g.hint, g.situation, g.task, g.action, g.result, g.experience_id, lang, ci as i64 * 100 + counter[ci]],
        )?;
        added += 1;
    }
    tx.commit()?;
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM interview_questions WHERE application_id = ?1", [application_id], |r| r.get(0))?;
    Ok(json!({"added": added, "removed": removed, "total": total}))
}

pub fn list(conn: &Connection, application_id: i64) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT id, application_id, category, question, hint, situation, task, action, result, answer, experience_id, source, language, sort_order, practiced, last_score, created_at, updated_at
         FROM interview_questions WHERE application_id = ?1 ORDER BY sort_order, id",
    )?;
    let rows = st.query_map([application_id], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "application_id": r.get::<_, i64>(1)?, "category": r.get::<_, String>(2)?, "question": r.get::<_, String>(3)?,
            "hint": r.get::<_, String>(4)?, "situation": r.get::<_, String>(5)?, "task": r.get::<_, String>(6)?, "action": r.get::<_, String>(7)?,
            "result": r.get::<_, String>(8)?, "answer": r.get::<_, String>(9)?, "experience_id": r.get::<_, Option<i64>>(10)?, "source": r.get::<_, String>(11)?,
            "language": r.get::<_, String>(12)?, "sort_order": r.get::<_, i64>(13)?, "practiced": r.get::<_, i64>(14)?, "last_score": r.get::<_, Option<f64>>(15)?,
            "created_at": r.get::<_, String>(16)?, "updated_at": r.get::<_, String>(17)?,
        }))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Vorbereitung (gespeicherte Texte) + frisch berechnete Entwürfe und Sprechdauer
pub fn prep_get(conn: &Connection, application_id: i64) -> AppResult<Value> {
    let ctx = load_ctx(conn, application_id)?;
    let saved: Option<(String, String, String, String, String)> = conn
        .query_row("SELECT pitch, pitch_en, motivation, notes, updated_at FROM interview_preps WHERE application_id = ?1", [application_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .optional()?;
    let (p, pe, m, n, u) = saved.clone().unwrap_or_default();
    let (dp, dpe, dm) = (pitch(&ctx, "de"), pitch(&ctx, "en"), motivation_draft(&ctx));
    Ok(json!({
        "application_id": application_id, "saved": saved.is_some(), "pitch": p, "pitch_en": pe, "motivation": m, "notes": n, "updated_at": u,
        "draft": {"pitch": dp, "pitch_en": dpe, "motivation": dm},
        "seconds": {"pitch": speaking_seconds(&p), "pitch_en": speaking_seconds(&pe), "draft_pitch": speaking_seconds(&dp), "draft_pitch_en": speaking_seconds(&dpe)},
        "research_quotes": ctx.research.len(), "experiences": ctx.experiences.len(),
    }))
}

pub fn prep_save(conn: &Connection, application_id: i64, data: &Value) -> AppResult<Value> {
    let field = |k: &str| -> AppResult<String> {
        let s = data[k].as_str().unwrap_or("").to_string();
        if s.chars().count() > 20_000 {
            return Err(AppError::Validation(format!("„{k}“ ist zu lang (max. 20000 Zeichen)")));
        }
        Ok(s)
    };
    let (p, pe, m, n) = (field("pitch")?, field("pitch_en")?, field("motivation")?, field("notes")?);
    conn.execute(
        "INSERT INTO interview_preps (application_id, pitch, pitch_en, motivation, notes) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(application_id) DO UPDATE SET pitch = excluded.pitch, pitch_en = excluded.pitch_en, motivation = excluded.motivation,
           notes = excluded.notes, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![application_id, p, pe, m, n],
    )?;
    prep_get(conn, application_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exp(id: i64, title: &str, problem: &str, result: &str, tech: &str) -> Exp {
        Exp { id, title: title.into(), company: "Alt AG".into(), problem: problem.into(), task: "Berichte automatisieren".into(), approach: "Analyse mit SQL".into(), technologies: tech.into(), result: result.into(), ..Default::default() }
    }

    fn ctx() -> Ctx {
        Ctx {
            company: "Muster GmbH".into(),
            position: "Data Analyst".into(),
            name: "Alex Beispiel".into(),
            headline: "Datenanalyst mit Fokus Controlling".into(),
            requirements: vec![("Sehr gute SQL-Kenntnisse".into(), true), ("Teamfähigkeit und Kommunikationsstärke".into(), true), ("Erfahrung mit Python".into(), false)],
            gaps: vec!["Abgeschlossenes Studium der Informatik".into()],
            met: vec!["Sehr gute SQL-Kenntnisse".into()],
            skills: vec!["SQL".into(), "Excel".into()],
            experiences: vec![exp(1, "Werkstudent Controlling", "Manuelle Monatsberichte dauerten zwei Tage.", "Bericht in 2 Stunden statt 2 Tagen.", "SQL, Power BI"), exp(2, "Praktikum Vertrieb", "", "", "")],
            research: vec![("strategy".into(), "Unsere Strategie: Wachstum durch Digitalisierung der Lieferketten bis 2030.".into(), "Muster – Strategie".into())],
        }
    }

    #[test]
    fn generates_grounded_questions_in_both_languages() {
        let c = ctx();
        let de = generate(&c, "de");
        let cats: HashSet<&str> = de.iter().map(|g| g.category.as_str()).collect();
        assert_eq!(cats.len(), 5, "alle Kategorien");
        let sql = de.iter().find(|g| g.question.contains("SQL-Kenntnisse")).unwrap();
        assert_eq!(sql.category, "technical");
        assert_eq!(sql.experience_id, Some(1), "beste Erfahrung zugeordnet");
        assert_eq!(sql.situation, "Manuelle Monatsberichte dauerten zwei Tage.");
        assert!(sql.hint.contains("Pflichtanforderung") && sql.hint.contains("wörtlich"));
        assert_eq!(de.iter().find(|g| g.question.contains("Teamfähigkeit")).unwrap().category, "situational");
        assert!(de.iter().any(|g| g.question.contains("Informatik") && g.hint.contains("Lücke")));
        assert!(de.iter().any(|g| g.category == "reverse" && g.question.contains("Digitalisierung") && g.hint.contains("Muster – Strategie")));
        // Konfliktfrage wird nicht automatisch mit Profiltext befüllt
        assert!(de.iter().find(|g| g.question.contains("Konflikt")).unwrap().situation.is_empty());
        // Erfahrung ohne STAR-Angaben wird nie zugeordnet
        assert!(!de.iter().any(|g| g.experience_id == Some(2)));
        // Alle STAR-Felder stammen wörtlich aus dem Profil
        let corpus: String = c.experiences.iter().map(|e| e.text()).collect::<Vec<_>>().join("\n");
        for g in &de {
            for f in [&g.situation, &g.task, &g.action, &g.result] {
                for line in f.lines() {
                    assert!(corpus.contains(line), "{line}");
                }
            }
        }
        let en = generate(&c, "en");
        assert!(en.iter().any(|g| g.question == "Tell us a little about yourself."));
        assert!(en.iter().any(|g| g.question.contains("Why do you want to work for Muster GmbH?")));
    }

    #[test]
    fn pitch_marks_missing_information() {
        let c = ctx();
        let p = pitch(&c, "de");
        assert!(p.starts_with("Mein Name ist Alex Beispiel – Datenanalyst"));
        assert!(p.contains("Ein Ergebnis, auf das ich stolz bin: Bericht in 2 Stunden statt 2 Tagen."));
        let mut c2 = c.clone();
        c2.experiences[0].current = true;
        c2.experiences[0].start = "2023-04-01".into();
        c2.experiences[0].result = "Bericht in 2 Stunden\nzweite Zeile".into();
        let p2 = pitch(&c2, "de");
        assert!(p2.contains("Seit 2023 arbeite ich als Werkstudent Controlling bei Alt AG.") && p2.contains("stolz bin: Bericht in 2 Stunden."), "{p2}");
        assert!(p.contains("insbesondere mit: Sehr gute SQL-Kenntnisse"));
        assert!(p.contains("[Platzhalter: konkreter Bezug"));
        let empty = pitch(&Ctx::default(), "en");
        assert_eq!(empty.matches("[Placeholder:").count(), 5, "{empty}");
        assert!(motivation_draft(&c).contains("„Unsere Strategie: Wachstum durch Digitalisierung der Lieferketten bis 2030.“ (Muster – Strategie)"));
        assert_eq!(speaking_seconds(&"wort ".repeat(130)), 60.0);
        assert_eq!(speaking_seconds("[Platzhalter: viele Worte hier drin]"), 0.0);
    }

    #[test]
    fn regenerate_keeps_user_edits() {
        let db = crate::db::Db::open_in_memory().unwrap();
        let mut conn = db.conn();
        conn.execute("INSERT INTO companies (name) VALUES ('Muster GmbH')", []).unwrap();
        conn.execute("INSERT INTO applications (company_id, position, job_description) VALUES (1, 'Data Analyst', 'Ihr Profil:\n- Sehr gute SQL-Kenntnisse\n- Erfahrung mit Python')", []).unwrap();
        conn.execute("INSERT INTO profile_experience (company, title, problem, result) VALUES ('Alt AG', 'Werkstudent', 'Berichte mit SQL dauerten lange', 'Schneller')", []).unwrap();
        let r = regenerate(&mut conn, 1, "de").unwrap();
        let first = r["added"].as_i64().unwrap();
        assert!(first >= 15, "{r}");
        // Nutzer bearbeitet eine Frage (generisches Update setzt updated_at) und legt eine eigene an
        conn.execute("UPDATE interview_questions SET answer = 'Meine Antwort', updated_at = '2099-01-01T00:00:00Z' WHERE id = 1", []).unwrap();
        conn.execute("INSERT INTO interview_questions (application_id, category, question) VALUES (1, 'personal', 'Eigene Frage?')", []).unwrap();
        let r2 = regenerate(&mut conn, 1, "de").unwrap();
        assert_eq!(r2["removed"].as_i64().unwrap(), first - 1);
        assert_eq!(r2["added"].as_i64().unwrap(), first - 1, "bearbeitete Frage nicht doppelt");
        let all = list(&conn, 1).unwrap();
        assert_eq!(all.len() as i64, first + 1);
        assert!(all.iter().any(|q| q["answer"] == "Meine Antwort"));
        assert!(all.iter().any(|q| q["question"] == "Eigene Frage?" && q["source"] == "manual"));
        assert!(regenerate(&mut conn, 1, "fr").is_err());
        assert!(regenerate(&mut conn, 99, "de").is_err());

        let p = prep_save(&conn, 1, &json!({"pitch": "Hallo ".repeat(65), "notes": "x"})).unwrap();
        assert_eq!(p["seconds"]["pitch"], 30.0);
        assert!(p["draft"]["pitch"].as_str().unwrap().contains("Werkstudent bei Alt AG"));
        assert!(prep_save(&conn, 1, &json!({"pitch": "x".repeat(20_001)})).is_err());
    }
}

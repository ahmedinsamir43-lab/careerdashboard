//! Anpassung der Bewerbungsunterlagen an eine Stellenanzeige (Nutzerwunsch „nach bisherigem Muster“).
//!
//! Muster sind die Master-Dokumente (Lebenslauf, Anschreiben). Für eine Bewerbung entsteht eine
//! Kopie, die hier deterministisch – ohne KI und ohne neue Inhalte – angepasst wird:
//! - Platzhalter wie `{{Firma}}` oder `[Position]` werden aus der Bewerbung gefüllt,
//! - das Briefdatum wird aktualisiert,
//! - Stichpunkte im Lebenslauf und Kenntnislisten werden nach Bezug zur Anzeige sortiert
//!   (Einträge selbst bleiben chronologisch),
//! - Kenntnisse, die im Profil stehen und in der Anzeige gefordert sind, können ergänzt werden,
//! - Firmen-/Positionsnamen früherer Bewerbungen im Anschreiben werden gemeldet (nur auf Wunsch ersetzt).
//!
//! Jede Änderung ist einzeln abwählbar; vor dem Übernehmen wird eine Version gesichert.
//! Begriffe der Anzeige, die weder im Dokument noch im Profil belegt sind, werden nur gemeldet.

use crate::discovery::{html_to_text, matching::VOCAB};
use crate::error::{AppError, AppResult};
use crate::matching::{contains_term, content_tokens, extract_requirements, ProfileData};
use chrono::Datelike;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

// ----------------------------------------------------------------------------- Datentypen

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Change {
    pub id: String,
    /// placeholder | date | reorder_bullets | reorder_skills | add_skill | old_company | old_position
    pub kind: String,
    pub label: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
    /// Standardmäßig ausgewählt (und im Workflow automatisch übernommen)
    pub default: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Coverage {
    /// Begriffe der Anzeige, die im Dokument stehen
    pub in_document: Vec<String>,
    /// im Profil belegt, aber nicht im Dokument
    pub in_profile: Vec<String>,
    /// weder im Dokument noch im Profil – nicht behaupten
    pub missing: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Plan {
    pub document_id: i64,
    pub kind: String,
    pub mode: String,
    pub has_job: bool,
    pub changes: Vec<Change>,
    pub coverage: Coverage,
    pub notes: Vec<String>,
}

/// Alles, was die Anpassung braucht – aus der Datenbank geladen oder in Tests direkt gebaut.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub kind: String,
    pub mode: String,
    pub model: Value,
    pub latex: String,
    pub company: String,
    pub position: String,
    pub location: String,
    pub contact: String,
    pub source: String,
    pub industry: String,
    pub job: String,
    /// (Name, Kategorie, Suchbegriffe)
    pub skills: Vec<(String, String, Vec<String>)>,
    pub corpus: String,
    pub other_companies: Vec<String>,
    pub other_positions: Vec<String>,
    pub today: chrono::NaiveDate,
}

impl Input {
    fn is_letter(&self) -> bool {
        matches!(self.kind.as_str(), "cover_letter" | "motivation")
    }
    fn is_latex(&self) -> bool {
        self.mode == "latex"
    }
    fn english(&self) -> bool {
        self.model.pointer("/meta/language").and_then(Value::as_str) == Some("en")
    }
}

// ----------------------------------------------------------------------------- Platzhalter

/// Kanonischer Name → erkannte Schreibweisen (klein)
const PLACEHOLDERS: &[(&str, &[&str])] = &[
    ("Firma", &["firma", "unternehmen", "company", "arbeitgeber", "firmenname"]),
    ("Position", &["position", "stelle", "stellenbezeichnung", "jobtitel", "job", "job title"]),
    ("Ort", &["ort", "standort", "location", "arbeitsort"]),
    ("Ansprechpartner", &["ansprechpartner", "ansprechpartnerin", "ansprechperson", "kontakt", "contact"]),
    ("Anrede", &["anrede", "salutation"]),
    ("Quelle", &["quelle", "source", "stellenbörse", "jobbörse"]),
    ("Branche", &["branche", "industry"]),
    ("Datum", &["datum", "date"]),
];

fn placeholder_value(inp: &Input, canon: &str) -> Option<String> {
    let en = inp.english();
    let v = match canon {
        "Firma" => inp.company.clone(),
        "Position" => inp.position.clone(),
        "Ort" => inp.location.clone(),
        "Ansprechpartner" => inp.contact.clone(),
        // Ohne Geschlechtsangabe: neutrale Anrede; „Sehr geehrte Frau/Sehr geehrter Herr“ wählst du selbst
        "Anrede" => match (inp.contact.trim().is_empty(), en) {
            (true, false) => "Sehr geehrte Damen und Herren".into(),
            (true, true) => "Dear Sir or Madam".into(),
            (false, false) => format!("Guten Tag {}", inp.contact.trim()),
            (false, true) => format!("Dear {}", inp.contact.trim()),
        },
        "Quelle" => inp.source.clone(),
        "Branche" => inp.industry.clone(),
        "Datum" => format_date(inp.today, en),
        _ => String::new(),
    };
    let v = v.trim().to_string();
    (!v.is_empty()).then_some(v)
}

fn placeholder_regex() -> regex::Regex {
    regex::Regex::new(r"\{\{\s*([\p{L}][\p{L} ]{1,29}?)\s*\}\}|\[([\p{L}][\p{L} ]{1,29}?)\]").unwrap()
}

fn canonical(name: &str) -> Option<&'static str> {
    let l = name.trim().to_lowercase();
    PLACEHOLDERS.iter().find(|(_, al)| al.contains(&l.as_str())).map(|(c, _)| *c)
}

fn format_date(d: chrono::NaiveDate, en: bool) -> String {
    if en {
        const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        format!("{} {} {}", d.day(), M[d.month0() as usize], d.year())
    } else {
        d.format("%d.%m.%Y").to_string()
    }
}

/// Maskiert Sonderzeichen für LaTeX-Quelltext.
pub fn latex_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str(r"\textbackslash{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                o.push('\\');
                o.push(c);
            }
            '~' => o.push_str(r"\textasciitilde{}"),
            '^' => o.push_str(r"\textasciicircum{}"),
            _ => o.push(c),
        }
    }
    o
}

// ----------------------------------------------------------------------------- Relevanz

struct Relevance {
    job_lower: String,
    /// Fachbegriffe (Vokabular, Profil-Skills) aus der Anzeige – Gewicht 3
    terms: Vec<String>,
    /// Inhaltswörter der Anforderungen – Gewicht 1 (Wortstamm-Vergleich)
    tokens: Vec<String>,
}

impl Relevance {
    fn new(inp: &Input) -> Self {
        let job = if inp.job.contains('<') { html_to_text(&inp.job) } else { inp.job.clone() };
        let job_lower = job.to_lowercase();
        let mut terms: Vec<String> = VOCAB.iter().filter(|v| contains_term(&job_lower, v)).map(|v| v.to_lowercase()).collect();
        for (n, _, kw) in &inp.skills {
            if std::iter::once(n).chain(kw.iter()).any(|t| contains_term(&job_lower, t)) {
                terms.push(n.to_lowercase());
                terms.extend(kw.iter().map(|k| k.to_lowercase()));
            }
        }
        dedup(&mut terms);
        let mut tokens: Vec<String> = extract_requirements(&job).iter().flat_map(|(t, _)| content_tokens(t)).filter(|t| t.chars().count() >= 5).collect();
        tokens.extend(content_tokens(&inp.position).into_iter().filter(|t| t.chars().count() >= 5));
        dedup(&mut tokens);
        Relevance { job_lower, terms, tokens }
    }

    fn empty(&self) -> bool {
        self.terms.is_empty() && self.tokens.is_empty()
    }

    /// Bezug eines Textes zur Anzeige (Fachbegriffe ×3, Wortstämme ×1).
    fn score(&self, text: &str) -> u32 {
        let l = text.to_lowercase();
        let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric() && c != '+' && c != '#').filter(|w| !w.is_empty()).collect();
        let t = self.terms.iter().filter(|t| contains_term(&l, t)).count() as u32 * 3;
        let k = self.tokens.iter().filter(|tok| {
            let n = tok.chars().count();
            let stem: String = tok.chars().take(n.saturating_sub(2).max(5)).collect();
            words.iter().any(|w| w.starts_with(&stem))
        });
        t + k.count() as u32
    }

    /// Wird ein Kenntnis-Eintrag („Power BI (sehr gut)“) in der Anzeige genannt?
    fn mentions(&self, item: &str, skills: &[(String, String, Vec<String>)]) -> bool {
        let core = item.split('(').next().unwrap_or(item).trim();
        if core.chars().count() < 2 {
            return false;
        }
        if contains_term(&self.job_lower, core) {
            return true;
        }
        skills.iter().any(|(n, _, kw)| n.eq_ignore_ascii_case(core) && kw.iter().any(|k| contains_term(&self.job_lower, k)))
    }
}

fn dedup(v: &mut Vec<String>) {
    let mut seen = HashSet::new();
    v.retain(|x| seen.insert(x.clone()));
}

/// Stabile Sortierung nach absteigendem Wert; None, wenn sich nichts ändert oder nichts passt.
fn reorder(scores: &[u32]) -> Option<Vec<usize>> {
    if scores.len() < 2 || scores.iter().all(|s| *s == 0) {
        return None;
    }
    let mut idx: Vec<usize> = (0..scores.len()).collect();
    idx.sort_by(|a, b| scores[*b].cmp(&scores[*a]));
    (idx.iter().enumerate().any(|(i, x)| i != *x)).then_some(idx)
}

// ----------------------------------------------------------------------------- Kenntnislisten

const SEPARATORS: &[&str] = &[" · ", " | ", " • ", "; ", ", "];

/// Zerlegt „Label: A, B, C“ in (Präfix, Trenner, Einträge). Nur Listen mit mindestens 3 Einträgen.
fn split_list(s: &str) -> Option<(String, &'static str, Vec<String>, String)> {
    let trail_len = s.len() - s.trim_end().len();
    let (body, trail) = s.split_at(s.len() - trail_len);
    let (prefix, rest) = match body.find(": ") {
        Some(i) if body[..i].chars().count() <= 40 && !SEPARATORS.iter().any(|sep| body[..i].contains(sep)) => (body[..i + 2].to_string(), &body[i + 2..]),
        _ => (String::new(), body),
    };
    let sep = SEPARATORS.iter().max_by_key(|sep| rest.matches(*sep).count()).copied()?;
    let items: Vec<String> = rest.split(sep).map(|x| x.trim().to_string()).collect();
    if items.len() < 3 || items.iter().any(|x| x.is_empty() || x.chars().count() > 60) {
        return None;
    }
    Some((prefix, sep, items, trail.to_string()))
}

fn is_skills_heading(h: &str) -> bool {
    let l = h.to_lowercase();
    let lang = ["sprach", "language"].iter().any(|x| l.contains(x));
    !lang && ["kenntnisse", "skills", "kompetenz", "fähigkeiten", "it-", "edv", "software", "tools", "technolog", "qualifikation"].iter().any(|x| l.contains(x))
}

const CATEGORY_LABELS: &[(&str, &[&str])] = &[
    ("domain", &["fachlich", "domain"]),
    ("technical", &["technisch", "technical", "it", "edv", "software", "tools"]),
    ("method", &["methoden", "methods"]),
    ("soft", &["persönlich", "soft skills", "soft"]),
    ("other", &["weitere", "other", "sonstiges"]),
];

// ----------------------------------------------------------------------------- Lauf über das Dokument

struct Run<'a> {
    inp: &'a Input,
    rel: Relevance,
    accept: &'a dyn Fn(&str) -> bool,
    changes: BTreeMap<String, Change>,
    order: Vec<String>,
    /// Kenntnislisten (Pfad, erkannte Kategorie) – Ziel für ergänzte Profil-Skills
    /// Ziele für Ergänzungen: (Pfad, Kategorie, Aufzählung statt Komma-Liste)
    targets: Vec<(String, Option<String>, bool)>,
}

impl Run<'_> {
    fn push(&mut self, c: Change) -> bool {
        let ok = (self.accept)(&c.id);
        if let Some(old) = self.changes.get_mut(&c.id) {
            old.before.extend(c.before);
            old.after.extend(c.after);
        } else {
            self.order.push(c.id.clone());
            self.changes.insert(c.id.clone(), c);
        }
        ok
    }

    /// Ersetzt Platzhalter in einem Text (LaTeX: Werte maskiert).
    fn placeholders(&mut self, s: &str, latex: bool) -> Option<String> {
        let re = placeholder_regex();
        if !re.is_match(s) {
            return None;
        }
        let mut out = String::new();
        let mut last = 0;
        let mut changed = false;
        for cap in re.captures_iter(s) {
            let m = cap.get(0).unwrap();
            let name = cap.get(1).or(cap.get(2)).unwrap().as_str();
            let Some(canon) = canonical(name) else { continue };
            let Some(val) = placeholder_value(self.inp, canon) else { continue };
            let label = if canon == "Anrede" && !self.inp.contact.trim().is_empty() {
                "Platzhalter „Anrede“ (ohne Geschlechtsangabe – bei Bedarf selbst anpassen)".to_string()
            } else {
                format!("Platzhalter „{canon}“ füllen")
            };
            let c = Change { id: format!("ph:{canon}"), kind: "placeholder".into(), label, before: vec![m.as_str().into()], after: vec![val.clone()], default: true };
            if self.push(c) {
                out.push_str(&s[last..m.start()]);
                out.push_str(&if latex { latex_escape(&val) } else { val });
                last = m.end();
                changed = true;
            }
        }
        if !changed {
            return None;
        }
        out.push_str(&s[last..]);
        Some(out)
    }

    /// Ersetzt Firmen-/Positionsnamen früherer Bewerbungen (nur Anschreiben, nicht vorausgewählt).
    fn old_names(&mut self, s: &str, latex: bool) -> Option<String> {
        if !self.inp.is_letter() {
            return None;
        }
        let mut cur = s.to_string();
        let mut cur_lower = cur.to_lowercase();
        let mut changed = false;
        let pairs: Vec<(String, String, &str)> = self
            .inp
            .other_companies
            .iter()
            .map(|c| (c.clone(), self.inp.company.clone(), "old_company"))
            .chain(self.inp.other_positions.iter().map(|p| (p.clone(), self.inp.position.clone(), "old_position")))
            .collect();
        for (old, new, kind) in pairs {
            if old.trim().is_empty() || new.trim().is_empty() || old.eq_ignore_ascii_case(&new) {
                continue;
            }
            // Schneller Vorfilter ohne Regex (viele frühere Bewerbungen, meist kein Treffer)
            if !crate::matching::contains_word(&cur_lower, &old.trim().to_lowercase()) {
                continue;
            }
            let re = regex::Regex::new(&format!(r"(?i)(^|[^\p{{L}}\p{{N}}]){}($|[^\p{{L}}\p{{N}}])", regex::escape(&old))).unwrap();
            let what = if kind == "old_company" { "Unternehmen" } else { "Position" };
            let c = Change {
                id: format!("{kind}:{}", old.to_lowercase()),
                kind: kind.into(),
                label: format!("{what} „{old}“ aus einer früheren Bewerbung durch „{new}“ ersetzen?"),
                before: vec![old.clone()],
                after: vec![new.clone()],
                default: false,
            };
            if self.push(c) {
                let rep = if latex { latex_escape(&new) } else { new.clone() };
                cur = re.replace_all(&cur, |c: &regex::Captures| format!("{}{}{}", &c[1], rep, &c[2])).into_owned();
                cur_lower = cur.to_lowercase();
                changed = true;
            }
        }
        changed.then_some(cur)
    }

    fn text(&mut self, s: &str, latex: bool) -> Option<String> {
        let a = self.placeholders(s, latex);
        let b = self.old_names(a.as_deref().unwrap_or(s), latex);
        b.or(a)
    }
}

fn plain(v: &Value) -> String {
    let mut s = String::new();
    fn walk(v: &Value, s: &mut String) {
        if let Some(t) = v.get("text").and_then(Value::as_str) {
            s.push_str(t);
        }
        if v.get("type").and_then(Value::as_str) == Some("hardBreak") {
            s.push('\n');
        }
        if let Some(c) = v.get("content").and_then(Value::as_array) {
            for (i, x) in c.iter().enumerate() {
                if i > 0 && x.get("text").is_none() {
                    s.push('\n');
                }
                walk(x, s);
            }
        }
    }
    walk(v, &mut s);
    s
}

fn short(s: &str) -> String {
    let t: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 80 {
        format!("{}…", t.chars().take(79).collect::<String>())
    } else {
        t
    }
}

/// Visuelles Modell: rekursiv, `section` = letzte Überschrift auf oberster Ebene.
fn walk_node(run: &mut Run, node: &mut Value, path: &str, section: &str, entry: &str) {
    // Text
    if let Some(t) = node.get("text").and_then(Value::as_str).map(String::from) {
        if let Some(n) = run.text(&t, false) {
            node["text"] = json!(n);
        }
        return;
    }
    let ty = node.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    let cv = matches!(run.inp.kind.as_str(), "cv" | "project_profile");
    let entry_title = if ty == "cvEntry" {
        node.get("content").and_then(Value::as_array).and_then(|c| c.iter().find(|x| x["type"] == "cvTitle")).map(plain).unwrap_or_default()
    } else {
        entry.to_string()
    };
    // Kinder zuerst (Platzhalter), dann Sortierung
    let mut sec = section.to_string();
    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for (i, c) in children.iter_mut().enumerate() {
            if path.is_empty() && c["type"] == "heading" {
                sec = plain(c);
            }
            walk_node(run, c, &format!("{path}/{i}"), &sec, &entry_title);
        }
    }
    if !cv || run.rel.empty() {
        return;
    }
    // Stichpunkte nach Bezug zur Anzeige sortieren
    if ty == "bulletList" {
        let Some(items) = node.get("content").and_then(Value::as_array) else { return };
        let texts: Vec<String> = items.iter().map(plain).collect();
        let scores: Vec<u32> = texts.iter().map(|t| run.rel.score(t)).collect();
        if let Some(order) = reorder(&scores) {
            let where_ = if entry_title.trim().is_empty() { if section.trim().is_empty() { "Liste".to_string() } else { format!("„{}“", section.trim()) } } else { format!("„{}“", short(&entry_title)) };
            let c = Change {
                id: format!("bullets:{path}"),
                kind: "reorder_bullets".into(),
                label: format!("Stichpunkte in {where_} nach Bezug zur Anzeige ordnen"),
                before: texts.iter().map(|t| short(t)).collect(),
                after: order.iter().map(|i| short(&texts[*i])).collect(),
                default: true,
            };
            if run.push(c) {
                let items = node["content"].as_array().unwrap().clone();
                node["content"] = Value::Array(order.iter().map(|i| items[*i].clone()).collect());
            }
        }
    }
    // Aufzählung mit einer Kenntnis je Punkt („• SQL“, „• Python“) – Ziel für Ergänzungen
    if ty == "bulletList" && is_skills_heading(section) {
        let items: Vec<String> = node.get("content").and_then(Value::as_array).map(|c| c.iter().map(plain).collect()).unwrap_or_default();
        if !items.is_empty() && items.iter().all(|t| t.chars().count() <= 40 && split_list(t).is_none() && !t.contains(':')) {
            run.targets.push((path.to_string(), None, true));
        }
    }
    // Kenntnislisten im Abschnitt „Kenntnisse“ o. Ä.
    if ty == "paragraph" && is_skills_heading(section) {
        skills_paragraph(run, node, path);
    }
}

fn skills_paragraph(run: &mut Run, node: &mut Value, path: &str) {
    let Some(content) = node.get("content").and_then(Value::as_array) else { return };
    let Some(last) = content.len().checked_sub(1) else { return };
    let Some(t) = content[last].get("text").and_then(Value::as_str).map(String::from) else { return };
    // Präfix kann ein eigener (fetter) Textknoten sein
    let label_before: String = content[..last].iter().map(plain).collect::<String>();
    let Some((prefix, sep, items, trail)) = split_list(&t) else { return };
    let scores: Vec<u32> = items.iter().map(|x| u32::from(run.rel.mentions(x, &run.inp.skills))).collect();
    let label = format!("{label_before}{prefix}").trim().trim_end_matches(':').to_string();
    if let Some(order) = reorder(&scores) {
        let after: Vec<String> = order.iter().map(|i| items[*i].clone()).collect();
        let c = Change {
            id: format!("skills:{path}"),
            kind: "reorder_skills".into(),
            label: if label.is_empty() { "Kenntnisse aus der Anzeige nach vorn".into() } else { format!("„{label}“: Kenntnisse aus der Anzeige nach vorn") },
            before: vec![items.join(sep)],
            after: vec![after.join(sep)],
            default: true,
        };
        if run.push(c) {
            node["content"][last]["text"] = json!(format!("{prefix}{}{trail}", after.join(sep)));
        }
    }
    // Merken, wohin ergänzt werden kann
    let cat = CATEGORY_LABELS.iter().find(|(_, ls)| ls.iter().any(|l| label.to_lowercase() == *l || label.to_lowercase().starts_with(&format!("{l} ")))).map(|(c, _)| *c);
    run.targets.push((path.to_string(), cat.map(String::from), false));
}

fn node_at<'v>(root: &'v mut Value, path: &str) -> Option<&'v mut Value> {
    let mut cur = root;
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        let i: usize = seg.parse().ok()?;
        cur = cur.get_mut("content")?.get_mut(i)?;
    }
    Some(cur)
}

/// Profil-Skills, die die Anzeige nennt und die im Dokument fehlen, in eine Kenntnisliste aufnehmen.
fn add_skills(run: &mut Run, content: &mut Value, doc_lower: &str) {
    let targets = std::mem::take(&mut run.targets);
    if targets.is_empty() {
        return;
    }
    let wanted: Vec<(String, String)> = run
        .inp
        .skills
        .iter()
        .filter(|(n, _, kw)| std::iter::once(n).chain(kw.iter()).any(|t| contains_term(&run.rel.job_lower, t)))
        .filter(|(n, _, kw)| !std::iter::once(n).chain(kw.iter()).any(|t| contains_term(doc_lower, t)))
        .map(|(n, c, _)| (n.clone(), c.clone()))
        .take(8)
        .collect();
    for (name, cat) in wanted {
        let (target, _, list) = targets.iter().find(|(_, c, _)| c.as_deref() == Some(cat.as_str())).or(targets.first()).cloned().unwrap();
        let Some(node) = node_at(content, &target) else { continue };
        if list {
            let items: Vec<String> = node["content"].as_array().map(|c| c.iter().map(plain).collect()).unwrap_or_default();
            let c = Change {
                id: format!("add:{}", name.to_lowercase()),
                kind: "add_skill".into(),
                label: format!("„{name}“ aus deinem Profil ergänzen (in der Anzeige gefordert)"),
                before: vec![items.join(" · ")],
                after: vec![format!("{} · {name}", items.join(" · "))],
                default: true,
            };
            if run.push(c) {
                if let Some(arr) = node["content"].as_array_mut() {
                    arr.push(json!({"type": "listItem", "content": [{"type": "paragraph", "content": [{"type": "text", "text": name}]}]}));
                }
            }
            continue;
        }
        let Some(last) = node.get("content").and_then(Value::as_array).map(|c| c.len() - 1) else { continue };
        let Some(t) = node["content"][last].get("text").and_then(Value::as_str).map(String::from) else { continue };
        let Some((prefix, sep, items, trail)) = split_list(&t) else { continue };
        let c = Change {
            id: format!("add:{}", name.to_lowercase()),
            kind: "add_skill".into(),
            label: format!("„{name}“ aus deinem Profil ergänzen (in der Anzeige gefordert)"),
            before: vec![items.join(sep)],
            after: vec![format!("{}{sep}{name}", items.join(sep))],
            default: true,
        };
        if run.push(c) {
            node["content"][last]["text"] = json!(format!("{prefix}{}{sep}{name}{trail}", items.join(sep)));
        }
    }
}

/// LaTeX-Projekt: einfache itemize-Umgebungen (ohne Verschachtelung) nach Bezug sortieren.
fn latex_bullets(run: &mut Run, src: &str) -> String {
    let re = regex::Regex::new(r"(?s)(\\begin\{itemize\}(?:\[[^\]]*\])?)(.*?)(\\end\{itemize\})").unwrap();
    let mut out = String::new();
    let mut last = 0;
    for (n, cap) in re.captures_iter(src).enumerate() {
        let body = cap.get(2).unwrap();
        let b = body.as_str();
        if b.contains("\\begin{") {
            continue;
        }
        let Some(first) = b.find("\\item") else { continue };
        let head = &b[..first];
        let tail_ws = &b[b.trim_end().len()..];
        let core = &b[first..b.trim_end().len()];
        let starts: Vec<usize> = core.match_indices("\\item").map(|m| m.0).filter(|i| *i == 0 || core[..*i].ends_with(char::is_whitespace)).collect();
        if starts.len() < 2 {
            continue;
        }
        let chunks: Vec<&str> = starts.iter().enumerate().map(|(k, s)| core[*s..starts.get(k + 1).copied().unwrap_or(core.len())].trim_end()).collect();
        let sep = &core[chunks[0].len()..starts[1]];
        let texts: Vec<String> = chunks.iter().map(|c| c.trim_start_matches("\\item").trim().to_string()).collect();
        let scores: Vec<u32> = texts.iter().map(|t| run.rel.score(t)).collect();
        let Some(order) = reorder(&scores) else { continue };
        let c = Change {
            id: format!("bullets:tex{n}"),
            kind: "reorder_bullets".into(),
            label: format!("Stichpunkte (Liste {}) nach Bezug zur Anzeige ordnen", n + 1),
            before: texts.iter().map(|t| short(t)).collect(),
            after: order.iter().map(|i| short(&texts[*i])).collect(),
            default: true,
        };
        if run.push(c) {
            out.push_str(&src[last..body.start()]);
            out.push_str(head);
            out.push_str(&order.iter().map(|i| chunks[*i]).collect::<Vec<_>>().join(sep));
            out.push_str(tail_ws);
            last = body.end();
        }
    }
    out.push_str(&src[last..]);
    out
}

/// Führt die Anpassung aus. `accept` entscheidet je Änderungs-ID, ob sie angewendet wird;
/// gemeldet werden immer alle möglichen Änderungen.
pub fn run(inp: &Input, accept: &dyn Fn(&str) -> bool) -> (Value, String, Vec<Change>, Coverage, Vec<String>) {
    let mut r = Run { inp, rel: Relevance::new(inp), accept, changes: BTreeMap::new(), order: Vec::new(), targets: Vec::new() };
    let mut model = inp.model.clone();
    let mut latex = inp.latex.clone();
    let mut notes = Vec::new();
    if inp.is_latex() {
        if let Some(n) = r.text(&latex, true) {
            latex = n;
        }
        if matches!(inp.kind.as_str(), "cv" | "project_profile") && !r.rel.empty() {
            latex = latex_bullets(&mut r, &latex);
        }
    } else {
        // Kopfdaten (Empfänger, Betreff, …)
        if let Some(meta) = model.get_mut("meta").and_then(Value::as_object_mut) {
            let keys: Vec<String> = meta.keys().cloned().collect();
            for k in keys {
                if k == "date" {
                    continue;
                }
                if let Some(s) = meta.get(&k).and_then(Value::as_str).map(String::from) {
                    if let Some(n) = r.text(&s, false) {
                        meta.insert(k, json!(n));
                    }
                }
            }
            // Briefdatum
            if inp.is_letter() {
                if let Some(d) = meta.get("date").and_then(Value::as_str).map(String::from) {
                    let today = format_date(inp.today, inp.english());
                    let looks_date = regex::Regex::new(r"^\s*(\d{1,2}\.\d{1,2}\.\d{4}|\d{1,2}\.? [\p{L}]+ \d{4}|[\p{L}]+ \d{1,2}, \d{4})\s*$").unwrap().is_match(&d);
                    let ph = r.placeholders(&d, false);
                    if let Some(n) = ph {
                        meta.insert("date".into(), json!(n));
                    } else if looks_date && d.trim() != today {
                        let c = Change { id: "date".into(), kind: "date".into(), label: "Briefdatum auf heute setzen".into(), before: vec![d.trim().into()], after: vec![today.clone()], default: true };
                        if r.push(c) {
                            meta.insert("date".into(), json!(today));
                        }
                    }
                }
            }
        }
        if let Some(content) = model.get_mut("content") {
            walk_node(&mut r, content, "", "", "");
            if matches!(inp.kind.as_str(), "cv" | "project_profile") && !r.rel.empty() {
                let doc_lower = plain(content).to_lowercase();
                add_skills(&mut r, content, &doc_lower);
            }
        }
    }
    // Abdeckung der Anzeige
    let doc_lower = if inp.is_latex() { latex.to_lowercase() } else { format!("{} {}", plain(model.get("content").unwrap_or(&Value::Null)), model.get("meta").map(|m| m.to_string()).unwrap_or_default()).to_lowercase() };
    let mut cov = Coverage::default();
    let mut seen = HashSet::new();
    for t in VOCAB.iter().map(|v| v.to_string()).chain(inp.skills.iter().map(|s| s.0.clone())) {
        if !contains_term(&r.rel.job_lower, &t) || !seen.insert(t.to_lowercase()) {
            continue;
        }
        if contains_term(&doc_lower, &t) {
            cov.in_document.push(t);
        } else if contains_term(&inp.corpus, &t) {
            cov.in_profile.push(t);
        } else {
            cov.missing.push(t);
        }
    }
    if inp.job.trim().is_empty() {
        notes.push("Keine Stellenanzeige hinterlegt – nur Platzhalter und Datum werden angepasst.".into());
    }
    let left: Vec<String> = placeholder_regex()
        .captures_iter(&if inp.is_latex() { latex.clone() } else { model.to_string() })
        .filter_map(|c| c.get(1).or(c.get(2)).and_then(|m| canonical(m.as_str()).map(|_| c[0].to_string())))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if !left.is_empty() {
        let mut left = left;
        left.sort();
        notes.push(format!("Ohne Wert in der Bewerbung (bitte ergänzen oder selbst ersetzen): {}", left.join(", ")));
    }
    if !cov.missing.is_empty() {
        notes.push("Begriffe der Anzeige ohne Beleg in Dokument und Profil werden nicht eingefügt – nur ergänzen, wenn sie tatsächlich zutreffen.".into());
    }
    let changes = r.order.iter().filter_map(|id| r.changes.get(id).cloned()).map(|mut c| {
        c.before.dedup();
        c.after.dedup();
        c
    });
    (model, latex, changes.collect(), cov, notes)
}

// ----------------------------------------------------------------------------- Datenbank

pub fn load_input(conn: &Connection, document_id: i64) -> AppResult<Input> {
    let row: Option<(String, String, String, String, Option<i64>)> = conn
        .query_row("SELECT kind, mode, model, latex_source, application_id FROM documents WHERE id = ?1", [document_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .optional()?;
    let Some((kind, mode, model, latex, app)) = row else { return Err(AppError::NotFound(format!("Dokument {document_id}"))) };
    let Some(app) = app else { return Err(AppError::Validation("Das Dokument gehört zu keiner Bewerbung – Anpassung nur für Kopien je Bewerbung.".into())) };
    let mut inp = Input { kind, mode, model: serde_json::from_str(&model).unwrap_or(json!({})), latex, today: chrono::Local::now().date_naive(), ..Default::default() };
    let company_id: i64;
    (inp.company, inp.position, inp.location, inp.contact, inp.source, inp.industry, inp.job, company_id) = conn.query_row(
        "SELECT c.name, a.position, CASE WHEN a.location <> '' THEN a.location ELSE c.location END, a.contact_name, a.source, c.industry, a.job_description, c.id
         FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1",
        [app],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
    )?;
    let profile = ProfileData::load(conn)?;
    inp.corpus = profile.corpus();
    inp.skills = profile.skills.into_iter().map(|(n, c, _, kw)| (n, c, kw)).collect();
    let mut st = conn.prepare("SELECT name FROM companies WHERE id <> ?1 AND length(name) >= 3 AND id IN (SELECT company_id FROM applications)")?;
    inp.other_companies = st.query_map([company_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut st = conn.prepare("SELECT DISTINCT position FROM applications WHERE id <> ?1 AND length(position) >= 6")?;
    let pos_lower = inp.position.to_lowercase();
    inp.other_positions = st.query_map([app], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?.into_iter().filter(|p| p.to_lowercase() != pos_lower).collect();
    Ok(inp)
}

pub fn plan(conn: &Connection, document_id: i64) -> AppResult<Plan> {
    let inp = load_input(conn, document_id)?;
    let (_, _, changes, coverage, notes) = run(&inp, &|_| false);
    Ok(Plan { document_id, kind: inp.kind.clone(), mode: inp.mode.clone(), has_job: !inp.job.trim().is_empty(), changes, coverage, notes })
}

#[derive(Serialize, Debug)]
pub struct Applied {
    pub applied: Vec<String>,
    pub model: String,
    pub latex_source: String,
    pub version_id: Option<i64>,
    pub updated_at: String,
}

/// Übernimmt die gewählten Änderungen (oder alle vorausgewählten bei `ids = None`) in einer Transaktion;
/// der vorherige Stand wird als Version gesichert.
pub fn apply(tx: &Transaction, document_id: i64, ids: Option<&[String]>, label: &str) -> AppResult<Applied> {
    let inp = load_input(tx, document_id)?;
    let (_, _, all, _, _) = run(&inp, &|_| false);
    let chosen: HashSet<String> = match ids {
        Some(ids) => ids.iter().filter(|id| all.iter().any(|c| &c.id == *id)).cloned().collect(),
        None => all.iter().filter(|c| c.default).map(|c| c.id.clone()).collect(),
    };
    if chosen.is_empty() {
        let at: String = tx.query_row("SELECT updated_at FROM documents WHERE id = ?1", [document_id], |r| r.get(0))?;
        return Ok(Applied { applied: vec![], model: inp.model.to_string(), latex_source: inp.latex, version_id: None, updated_at: at });
    }
    let (model, latex, _, _, _) = run(&inp, &|id| chosen.contains(id));
    let (old_model, old_latex): (String, String) = tx.query_row("SELECT model, latex_source FROM documents WHERE id = ?1", [document_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    tx.execute("INSERT INTO document_versions (document_id, label, model, latex) VALUES (?1, ?2, ?3, ?4)", params![document_id, label, old_model, old_latex])?;
    let vid = tx.last_insert_rowid();
    let model_s = if inp.is_latex() { old_model } else { model.to_string() };
    tx.execute(
        "UPDATE documents SET model = ?2, latex_source = ?3, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        params![document_id, model_s, latex],
    )?;
    let at: String = tx.query_row("SELECT updated_at FROM documents WHERE id = ?1", [document_id], |r| r.get(0))?;
    let mut applied: Vec<String> = chosen.into_iter().collect();
    applied.sort();
    Ok(Applied { applied, model: model_s, latex_source: latex, version_id: Some(vid), updated_at: at })
}

pub enum Copy {
    Existing(i64),
    Created(i64),
    NoMaster,
}

/// Kopie des jüngsten Master-Dokuments für eine Bewerbung (Empfänger/Betreff übernommen).
/// Eine vorhandene Kopie derselben Art wird wiederverwendet.
pub fn copy_from_master(tx: &Transaction, app: i64, kind: &str, kind_label: &str) -> AppResult<Copy> {
    if let Some(id) = tx.query_row("SELECT id FROM documents WHERE application_id = ?1 AND kind = ?2 ORDER BY id LIMIT 1", params![app, kind], |r| r.get::<_, i64>(0)).optional()? {
        return Ok(Copy::Existing(id));
    }
    let master: Option<(i64, String, String, String, bool)> = tx
        .query_row(
            "SELECT id, mode, model, latex_source, trusted FROM documents WHERE is_master = 1 AND kind = ?1 ORDER BY updated_at DESC LIMIT 1",
            [kind],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let Some((mid, mode, model, latex, trusted)) = master else { return Ok(Copy::NoMaster) };
    let (position, company): (String, String) = tx.query_row("SELECT a.position, c.name FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1", [app], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut model_v: Value = serde_json::from_str(&model).unwrap_or(json!({}));
    if matches!(kind, "cover_letter" | "motivation") {
        if let Some(meta) = model_v.get_mut("meta").and_then(Value::as_object_mut) {
            let en = meta.get("language").and_then(Value::as_str) == Some("en");
            if meta.get("recipient").and_then(Value::as_str).map_or(true, |s| s.trim().is_empty()) {
                meta.insert("recipient".into(), json!(company));
            }
            // Betreff mit Platzhalter bleibt dem Muster überlassen (wird beim Anpassen gefüllt)
            let has_ph = meta.get("subject").and_then(Value::as_str).is_some_and(|s| placeholder_regex().is_match(s));
            if !has_ph {
                meta.insert("subject".into(), json!(format!("{} {position}", if en { "Application for the position of" } else { "Bewerbung als" })));
            }
        }
    }
    tx.execute(
        "INSERT INTO documents (title, kind, application_id, is_master, parent_id, mode, model, latex_source, trusted) VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?7, ?8)",
        params![format!("{kind_label} – {company}"), kind, app, mid, mode, model_v.to_string(), latex, trusted],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute("INSERT INTO document_assets (document_id, name, mime, size, data) SELECT ?1, name, mime, size, data FROM document_assets WHERE document_id = ?2", params![id, mid])?;
    Ok(Copy::Created(id))
}

/// Noch nie bearbeitet (seit dem Anlegen unverändert, keine Versionen)?
pub fn untouched(conn: &Connection, document_id: i64) -> AppResult<bool> {
    Ok(conn.query_row(
        "SELECT d.updated_at = d.created_at AND NOT EXISTS (SELECT 1 FROM document_versions v WHERE v.document_id = d.id) FROM documents d WHERE d.id = ?1",
        [document_id],
        |r| r.get(0),
    )?)
}

/// Lebenslauf und Anschreiben aus den Mustern erstellen und an die Anzeige anpassen (ein Klick).
/// Bereits vorhandene, bearbeitete Kopien werden nicht verändert.
pub fn prepare(conn: &mut Connection, app: i64) -> AppResult<Value> {
    let tx = conn.transaction()?;
    let mut docs = Vec::new();
    for (kind, label) in [("cv", "Lebenslauf"), ("cover_letter", "Anschreiben")] {
        match copy_from_master(&tx, app, kind, label)? {
            Copy::NoMaster => docs.push(json!({"kind": kind, "status": "no_master", "message": format!("Kein Master-{label} – im Document Studio ein Dokument als Master markieren")})),
            Copy::Existing(id) if !untouched(&tx, id)? => docs.push(json!({"kind": kind, "document_id": id, "status": "kept", "message": format!("{label} ist bereits bearbeitet – Vorschläge im Document Studio unter „Anzeige“")})),
            Copy::Existing(id) | Copy::Created(id) => {
                let a = apply(&tx, id, None, "Vor Anpassung an die Anzeige")?;
                docs.push(json!({"kind": kind, "document_id": id, "status": "tailored", "applied": a.applied.len(), "message": format!("{label}: {} Anpassung(en)", a.applied.len())}));
            }
        }
    }
    tx.commit()?;
    Ok(json!({"documents": docs}))
}

// ----------------------------------------------------------------------------- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn p(t: &str) -> Value {
        json!({"type": "paragraph", "content": [{"type": "text", "text": t}]})
    }
    fn bullets(items: &[&str]) -> Value {
        json!({"type": "bulletList", "content": items.iter().map(|t| json!({"type": "listItem", "content": [p(t)]})).collect::<Vec<_>>()})
    }

    fn base() -> Input {
        Input {
            company: "Nordlicht Analytics GmbH".into(),
            position: "Data Analyst (m/w/d)".into(),
            location: "Hamburg".into(),
            job: "Data Analyst\nIhr Profil:\n- Sehr gute Kenntnisse in SQL und Power BI\n- Erfahrung im Reporting und in der Datenvisualisierung\n- Englisch fließend".into(),
            skills: vec![("SQL".into(), "technical".into(), vec![]), ("Power BI".into(), "technical".into(), vec![]), ("Python".into(), "technical".into(), vec![])],
            corpus: "sql power bi python excel reporting".into(),
            today: chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap(),
            ..Default::default()
        }
    }

    #[test]
    fn letter_placeholders_date_and_old_company() {
        let mut inp = base();
        inp.kind = "cover_letter".into();
        inp.mode = "visual".into();
        inp.other_companies = vec!["Musterhandel AG".into()];
        inp.model = json!({"version": 1, "meta": {"language": "de", "date": "01.03.2026", "subject": "Bewerbung als {{Position}}", "recipient": "[Firma]\n{{Ansprechpartner}}"},
            "content": {"type": "doc", "content": [p("{{Anrede}},"), p("bei der Musterhandel AG möchte ich als {{Position}} in {{Ort}} beginnen."), p("Ich nutze [utf8] nicht.")]}});
        let (m, _, changes, _, notes) = run(&inp, &|id| id != "old_company:musterhandel ag");
        let ids: Vec<&str> = changes.iter().map(|c| c.id.as_str()).collect();
        assert!(ids.contains(&"ph:Position") && ids.contains(&"ph:Firma") && ids.contains(&"ph:Ort") && ids.contains(&"ph:Anrede") && ids.contains(&"date"));
        assert_eq!(m["meta"]["subject"], "Bewerbung als Data Analyst (m/w/d)");
        assert_eq!(m["meta"]["date"], "05.12.2026");
        assert_eq!(m["content"]["content"][0]["content"][0]["text"], "Sehr geehrte Damen und Herren,");
        // Ansprechpartner ohne Wert bleibt stehen und wird gemeldet
        assert!(m["meta"]["recipient"].as_str().unwrap().starts_with("Nordlicht Analytics GmbH\n{{Ansprechpartner}}"));
        assert!(notes.iter().any(|n| n.contains("{{Ansprechpartner}}")));
        // Alte Firma: gemeldet, nicht vorausgewählt, hier nicht übernommen
        let old = changes.iter().find(|c| c.kind == "old_company").unwrap();
        assert!(!old.default);
        assert!(m["content"]["content"][1]["content"][0]["text"].as_str().unwrap().contains("Musterhandel AG"));
        // Unbekannte eckige Klammern bleiben unverändert
        assert_eq!(m["content"]["content"][2]["content"][0]["text"], "Ich nutze [utf8] nicht.");
        // Mit Auswahl wird ersetzt
        let (m2, _, _, _, _) = run(&inp, &|_| true);
        assert!(m2["content"]["content"][1]["content"][0]["text"].as_str().unwrap().contains("Nordlicht Analytics GmbH"));
    }

    #[test]
    fn cv_bullets_and_skills_follow_the_job_without_inventing() {
        let mut inp = base();
        inp.kind = "cv".into();
        inp.mode = "visual".into();
        inp.model = json!({"version": 1, "meta": {}, "content": {"type": "doc", "content": [
            {"type": "heading", "attrs": {"level": 1}, "content": [{"type": "text", "text": "Berufserfahrung"}]},
            {"type": "cvEntry", "content": [{"type": "cvDate", "content": [{"type": "text", "text": "2023 – heute"}]}, {"type": "cvTitle", "content": [{"type": "text", "text": "Werkstudent Controlling"}]},
                bullets(&["Organisation von Teamevents", "Aufbau von Power BI Dashboards für das Reporting", "Datenabfragen mit SQL"])]},
            {"type": "heading", "attrs": {"level": 1}, "content": [{"type": "text", "text": "Kenntnisse"}]},
            {"type": "paragraph", "content": [{"type": "text", "text": "Technisch: ", "marks": [{"type": "bold"}]}, {"type": "text", "text": "Excel, Python, SQL"}]},
            {"type": "heading", "attrs": {"level": 1}, "content": [{"type": "text", "text": "Sprachen"}]},
            p("Deutsch (Muttersprache), Englisch (C1), Spanisch (A2)")
        ]}});
        let (m, _, changes, cov, _) = run(&inp, &|_| true);
        let list = &m["content"]["content"][1]["content"][2]["content"];
        assert_eq!(plain(&list[0]), "Aufbau von Power BI Dashboards für das Reporting");
        assert_eq!(plain(&list[2]), "Organisation von Teamevents");
        // SQL nach vorn, Power BI (im Profil, in der Anzeige, nicht im Dokument?) – steht schon in einem Stichpunkt → nicht ergänzen
        assert_eq!(m["content"]["content"][3]["content"][1]["text"], "SQL, Excel, Python");
        assert!(!changes.iter().any(|c| c.kind == "add_skill"), "{changes:?}");
        // Sprachen werden nicht umsortiert
        assert_eq!(m["content"]["content"][5]["content"][0]["text"], "Deutsch (Muttersprache), Englisch (C1), Spanisch (A2)");
        assert!(cov.in_document.iter().any(|t| t == "SQL"));
        // Nichts erfunden: alle Texte des Ergebnisses stammen aus dem Original
        let orig = plain(&inp.model["content"]);
        let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(words(&plain(&m["content"])), words(&orig));
    }

    #[test]
    fn profile_skill_is_added_only_when_job_and_profile_have_it() {
        let mut inp = base();
        inp.kind = "cv".into();
        inp.mode = "visual".into();
        inp.job.push_str("\n- Kenntnisse in Tableau von Vorteil");
        inp.model = json!({"version": 1, "meta": {}, "content": {"type": "doc", "content": [
            {"type": "heading", "content": [{"type": "text", "text": "IT-Kenntnisse"}]},
            p("Excel, Python, SQL")
        ]}});
        let (m, _, changes, cov, _) = run(&inp, &|_| true);
        let add: Vec<&Change> = changes.iter().filter(|c| c.kind == "add_skill").collect();
        assert_eq!(add.len(), 1);
        assert_eq!(add[0].id, "add:power bi");
        assert_eq!(m["content"]["content"][1]["content"][0]["text"], "SQL, Excel, Python, Power BI");
        // Tableau steht weder im Profil noch im Dokument → nur gemeldet
        assert!(cov.missing.iter().any(|t| t == "Tableau"));
        assert!(!plain(&m["content"]).contains("Tableau"));
    }

    #[test]
    fn skills_as_bullet_points_are_sorted_and_extended() {
        let mut inp = base();
        inp.kind = "cv".into();
        inp.mode = "visual".into();
        inp.model = json!({"version": 1, "meta": {}, "content": {"type": "doc", "content": [
            {"type": "heading", "content": [{"type": "text", "text": "IT-Kenntnisse"}]},
            bullets(&["Excel", "Python", "SQL"])
        ]}});
        let (m, _, changes, _, _) = run(&inp, &|_| true);
        assert!(changes.iter().any(|c| c.id == "add:power bi"), "{changes:?}");
        let items: Vec<String> = m["content"]["content"][1]["content"].as_array().unwrap().iter().map(plain).collect();
        assert_eq!(items, ["SQL", "Excel", "Python", "Power BI"]);
        // Erfahrungs-Stichpunkte (lange Sätze) sind kein Ergänzungsziel
        inp.model["content"]["content"][1] = bullets(&["Aufbau von Dashboards für den Vertrieb mit wöchentlichem Reporting", "Datenbereinigung"]);
        let (_, _, changes, _, _) = run(&inp, &|_| true);
        assert!(!changes.iter().any(|c| c.kind == "add_skill"), "{changes:?}");
    }

    #[test]
    fn latex_project_placeholders_are_escaped_and_items_sorted() {
        let mut inp = base();
        inp.kind = "cv".into();
        inp.mode = "latex".into();
        inp.company = "Müller & Söhne".into();
        inp.latex = "\\documentclass{article}\\begin{document}\nBei {{Firma}}\n\\begin{itemize}\n  \\item Teamevents organisiert\n  \\item SQL-Abfragen und Power BI Berichte % wichtig\n\\end{itemize}\n\\end{document}\n".into();
        let (_, l, changes, _, _) = run(&inp, &|_| true);
        assert!(l.contains("Bei Müller \\& Söhne"));
        assert!(l.contains("\\begin{itemize}\n  \\item SQL-Abfragen und Power BI Berichte % wichtig\n  \\item Teamevents organisiert\n\\end{itemize}"), "{l}");
        assert!(changes.iter().any(|c| c.kind == "reorder_bullets"));
        // Nichts gewählt → unverändert
        let (_, l2, _, _, _) = run(&inp, &|_| false);
        assert_eq!(l2, inp.latex);
    }

    #[test]
    fn database_prepare_copies_masters_and_keeps_edited_copies() {
        let db = crate::db::Db::open_in_memory().unwrap();
        crate::matching::tests::seed_application(&db);
        let app = 1;
        let mut conn = db.conn();
        let letter = json!({"version": 1, "template": "builtin:letter-classic", "meta": {"language": "de", "date": "01.01.2026", "subject": "Bewerbung als {{Position}}"}, "settings": {},
            "content": {"type": "doc", "content": [p("Sehr geehrte Damen und Herren,"), p("hiermit bewerbe ich mich bei {{Firma}}.")]}});
        conn.execute("INSERT INTO documents (title, kind, is_master, model) VALUES ('Muster', 'cover_letter', 1, ?1)", [letter.to_string()]).unwrap();
        let r = prepare(&mut conn, app).unwrap();
        let docs = r["documents"].as_array().unwrap();
        assert_eq!(docs[0]["status"], "no_master");
        assert_eq!(docs[1]["status"], "tailored");
        let id = docs[1]["document_id"].as_i64().unwrap();
        let (model, versions): (String, i64) = conn.query_row("SELECT model, (SELECT count(*) FROM document_versions WHERE document_id = ?1) FROM documents WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert!(!model.contains("{{Firma}}") && !model.contains("{{Position}}"), "{model}");
        assert_eq!(versions, 1);
        // Zweiter Aufruf: bearbeitete Kopie bleibt unangetastet
        let r2 = prepare(&mut conn, app).unwrap();
        assert_eq!(r2["documents"][1]["status"], "kept");
        let p = plan(&conn, id).unwrap();
        assert!(p.changes.iter().all(|c| c.kind != "placeholder"));
    }
}

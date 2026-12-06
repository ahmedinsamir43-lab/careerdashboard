//! Regelbasierter Lebenslauf-Import aus LaTeX (ohne KI). Liest die übliche Struktur
//! `\section*{…}` mit Einträgen `\textbf{Firma} \hfill Ort \\ \textit{Rolle} \hfill Zeitraum`
//! plus `itemize`, Kenntniszeilen `\item \textbf{Kategorie:} a, b (x, y)` und moderncv `\cventry`.
//! Ergebnis im Format des KI-Imports (Vorschau, Übernahme erst nach Bestätigung). Nur was im
//! Quelltext steht – keine Ergänzungen, Sprachniveaus nur bei ausdrücklicher Angabe.

use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

use crate::tailor::{label_category, split_top};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Summary,
    Experience,
    Education,
    Projects,
    Skills,
    Languages,
    Certificates,
    Other,
}

fn section_kind(title: &str) -> Kind {
    let t = title.to_lowercase();
    let has = |xs: &[&str]| xs.iter().any(|x| t.contains(x));
    if has(&["projekt", "project"]) {
        Kind::Projects
    } else if has(&["erfahrung", "experience", "beruf", "praxis", "werdegang", "employment", "tätigkeit"]) {
        Kind::Experience
    } else if has(&["ausbildung", "bildung", "studium", "education", "schule"]) {
        Kind::Education
    } else if has(&["zertifik", "certific", "weiterbildung", "fortbildung", "lizenz"]) {
        Kind::Certificates
    } else if has(&["sprach", "language"]) && !has(&["kenntnis", "skill", "fähigkeit"]) {
        Kind::Languages
    } else if has(&["kenntnis", "skill", "fähigkeit", "kompetenz", "qualifikation", "tools"]) {
        Kind::Skills
    } else if has(&["profil", "profile", "über mich", "about", "summary", "kurzprofil"]) {
        Kind::Summary
    } else {
        Kind::Other
    }
}

/// Kommentare entfernen (`%` ohne vorangestellten Backslash) und auf den Dokumentkörper kürzen.
fn body(src: &str) -> String {
    let src = src.replace("\r\n", "\n");
    let mut out = String::with_capacity(src.len());
    for line in src.lines() {
        let b = line.as_bytes();
        let cut = (0..b.len()).find(|&i| b[i] == b'%' && (i == 0 || b[i - 1] != b'\\')).unwrap_or(b.len());
        out.push_str(&line[..cut]);
        out.push('\n');
    }
    let start = out.find("\\begin{document}").map(|i| i + "\\begin{document}".len()).unwrap_or(0);
    let end = out.find("\\end{document}").unwrap_or(out.len());
    out[start..end.max(start)].to_string()
}

/// LaTeX-Fragment → Klartext (eine Zeile).
fn clean(s: &str) -> String {
    static WRAP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\(?:textbf|textit|emph|underline|textsc|text|mbox|small|footnotesize|large|Large|LARGE)\s*\{([^{}]*)\}").unwrap());
    static HREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\href\s*\{[^{}]*\}\s*\{([^{}]*)\}").unwrap());
    static CMD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\[a-zA-Z@]+\*?(\[[^\]]*\])?").unwrap());
    static SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\(?:vspace|hspace|rule|includegraphics|profilbild|label)\*?(\[[^\]]*\])?(\{[^{}]*\})+").unwrap());
    let s = SPACE.replace_all(s, " ");
    let mut s = s.replace("$\\cdot$", "·").replace("\\cdot", "·").replace("\\,", " ").replace("\\\\", " ").replace("\\hfill", " ");
    s = HREF.replace_all(&s, "$1").into_owned();
    loop {
        let n = WRAP.replace_all(&s, "$1").into_owned();
        if n == s {
            break;
        }
        s = n;
    }
    for (a, b) in [("\\&", "&"), ("\\%", "%"), ("\\#", "#"), ("\\_", "_"), ("\\$", "$"), ("---", "—"), ("--", "–"), ("~", " ")] {
        s = s.replace(a, b);
    }
    let s = CMD.replace_all(&s, " ");
    let s: String = s.chars().filter(|c| *c != '{' && *c != '}' && *c != '$').collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(|c: char| c == ',' || c == ';' || c.is_whitespace()).to_string()
}

const MONTHS: &[(&str, u32)] = &[
    ("januar", 1), ("january", 1), ("jan", 1), ("februar", 2), ("february", 2), ("feb", 2), ("märz", 3), ("maerz", 3), ("march", 3), ("mär", 3), ("mar", 3), ("mrz", 3),
    ("april", 4), ("apr", 4), ("mai", 5), ("may", 5), ("juni", 6), ("june", 6), ("jun", 6), ("juli", 7), ("july", 7), ("jul", 7), ("august", 8), ("aug", 8),
    ("september", 9), ("sept", 9), ("sep", 9), ("oktober", 10), ("october", 10), ("okt", 10), ("oct", 10), ("november", 11), ("nov", 11), ("dezember", 12), ("december", 12), ("dez", 12), ("dec", 12),
];

/// Zeitraum: (Beginn, Ende, aktuell)
type Period = (Option<String>, Option<String>, bool);

/// Einzeldatum → `YYYY-MM` bzw. `YYYY`.
fn date(s: &str) -> Option<String> {
    static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(\d{1,2})\.)?(\d{1,2})[./](\d{4})$").unwrap());
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([[:alpha:]ä]+)\.?\s+(\d{4})$").unwrap());
    let s = s.trim().trim_end_matches('.').trim();
    if let Some(c) = NUM.captures(s) {
        let m: u32 = c[2].parse().ok()?;
        return (1..=12).contains(&m).then(|| format!("{}-{m:02}", &c[3]));
    }
    if let Some(c) = WORD.captures(s) {
        let w = c[1].to_lowercase();
        let m = MONTHS.iter().find(|(n, _)| *n == w)?.1;
        return Some(format!("{}-{m:02}", &c[2]));
    }
    (s.len() == 4 && s.chars().all(|c| c.is_ascii_digit())).then(|| s.to_string())
}

/// Zeitraum → (Beginn, Ende, aktuell). None, wenn der Text kein Zeitraum/Datum ist.
fn period(s: &str) -> Option<Period> {
    let s = s.trim();
    let l = s.to_lowercase();
    let now = |x: &str| ["heute", "jetzt", "present", "today", "now", "laufend", "aktuell"].contains(&x.trim().trim_end_matches('.'));
    if let Some(rest) = l.strip_prefix("seit ").or_else(|| l.strip_prefix("since ")) {
        return date(rest).map(|d| (Some(d), None, true));
    }
    for sep in [" – ", " — ", " - ", " bis ", "–", "—", " to "] {
        if let Some((a, b)) = l.split_once(sep) {
            let start = date(a)?;
            return if now(b) { Some((Some(start), None, true)) } else { date(b).map(|e| (Some(start), Some(e), false)) };
        }
    }
    date(&l).map(|d| (None, Some(d), false))
}

/// `\begin{itemize}…\end{itemize}` → Einträge (Klartext). Gibt auch den Rest ohne Listen zurück.
fn items_and_rest(s: &str) -> (Vec<String>, String) {
    static LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\\begin\{(?:itemize|enumerate|cvitems)\}(?:\[[^\]]*\])?(.*?)\\end\{(?:itemize|enumerate|cvitems)\}").unwrap());
    let mut items = Vec::new();
    for c in LIST.captures_iter(s) {
        items.extend(c[1].split("\\item").skip(1).map(raw_trim).filter(|x| !x.is_empty()).map(String::from));
    }
    (items, LIST.replace_all(s, "\n").into_owned())
}

fn raw_trim(s: &str) -> &str {
    s.trim()
}

/// `\textbf{Label:} Text` bzw. `Label: Text` → (Label, Text).
fn labelled(item: &str) -> (Option<String>, String) {
    static BOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\\textbf\s*\{((?:[^{}]|\{[^{}]*\})*)\}\s*:?\s*").unwrap());
    if let Some(c) = BOLD.captures(item) {
        let label = clean(&c[1]).trim_end_matches(':').trim().to_string();
        return (Some(label), item[c.get(0).unwrap().end()..].to_string());
    }
    let plain = clean(item);
    match plain.split_once(": ") {
        Some((a, b)) if a.chars().count() <= 40 => (Some(a.to_string()), b.to_string()),
        _ => (None, item.to_string()),
    }
}

/// `{…}`-Argumente ab Position `at` (mehrere hintereinander).
fn args(s: &str, mut at: usize, n: usize) -> Option<(Vec<String>, usize)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    while out.len() < n {
        while at < b.len() && (b[at] as char).is_whitespace() {
            at += 1;
        }
        if b.get(at) != Some(&b'{') {
            return None;
        }
        let (mut depth, start) = (0i32, at + 1);
        loop {
            match b.get(at)? {
                b'\\' => at += 1,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        out.push(s[start..at].to_string());
        at += 1;
    }
    Some((out, at))
}

struct Entry {
    org: String,
    org_side: String,
    role: String,
    role_side: String,
    items: Vec<String>,
    extra: String,
}

/// Einträge einer Abschnitts: Kopf `\textbf{A} \hfill B \\ \textit{C} \hfill D` + Liste.
fn entries(sec: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    // moderncv: \cventry{Zeit}{Rolle}{Firma}{Ort}{Note}{Beschreibung}
    let mut from = 0;
    while let Some(off) = sec[from..].find("\\cventry") {
        let at = from + off + "\\cventry".len();
        let at = if sec[at..].trim_start().starts_with('[') { sec[at..].find(']').map(|i| at + i + 1).unwrap_or(at) } else { at };
        match args(sec, at, 6) {
            Some((a, end)) => {
                let (items, rest) = items_and_rest(&a[5]);
                out.push(Entry { org: clean(&a[2]), org_side: clean(&a[3]), role: clean(&a[1]), role_side: clean(&a[0]), items, extra: format!("{}\n{}", a[4], rest) });
                from = end;
            }
            None => from = at,
        }
    }
    if !out.is_empty() {
        return out;
    }
    // Blöcke ab Zeilen, die mit \textbf{ beginnen (nicht in Listen)
    let mut blocks: Vec<String> = Vec::new();
    let mut in_list = 0i32;
    for line in sec.lines() {
        let t = line.trim_start();
        if in_list == 0 && (t.starts_with("\\textbf{") || t.starts_with("{\\bfseries")) {
            blocks.push(String::new());
        }
        in_list += line.matches("\\begin{itemize}").count() as i32 + line.matches("\\begin{enumerate}").count() as i32;
        in_list -= line.matches("\\end{itemize}").count() as i32 + line.matches("\\end{enumerate}").count() as i32;
        if let Some(b) = blocks.last_mut() {
            b.push_str(line);
            b.push('\n');
        }
    }
    for b in blocks {
        let (items, head) = items_and_rest(&b);
        let mut lines = head.split("\\\\").map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with("\\vspace"));
        let split = |l: &str| -> (String, String) {
            match l.split_once("\\hfill") {
                Some((a, b)) => (clean(a), clean(b)),
                None => (clean(l), String::new()),
            }
        };
        let (org, org_side) = lines.next().map(split).unwrap_or_default();
        let (role, role_side) = lines.next().map(split).unwrap_or_default();
        let extra: Vec<String> = lines.map(clean).filter(|l| !l.is_empty()).collect();
        if !org.is_empty() {
            out.push(Entry { org, org_side, role, role_side, items, extra: extra.join("\n") });
        }
    }
    out
}

/// Ort und Zeitraum aus den beiden rechten Spalten (Reihenfolge je Vorlage verschieden).
fn place_and_period(e: &Entry) -> (String, Option<Period>) {
    match (period(&e.role_side), period(&e.org_side)) {
        (Some(p), _) => (e.org_side.clone(), Some(p)),
        (None, Some(p)) => (e.role_side.clone(), Some(p)),
        _ => (if e.org_side.is_empty() { e.role_side.clone() } else { e.org_side.clone() }, None),
    }
}

fn bullet_text(items: &[String]) -> String {
    items
        .iter()
        .map(|i| {
            let (label, text) = labelled(i);
            let text = clean(&text);
            match label {
                Some(l) if !text.is_empty() => format!("• {l}: {text}"),
                Some(l) => format!("• {l}"),
                None => format!("• {text}"),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn level_of(paren: &str) -> Option<&'static str> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([ABC][12])\b").unwrap());
    if let Some(c) = CODE.captures(paren) {
        return ["A1", "A2", "B1", "B2", "C1", "C2"].into_iter().find(|x| *x == &c[1]);
    }
    let l = paren.to_lowercase();
    (l.contains("muttersprach") || l.contains("native") || l.contains("mother tongue")).then_some("native")
}

/// „Deutsch (Muttersprache), Englisch (C1) & Tigrinya“ → Sprachen mit ausdrücklich genanntem Niveau.
fn languages(list: &str) -> Vec<Value> {
    let flat = clean(list).replace(" & ", ", ").replace(" und ", ", ").replace(" and ", ", ").replace(" · ", ", ");
    split_top(&flat, ",")
        .into_iter()
        .filter_map(|p| {
            let p = p.trim().trim_end_matches('.');
            let (name, paren) = match p.split_once('(') {
                Some((n, r)) => (n.trim(), r.trim_end_matches(')')),
                None => match p.split_once(" – ").or_else(|| p.split_once(": ")) {
                    Some((n, r)) => (n.trim(), r),
                    None => (p, ""),
                },
            };
            let ok = !name.is_empty() && name.chars().count() <= 30 && name.chars().next().is_some_and(char::is_alphabetic);
            ok.then(|| {
                let mut v = json!({ "language": name });
                if let Some(l) = level_of(paren) {
                    v["level"] = json!(l);
                }
                v
            })
        })
        .collect()
}

fn skill_list(list: &str, category: &str) -> Vec<Value> {
    split_top(&clean(list), ",")
        .into_iter()
        .map(|s| s.trim().trim_end_matches('.').trim())
        .filter(|s| !s.is_empty() && s.chars().count() <= 100)
        .map(|s| json!({ "name": s, "category": category }))
        .collect()
}

fn is_hobby(label: &str) -> bool {
    let l = label.to_lowercase();
    ["interesse", "hobby", "hobbies", "freizeit", "interests"].iter().any(|x| l.contains(x))
}

/// Liest einen LaTeX-Lebenslauf regelbasiert. `_warnings` nennt, was nicht übernommen wurde.
pub fn parse_latex_cv(src: &str) -> Value {
    static SECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\(?:section|cvsection)\*?\s*\{((?:[^{}]|\{[^{}]*\})*)\}").unwrap());
    let body = body(src);
    let heads: Vec<(usize, usize, String)> = SECTION.captures_iter(&body).map(|c| {
        let m = c.get(0).unwrap();
        (m.start(), m.end(), clean(&c[1]))
    }).collect();
    let (mut summary, mut exp, mut edu, mut proj, mut skills, mut langs, mut certs, mut skipped) = (String::new(), vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    for (i, (_, end, title)) in heads.iter().enumerate() {
        let sec = &body[*end..heads.get(i + 1).map(|h| h.0).unwrap_or(body.len())];
        match section_kind(title) {
            Kind::Summary => {
                let (items, rest) = items_and_rest(sec);
                let mut parts: Vec<String> = rest.split("\n\n").map(clean).filter(|p| !p.is_empty()).collect();
                parts.extend(items.iter().map(|i| clean(i)));
                summary = parts.join("\n\n");
            }
            Kind::Experience => {
                for e in entries(sec) {
                    let (location, p) = place_and_period(&e);
                    let (start, end, current) = p.unwrap_or((None, None, false));
                    let mut description = bullet_text(&e.items);
                    if !e.extra.trim().is_empty() {
                        description = format!("{}\n{description}", clean(&e.extra)).trim().to_string();
                    }
                    exp.push(json!({ "company": e.org, "title": e.role, "location": location, "start_date": start, "end_date": end, "current": current, "description": description }));
                }
            }
            Kind::Education => {
                static GRADE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:gesamtnote|abschlussnote|note|grade|gpa)\s*:?\s*([0-9][.,][0-9]{1,2}|[0-9])").unwrap());
                for e in entries(sec) {
                    let (location, p) = place_and_period(&e);
                    let (start, end, current) = p.unwrap_or((None, None, false));
                    let (degree, field) = match e.role.split_once(" – ").or_else(|| e.role.split_once(" - ")) {
                        Some((d, f)) => (d.trim().to_string(), f.trim().to_string()),
                        None => (e.role.clone(), String::new()),
                    };
                    let all = format!("{} {}", e.items.iter().map(|i| clean(i)).collect::<Vec<_>>().join(" "), clean(&e.extra));
                    let grade = GRADE.captures(&all).map(|c| c[1].to_string()).unwrap_or_default();
                    let description = bullet_text(&e.items);
                    edu.push(json!({ "institution": e.org, "degree": degree, "field": field, "location": location, "start_date": start, "end_date": if current { None } else { end }, "current": current, "grade": grade, "description": description }));
                }
            }
            Kind::Projects => {
                let (items, _) = items_and_rest(sec);
                for it in items {
                    let (label, text) = labelled(&it);
                    match label {
                        Some(name) => proj.push(json!({ "name": name, "context": clean(&text) })),
                        None => {
                            let t = clean(&it);
                            proj.push(json!({ "name": t.chars().take(80).collect::<String>(), "context": if t.chars().count() > 80 { t.clone() } else { String::new() } }));
                        }
                    }
                }
                for e in entries(sec) {
                    let (_, p) = place_and_period(&e);
                    let (start, end, _) = p.unwrap_or((None, None, false));
                    proj.push(json!({ "name": e.org, "role": e.role, "context": bullet_text(&e.items), "start_date": start, "end_date": end }));
                }
            }
            Kind::Skills | Kind::Languages | Kind::Certificates => {
                let kind = section_kind(title);
                let (items, rest) = items_and_rest(sec);
                let lines: Vec<String> = if items.is_empty() { rest.split("\\\\").chain(std::iter::empty()).flat_map(|l| l.split('\n').map(String::from).collect::<Vec<_>>()).filter(|l| !clean(l).is_empty()).collect() } else { items };
                for it in lines {
                    let (label, text) = labelled(&it);
                    let l = label.clone().unwrap_or_default();
                    let ll = l.to_lowercase();
                    if kind == Kind::Languages || ll.contains("sprach") || ll.contains("language") {
                        langs.extend(languages(if kind == Kind::Languages && label.is_none() { &it } else { &text }));
                    } else if kind == Kind::Certificates || ll.contains("zertifik") || ll.contains("certific") {
                        certs.extend(split_top(&clean(if label.is_some() && kind != Kind::Certificates { &text } else { &it }), ",").into_iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).map(|c| json!({ "name": c })));
                    } else if is_hobby(&l) {
                        skipped.push(format!("„{l}“ nicht übernommen (keine Fachkenntnis)"));
                    } else {
                        let cat = label_category(&l).unwrap_or("other");
                        skills.extend(skill_list(if label.is_some() { &text } else { &it }, cat));
                    }
                }
            }
            Kind::Other => {
                if !clean(sec).is_empty() {
                    skipped.push(format!("Abschnitt „{title}“ nicht zugeordnet – bei Bedarf manuell ergänzen"));
                }
            }
        }
    }
    if heads.is_empty() {
        skipped.push("Keine Abschnitte (\\section) gefunden – für diese Vorlage den KI-Import verwenden".into());
    }
    json!({
        "summary": summary,
        "experience": exp,
        "education": edu,
        "projects": proj,
        "skills": skills,
        "languages": langs,
        "certificates": certs,
        "_warnings": skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> String {
        std::fs::read_to_string(format!("{}/tests/fixtures/latex/muster_lebenslauf.tex", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn dates_and_periods() {
        assert_eq!(date("Apr 2026").as_deref(), Some("2026-04"));
        assert_eq!(date("Mär 2025").as_deref(), Some("2025-03"));
        assert_eq!(date("Oktober 2021").as_deref(), Some("2021-10"));
        assert_eq!(date("04/2023").as_deref(), Some("2023-04"));
        assert_eq!(date("01.09.2024").as_deref(), Some("2024-09"));
        assert_eq!(date("2016").as_deref(), Some("2016"));
        assert_eq!(date("Berlin"), None);
        assert_eq!(period("Apr 2026 – Jul 2026"), Some((Some("2026-04".into()), Some("2026-07".into()), false)));
        assert_eq!(period("seit 03/2024"), Some((Some("2024-03".into()), None, true)));
        assert_eq!(period("2019 - heute"), Some((Some("2019".into()), None, true)));
        assert_eq!(period("Jul 2016"), Some((None, Some("2016-07".into()), false)));
        assert_eq!(period("Stuttgart"), None);
    }

    #[test]
    fn languages_take_only_stated_levels() {
        let l = languages("Deutsch (Muttersprachniveau, C2) \\& Tigrinya (Muttersprache), Englisch (verhandlungssicher, C1), Spanisch");
        assert_eq!(l, vec![
            json!({"language": "Deutsch", "level": "C2"}),
            json!({"language": "Tigrinya", "level": "native"}),
            json!({"language": "Englisch", "level": "C1"}),
            json!({"language": "Spanisch"}),
        ]);
    }

    #[test]
    fn fixture_cv_is_read_without_ai() {
        let v = parse_latex_cv(&fixture());
        assert!(v["summary"].as_str().unwrap().starts_with("Wirtschaftsingenieur (B.Eng.) mit praktischer Erfahrung"));
        let exp = v["experience"].as_array().unwrap();
        assert_eq!(exp.len(), 2, "{v:#}");
        assert_eq!(exp[0]["company"], "Kranich Mobility AG");
        assert_eq!(exp[0]["title"], "Werkstudent – Einkauf");
        assert_eq!(exp[0]["location"], "Beispielstadt");
        assert_eq!(exp[0]["start_date"], "2026-04");
        assert_eq!(exp[0]["end_date"], "2026-07");
        assert_eq!(exp[1]["company"], "Werkhof Logistik GmbH");
        assert_eq!(exp[1]["title"], "Praktikant – Versand & Disposition");
        assert!(exp[1]["description"].as_str().unwrap().contains("\n• Reporting & KPIs: Wöchentliche Auswertungen mit Excel und SQL"), "{}", exp[1]["description"]);
        assert_eq!(exp[1]["description"].as_str().unwrap().lines().count(), 4);
        let edu = v["education"].as_array().unwrap();
        assert_eq!(edu.len(), 1);
        assert_eq!(edu[0]["institution"], "Hochschule Beispielstadt");
        assert_eq!(edu[0]["degree"], "Bachelor of Engineering (B.Eng.)");
        assert_eq!(edu[0]["field"], "Wirtschaftsingenieurwesen");
        assert_eq!(edu[0]["grade"], "2,0");
        assert_eq!(edu[0]["start_date"], "2021-10");
        assert_eq!(edu[0]["end_date"], "2026-01");
        let proj = v["projects"].as_array().unwrap();
        assert_eq!(proj[1], json!({"name": "Tourenplaner", "context": "Prototyp zur Optimierung von Lieferrouten mit Python und SQL."}));
        let skills: Vec<(&str, &str)> = v["skills"].as_array().unwrap().iter().map(|s| (s["name"].as_str().unwrap(), s["category"].as_str().unwrap())).collect();
        assert!(skills.contains(&("Prozessmodellierung (BPMN)", "method")), "{skills:?}");
        assert!(skills.contains(&("SAP (SD, MM, WM)", "technical")));
        assert!(skills.contains(&("MS Office (Excel, Word)", "technical")));
        assert!(!skills.iter().any(|s| s.0 == "Schach" || s.0.starts_with("Deutsch")), "Hobbys und Sprachen sind keine Kenntnisse");
        assert_eq!(v["languages"], json!([{"language": "Deutsch", "level": "native"}, {"language": "Englisch", "level": "C1"}, {"language": "Spanisch", "level": "B1"}]));
        assert!(v["_warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("Interessen")));
    }

    #[test]
    fn entries_without_lists_single_dates_and_moderncv() {
        let src = r"\begin{document}
\section*{Ausbildung}
\textbf{Gymnasium Musterstadt} \hfill Musterstadt \\
\textit{Allgemeine Hochschulreife} \hfill Jul 2016

\section{Berufserfahrung}
\cventry{04/2023 -- heute}{Werkstudent Controlling}{Muster GmbH}{Bielefeld}{}{Monatsabschluss mit SAP FI}
\section*{Interessen}
Lesen
\end{document}";
        let v = parse_latex_cv(src);
        assert_eq!(v["education"][0]["degree"], "Allgemeine Hochschulreife");
        assert_eq!(v["education"][0]["end_date"], "2016-07");
        assert_eq!(v["education"][0]["start_date"], Value::Null);
        assert_eq!(v["experience"][0]["company"], "Muster GmbH");
        assert_eq!(v["experience"][0]["title"], "Werkstudent Controlling");
        assert_eq!(v["experience"][0]["start_date"], "2023-04");
        assert_eq!(v["experience"][0]["current"], true);
        assert!(v["experience"][0]["description"].as_str().unwrap().contains("SAP FI"));
        assert!(v["_warnings"][0].as_str().unwrap().contains("Interessen"));
    }

    /// Eigener Lebenslauf (nicht im Repo): `CAREER_OS_TEX_CV=… cargo test own_cv_import -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn own_cv_import() {
        let p = std::env::var("CAREER_OS_TEX_CV").expect("CAREER_OS_TEX_CV");
        println!("{:#}", parse_latex_cv(&std::fs::read_to_string(p).unwrap()));
    }
}

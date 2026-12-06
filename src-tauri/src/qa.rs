//! Qualitätsprüfung der Bewerbungsunterlagen (regelbasiert, ohne KI).
//! Grundlage für den Workflow-Knoten „Unterlagen prüfen“, den Reiter „Prüfen“ im Document Studio
//! und als Eingabe für den optionalen Agenten „Quality Assurance“.

use crate::error::{AppError, AppResult};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Issue {
    pub document: String,
    pub document_id: Option<i64>,
    /// error | warning | info
    pub severity: String,
    pub message: String,
    /// wörtlicher Ausschnitt aus dem Dokument (falls vorhanden)
    pub quote: Option<String>,
}

/// Lesbarer Text eines Dokuments (visuell: Inhalt + Kopfdaten; LaTeX: Befehle grob entfernt).
pub fn document_text(mode: &str, model: &str, latex: &str) -> String {
    if mode == "latex" {
        return latex_text(latex);
    }
    let v: Value = serde_json::from_str(model).unwrap_or(Value::Null);
    let mut s = String::new();
    if let Some(meta) = v.get("meta").and_then(Value::as_object) {
        for k in ["recipient", "subject", "date"] {
            if let Some(t) = meta.get(k).and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
                s.push_str(t);
                s.push('\n');
            }
        }
    }
    fn walk(v: &Value, s: &mut String) {
        if let Some(t) = v.get("text").and_then(Value::as_str) {
            s.push_str(t);
            return;
        }
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
        if ty == "hardBreak" {
            s.push('\n');
        }
        if let Some(c) = v.get("content").and_then(Value::as_array) {
            for x in c {
                walk(x, s);
            }
        }
        if matches!(ty, "paragraph" | "heading" | "cvDate" | "cvTitle" | "cvMeta" | "listItem" | "tableCell") {
            s.push('\n');
        }
    }
    if let Some(c) = v.get("content") {
        walk(c, &mut s);
    }
    s
}

/// Dokumentkörper ohne Präambel und Kommentare.
fn latex_body(src: &str) -> String {
    let body = src.split_once("\\begin{document}").map(|x| x.1).unwrap_or(src);
    let body = body.split("\\end{document}").next().unwrap_or(body);
    body
        .lines()
        .map(|l| {
            let mut prev = ' ';
            let mut cut = l.len();
            for (i, c) in l.char_indices() {
                if c == '%' && prev != '\\' {
                    cut = i;
                    break;
                }
                prev = c;
            }
            &l[..cut]
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn latex_text(src: &str) -> String {
    let no_comments = latex_body(src);
    let cmd = regex::Regex::new(r"\\(?:begin|end)\{[^}]*\}|\\[a-zA-Z]+\*?(?:\[[^\]]*\])?").unwrap();
    let t = cmd.replace_all(&no_comments, " ");
    let t = t.replace("\\&", "&").replace("\\%", "%").replace("\\_", "_").replace("\\\\", "\n").replace(['{', '}', '~'], " ");
    t.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn word_count(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).count()
}

/// Doppelte Wörter („die die“) – Ausschnitte.
fn doubled_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        for w in words.windows(2) {
            let a = w[0].trim_matches(|c: char| !c.is_alphanumeric());
            let b = w[1].trim_matches(|c: char| !c.is_alphanumeric());
            // Satzzeichen dazwischen („Analyse. Analyse“) ist keine Dopplung
            let punct = w[0].ends_with(['.', ',', ';', ':', '!', '?']);
            if a.chars().count() >= 2 && a.chars().all(char::is_alphabetic) && a.eq_ignore_ascii_case(b) && !punct {
                out.push(format!("{} {}", w[0], w[1]));
            }
        }
    }
    out.dedup();
    out
}

type DocRow = (i64, String, String, String, String, String, Option<String>, Option<bool>);

fn load_doc(conn: &Connection, id: i64) -> AppResult<(DocRow, Option<i64>)> {
    conn.query_row(
        "SELECT id, title, kind, mode, model, latex_source, last_compiled_at, last_compile_ok, application_id FROM documents WHERE id = ?1",
        [id],
        |r| Ok(((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?), r.get(8)?)),
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("Dokument {id}")))
}

/// Regelprüfung eines Dokuments. `app` = (Firma, Position, andere Firmen), falls einer Bewerbung zugeordnet.
fn check(row: &DocRow, app: Option<&(String, String, Vec<String>)>, today: chrono::NaiveDate) -> Vec<Issue> {
    let (id, title, kind, mode, model, latex, compiled, ok) = row;
    let mut out = Vec::new();
    let mut push = |sev: &str, msg: String, quote: Option<String>| out.push(Issue { document: title.clone(), document_id: Some(*id), severity: sev.into(), message: msg, quote });
    let text = document_text(mode, model, latex);
    let letter = matches!(kind.as_str(), "cover_letter" | "motivation");

    // Platzhalter und Entwurfsreste
    let placeholder = regex::Regex::new(r"\{\{[^}\n]{1,40}\}\}|\[[^\]\n]{2,40}\]|\bTODO\b|\bXXX\b|Lorem ipsum").unwrap();
    let src = if mode == "latex" { latex_body(latex) } else { text.clone() };
    let found: Vec<String> = placeholder
        .find_iter(&src)
        // LaTeX-Optionen (`\\item[x]`, `\\begin{itemize}[…]`) sind keine Platzhalter
        .filter(|m| mode != "latex" || !m.as_str().starts_with('[') || src[..m.start()].chars().last().map_or(true, |c| c.is_whitespace() || c == '('))
        .map(|m| m.as_str().to_string())
        .take(5)
        .collect();
    if !found.is_empty() {
        push("error", format!("Platzhalter/Entwurfsreste: {}", found.join(", ")), found.first().cloned());
    }
    let lower = text.to_lowercase();
    if letter {
        if let Some((company, position, others)) = app {
            let key = crate::inbox::company_key(company);
            if !key.is_empty() && !lower.contains(&company.to_lowercase()) && !lower.contains(&key) {
                push("warning", format!("Unternehmen „{company}“ wird nicht genannt"), None);
            }
            if !position.trim().is_empty() && !lower.contains(&position.to_lowercase()) {
                push("warning", format!("Position „{position}“ wird nicht genannt"), None);
            }
            let own_key = key.clone();
            for o in others {
                if crate::matching::contains_term(&lower, o) {
                    push("error", format!("Nennt „{o}“ aus einer anderen Bewerbung – Muster nicht angepasst?"), Some(o.clone()));
                    continue;
                }
                // Kurzform ohne Rechtsform („Beispielwerk“ statt „Beispielwerk AG“) – nur Warnung, da allgemeiner
                let k = crate::inbox::company_key(o);
                if k.chars().count() >= 5 && k != own_key && !own_key.contains(&k) && crate::matching::contains_word(&lower, &k) {
                    let i = lower.find(&k).unwrap_or(0);
                    // Zitat in Originalschreibweise, sofern die Position im Original passt
                    let quote = text.get(i..i + k.len()).filter(|q| q.to_lowercase() == k).map_or_else(|| k.clone(), String::from);
                    push("warning", format!("Nennt „{quote}“ – Name aus einer anderen Bewerbung ({o})?"), Some(quote));
                }
            }
        }
        // Briefdatum
        if mode != "latex" {
            let date = serde_json::from_str::<Value>(model).ok().and_then(|v| v.pointer("/meta/date").and_then(Value::as_str).map(String::from)).unwrap_or_default();
            if let Ok(d) = chrono::NaiveDate::parse_from_str(date.trim(), "%d.%m.%Y") {
                let age = (today - d).num_days();
                if age > 14 {
                    push("warning", format!("Briefdatum {} liegt {age} Tage zurück", date.trim()), Some(date.trim().to_string()));
                } else if age < -1 {
                    push("warning", format!("Briefdatum {} liegt in der Zukunft", date.trim()), Some(date.trim().to_string()));
                }
            }
        }
        let n = word_count(&text);
        if n > 480 {
            push("warning", format!("{n} Wörter – Anschreiben passt so meist nicht auf eine Seite (Richtwert 250–400)"), None);
        } else if n > 0 && n < 120 {
            push("info", format!("Nur {n} Wörter – Anschreiben wirkt sehr knapp (Richtwert 250–400)"), None);
        }
    }
    for d in doubled_words(&text).into_iter().take(3) {
        push("warning", format!("Doppeltes Wort: „{d}“"), Some(d));
    }
    match (compiled, ok) {
        (None, _) => push("info", "Noch kein PDF erzeugt".into(), None),
        (_, Some(false)) => push("error", "Letzte Kompilierung fehlgeschlagen".into(), None),
        _ => {}
    }
    out
}

fn app_context(conn: &Connection, app: i64) -> AppResult<(String, String, Vec<String>)> {
    let (position, company, cid): (String, String, i64) =
        conn.query_row("SELECT a.position, c.name, c.id FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1", [app], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let mut st = conn.prepare("SELECT name FROM companies WHERE id <> ?1 AND length(name) >= 4 AND id IN (SELECT company_id FROM applications)")?;
    let own = company.to_lowercase();
    let others: Vec<String> = st
        .query_map([cid], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        // Namen, die im eigenen Firmennamen stecken („Nordlicht“ ⊂ „Nordlicht Analytics“), nicht melden
        .filter(|o| !own.contains(&o.to_lowercase()) && !o.to_lowercase().contains(&own))
        .collect();
    Ok((company, position, others))
}

/// Prüfung eines einzelnen Dokuments (Document Studio).
pub fn check_document(conn: &Connection, id: i64) -> AppResult<Vec<Issue>> {
    let (row, app) = load_doc(conn, id)?;
    let ctx = app.map(|a| app_context(conn, a)).transpose()?;
    Ok(check(&row, ctx.as_ref(), chrono::Local::now().date_naive()))
}

/// Prüfung aller Unterlagen einer Bewerbung (Workflow-Knoten): (Hinweise, Anzahl Dokumente).
pub fn check_application(conn: &Connection, app: i64) -> AppResult<(Vec<Issue>, usize)> {
    let ctx = app_context(conn, app)?;
    let ids: Vec<i64> = {
        let mut st = conn.prepare("SELECT id FROM documents WHERE application_id = ?1 ORDER BY id")?;
        let v = st.query_map([app], |r| r.get(0))?.collect::<Result<_, _>>()?;
        v
    };
    let mut issues = Vec::new();
    if ids.is_empty() {
        issues.push(Issue { document: String::new(), document_id: None, severity: "warning".into(), message: "Keine Unterlagen zu dieser Bewerbung".into(), quote: None });
    }
    let (email, phone): (String, String) = conn.query_row("SELECT email, phone FROM profile WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or_default();
    if email.trim().is_empty() || phone.trim().is_empty() {
        issues.push(Issue { document: String::new(), document_id: None, severity: "warning".into(), message: "Kontaktdaten im Profil unvollständig (E-Mail/Telefon)".into(), quote: None });
    }
    let today = chrono::Local::now().date_naive();
    for id in &ids {
        let (row, _) = load_doc(conn, *id)?;
        issues.extend(check(&row, Some(&ctx), today));
    }
    Ok((issues, ids.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(kind: &str, mode: &str, model: Value, latex: &str) -> DocRow {
        (1, "Testdokument".into(), kind.into(), mode.into(), model.to_string(), latex.into(), Some("x".into()), Some(true))
    }

    #[test]
    fn letter_rules() {
        let text = "Sehr geehrte Damen und Herren, ich bewerbe mich als Data Analyst bei der Musterhandel AG. Ich habe die die Erfahrung.";
        let m = json!({"meta": {"date": "01.10.2026", "subject": "Bewerbung"}, "content": {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]}});
        let ctx = ("Nordlicht Analytics GmbH".to_string(), "Data Analyst".to_string(), vec!["Musterhandel AG".to_string()]);
        let issues = check(&row("cover_letter", "visual", m, ""), Some(&ctx), chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());
        let msgs: Vec<&str> = issues.iter().map(|i| i.message.as_str()).collect();
        assert!(msgs.iter().any(|m| m.contains("Nordlicht Analytics GmbH") && m.contains("nicht genannt")), "{msgs:?}");
        assert!(!msgs.iter().any(|m| m.contains("Position")));
        assert!(msgs.iter().any(|m| m.contains("Musterhandel AG") && m.contains("anderen Bewerbung")));
        assert!(msgs.iter().any(|m| m.contains("65 Tage")));
        assert!(msgs.iter().any(|m| m.contains("„die die“")));
        assert!(msgs.iter().any(|m| m.contains("Wörter")));
    }

    #[test]
    fn latex_text_and_options() {
        let src = "\\documentclass[a4paper]{article}\n\\usepackage[utf8]{inputenc}\n\\begin{document}\n\\section{Profil} Daten \\& Analyse % Kommentar [TODO intern]\n\\begin{itemize}[leftmargin=*] \\item[a] x \\end{itemize}\n\\textbf{SQL} [Firma] {{Position}}\n\\end{document}";
        let t = latex_text(src);
        assert!(t.contains("Profil Daten & Analyse") && t.contains("SQL") && !t.contains("Kommentar") && !t.contains("usepackage"), "{t}");
        let issues = check(&row("cv", "latex", json!({}), src), None, chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());
        // [Firma] gemeldet, [a4paper]/[utf8] nicht
        let ph = issues.iter().find(|i| i.message.starts_with("Platzhalter")).unwrap();
        assert_eq!(ph.message, "Platzhalter/Entwurfsreste: [Firma], {{Position}}");
    }

    #[test]
    fn doubled_words_ignore_punctuation() {
        assert_eq!(doubled_words("Analyse. Analyse der Daten"), Vec::<String>::new());
        assert_eq!(doubled_words("mit mit SQL"), vec!["mit mit".to_string()]);
        assert!(doubled_words("2023 2023").is_empty());
    }
}

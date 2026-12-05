//! Agenten „Quality Assurance“ und „Analytics“ (Phase 8).
//!
//! Quality Assurance: prüft ein Dokument sprachlich und inhaltlich. Jeder Hinweis muss eine wörtliche
//! Stelle des Dokuments zitieren – Hinweise ohne auffindbares Zitat werden verworfen; Vorschläge mit
//! Zahlen, die weder im Dokument noch im Profil stehen, werden geleert.
//!
//! Analytics: schreibt einen kurzen Textbericht zu regelbasiert berechneten Kennzahlen (M1, M2 …).
//! Jede Aussage verweist auf Kennzahlen; Aussagen mit Zahlen, die dort nicht (gerundet) vorkommen,
//! oder ohne gültigen Verweis werden entfernt. Die Kennzahlen selbst berechnet nie das Modell.

use crate::error::{validation, AppResult};
use crate::matching::ProfileData;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashSet;

const MAX_DOC: usize = 6000;

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase().replace(['„', '“', '”', '"', '‚', '‘', '’'], "'")
}

fn numbers(s: &str) -> Vec<f64> {
    regex::Regex::new(r"\d+(?:[.,]\d+)?").unwrap().find_iter(s).filter_map(|m| m.as_str().replace(',', ".").parse().ok()).collect()
}

/// Zahl belegt, wenn sie (auch gerundet) unter den erlaubten Zahlen vorkommt.
fn number_ok(n: f64, allowed: &[f64]) -> bool {
    allowed.iter().any(|a| (a - n).abs() < 1e-9 || (a.round() - n).abs() < 1e-9 || ((a * 10.0).round() / 10.0 - n).abs() < 1e-9)
}

fn numbers_ok(text: &str, allowed: &[f64]) -> bool {
    numbers(text).iter().all(|n| number_ok(*n, allowed))
}

// ----------------------------------------------------------------------------- Quality Assurance

pub fn qa_input(conn: &Connection, document_id: i64) -> AppResult<Value> {
    let row: Option<(String, String, String, String, String, Option<i64>)> = conn
        .query_row("SELECT title, kind, mode, model, latex_source, application_id FROM documents WHERE id = ?1", [document_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .optional()?;
    let Some((title, kind, mode, model, latex, app)) = row else { return validation("Dokument nicht gefunden") };
    let text = crate::qa::document_text(&mode, &model, &latex);
    if text.split_whitespace().count() < 20 {
        return validation("Dokument enthält zu wenig Text für eine Prüfung");
    }
    let language = serde_json::from_str::<Value>(&model).ok().and_then(|v| v.pointer("/meta/language").and_then(Value::as_str).map(String::from)).unwrap_or_else(|| "de".into());
    let (mut company, mut position, mut missing) = (String::new(), String::new(), Vec::<String>::new());
    if let Some(a) = app {
        let job: String;
        (company, position, job) = conn.query_row("SELECT c.name, a.position, a.job_description FROM applications a JOIN companies c ON c.id = a.company_id WHERE a.id = ?1", [a], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if !job.trim().is_empty() {
            let rep = crate::matching::analyze(&job, &ProfileData::load(conn)?, &crate::matching::load_weights(conn));
            missing = rep.requirements.iter().filter(|r| r.status == "missing").map(|r| r.text.clone()).take(10).collect();
        }
    }
    let profile = ProfileData::load(conn)?;
    let rules: Vec<String> = crate::qa::check_document(conn, document_id)?.into_iter().filter(|i| i.severity != "info").map(|i| i.message).collect();
    Ok(json!({
        "document_id": document_id, "title": title, "kind": kind, "language": language,
        "text": text.chars().take(MAX_DOC).collect::<String>(),
        "company": company, "position": position, "missing_requirements": missing,
        "profile": profile.compact(1800), "profile_corpus": profile.corpus(), "rule_findings": rules,
    }))
}

pub fn qa_schema() -> Value {
    json!({
        "type": "object", "required": ["issues", "summary"],
        "properties": {
            "issues": {"type": "array", "maxItems": 12, "items": {"type": "object", "required": ["severity", "category", "quote", "message"], "properties": {
                "severity": {"enum": ["error", "warning", "hint"]},
                "category": {"enum": ["spelling", "grammar", "style", "consistency", "relevance", "claim", "format"]},
                "quote": {"type": "string", "minLength": 2, "maxLength": 200},
                "message": {"type": "string", "minLength": 3, "maxLength": 300},
                "suggestion": {"type": "string", "maxLength": 400}}}},
            "summary": {"type": "string", "maxLength": 600}
        }
    })
}

pub fn qa_messages(input: &Value, ctx_chars: usize, wrap: impl Fn(&str, &str, usize) -> String, data_rule: &str) -> Result<(String, String), String> {
    let text = input["text"].as_str().unwrap_or("");
    if text.trim().is_empty() {
        return Err("Dokumenttext fehlt".into());
    }
    let kind = match input["kind"].as_str() {
        Some("cv") => "Lebenslauf",
        Some("cover_letter") => "Anschreiben",
        Some("motivation") => "Motivationsschreiben",
        _ => "Projektprofil",
    };
    let lang = if input["language"] == "en" { "Englisch" } else { "Deutsch" };
    let system = format!(
        "Du bist eine sorgfältige Lektorin für Bewerbungsunterlagen ({kind}, Sprache {lang}). Finde konkrete Probleme: Rechtschreibung, Grammatik, Stil (Floskeln, Passiv, zu lange Sätze), Widersprüche, fehlender Bezug zur Stelle und Behauptungen, die das Profil nicht belegt (category \"claim\"). \
         \"quote\" muss eine wörtlich aus dem Dokument kopierte Stelle sein (2–200 Zeichen). \"suggestion\" ist eine konkrete Verbesserung ohne neue Fakten, Zahlen, Werkzeuge oder Qualifikationen – fehlt eine Angabe, schreibe z. B. „[Ergebnis ergänzen]“. Kein Lob, höchstens 12 Hinweise, wichtigste zuerst; summary: zwei Sätze Gesamteindruck. {data_rule}"
    );
    let mut user = format!("Stelle: {} bei {}\n\n{}", input["position"].as_str().unwrap_or("–"), input["company"].as_str().unwrap_or("–"), wrap("Dokument", text, ctx_chars * 2 / 3));
    user.push_str(&format!("\n\n{}", wrap("Profil (Belege)", input["profile"].as_str().unwrap_or(""), ctx_chars / 4)));
    if let Some(m) = input["missing_requirements"].as_array().filter(|a| !a.is_empty()) {
        let list = m.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; ");
        user.push_str(&format!("\n\nAnforderungen, die das Profil NICHT belegt (dürfen nicht behauptet werden): {list}"));
    }
    if let Some(r) = input["rule_findings"].as_array().filter(|a| !a.is_empty()) {
        user.push_str(&format!("\n\nBereits regelbasiert gefunden (nicht wiederholen): {}", r.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; ")));
    }
    Ok((system, user))
}

pub fn qa_postprocess(input: &Value, mut out: Value) -> Value {
    let doc = input["text"].as_str().unwrap_or("");
    let doc_n = norm(doc);
    let mut allowed = numbers(doc);
    allowed.extend(numbers(input["profile_corpus"].as_str().unwrap_or("")));
    let mut warn = Vec::new();
    let mut removed = 0;
    let mut cleared = 0;
    let mut seen = HashSet::new();
    if let Some(a) = out["issues"].as_array_mut() {
        a.retain(|i| {
            let q = norm(i["quote"].as_str().unwrap_or(""));
            let ok = q.chars().count() >= 2 && doc_n.contains(&q) && seen.insert(q);
            if !ok {
                removed += 1;
            }
            ok
        });
        for i in a.iter_mut() {
            let s = i["suggestion"].as_str().unwrap_or("").to_string();
            if !s.is_empty() && !numbers_ok(&s, &allowed) {
                i["suggestion"] = json!("");
                cleared += 1;
            }
            i["quote_verified"] = json!(true);
        }
    }
    if removed > 0 {
        warn.push(format!("{removed} Hinweis(e) ohne wörtliches Zitat aus dem Dokument verworfen"));
    }
    if cleared > 0 {
        warn.push(format!("{cleared} Vorschlag/Vorschläge mit unbelegten Zahlen geleert"));
    }
    let sum = out["summary"].as_str().unwrap_or("").to_string();
    if !numbers_ok(&sum, &allowed) {
        out["summary"] = json!("");
        warn.push("Gesamteindruck enthielt unbelegte Zahlen und wurde entfernt".into());
    }
    out["_warnings"] = json!(warn);
    out
}

// ----------------------------------------------------------------------------- Analytics

fn pct(v: &Value) -> Option<String> {
    v.as_f64().map(|x| format!("{:.0} %", x * 100.0))
}

/// Kennzahlen M1… aus dem regelbasierten Bericht (nur Werte mit Daten).
pub fn analytics_facts(rep: &Value) -> Vec<(String, String)> {
    let mut f: Vec<String> = Vec::new();
    let a = &rep["applications"];
    f.push(format!("Bewerbungen im Zeitraum: {}", a["total"]));
    f.push(format!("Davon versendet: {}", a["submitted"]));
    f.push(format!("Absagen: {}", a["rejected"]));
    for s in rep["funnel"].as_array().into_iter().flatten().skip(1) {
        if s["count"].as_u64().unwrap_or(0) > 0 {
            f.push(format!("Erreicht „{}“: {}{}", s["label"].as_str().unwrap_or(""), s["count"], pct(&s["rate"]).map(|p| format!(" ({p} der versendeten)")).unwrap_or_default()));
        }
    }
    for (key, label) in [("industries", "Branche"), ("sources", "Quelle"), ("positions", "Position")] {
        for g in rep[key].as_array().into_iter().flatten().take(5) {
            if g["submitted"].as_u64().unwrap_or(0) == 0 {
                continue;
            }
            f.push(format!(
                "{label} „{}“: {} Bewerbungen, {} versendet, {} mit Interview{}",
                g["label"].as_str().unwrap_or(""), g["total"], g["submitted"], g["interview"], pct(&g["interview_rate"]).map(|p| format!(" (Interviewquote {p})")).unwrap_or_default()
            ));
        }
    }
    let m = &rep["matching"];
    if let Some(avg) = m["avg"].as_f64() {
        f.push(format!("Durchschnittlicher Matching-Score: {avg:.0} (bei {} bewerteten Bewerbungen)", m["scored"]));
    }
    for b in m["bands"].as_array().into_iter().flatten() {
        if b["submitted"].as_u64().unwrap_or(0) > 0 {
            f.push(format!("Matching-Score {}: {} versendet, {} mit Interview{}", b["label"].as_str().unwrap_or(""), b["submitted"], b["interview"], pct(&b["interview_rate"]).map(|p| format!(" ({p})")).unwrap_or_default()));
        }
    }
    for g in rep["skill_gaps"]["items"].as_array().into_iter().flatten().take(5) {
        f.push(format!("Häufige Lücke{}: „{}“ – fehlt in {}, teilweise in {} Bewerbungen", if g["must"] == true { " (Pflicht)" } else { "" }, g["text"].as_str().unwrap_or(""), g["missing"], g["partial"]));
    }
    for p in rep["process"].as_array().into_iter().flatten() {
        if let Some(med) = p["median"].as_f64() {
            f.push(format!("{}: Median {med:.0} Tage (n = {})", p["label"].as_str().unwrap_or(""), p["n"]));
        }
    }
    f.into_iter().enumerate().map(|(i, t)| (format!("M{}", i + 1), t)).collect()
}

pub fn analytics_input(report: &Value) -> AppResult<Value> {
    let facts = analytics_facts(report);
    let total = report["applications"]["total"].as_u64().unwrap_or(0);
    if total == 0 {
        return validation("Keine Bewerbungen im Zeitraum – kein Bericht möglich");
    }
    Ok(json!({
        "facts": facts.iter().map(|(id, t)| json!({"id": id, "text": t})).collect::<Vec<_>>(),
        "total": total, "submitted": report["applications"]["submitted"], "demo": report["demo"],
        "period": report["period"],
    }))
}

pub fn analytics_schema() -> Value {
    let item = json!({"type": "object", "required": ["text", "refs"], "properties": {
        "text": {"type": "string", "minLength": 3, "maxLength": 300},
        "refs": {"type": "array", "minItems": 1, "maxItems": 4, "items": {"type": "string", "maxLength": 6}}}});
    json!({
        "type": "object", "required": ["summary", "insights", "next_steps"],
        "properties": {
            "summary": {"type": "string", "maxLength": 600},
            "insights": {"type": "array", "maxItems": 6, "items": item},
            "next_steps": {"type": "array", "maxItems": 4, "items": item}
        }
    })
}

pub fn analytics_messages(input: &Value, ctx_chars: usize, wrap: impl Fn(&str, &str, usize) -> String, data_rule: &str) -> Result<(String, String), String> {
    let facts = input["facts"].as_array().filter(|a| !a.is_empty()).ok_or("Keine Kennzahlen")?;
    let list = facts.iter().map(|f| format!("[{}] {}", f["id"].as_str().unwrap_or(""), f["text"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
    let small = input["submitted"].as_u64().unwrap_or(0) < 10;
    let system = format!(
        "Du schreibst einen kurzen, sachlichen Bericht über die eigene Bewerbungsstatistik einer Person (Deutsch, Du-Form). Verwende ausschließlich die nummerierten Kennzahlen; jede Aussage nennt in \"refs\" die Kennungen (z. B. \"M3\"). \
         Rechne nichts neu aus und nenne keine Zahlen, die nicht in den Kennzahlen stehen. Zusammenhänge nur als Beobachtung, keine Ursachen behaupten. {} \
         insights: höchstens 6 Beobachtungen; next_steps: höchstens 4 konkrete nächste Schritte, die sich aus den Kennzahlen ergeben. {data_rule}",
        if small { "Die Fallzahl ist klein – weise darauf hin und formuliere vorsichtig." } else { "" }
    );
    Ok((system, wrap("Kennzahlen", &list, ctx_chars)))
}

pub fn analytics_postprocess(input: &Value, mut out: Value) -> Value {
    let facts: Vec<(String, String)> = input["facts"].as_array().into_iter().flatten().map(|f| (f["id"].as_str().unwrap_or("").to_string(), f["text"].as_str().unwrap_or("").to_string())).collect();
    let all: Vec<f64> = facts.iter().flat_map(|(_, t)| numbers(t)).collect();
    let mut warn = Vec::new();
    let ref_re = regex::Regex::new(r"\bM\d+\b").unwrap();
    for key in ["insights", "next_steps"] {
        if let Some(a) = out[key].as_array_mut() {
            let before = a.len();
            a.retain(|x| {
                let refs: Vec<&str> = x["refs"].as_array().map(|r| r.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                let src: Vec<f64> = facts.iter().filter(|(id, _)| refs.contains(&id.as_str())).flat_map(|(_, t)| numbers(t)).collect();
                let valid_refs = !refs.is_empty() && refs.iter().all(|r| facts.iter().any(|(id, _)| id == r));
                // Kennungen selbst („M3“) sind keine Zahlenangaben
                let text = ref_re.replace_all(x["text"].as_str().unwrap_or(""), "");
                valid_refs && numbers_ok(&text, &src)
            });
            if a.len() < before {
                warn.push(format!("{} Aussage(n) in „{key}“ ohne gültigen Kennzahlbeleg oder mit nicht belegten Zahlen entfernt", before - a.len()));
            }
        }
    }
    let sum = out["summary"].as_str().unwrap_or("").to_string();
    if !numbers_ok(&ref_re.replace_all(&sum, ""), &all) {
        out["summary"] = json!("");
        warn.push("Zusammenfassung enthielt nicht belegte Zahlen und wurde entfernt".into());
    }
    if input["submitted"].as_u64().unwrap_or(0) < 10 {
        warn.push("Kleine Fallzahl (unter 10 versendeten Bewerbungen) – Beobachtungen sind nicht belastbar".into());
    }
    if input["demo"] == true {
        warn.push("Demo-Modus: Bericht über simulierte Daten".into());
    }
    out["_warnings"] = json!(warn);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qa_drops_unquoted_and_invented_numbers() {
        let input = json!({"text": "Ich habe die Datenbank   betreut und Berichte erstellt. Mein Ergebnis war gut.", "profile_corpus": "sql reporting 2 jahre"});
        let out = qa_postprocess(&input, json!({"summary": "Insgesamt solide.", "issues": [
            {"severity": "hint", "category": "style", "quote": "Datenbank betreut", "message": "Vage", "suggestion": "Konkret: welche Datenbank? [ergänzen]"},
            {"severity": "warning", "category": "claim", "quote": "10 Jahre Erfahrung", "message": "Nicht im Dokument"},
            {"severity": "hint", "category": "style", "quote": "Mein Ergebnis war gut", "message": "Ergebnis quantifizieren", "suggestion": "Steigerung um 30 % durch …"},
            {"severity": "hint", "category": "style", "quote": "datenbank betreut", "message": "Doppelt"}
        ]}));
        let issues = out["issues"].as_array().unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[1]["suggestion"], "");
        assert_eq!(out["_warnings"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn analytics_numbers_must_come_from_referenced_facts() {
        let rep = json!({"applications": {"total": 12, "submitted": 10, "rejected": 3}, "demo": false,
            "funnel": [{"label": "Beworben", "count": 10, "rate": 1.0}, {"label": "Interview", "count": 3, "rate": 0.3333}],
            "industries": [{"label": "Software", "total": 6, "submitted": 5, "interview": 2, "interview_rate": 0.4}],
            "matching": {"avg": 71.4, "scored": 12, "bands": []}, "skill_gaps": {"items": []}, "process": [{"label": "Versand → erste Rückmeldung", "median": 9.0, "n": 4}]});
        let inp = analytics_input(&rep).unwrap();
        let facts = analytics_facts(&rep);
        assert!(facts.iter().any(|(_, t)| t.contains("33 %")));
        let id_of = |needle: &str| facts.iter().find(|(_, t)| t.contains(needle)).unwrap().0.clone();
        let (iv, sw, avg) = (id_of("Interview"), id_of("Software"), id_of("Matching-Score"));
        let out = analytics_postprocess(&inp, json!({"summary": "10 Bewerbungen versendet, 3 Interviews.", "insights": [
            {"text": "3 von 10 versendeten Bewerbungen erreichten ein Interview (33 %).", "refs": [iv, "M2"]},
            {"text": "Software lief mit 40 % Interviewquote am besten.", "refs": [sw]},
            {"text": "Ein Score über 80 verdoppelt die Chancen.", "refs": [avg]},
            {"text": "Software ist stark.", "refs": ["M99"]}
        ], "next_steps": [{"text": "Mehr Bewerbungen in Software (aktuell 5 versendet).", "refs": [sw.clone()]}]}));
        let ins = out["insights"].as_array().unwrap();
        assert_eq!(ins.len(), 2, "{ins:?}");
        assert_eq!(out["next_steps"].as_array().unwrap().len(), 1);
        assert_eq!(out["summary"], "10 Bewerbungen versendet, 3 Interviews.");
        assert!(analytics_input(&json!({"applications": {"total": 0}})).is_err());
    }
}

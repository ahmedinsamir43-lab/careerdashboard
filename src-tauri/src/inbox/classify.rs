//! Deterministische E-Mail-Klassifikation (DE/EN) und Terminerkennung. Keine KI nötig;
//! Begründungen werden mitgeliefert, damit Vorschläge nachvollziehbar bleiben.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use serde::Serialize;

pub const CATEGORIES: &[&str] = &["invitation", "rejection", "confirmation", "request", "offer", "job_alert", "other"];

/// Absender typischer Job-Alert-Dienste (Domain-Suffix)
const ALERT_SENDERS: &[&str] = &[
    "indeed.com", "indeed.de", "linkedin.com", "stepstone.de", "xing.com", "arbeitsagentur.de", "glassdoor.com", "glassdoor.de", "monster.de", "stellenanzeigen.de", "jobware.de", "kimeta.de", "meinestadt.de",
];

struct Rule {
    cat: &'static str,
    w: f64,
    pats: &'static [&'static str],
}

const RULES: &[Rule] = &[
    Rule { cat: "rejection", w: 3.0, pats: &["leider mitteilen", "leider nicht berücksichtigen", "nicht weiter berücksichtigen", "für einen anderen kandidaten", "für eine andere kandidatin", "anderen bewerber", "anderen bewerberin", "absage", "haben uns gegen", "nicht in die engere auswahl", "unfortunately", "not to move forward", "not be moving forward", "decided to pursue other candidates", "other candidates", "regret to inform", "position has been filled", "stelle wurde bereits besetzt", "stelle ist bereits besetzt", "nicht weiterverfolgen", "keine positive rückmeldung"] },
    Rule { cat: "rejection", w: 1.0, pats: &["leider", "viel erfolg für ihre weitere", "alles gute für ihre berufliche", "best of luck in your", "wish you every success"] },
    Rule { cat: "invitation", w: 3.0, pats: &["einladung zum", "einladung zu einem", "laden sie", "möchten sie gerne kennenlernen", "möchten wir sie kennenlernen", "persönlich kennenlernen", "vorstellungsgespräch", "bewerbungsgespräch", "kennenlerngespräch", "telefoninterview", "video-interview", "videointerview", "zweites gespräch", "invite you to", "invitation to interview", "interview invitation", "schedule an interview", "schedule a call", "next round", "assessment center"] },
    Rule { cat: "invitation", w: 1.0, pats: &["interview", "gespräch", "microsoft teams", "zoom.us", "google meet", "webex", "terminvorschlag", "termin vorschlagen", "availability", "verfügbar"] },
    Rule { cat: "confirmation", w: 2.5, pats: &["eingangsbestätigung", "bewerbung ist bei uns eingegangen", "bewerbung erhalten", "ihre bewerbung ist eingegangen", "haben ihre bewerbung erhalten", "eingang ihrer bewerbung", "thank you for applying", "thanks for applying", "we have received your application", "we received your application", "application has been received", "application received"] },
    Rule { cat: "confirmation", w: 1.0, pats: &["vielen dank für ihre bewerbung", "danke für ihre bewerbung", "thank you for your application", "melden uns", "get back to you"] },
    Rule { cat: "request", w: 2.5, pats: &["bitte senden sie uns", "bitte schicken sie uns", "reichen sie", "nachreichen", "fehlende unterlagen", "fehlen noch", "benötigen wir noch", "rückfrage", "gehaltsvorstellung", "frühestmöglichen eintrittstermin", "kündigungsfrist", "could you please send", "please send us", "please provide", "salary expectations", "notice period", "additional information", "fragebogen", "coding challenge", "testaufgabe", "case study"] },
    Rule { cat: "offer", w: 3.5, pats: &["vertragsangebot", "arbeitsvertrag", "ihnen ein angebot", "angebot unterbreiten", "zusage", "freuen uns, ihnen mitteilen zu können", "freuen uns ihnen mitzuteilen", "job offer", "offer letter", "pleased to offer", "happy to offer", "offer of employment"] },
    Rule { cat: "job_alert", w: 3.0, pats: &["job alert", "jobalert", "job-alert", "neue jobs für", "jobs für sie", "jobs für dich", "passende stellen", "neue stellenangebote", "stellenangebote für sie", "jobs you may be interested", "new jobs for you", "jobs matching", "jobempfehlungen", "suchauftrag"] },
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Classification {
    pub category: String,
    pub confidence: f64,
    pub reasons: Vec<String>,
}

fn domain_of(addr: &str) -> &str {
    addr.rsplit('@').next().unwrap_or("")
}

pub fn is_alert_sender(addr: &str) -> bool {
    let d = domain_of(addr).to_ascii_lowercase();
    ALERT_SENDERS.iter().any(|s| d == *s || d.ends_with(&format!(".{s}")))
}

pub fn classify(from_addr: &str, subject: &str, body: &str) -> Classification {
    let subj = subject.to_lowercase();
    let text: String = body.chars().take(6000).collect::<String>().to_lowercase();
    // Zitierte Vorgängernachrichten ignorieren (sonst „erbt“ eine Antwort die Kategorie)
    let text: String = text.lines().take_while(|l| !l.starts_with("am ") || !l.contains("schrieb")).filter(|l| !l.trim_start().starts_with('>')).collect::<Vec<_>>().join("\n");
    let mut score: Vec<(&str, f64, Vec<String>)> = CATEGORIES.iter().map(|c| (*c, 0.0, Vec::new())).collect();
    let mut add = |cat: &str, w: f64, why: String| {
        if let Some(e) = score.iter_mut().find(|e| e.0 == cat) {
            e.1 += w;
            if e.2.len() < 4 {
                e.2.push(why);
            }
        }
    };
    if is_alert_sender(from_addr) {
        add("job_alert", 2.0, format!("Absender {} ist ein Jobportal", domain_of(from_addr)));
    }
    for r in RULES {
        for p in r.pats {
            if subj.contains(p) {
                add(r.cat, r.w * 1.5, format!("Betreff enthält „{p}“"));
            } else if text.contains(p) {
                add(r.cat, r.w, format!("Text enthält „{p}“"));
            }
        }
    }
    // Absage-Formulierungen schlagen die höfliche Eingangsformel
    let rej = score.iter().find(|e| e.0 == "rejection").map(|e| e.1).unwrap_or(0.0);
    if rej >= 3.0 {
        for e in score.iter_mut().filter(|e| e.0 == "confirmation" || e.0 == "invitation") {
            e.1 *= 0.4;
        }
    }
    // Portal-Mails sind keine Einladungen, nur weil „Interview“ vorkommt
    let alert = score.iter().find(|e| e.0 == "job_alert").map(|e| e.1).unwrap_or(0.0);
    if alert >= 3.0 {
        for e in score.iter_mut().filter(|e| e.0 != "job_alert") {
            e.1 *= 0.5;
        }
    }
    score.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let (best, second) = (&score[0], &score[1]);
    if best.1 < 2.0 {
        return Classification { category: "other".into(), confidence: 0.3, reasons: vec!["Keine eindeutigen Merkmale".into()] };
    }
    let margin = (best.1 - second.1) / best.1;
    let conf = ((0.45 + 0.08 * best.1).min(0.95) * (0.6 + 0.4 * margin)).clamp(0.3, 0.95);
    Classification { category: best.0.to_string(), confidence: (conf * 100.0).round() / 100.0, reasons: best.2.clone() }
}

// ----------------------------------------------------------------------------- Termine

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DateCandidate {
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub all_day: bool,
    pub snippet: String,
}

const MONTHS: &[(&str, u32)] = &[
    ("januar", 1), ("jänner", 1), ("january", 1), ("jan", 1), ("februar", 2), ("february", 2), ("feb", 2), ("märz", 3), ("maerz", 3), ("march", 3), ("mär", 3), ("mar", 3), ("april", 4), ("apr", 4), ("mai", 5), ("may", 5),
    ("juni", 6), ("june", 6), ("jun", 6), ("juli", 7), ("july", 7), ("jul", 7), ("august", 8), ("aug", 8), ("september", 9), ("sept", 9), ("sep", 9), ("oktober", 10), ("october", 10), ("okt", 10), ("oct", 10),
    ("november", 11), ("nov", 11), ("dezember", 12), ("december", 12), ("dez", 12), ("dec", 12),
];

fn month(s: &str) -> Option<u32> {
    let s = s.to_lowercase();
    let s = s.trim_end_matches('.');
    MONTHS.iter().find(|m| m.0 == s).map(|m| m.1)
}

fn infer_year(m: u32, d: u32, y: Option<i32>, received: NaiveDate) -> Option<NaiveDate> {
    if let Some(y) = y {
        let y = if y < 100 { 2000 + y } else { y };
        return NaiveDate::from_ymd_opt(y, m, d);
    }
    let cand = NaiveDate::from_ymd_opt(received.year(), m, d)?;
    if cand < received - Duration::days(30) {
        NaiveDate::from_ymd_opt(received.year() + 1, m, d)
    } else {
        Some(cand)
    }
}

fn parse_time(h: &str, m: Option<&str>, ampm: Option<&str>) -> Option<NaiveTime> {
    let mut h: u32 = h.parse().ok()?;
    let m: u32 = m.map(|x| x.parse().unwrap_or(0)).unwrap_or(0);
    match ampm.map(|a| a.to_lowercase().replace('.', "")) {
        Some(a) if a == "pm" && h < 12 => h += 12,
        Some(a) if a == "am" && h == 12 => h = 0,
        _ => {}
    }
    NaiveTime::from_hms_opt(h, m, 0)
}

/// Findet konkrete Terminangaben (Datum + optional Uhrzeit/Zeitspanne) ab `received` − 1 Tag.
pub fn extract_dates(text: &str, received: NaiveDateTime) -> Vec<DateCandidate> {
    let date_res = [
        // 19.01.2027 / 19.1.27 / 19.01.
        r"(?i)\b(?P<d>[0-3]?\d)\.(?P<m>[01]?\d)\.(?P<y>(?:20)?\d{2})?\b",
        // 19. Januar 2027 / 19 January 2027
        r"(?i)\b(?P<d>[0-3]?\d)\.?\s+(?P<mn>[a-zäö]{3,9})\.?(?:\s+(?P<y>20\d{2}))?",
        // January 19, 2027 / Jan 19th
        r"(?i)\b(?P<mn>[a-z]{3,9})\.?\s+(?P<d>[0-3]?\d)(?:st|nd|rd|th)?(?:,?\s+(?P<y>20\d{2}))?\b",
        // 2027-01-19
        r"\b(?P<y>20\d{2})-(?P<m>[01]\d)-(?P<d>[0-3]\d)\b",
    ];
    let time_re = regex::Regex::new(r"(?i)^[^.\n]{0,40}?\b(?:um|ab|at|von|from|,|–|-)?\s*(?P<h>[0-2]?\d)(?:[:.](?P<mi>[0-5]\d))?\s*(?P<ap>a\.?m\.?|p\.?m\.?)?\s*(?P<uhr>uhr|h\b)?(?:\s*(?:-|–|bis|to|until)\s*(?P<h2>[0-2]?\d)(?:[:.](?P<mi2>[0-5]\d))?\s*(?P<ap2>a\.?m\.?|p\.?m\.?)?\s*(?P<uhr2>uhr)?)?").unwrap();
    let lower_bound = received.date() - Duration::days(1);
    let mut out: Vec<DateCandidate> = Vec::new();
    let mut seen_spans: Vec<(usize, usize)> = Vec::new();
    for re in date_res {
        let re = regex::Regex::new(re).unwrap();
        for c in re.captures_iter(text) {
            let m0 = c.get(0).unwrap();
            if seen_spans.iter().any(|(a, b)| m0.start() < *b && *a < m0.end()) {
                continue;
            }
            let d: u32 = match c.name("d").and_then(|x| x.as_str().parse().ok()) {
                Some(d) if (1..=31).contains(&d) => d,
                _ => continue,
            };
            let mo = match (c.name("m"), c.name("mn")) {
                (Some(m), _) => m.as_str().parse().ok(),
                (None, Some(mn)) => month(mn.as_str()),
                _ => None,
            };
            let Some(mo) = mo.filter(|m| (1..=12).contains(m)) else { continue };
            let y = c.name("y").and_then(|y| y.as_str().parse::<i32>().ok());
            let Some(date) = infer_year(mo, d, y, received.date()) else { continue };
            if date < lower_bound || date > received.date() + Duration::days(400) {
                continue;
            }
            seen_spans.push((m0.start(), m0.end()));
            // Uhrzeit im Anschluss (gleicher Satz) – nur mit „Uhr“, „:“ oder am/pm als echte Zeit werten
            let rest = &text[m0.end()..];
            let mut start_t = None;
            let mut end_t = None;
            if let Some(t) = time_re.captures(rest) {
                let explicit = t.name("uhr").is_some() || t.name("uhr2").is_some() || t.name("mi").is_some() || t.name("ap").is_some() || t.name("ap2").is_some();
                if explicit {
                    start_t = parse_time(&t["h"], t.name("mi").map(|x| x.as_str()), t.name("ap").map(|x| x.as_str()));
                    if let Some(h2) = t.name("h2") {
                        end_t = parse_time(h2.as_str(), t.name("mi2").map(|x| x.as_str()), t.name("ap2").or(t.name("ap")).map(|x| x.as_str()));
                    }
                }
            }
            let s_ctx = text[..m0.start()].char_indices().rev().nth(40).map(|(i, _)| i).unwrap_or(0);
            let e_ctx = m0.end() + rest.char_indices().nth(60).map(|(i, _)| i).unwrap_or(rest.len());
            let snippet = text[s_ctx..e_ctx].split_whitespace().collect::<Vec<_>>().join(" ");
            let cand = match start_t {
                Some(st) => {
                    let s = date.and_time(st);
                    DateCandidate {
                        starts_at: s.format("%Y-%m-%dT%H:%M").to_string(),
                        ends_at: end_t.map(|e| date.and_time(e)).filter(|e| *e > s).map(|e| e.format("%Y-%m-%dT%H:%M").to_string()),
                        all_day: false,
                        snippet,
                    }
                }
                None => DateCandidate { starts_at: format!("{}T00:00", date.format("%Y-%m-%d")), ends_at: None, all_day: true, snippet },
            };
            if !out.iter().any(|x| x.starts_at == cand.starts_at) {
                out.push(cand);
            }
            if out.len() >= 10 {
                return out;
            }
        }
    }
    // Termine mit Uhrzeit zuerst
    out.sort_by(|a, b| a.all_day.cmp(&b.all_day).then(a.starts_at.cmp(&b.starts_at)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(from: &str, s: &str, b: &str) -> String {
        classify(from, s, b).category
    }

    #[test]
    fn classifies_de_en() {
        assert_eq!(cat("hr@muster.de", "Einladung zum Vorstellungsgespräch", "Wir möchten Sie gerne kennenlernen."), "invitation");
        assert_eq!(cat("hr@muster.de", "Ihre Bewerbung", "Vielen Dank für Ihre Bewerbung. Leider müssen wir Ihnen mitteilen, dass wir uns für einen anderen Kandidaten entschieden haben."), "rejection");
        assert_eq!(cat("noreply@greenhouse.io", "Thank you for applying to ACME", "We have received your application and will get back to you."), "confirmation");
        assert_eq!(cat("talent@acme.com", "Your application", "Unfortunately, we have decided not to move forward with your application."), "rejection");
        assert_eq!(cat("hr@x.de", "Rückfrage zu Ihrer Bewerbung", "Bitte senden Sie uns noch Ihre Gehaltsvorstellung und Ihre Kündigungsfrist."), "request");
        assert_eq!(cat("ceo@x.de", "Vertragsangebot", "Wir freuen uns, Ihnen ein Angebot zu machen. Anbei der Arbeitsvertrag."), "offer");
        assert_eq!(cat("alert@indeed.com", "15 neue Jobs für Data Analyst", "Interview-Tipps und neue Jobs für Sie"), "job_alert");
        assert_eq!(cat("x@y.de", "Newsletter", "Unser Sommerfest"), "other");
        let c = classify("hr@muster.de", "Einladung zum Vorstellungsgespräch", "Termin am 19.01.");
        assert!(c.confidence >= 0.8, "{c:?}");
        assert!(!c.reasons.is_empty());
    }

    #[test]
    fn quoted_history_ignored() {
        let body = "Danke für den Termin, ich bestätige gern.\n\nAm 10.01.2027 schrieb HR:\n> Einladung zum Vorstellungsgespräch";
        assert_eq!(cat("ich@x.de", "AW: Termin", body), "other");
    }

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap()
    }

    #[test]
    fn extracts_dates() {
        let r = at("2026-12-20T09:00");
        let v = extract_dates("Wir laden Sie am Dienstag, 12.01.2027 um 10:30 Uhr ein (bis 11:30 Uhr).", r);
        assert_eq!(v[0].starts_at, "2027-01-12T10:30");
        let v = extract_dates("Termin: 12. Januar von 14 - 15 Uhr in Raum 2", r);
        assert_eq!((v[0].starts_at.as_str(), v[0].ends_at.as_deref()), ("2027-01-12T14:00", Some("2027-01-12T15:00")), "Jahr fortgeschrieben");
        let v = extract_dates("Are you available on January 14, 2027 at 2:30 pm?", r);
        assert_eq!(v[0].starts_at, "2027-01-14T14:30");
        let v = extract_dates("Bitte bis zum 31.12.2026 zurückmelden. Ihre Bewerbung vom 01.12.2026.", r);
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].all_day);
        assert!(extract_dates("Version 2.0.1 und 3.5 Jahre", r).is_empty());
    }
}

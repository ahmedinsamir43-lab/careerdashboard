//! Analytics (B1), Business Impact (B2) und Kostenübersicht (K4).
//!
//! Alle Werte werden aus der lokalen Datenbank berechnet und tragen eine Herkunft:
//! `measured` (aus Daten/Zeitmessung), `manual` (vom Nutzer eingetragen), `derived` (aus beiden berechnet).
//! Im Demo-Modus sind alle Werte `simulated` (fiktive Daten). Es gibt keine Standard-Referenzzeiten:
//! ohne eigene Eingabe wird keine Zeitersparnis ausgewiesen.

use crate::db::Db;
use crate::error::{validation, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

/// Bereiche, für die aktive Zeit gemessen wird (entspricht den Seiten der Navigation).
pub const AREAS: &[&str] = &[
    "dashboard", "applications", "discovery", "profile", "documents", "inbox", "interview", "calendar", "workflows", "analytics",
    "settings", "portfolio",
];

/// Tätigkeiten für den Vergleich mit manuellen Referenzzeiten: Schlüssel, Bezeichnung, Einheit, gemessene Bereiche.
pub const ACTIVITIES: &[(&str, &str, &str, &[&str])] = &[
    ("search", "Stellensuche & Erfassung", "erfasste Bewerbung", &["discovery"]),
    ("documents", "Unterlagen erstellen", "Bewerbung mit Unterlagen", &["documents"]),
    ("email", "E-Mails beantworten", "Antwortentwurf", &["inbox"]),
    ("interview", "Interviewvorbereitung", "vorbereitete Bewerbung", &["interview"]),
    ("tracking", "Verwaltung & Nachverfolgung", "Statuswechsel", &["applications", "dashboard", "calendar"]),
];

const MAX_TRACK_SECONDS: i64 = 300;

#[derive(Debug, Clone)]
pub struct Period {
    pub from: String,
    pub to: String,
}

fn valid_date(d: &str) -> bool {
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok()
}

impl Period {
    pub fn new(from: Option<String>, to: Option<String>) -> AppResult<Self> {
        let from = from.filter(|s| !s.is_empty()).unwrap_or_else(|| "0000-01-01".into());
        let to = to.filter(|s| !s.is_empty()).unwrap_or_else(|| "9999-12-31".into());
        for d in [&from, &to] {
            if !(d == "0000-01-01" || d == "9999-12-31" || valid_date(d)) {
                return validation("Ungültiges Datum im Zeitraum");
            }
        }
        if from > to {
            return validation("Zeitraum: Beginn liegt nach dem Ende");
        }
        Ok(Self { from, to })
    }
    fn all(&self) -> bool {
        self.from == "0000-01-01" && self.to == "9999-12-31"
    }
    /// Anzahl Kalendermonate im Zeitraum (für anteilige manuelle Fixkosten); bei „gesamt“ ab erster Aktivität.
    fn months(&self, conn: &Connection) -> f64 {
        let first: Option<String> = conn
            .query_row("SELECT MIN(substr(created_at,1,10)) FROM applications", [], |r| r.get(0))
            .ok()
            .flatten();
        let today = chrono::Local::now().date_naive();
        let from = chrono::NaiveDate::parse_from_str(&self.from, "%Y-%m-%d")
            .ok()
            .or_else(|| first.and_then(|f| chrono::NaiveDate::parse_from_str(&f, "%Y-%m-%d").ok()))
            .unwrap_or(today);
        let to = chrono::NaiveDate::parse_from_str(&self.to, "%Y-%m-%d").ok().map(|t| t.min(today)).unwrap_or(today);
        let days = (to - from).num_days().max(0) as f64 + 1.0;
        (days / 30.4375).max(0.0)
    }
}

/// SQL-Ausdruck für das Datum einer Bewerbung (Bewerbungsdatum, sonst Anlage).
const APP_DAY: &str = "COALESCE(a.applied_on, substr(a.created_at,1,10))";

fn stage(status: &str) -> i32 {
    match status {
        "draft" => 0,
        "applied" => 1,
        "screening" => 2,
        "interview" => 3,
        "second_interview" => 4,
        "offer" => 5,
        "accepted" => 6,
        _ => -1,
    }
}

#[derive(Debug, Clone)]
struct App {
    id: i64,
    position: String,
    industry: String,
    source: String,
    status: String,
    created: String,
    applied_on: Option<String>,
    score: Option<f64>,
    /// (Zeitpunkt, Zielstatus, Quelle), chronologisch
    history: Vec<(String, String, String)>,
}

impl App {
    fn reached(&self) -> i32 {
        self.history.iter().map(|h| stage(&h.1)).chain([stage(&self.status)]).max().unwrap_or(0)
    }
    fn submitted(&self) -> bool {
        self.applied_on.is_some() || self.reached() >= 1 || self.status == "rejected"
    }
    fn first(&self, status: &str) -> Option<&str> {
        self.history.iter().find(|h| h.1 == status).map(|h| h.0.as_str())
    }
    fn sent_at(&self) -> Option<String> {
        // Das Bewerbungsdatum (vom Nutzer korrigierbar) hat Vorrang vor dem Zeitpunkt des Statuswechsels
        self.applied_on.clone().or_else(|| self.first("applied").filter(|s| !s.is_empty()).map(String::from))
    }
}

fn load_apps(conn: &Connection, p: &Period) -> AppResult<Vec<App>> {
    let sql = format!(
        "SELECT a.id, a.position, COALESCE(c.industry,''), a.source, a.status, a.created_at, a.applied_on, a.match_score
         FROM applications a LEFT JOIN companies c ON c.id = a.company_id
         WHERE {APP_DAY} BETWEEN ?1 AND ?2 ORDER BY a.id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut apps: Vec<App> = stmt
        .query_map(params![p.from, p.to], |r| {
            Ok(App {
                id: r.get(0)?,
                position: r.get(1)?,
                industry: r.get(2)?,
                source: r.get(3)?,
                status: r.get(4)?,
                created: r.get(5)?,
                applied_on: r.get(6)?,
                score: r.get(7)?,
                history: vec![],
            })
        })?
        .collect::<Result<_, _>>()?;
    let idx: HashMap<i64, usize> = apps.iter().enumerate().map(|(i, a)| (a.id, i)).collect();
    let mut stmt = conn.prepare(
        "SELECT application_id, changed_at, to_status, source, note FROM application_status_history ORDER BY changed_at, id",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))?;
    for row in rows {
        let (id, at, to, src, note) = row?;
        if let Some(&i) = idx.get(&id) {
            // Übernommene Schritte ohne Datum (Excel): zählen für Stufen, nicht für Prozesszeiten
            let at = if note.contains(crate::excel::UNKNOWN_DATE) { String::new() } else { at };
            apps[i].history.push((at, to, src));
        }
    }
    Ok(apps)
}

/// Positionsbezeichnung vereinheitlichen: Kleinschreibung, Genderzusätze und Klammern entfernen.
pub fn normalize_position(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut depth = 0;
    for ch in lower.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let out = out.replace("*in", "").replace(":in", "").replace("/-in", "").replace("/in ", " ");
    let out = out.trim_end_matches("/in");
    let words: Vec<&str> = out
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty() && !matches!(*w, "m/w/d" | "w/m/d" | "d/m/w" | "m/f/d" | "f/m/d" | "-" | "–" | "|"))
        .collect();
    words.join(" ")
}

fn rate(n: usize, of: usize) -> Value {
    if of == 0 { Value::Null } else { json!(n as f64 / of as f64) }
}

fn days_between(a: &str, b: &str) -> Option<f64> {
    let p = |s: &str| -> Option<chrono::NaiveDateTime> {
        if s.len() >= 19 {
            chrono::NaiveDateTime::parse_from_str(&s[..19], "%Y-%m-%dT%H:%M:%S").ok()
        } else {
            chrono::NaiveDate::parse_from_str(&s[..s.len().min(10)], "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0))
        }
    };
    let (x, y) = (p(a)?, p(b)?);
    Some(((y - x).num_seconds() as f64 / 86_400.0).max(0.0))
}

fn stats(mut xs: Vec<f64>) -> Value {
    if xs.is_empty() {
        return json!({"n": 0, "avg": null, "median": null});
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = xs.len();
    let median = if n % 2 == 1 { xs[n / 2] } else { (xs[n / 2 - 1] + xs[n / 2]) / 2.0 };
    json!({"n": n, "avg": xs.iter().sum::<f64>() / n as f64, "median": median})
}

/// Gruppiert Bewerbungen nach Schlüssel und berechnet Versand-, Interview- und Angebotsquoten.
fn group_by(apps: &[App], key: impl Fn(&App) -> (String, String), limit: usize) -> Vec<Value> {
    let mut map: BTreeMap<String, (String, usize, usize, usize, usize)> = BTreeMap::new();
    for a in apps {
        let (k, label) = key(a);
        let e = map.entry(k).or_insert((label, 0, 0, 0, 0));
        e.1 += 1;
        if a.submitted() {
            e.2 += 1;
            let r = a.reached();
            if r >= 3 {
                e.3 += 1;
            }
            if r >= 5 {
                e.4 += 1;
            }
        }
    }
    let mut rows: Vec<_> = map.into_values().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    rows.into_iter()
        .take(limit)
        .map(|(label, total, sub, iv, off)| json!({"label": label, "total": total, "submitted": sub, "interview": iv, "offer": off, "interview_rate": rate(iv, sub)}))
        .collect()
}

fn count(conn: &Connection, sql: &str, p: &Period) -> AppResult<i64> {
    Ok(conn.query_row(sql, params![p.from, p.to], |r| r.get(0))?)
}

pub fn is_demo(conn: &Connection) -> bool {
    conn.query_row("SELECT value FROM settings WHERE key = 'demo.seeded'", [], |r| r.get::<_, String>(0)).optional().ok().flatten().is_some()
}

/// B1: Auswertung über Bewerbungen, Matching, Prozesse, Automatisierung und Kosten.
pub fn report(conn: &Connection, p: &Period) -> AppResult<Value> {
    let apps = load_apps(conn, p)?;
    let submitted = apps.iter().filter(|a| a.submitted()).count();

    // Funnel nach höchster erreichter Stufe (versendete Bewerbungen)
    let labels = [(1, "applied", "Beworben"), (2, "screening", "Screening"), (3, "interview", "Interview"), (4, "second_interview", "Zweitgespräch"), (5, "offer", "Angebot"), (6, "accepted", "Zusage")];
    let funnel: Vec<Value> = labels
        .iter()
        .map(|(s, key, label)| {
            let n = apps.iter().filter(|a| a.submitted() && a.reached().max(1) >= *s).count();
            json!({"status": key, "label": label, "count": n, "rate": rate(n, submitted)})
        })
        .collect();
    let rejected = apps.iter().filter(|a| a.status == "rejected").count();

    let industries = group_by(&apps, |a| {
        let l = a.industry.trim();
        if l.is_empty() { ("".into(), "ohne Angabe".into()) } else { (l.to_lowercase(), l.to_string()) }
    }, 12);
    let positions = group_by(&apps, |a| (normalize_position(&a.position), a.position.trim().to_string()), 12);
    let sources = group_by(&apps, |a| {
        let s = a.source.trim();
        if s.is_empty() { ("".into(), "ohne Angabe".into()) } else { (s.to_lowercase(), s.to_string()) }
    }, 10);

    // Matching-Bänder: Score vs. Ergebnis (gemessen, keine Kausalität)
    let bands = [("< 50", 0.0, 50.0), ("50–69", 50.0, 70.0), ("70–84", 70.0, 85.0), ("≥ 85", 85.0, 101.0)];
    let match_bands: Vec<Value> = bands
        .iter()
        .map(|(label, lo, hi)| {
            let inb: Vec<&App> = apps.iter().filter(|a| a.score.is_some_and(|s| s >= *lo && s < *hi)).collect();
            let sub: Vec<&&App> = inb.iter().filter(|a| a.submitted()).collect();
            let iv = sub.iter().filter(|a| a.reached() >= 3).count();
            json!({"label": label, "total": inb.len(), "submitted": sub.len(), "interview": iv, "interview_rate": rate(iv, sub.len())})
        })
        .collect();
    let scored: Vec<f64> = apps.iter().filter_map(|a| a.score).collect();
    let unscored = apps.len() - scored.len();

    // Skill-Gaps aus dem jeweils neuesten Matching-Bericht je Bewerbung
    let ids: std::collections::HashSet<i64> = apps.iter().map(|a| a.id).collect();
    let mut gaps: HashMap<String, (String, usize, usize, bool)> = HashMap::new();
    let mut reports = 0;
    {
        let mut stmt = conn.prepare(
            "SELECT m.subject_id, m.report FROM match_reports m
             WHERE m.subject_type = 'application'
               AND m.id = (SELECT MAX(id) FROM match_reports x WHERE x.subject_type = 'application' AND x.subject_id = m.subject_id)",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, rep) = row?;
            if !ids.contains(&id) {
                continue;
            }
            let Ok(rep) = serde_json::from_str::<crate::matching::MatchReport>(&rep) else { continue };
            reports += 1;
            let mut seen = std::collections::HashSet::new();
            for req in rep.requirements.iter().filter(|r| r.status != "met") {
                let text: String = req.text.trim().chars().take(90).collect();
                let key = text.to_lowercase();
                if !seen.insert(key.clone()) {
                    continue;
                }
                let e = gaps.entry(key).or_insert((text, 0, 0, false));
                if req.status == "missing" { e.1 += 1 } else { e.2 += 1 }
                e.3 |= req.must;
            }
        }
    }
    let mut gap_rows: Vec<_> = gaps.into_values().filter(|g| g.1 > 0 || g.2 > 1).collect();
    gap_rows.sort_by(|a, b| (b.1 * 2 + b.2).cmp(&(a.1 * 2 + a.2)).then(b.3.cmp(&a.3)).then(a.0.cmp(&b.0)));
    let skill_gaps: Vec<Value> = gap_rows.into_iter().take(12).map(|(t, m, pa, must)| json!({"text": t, "missing": m, "partial": pa, "must": must})).collect();

    // Prozesszeiten in Tagen
    let mut seg: [(&str, &str, Vec<f64>); 5] = [
        ("draft_to_sent", "Anlage → Versand", vec![]),
        ("sent_to_response", "Versand → erste Rückmeldung", vec![]),
        ("sent_to_interview", "Versand → Interview", vec![]),
        ("interview_to_offer", "Interview → Angebot", vec![]),
        ("sent_to_rejection", "Versand → Absage", vec![]),
    ];
    for a in &apps {
        let Some(sent) = a.sent_at() else { continue };
        if let Some(d) = days_between(&a.created, &sent) {
            if a.first("applied").is_some() || a.applied_on.is_some() {
                seg[0].2.push(d);
            }
        }
        if let Some(r) = a.history.iter().find(|h| h.0.as_str() > sent.as_str() && !matches!(h.1.as_str(), "applied" | "draft" | "withdrawn")) {
            if let Some(d) = days_between(&sent, &r.0) {
                seg[1].2.push(d);
            }
        }
        let iv = a.first("interview").map(String::from);
        if let Some(iv) = &iv {
            if let Some(d) = days_between(&sent, iv) {
                seg[2].2.push(d);
            }
            if let Some(off) = a.first("offer") {
                if let Some(d) = days_between(iv, off) {
                    seg[3].2.push(d);
                }
            }
        }
        if let Some(rej) = a.first("rejected") {
            if let Some(d) = days_between(&sent, rej) {
                seg[4].2.push(d);
            }
        }
    }
    let process: Vec<Value> = seg.into_iter().map(|(k, l, xs)| {
        let mut v = stats(xs);
        v["key"] = json!(k);
        v["label"] = json!(l);
        v
    }).collect();

    // Verlauf je Monat des Versands: verschickt, Einladung (ab Telefonat/Gespräch), Absage, offen.
    // Immer über alle Monate – die Oberfläche grenzt den Zeitraum darin per Schieberegler ein.
    let all_apps = if p.all() { None } else { Some(load_apps(conn, &Period::new(None, None)?)?) };
    let mut months: std::collections::BTreeMap<String, [usize; 4]> = std::collections::BTreeMap::new();
    for a in all_apps.as_ref().unwrap_or(&apps).iter().filter(|a| a.submitted()) {
        let Some(m) = a.sent_at().filter(|s| s.len() >= 7).map(|s| s[..7].to_string()) else { continue };
        let e = months.entry(m).or_default();
        e[0] += 1;
        if a.reached() >= 2 {
            e[1] += 1;
        }
        if a.status == "rejected" {
            e[2] += 1;
        }
        if matches!(a.status.as_str(), "applied" | "screening" | "interview" | "second_interview") {
            e[3] += 1;
        }
    }
    let timeline: Vec<Value> = months.into_iter().map(|(m, c)| json!({"month": m, "sent": c[0], "invited": c[1], "rejected": c[2], "open": c[3]})).collect();
    let invited = apps.iter().filter(|a| a.submitted() && a.reached() >= 2).count();
    let open = apps.iter().filter(|a| a.submitted() && matches!(a.status.as_str(), "applied" | "screening" | "interview" | "second_interview")).count();
    // Gespräch erreicht (lila in der Excel-Übersicht), Absagen direkt vs. nach Telefonat/Gespräch
    let interviews = apps.iter().filter(|a| a.submitted() && a.reached() >= 3).count();
    let second_interviews = apps.iter().filter(|a| a.submitted() && a.reached() >= 4).count();
    let rejected_after_invite = apps.iter().filter(|a| a.submitted() && a.status == "rejected" && a.reached() >= 2).count();
    let rejected_direct = apps.iter().filter(|a| a.submitted() && a.status == "rejected" && a.reached() < 2).count();

    Ok(json!({
        "period": {"from": p.from, "to": p.to, "all": p.all()},
        "timeline": timeline,
        "demo": is_demo(conn),
        "applications": {"total": apps.len(), "submitted": submitted, "rejected": rejected, "invited": invited, "invite_rate": rate(invited, submitted), "open": open,
            "interviews": interviews, "second_interviews": second_interviews, "rejected_direct": rejected_direct, "rejected_after_invite": rejected_after_invite},
        "funnel": funnel,
        "industries": industries,
        "positions": positions,
        "sources": sources,
        "matching": {"bands": match_bands, "scored": scored.len(), "unscored": unscored,
                     "avg": if scored.is_empty() { Value::Null } else { json!(scored.iter().sum::<f64>() / scored.len() as f64) }},
        "skill_gaps": {"reports": reports, "items": skill_gaps},
        "process": process,
        "automation": automation(conn, p)?,
        "costs": costs(conn, p)?,
    }))
}

/// Automatisierte Aufgaben: Workflow-Läufe, Effekte, Regel-Statuswechsel, E-Mail-Zuordnung, KI-Aufträge, Suchläufe.
pub fn automation(conn: &Connection, p: &Period) -> AppResult<Value> {
    let day = |col: &str| format!("substr({col},1,10) BETWEEN ?1 AND ?2");
    let runs = |status: &str| -> AppResult<i64> {
        count(conn, &format!("SELECT COUNT(*) FROM workflow_runs WHERE status = '{status}' AND {}", day("created_at")), p)
    };
    let effect = |e: &str| -> AppResult<i64> {
        count(conn, &format!("SELECT COUNT(*) FROM workflow_effects WHERE entity = '{e}' AND {}", day("created_at")), p)
    };
    let st = |src: &str| -> AppResult<i64> {
        count(conn, &format!("SELECT COUNT(*) FROM application_status_history WHERE source = '{src}' AND {}", day("changed_at")), p)
    };
    let tasks_total = count(conn, &format!("SELECT COUNT(*) FROM tasks WHERE {}", day("created_at")), p)?;
    let drafts_total = count(conn, &format!("SELECT COUNT(*) FROM email_drafts WHERE {}", day("created_at")), p)?;
    let docs_total = count(conn, &format!("SELECT COUNT(*) FROM documents WHERE is_master = 0 AND {}", day("created_at")), p)?;
    let appts_total = count(conn, &format!("SELECT COUNT(*) FROM appointments WHERE {}", day("created_at")), p)?;
    let (e_task, e_draft, e_doc, e_appt) = (effect("task")?, effect("email_draft")?, effect("document")?, effect("appointment")?);
    let (s_manual, s_rule, s_wf, s_import) = (st("manual")?, st("rule")?, st("workflow")?, st("import")?);
    let mail_rule = count(conn, &format!("SELECT COUNT(*) FROM emails WHERE assign_source = 'rule' AND {}", day("created_at")), p)?;
    let mail_manual = count(conn, &format!("SELECT COUNT(*) FROM emails WHERE assign_source = 'manual' AND {}", day("created_at")), p)?;
    let mail_classified = count(conn, &format!("SELECT COUNT(*) FROM emails WHERE category_source = 'rule' AND {}", day("created_at")), p)?;
    let ai_done = count(conn, &format!("SELECT COUNT(*) FROM ai_jobs WHERE status = 'done' AND {}", day("created_at")), p)?;
    let search_runs = count(conn, &format!("SELECT COUNT(*) FROM search_runs WHERE {}", day("started_at")), p)?;
    let jobs_new = count(conn, &format!("SELECT COALESCE(SUM(new_count),0) FROM search_runs WHERE {}", day("started_at")), p)?;

    // Automatisierungsgrad: automatisch erzeugte bzw. ausgeführte Einträge / alle Einträge dieser Arten
    let automated = e_task + e_draft + e_doc + e_appt + s_rule + s_wf + mail_rule;
    let total = tasks_total + drafts_total + docs_total + appts_total + s_manual + s_rule + s_wf + mail_rule + mail_manual;
    let parts = json!([
        {"key": "tasks", "label": "Aufgaben", "auto": e_task, "total": tasks_total},
        {"key": "drafts", "label": "Antwortentwürfe", "auto": e_draft, "total": drafts_total},
        {"key": "documents", "label": "Bewerbungsdokumente", "auto": e_doc, "total": docs_total},
        {"key": "appointments", "label": "Termine", "auto": e_appt, "total": appts_total},
        {"key": "status", "label": "Statuswechsel", "auto": s_rule + s_wf, "total": s_manual + s_rule + s_wf},
        {"key": "mail_assign", "label": "E-Mail-Zuordnungen", "auto": mail_rule, "total": mail_rule + mail_manual},
    ]);
    Ok(json!({
        "rate": if total > 0 { json!(automated as f64 / total as f64) } else { Value::Null },
        "automated": automated, "total": total, "parts": parts,
        "workflow_runs": {"ok": runs("ok")?, "error": runs("error")?, "cancelled": runs("cancelled")?,
                          "open": count(conn, &format!("SELECT COUNT(*) FROM workflow_runs WHERE status IN ('queued','running','waiting') AND {}", day("created_at")), p)?},
        "status_changes": {"manual": s_manual, "rule": s_rule, "workflow": s_wf, "import": s_import},
        "emails_classified": mail_classified,
        "ai_jobs": ai_done,
        "search": {"runs": search_runs, "new_jobs": jobs_new},
    }))
}

/// Ausgaben im laufenden Kalendermonat (gemessen über die KI-Aufträge).
pub fn spent_this_month(conn: &Connection) -> f64 {
    let month = chrono::Local::now().format("%Y-%m").to_string();
    conn.query_row("SELECT COALESCE(SUM(cost_eur),0) FROM ai_jobs WHERE substr(created_at,1,7) = ?1", [month], |r| r.get(0)).unwrap_or(0.0)
}

pub const BUDGET_EUR: f64 = 0.0;

/// K4: Anfragen, Laufzeiten, Tokens und Kosten der KI-Aufträge.
pub fn costs(conn: &Connection, p: &Period) -> AppResult<Value> {
    let row = |sql: &str| -> AppResult<Vec<Value>> {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![p.from, p.to], |r| {
            Ok(json!({
                "key": r.get::<_, String>(0)?, "requests": r.get::<_, i64>(1)?, "done": r.get::<_, i64>(2)?, "errors": r.get::<_, i64>(3)?,
                "cached": r.get::<_, i64>(4)?, "tokens_in": r.get::<_, i64>(5)?, "tokens_out": r.get::<_, i64>(6)?,
                "duration_ms": r.get::<_, i64>(7)?, "avg_ms": r.get::<_, Option<f64>>(8)?, "cost_eur": r.get::<_, f64>(9)?,
            }))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    };
    let cols = "COUNT(*), COALESCE(SUM(status='done'),0), COALESCE(SUM(status='error'),0), COALESCE(SUM(cached),0), COALESCE(SUM(tokens_in),0), COALESCE(SUM(tokens_out),0),
                COALESCE(SUM(duration_ms),0), AVG(CASE WHEN status='done' AND cached=0 THEN duration_ms END), COALESCE(SUM(cost_eur),0)";
    let filter = "status IN ('done','error','cancelled') AND substr(created_at,1,10) BETWEEN ?1 AND ?2";
    let by_month = row(&format!("SELECT substr(created_at,1,7), {cols} FROM ai_jobs WHERE {filter} GROUP BY 1 ORDER BY 1"))?;
    let by_agent = row(&format!("SELECT agent, {cols} FROM ai_jobs WHERE {filter} GROUP BY 1 ORDER BY 2 DESC"))?;
    let by_model = row(&format!("SELECT CASE WHEN model = '' THEN '–' ELSE model END, {cols} FROM ai_jobs WHERE {filter} GROUP BY 1 ORDER BY 2 DESC"))?;
    let total = row(&format!("SELECT 'total', {cols} FROM ai_jobs WHERE {filter}"))?.into_iter().next().unwrap_or(Value::Null);
    let spent = spent_this_month(conn);
    Ok(json!({
        "by_month": by_month, "by_agent": by_agent, "by_model": by_model, "total": total,
        "budget": {"limit_eur": BUDGET_EUR, "spent_month_eur": spent, "remaining_eur": BUDGET_EUR - spent,
                   "note": "Nur lokale Modelle (Ollama) – Kosten gemessen 0 €. Cloud-Provider sind gesperrt, solange das Budget 0 € beträgt."},
    }))
}

// ----------------------------------------------------------------------------- Zeitmessung & Business Impact

/// Addiert aktive Sekunden für einen Bereich am heutigen (lokalen) Tag.
pub fn track(conn: &Connection, area: &str, seconds: i64) -> AppResult<()> {
    if !AREAS.contains(&area) {
        return validation("Unbekannter Bereich");
    }
    if !(1..=MAX_TRACK_SECONDS).contains(&seconds) {
        return validation("Ungültige Dauer");
    }
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    conn.execute(
        "INSERT INTO activity_log (day, area, seconds) VALUES (?1, ?2, ?3)
         ON CONFLICT(day, area) DO UPDATE SET seconds = MIN(seconds + excluded.seconds, 86400)",
        params![day, area, seconds],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct ImpactSettings {
    /// Manuelle Referenzzeit in Minuten je Einheit und Tätigkeit (ohne Eintrag: keine Aussage)
    #[serde(default)]
    pub reference_min: BTreeMap<String, f64>,
    /// Stundensatz in € (0 = nicht gesetzt)
    #[serde(default)]
    pub hourly_rate: f64,
    /// Sonstige monatliche Betriebskosten in € (manuell, z. B. Strom, Abos)
    #[serde(default)]
    pub monthly_costs: f64,
    /// Zeitmessung aktiv (Standard: an)
    #[serde(default = "yes")]
    pub tracking: bool,
}

fn yes() -> bool {
    true
}

pub fn impact_settings(conn: &Connection) -> ImpactSettings {
    conn.query_row("SELECT value FROM settings WHERE key = 'impact'", [], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(ImpactSettings { tracking: true, ..Default::default() })
}

pub fn save_impact_settings(conn: &Connection, s: &ImpactSettings) -> AppResult<()> {
    for (k, v) in &s.reference_min {
        if !ACTIVITIES.iter().any(|a| a.0 == k) {
            return validation("Unbekannte Tätigkeit");
        }
        if !v.is_finite() || *v < 0.0 || *v > 24.0 * 60.0 {
            return validation("Referenzzeit muss zwischen 0 und 1440 Minuten liegen");
        }
    }
    if !s.hourly_rate.is_finite() || !(0.0..=1000.0).contains(&s.hourly_rate) {
        return validation("Stundensatz muss zwischen 0 und 1000 € liegen");
    }
    if !s.monthly_costs.is_finite() || !(0.0..=100_000.0).contains(&s.monthly_costs) {
        return validation("Monatliche Kosten müssen zwischen 0 und 100 000 € liegen");
    }
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('impact', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        [serde_json::to_string(s)?],
    )?;
    Ok(())
}

fn units(conn: &Connection, key: &str, p: &Period) -> AppResult<i64> {
    let sql = match key {
        "search" => "SELECT COUNT(*) FROM applications a WHERE substr(a.created_at,1,10) BETWEEN ?1 AND ?2".to_string(),
        "documents" => "SELECT COUNT(DISTINCT application_id) FROM documents WHERE application_id IS NOT NULL AND is_master = 0 AND substr(created_at,1,10) BETWEEN ?1 AND ?2".into(),
        "email" => "SELECT COUNT(*) FROM email_drafts WHERE substr(created_at,1,10) BETWEEN ?1 AND ?2".into(),
        "interview" => "SELECT COUNT(*) FROM (
                SELECT application_id FROM interview_preps WHERE substr(updated_at,1,10) BETWEEN ?1 AND ?2
                UNION SELECT application_id FROM interview_sessions WHERE application_id IS NOT NULL AND substr(started_at,1,10) BETWEEN ?1 AND ?2)".into(),
        "tracking" => "SELECT COUNT(*) FROM application_status_history WHERE substr(changed_at,1,10) BETWEEN ?1 AND ?2".into(),
        _ => return validation("Unbekannte Tätigkeit"),
    };
    count(conn, &sql, p)
}

fn area_seconds(conn: &Connection, p: &Period) -> AppResult<HashMap<String, i64>> {
    let mut stmt = conn.prepare("SELECT area, SUM(seconds) FROM activity_log WHERE day BETWEEN ?1 AND ?2 GROUP BY area")?;
    let rows = stmt.query_map(params![p.from, p.to], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// B2: Referenzzeiten (manuell) gegen gemessene aktive Zeit, Zeitersparnis, Automatisierungsgrad, Nutzen und Kosten.
pub fn impact(conn: &Connection, p: &Period) -> AppResult<Value> {
    let s = impact_settings(conn);
    let secs = area_seconds(conn, p)?;
    let mut rows = vec![];
    let (mut ref_total, mut measured_total, mut compared) = (0.0, 0.0, 0usize);
    for (key, label, unit, areas) in ACTIVITIES {
        let n = units(conn, key, p)?;
        let measured_s: i64 = areas.iter().map(|a| secs.get(*a).copied().unwrap_or(0)).sum();
        let measured_min = measured_s as f64 / 60.0;
        let reference = s.reference_min.get(*key).copied().filter(|v| *v > 0.0);
        let (ref_min, saved, pct) = match reference {
            Some(r) if n > 0 => {
                let rm = r * n as f64;
                ref_total += rm;
                measured_total += measured_min;
                compared += 1;
                (json!(rm), json!(rm - measured_min), json!((rm - measured_min) / rm))
            }
            _ => (Value::Null, Value::Null, Value::Null),
        };
        rows.push(json!({
            "key": key, "label": label, "unit": unit, "areas": areas, "units": n,
            "measured_min": measured_min, "per_unit_min": if n > 0 { json!(measured_min / n as f64) } else { Value::Null },
            "reference_per_unit_min": reference, "reference_min": ref_min, "saved_min": saved, "saved_pct": pct,
        }));
    }
    let other: i64 = secs.iter().filter(|(a, _)| !ACTIVITIES.iter().any(|x| x.3.contains(&a.as_str()))).map(|(_, v)| *v).sum();
    let saved = ref_total - measured_total;
    let months = p.months(conn);
    let api_eur: f64 = conn.query_row(
        "SELECT COALESCE(SUM(cost_eur),0) FROM ai_jobs WHERE substr(created_at,1,10) BETWEEN ?1 AND ?2",
        params![p.from, p.to],
        |r| r.get(0),
    )?;
    let other_eur = s.monthly_costs * months;
    let submitted = count(conn, &format!("SELECT COUNT(*) FROM applications a WHERE {APP_DAY} BETWEEN ?1 AND ?2 AND (a.applied_on IS NOT NULL OR a.status != 'draft')"), p)?;
    let total_cost = api_eur + other_eur;
    let value_eur = if compared > 0 && s.hourly_rate > 0.0 { json!(saved / 60.0 * s.hourly_rate) } else { Value::Null };
    Ok(json!({
        "period": {"from": p.from, "to": p.to, "all": p.all(), "months": months},
        "demo": is_demo(conn),
        "settings": s,
        "activities": rows,
        "other_min": other as f64 / 60.0,
        "totals": {
            "compared": compared, "reference_min": ref_total, "measured_min": measured_total,
            "saved_min": if compared > 0 { json!(saved) } else { Value::Null },
            "saved_pct": if ref_total > 0.0 { json!(saved / ref_total) } else { Value::Null },
        },
        "automation_rate": automation(conn, p)?["rate"].clone(),
        "value_eur": value_eur,
        "costs": {"api_eur": api_eur, "other_eur": other_eur, "total_eur": total_cost, "submitted": submitted,
                  "per_application_eur": if submitted > 0 { json!(total_cost / submitted as f64) } else { Value::Null }},
    }))
}

/// Kurzwerte für das Dashboard.
pub fn dashboard_summary(db: &Db) -> AppResult<Value> {
    let conn = db.conn();
    let month_start = chrono::Local::now().format("%Y-%m-01").to_string();
    let p = Period::new(Some(month_start), None)?;
    let imp = impact(&conn, &p)?;
    let runs: i64 = conn.query_row("SELECT COUNT(*) FROM workflow_runs WHERE substr(created_at,1,10) >= ?1", [&p.from], |r| r.get(0))?;
    let active_wf: i64 = conn.query_row("SELECT COUNT(*) FROM workflows WHERE enabled = 1", [], |r| r.get(0))?;
    Ok(json!({
        "spent_month_eur": spent_this_month(&conn), "budget_eur": BUDGET_EUR,
        "workflows_enabled": active_wf, "workflow_runs_month": runs,
        "saved_min_month": imp["totals"]["saved_min"], "compared": imp["totals"]["compared"],
        "automation_rate_month": imp["automation_rate"], "demo": is_demo(&conn),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Db {
        Db::open_in_memory().unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    fn app(conn: &Connection, company: &str, industry: &str, pos: &str, status: &str, created: &str, history: &[(&str, &str, &str)], score: Option<f64>) -> i64 {
        conn.execute("INSERT OR IGNORE INTO companies (name, industry) VALUES (?1, ?2)", params![company, industry]).unwrap();
        let cid: i64 = conn.query_row("SELECT id FROM companies WHERE name = ?1", [company], |r| r.get(0)).unwrap();
        conn.execute(
            "INSERT INTO applications (company_id, position, status, created_at, match_score) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![cid, pos, status, created, score],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        for (at, to, src) in history {
            conn.execute(
                "INSERT INTO application_status_history (application_id, to_status, changed_at, source) VALUES (?1, ?2, ?3, ?4)",
                params![id, to, at, src],
            )
            .unwrap();
        }
        id
    }

    #[test]
    fn positions_are_normalized() {
        assert_eq!(normalize_position("Data Analyst (m/w/d)"), "data analyst");
        assert_eq!(normalize_position("Data Analyst m/w/d"), "data analyst");
        assert_eq!(normalize_position("Controller*in – Vertrieb"), "controller vertrieb");
        assert_eq!(normalize_position("  Werkstudent  [Remote] "), "werkstudent");
    }

    #[test]
    fn report_counts_funnel_groups_process_and_gaps() {
        let db = db();
        let c = db.conn();
        let a1 = app(&c, "Alpha", "Software", "Data Analyst (m/w/d)", "interview", "2026-01-01T10:00:00.000Z",
            &[("2026-01-02T10:00:00.000Z", "applied", "manual"), ("2026-01-12T10:00:00.000Z", "interview", "rule")], Some(80.0));
        app(&c, "Beta", "Software", "Data Analyst", "rejected", "2026-01-05T10:00:00.000Z",
            &[("2026-01-05T10:00:00.000Z", "applied", "manual"), ("2026-01-09T10:00:00.000Z", "rejected", "manual")], Some(40.0));
        app(&c, "Gamma", "", "Controller", "draft", "2026-02-01T10:00:00.000Z", &[], None);
        let rep = serde_json::json!({"score": 80.0, "categories": [], "keywords": [], "missing_must": [], "suggestions": [], "notes": [], "method": "rule",
            "requirements": [{"id": 1, "text": "SQL", "category": "hard", "must": true, "status": "missing", "evidence": []},
                              {"id": 2, "text": "Python", "category": "hard", "must": false, "status": "met", "evidence": []}]});
        c.execute("INSERT INTO match_reports (subject_type, subject_id, report) VALUES ('application', ?1, ?2)", params![a1, rep.to_string()]).unwrap();
        drop(c);
        let r = report(&db.conn(), &Period::new(None, None).unwrap()).unwrap();
        assert_eq!(r["applications"]["total"], 3);
        assert_eq!(r["applications"]["submitted"], 2);
        assert_eq!(r["funnel"][0]["count"], 2);
        assert_eq!(r["funnel"][2]["count"], 1); // Interview
        assert_eq!(r["funnel"][2]["rate"], 0.5);
        let ind = r["industries"].as_array().unwrap();
        assert_eq!(ind[0]["label"], "Software");
        assert_eq!(ind[0]["total"], 2);
        assert_eq!(ind[1]["label"], "ohne Angabe");
        // „Data Analyst (m/w/d)“ und „Data Analyst“ sind eine Gruppe
        assert_eq!(r["positions"][0]["total"], 2);
        assert_eq!(r["matching"]["bands"][0]["total"], 1);
        assert_eq!(r["matching"]["bands"][2]["interview_rate"], 1.0);
        assert_eq!(r["skill_gaps"]["items"][0]["text"], "SQL");
        assert_eq!(r["skill_gaps"]["items"].as_array().unwrap().len(), 1);
        let p = r["process"].as_array().unwrap();
        assert_eq!(p[1]["n"], 2); // zwei Rückmeldungen
        assert!((p[2]["avg"].as_f64().unwrap() - 10.0).abs() < 1e-9); // Versand → Interview
        assert_eq!(r["automation"]["status_changes"]["rule"], 1);
        // Zeitraum filtert
        let feb = report(&db.conn(), &Period::new(Some("2026-02-01".into()), Some("2026-02-28".into())).unwrap()).unwrap();
        assert_eq!(feb["applications"]["total"], 1);
        assert!(Period::new(Some("2026-03-01".into()), Some("2026-02-01".into())).is_err());
        assert!(Period::new(Some("x".into()), None).is_err());
    }

    #[test]
    fn impact_needs_manual_reference_and_measures_time() {
        let db = db();
        let c = db.conn();
        let today = chrono::Local::now().format("%Y-%m-%dT10:00:00.000Z").to_string();
        let a = app(&c, "Alpha", "", "Analyst", "applied", &today, &[(&today, "applied", "manual")], None);
        c.execute("INSERT INTO documents (title, kind, application_id) VALUES ('CV', 'cv', ?1)", [a]).unwrap();
        track(&c, "documents", 300).unwrap();
        track(&c, "documents", 300).unwrap();
        track(&c, "settings", 60).unwrap();
        assert!(track(&c, "shell", 10).is_err());
        assert!(track(&c, "documents", 301).is_err());
        assert!(track(&c, "documents", 0).is_err());
        let p = Period::new(None, None).unwrap();
        let r = impact(&c, &p).unwrap();
        let docs = r["activities"].as_array().unwrap().iter().find(|x| x["key"] == "documents").unwrap().clone();
        assert_eq!(docs["units"], 1);
        assert_eq!(docs["measured_min"], 10.0);
        // ohne Referenzzeit keine Ersparnis
        assert!(docs["saved_min"].is_null());
        assert!(r["totals"]["saved_min"].is_null());
        assert!(r["value_eur"].is_null());
        assert_eq!(r["other_min"], 1.0);

        let mut s = impact_settings(&c);
        assert!(s.tracking);
        s.reference_min.insert("documents".into(), 60.0);
        s.hourly_rate = 30.0;
        save_impact_settings(&c, &s).unwrap();
        let r = impact(&c, &p).unwrap();
        let docs = r["activities"].as_array().unwrap().iter().find(|x| x["key"] == "documents").unwrap().clone();
        assert_eq!(docs["saved_min"], 50.0);
        assert_eq!(r["totals"]["saved_min"], 50.0);
        assert!((r["value_eur"].as_f64().unwrap() - 25.0).abs() < 1e-9);
        assert_eq!(r["costs"]["api_eur"], 0.0);
        assert_eq!(r["costs"]["submitted"], 1);

        let mut bad = s.clone();
        bad.reference_min.insert("unknown".into(), 5.0);
        assert!(save_impact_settings(&c, &bad).is_err());
        bad = s.clone();
        bad.hourly_rate = -1.0;
        assert!(save_impact_settings(&c, &bad).is_err());
    }

    #[test]
    fn costs_are_measured_per_month_and_agent() {
        let db = db();
        let c = db.conn();
        c.execute_batch(
            "INSERT INTO ai_jobs (agent, status, model, tokens_in, tokens_out, duration_ms, created_at) VALUES
               ('job_analyst', 'done', 'qwen2.5:1.5b', 100, 50, 2000, '2026-01-03T10:00:00.000Z'),
               ('job_analyst', 'error', 'qwen2.5:1.5b', NULL, NULL, 500, '2026-01-04T10:00:00.000Z'),
               ('research', 'done', 'qwen2.5:1.5b', 10, 5, 1000, '2026-02-03T10:00:00.000Z'),
               ('research', 'queued', '', NULL, NULL, NULL, '2026-02-03T10:00:00.000Z');",
        )
        .unwrap();
        let r = costs(&c, &Period::new(None, None).unwrap()).unwrap();
        assert_eq!(r["total"]["requests"], 3);
        assert_eq!(r["total"]["tokens_in"], 110);
        assert_eq!(r["total"]["errors"], 1);
        assert_eq!(r["by_month"].as_array().unwrap().len(), 2);
        assert_eq!(r["by_agent"][0]["key"], "job_analyst");
        assert_eq!(r["budget"]["limit_eur"], 0.0);
        assert_eq!(r["total"]["cost_eur"], 0.0);
    }
}

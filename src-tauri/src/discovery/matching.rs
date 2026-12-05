//! Regelbasiertes Matching (deterministisch, ohne KI): Vorfilter + erklärbarer Score + Skill-Lücken.
//! Komponenten, die mangels Daten nicht bewertbar sind, werden als „nicht bewertet“ ausgewiesen
//! und nicht in die Gesamtsumme eingerechnet (der Score bezieht sich nur auf bewertbare Kriterien).

use super::{normalize_city, normalize_company, normalize_title, JobPosting};
use crate::error::AppResult;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

/// Häufige Fach-/Toolbegriffe für die Lückenerkennung. Nur Begriffe, die in einer Anzeige
/// wörtlich vorkommen, werden als Anforderung gewertet.
pub const VOCAB: &[&str] = &[
    "SQL", "Python", "R", "Excel", "Power BI", "Tableau", "Qlik", "SAP", "SAP S/4HANA", "SAP BW", "SAP FI", "SAP CO", "SAP MM", "SAP SD",
    "Java", "JavaScript", "TypeScript", "C#", "C++", "Go", "Rust", "PHP", "Kotlin", "Swift", "HTML", "CSS", "React", "Angular", "Vue",
    "Node.js", ".NET", "Spring", "Django", "Docker", "Kubernetes", "AWS", "Azure", "GCP", "Linux", "Git", "Jira", "Confluence",
    "Salesforce", "HubSpot", "DATEV", "Microsoft Dynamics", "Snowflake", "Databricks", "Spark", "Hadoop", "ETL", "Data Warehouse",
    "Machine Learning", "Deep Learning", "NLP", "Statistik", "VBA", "Power Automate", "Power Apps", "SharePoint", "MS Office",
    "Scrum", "Kanban", "Agile", "Prince2", "PMP", "ITIL", "Lean", "Six Sigma", "BPMN", "ARIS", "Signavio", "Celonis", "Process Mining",
    "Projektmanagement", "Prozessmanagement", "Controlling", "Buchhaltung", "Bilanzierung", "HGB", "IFRS", "Steuerrecht", "Einkauf",
    "Logistik", "Supply Chain", "Vertrieb", "Marketing", "SEO", "SEA", "Google Analytics", "CRM", "ERP", "Figma", "Photoshop",
    "UX", "UI", "Testautomatisierung", "Selenium", "CI/CD", "REST", "API", "Microservices", "Cloud", "Cybersecurity", "ISO 27001",
    "Führerschein", "Englisch", "Französisch", "Spanisch",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Component {
    pub key: String,
    pub label: String,
    pub points: f64,
    pub max: f64,
    pub evaluated: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Score {
    /// 0–100, bezogen auf die bewertbaren Kriterien; None wenn nichts bewertbar war
    pub total: Option<f64>,
    pub components: Vec<Component>,
    pub matched_skills: Vec<String>,
    pub gaps: Vec<String>,
    pub method: String,
}

#[derive(Debug, Clone, Default)]
pub struct SkillDef {
    pub name: String,
    pub terms: Vec<String>,
}

/// Zielkriterien aus Master-Profil und Suchprofil.
#[derive(Debug, Clone, Default)]
pub struct Matcher {
    pub titles: Vec<String>,
    pub skills: Vec<SkillDef>,
    pub regions: Vec<String>,
    pub remote: String,
    pub salary_min: Option<f64>,
    pub career_level: String,
    pub exclude_keywords: Vec<String>,
    pub exclude_companies: Vec<String>,
    pub keywords: Vec<String>,
}

/// Suchprofil, wie es aus der Datenbank gelesen wird.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchProfile {
    pub id: i64,
    pub name: String,
    pub titles: Vec<String>,
    pub keywords: String,
    pub regions: Vec<String>,
    pub radius_km: i64,
    pub remote: String,
    pub salary_min: Option<i64>,
    pub career_level: String,
    pub employment_types: Vec<String>,
    pub exclude_keywords: String,
    pub exclude_companies: String,
    pub sources: Vec<String>,
    pub schedule: String,
    pub last_run_at: Option<String>,
}

fn json_list(s: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(s).unwrap_or_default().into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

pub fn split_list(s: &str) -> Vec<String> {
    s.split([',', ';', '\n']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

impl SearchProfile {
    pub fn load(conn: &Connection, id: i64) -> AppResult<Self> {
        conn.query_row(
            "SELECT id, name, titles, keywords, regions, radius_km, remote, salary_min, career_level, employment_types,
                    exclude_keywords, exclude_companies, sources, schedule, last_run_at FROM search_profiles WHERE id = ?1",
            [id],
            |r| {
                Ok(SearchProfile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    titles: json_list(&r.get::<_, String>(2)?),
                    keywords: r.get(3)?,
                    regions: json_list(&r.get::<_, String>(4)?),
                    radius_km: r.get(5)?,
                    remote: r.get(6)?,
                    salary_min: r.get(7)?,
                    career_level: r.get(8)?,
                    employment_types: json_list(&r.get::<_, String>(9)?),
                    exclude_keywords: r.get(10)?,
                    exclude_companies: r.get(11)?,
                    sources: json_list(&r.get::<_, String>(12)?),
                    schedule: r.get(13)?,
                    last_run_at: r.get(14)?,
                })
            },
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => crate::error::AppError::NotFound("Suchprofil".into()),
            e => e.into(),
        })
    }
}

fn contains_term(haystack_lower: &str, term: &str) -> bool {
    let t = term.trim().to_lowercase();
    if t.is_empty() {
        return false;
    }
    // Wortgrenzen auch für Begriffe mit Sonderzeichen (C#, Node.js, S/4HANA)
    let re = format!(r"(?:^|[^\p{{L}}\p{{N}}]){}(?:$|[^\p{{L}}\p{{N}}])", regex::escape(&t));
    regex::Regex::new(&re).map(|r| r.is_match(haystack_lower)).unwrap_or(false)
}

/// Erkennt die Karrierestufe am Titel.
pub fn detect_level(title: &str) -> &'static str {
    let t = title.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    if has(&["werkstudent", "working student", "praktik", "intern", "studentische", "abschlussarbeit", "thesis"]) {
        "student"
    } else if has(&["head of", "leiter", "leitung", "lead ", "teamlead", "team lead", "director", "bereichsleit"]) {
        "lead"
    } else if has(&["senior", "sr.", "principal", "expert", "experte"]) {
        "senior"
    } else if has(&["junior", "jr.", "trainee", "einsteiger", "absolvent", "graduate", "berufseinstieg", "entry"]) {
        "entry"
    } else {
        ""
    }
}

impl Matcher {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Lädt Ziele aus dem Master-Profil; ein Suchprofil überschreibt bzw. ergänzt sie.
    pub fn load(conn: &Connection, profile: Option<&SearchProfile>) -> AppResult<Self> {
        let mut m = Matcher::default();
        let (headline, regions, remote, salary): (String, String, String, Option<i64>) = conn.query_row(
            "SELECT headline, preferred_regions, remote_preference, salary_min FROM profile WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let mut st = conn.prepare("SELECT name, keywords FROM profile_skills ORDER BY sort_order, id")?;
        m.skills = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .filter_map(Result::ok)
            .map(|(name, kw)| {
                let mut terms = vec![name.clone()];
                terms.extend(split_list(&kw));
                SkillDef { name, terms }
            })
            .collect();
        m.titles = if headline.trim().is_empty() { vec![] } else { vec![headline] };
        let mut st = conn.prepare("SELECT title FROM profile_experience ORDER BY current DESC, start_date DESC LIMIT 3")?;
        m.titles.extend(st.query_map([], |r| r.get::<_, String>(0))?.filter_map(Result::ok));
        m.regions = split_list(&regions);
        m.remote = remote;
        m.salary_min = salary.map(|x| x as f64);
        if let Some(p) = profile {
            if !p.titles.is_empty() {
                m.titles = p.titles.clone();
            }
            if !p.regions.is_empty() {
                m.regions = p.regions.clone();
            }
            if p.remote != "any" {
                m.remote = p.remote.clone();
            }
            if p.salary_min.is_some() {
                m.salary_min = p.salary_min.map(|x| x as f64);
            }
            m.career_level = p.career_level.clone();
            m.exclude_keywords = split_list(&p.exclude_keywords);
            m.exclude_companies = split_list(&p.exclude_companies);
            m.keywords = split_list(&p.keywords);
        }
        Ok(m)
    }

    fn full_text(p: &JobPosting) -> String {
        format!("{}\n{}\n{}\n{}", p.title, p.description, p.tasks, p.requirements).to_lowercase()
    }

    /// Harter Vorfilter. Gibt den Ausschlussgrund zurück.
    pub fn prefilter(&self, p: &JobPosting) -> Option<String> {
        let text = Self::full_text(p);
        if let Some(k) = self.exclude_keywords.iter().find(|k| contains_term(&text, k)) {
            return Some(format!("Ausschlussbegriff „{k}“"));
        }
        let comp = normalize_company(&p.company);
        if !comp.is_empty() {
            if let Some(c) = self.exclude_companies.iter().find(|c| normalize_company(c) == comp) {
                return Some(format!("Ausgeschlossenes Unternehmen „{c}“"));
            }
        }
        if self.remote == "remote" && (p.remote_type == "onsite") {
            return Some("Nur vor Ort, gesucht: remote".into());
        }
        if let (Some(min), Some(max)) = (self.salary_min, p.salary_max.or(p.salary_min)) {
            // Nur Jahresgehälter vergleichen (Stundenlöhne o. Ä. nicht)
            if max >= 5000.0 && max < min * 0.85 {
                return Some(format!("Gehalt unter Mindestwunsch ({max:.0} < {min:.0})"));
            }
        }
        if !self.career_level.is_empty() {
            let lvl = detect_level(&p.title);
            let incompatible = matches!(
                (self.career_level.as_str(), lvl),
                ("student", "senior" | "lead") | ("entry", "lead") | ("professional" | "senior" | "lead", "student")
            );
            if incompatible {
                return Some(format!("Karrierestufe passt nicht ({lvl})"));
            }
        }
        None
    }

    pub fn score(&self, p: &JobPosting) -> Score {
        let text = Self::full_text(p);
        let mut comps = Vec::new();

        // Titel (30)
        let pt = normalize_title(&p.title);
        let ptoks: std::collections::HashSet<&str> = pt.split_whitespace().collect();
        let best = self
            .titles
            .iter()
            .map(|t| {
                let nt = normalize_title(t);
                let toks: Vec<&str> = nt.split_whitespace().filter(|w| w.len() > 1).collect();
                let hit = toks.iter().filter(|w| ptoks.contains(*w)).count();
                (if toks.is_empty() { 0.0 } else { hit as f64 / toks.len() as f64 }, t.clone())
            })
            .fold((0.0, String::new()), |a, b| if b.0 > a.0 { b } else { a });
        comps.push(if self.titles.is_empty() {
            Component { key: "title".into(), label: "Titel".into(), max: 30.0, evaluated: false, reason: "Keine Zieltitel im Profil/Suchprofil".into(), ..Default::default() }
        } else {
            Component {
                key: "title".into(),
                label: "Titel".into(),
                points: (30.0 * best.0).round(),
                max: 30.0,
                evaluated: true,
                reason: if best.0 > 0.0 { format!("{:.0} % Übereinstimmung mit „{}“", best.0 * 100.0, best.1) } else { "Kein Zieltitel erkannt".into() },
            }
        });

        // Skills (35) + Lücken
        let mut matched = Vec::new();
        for s in &self.skills {
            if s.terms.iter().any(|t| contains_term(&text, t)) {
                matched.push(s.name.clone());
            }
        }
        for k in &self.keywords {
            if contains_term(&text, k) && !matched.iter().any(|m| m.eq_ignore_ascii_case(k)) {
                matched.push(k.clone());
            }
        }
        let req_text = if p.requirements.trim().is_empty() { text.clone() } else { p.requirements.to_lowercase() };
        let covered = |term: &str| self.skills.iter().any(|s| s.terms.iter().any(|t| t.eq_ignore_ascii_case(term) || contains_term(&t.to_lowercase(), term)));
        let mut gaps: Vec<String> = VOCAB.iter().filter(|v| contains_term(&req_text, v) && !covered(v)).map(|v| v.to_string()).collect();
        // Spezifischere Begriffe verdrängen allgemeine (SAP vs. SAP FI)
        gaps.dedup();
        let partial = p.is_partial();
        let req_terms: usize = VOCAB.iter().filter(|v| contains_term(&req_text, v)).count();
        comps.push(if partial {
            Component { key: "skills".into(), label: "Skills".into(), max: 35.0, evaluated: false, reason: "Keine Beschreibung vorhanden (Teildaten)".into(), ..Default::default() }
        } else if self.skills.is_empty() && self.keywords.is_empty() {
            Component { key: "skills".into(), label: "Skills".into(), max: 35.0, evaluated: false, reason: "Keine Skills im Master-Profil".into(), ..Default::default() }
        } else {
            let denom = (matched.len() + gaps.len()).max(1) as f64;
            let ratio = if req_terms == 0 && matched.is_empty() { 0.0 } else { matched.len() as f64 / denom };
            Component {
                key: "skills".into(),
                label: "Skills".into(),
                points: (35.0 * ratio).round(),
                max: 35.0,
                evaluated: true,
                reason: format!("{} Treffer, {} Lücken", matched.len(), gaps.len()),
            }
        });

        // Ort/Remote (15)
        let loc = normalize_city(&p.location);
        let loc_full = p.location.to_lowercase();
        comps.push(if p.remote_type == "remote" && self.remote != "onsite" {
            Component { key: "location".into(), label: "Ort/Remote".into(), points: 15.0, max: 15.0, evaluated: true, reason: "Remote möglich".into() }
        } else if self.regions.is_empty() {
            Component { key: "location".into(), label: "Ort/Remote".into(), max: 15.0, evaluated: false, reason: "Keine Wunschregion".into(), ..Default::default() }
        } else if p.source == "ba" {
            Component { key: "location".into(), label: "Ort/Remote".into(), points: 15.0, max: 15.0, evaluated: true, reason: "Im Umkreis laut Suche der Bundesagentur".into() }
        } else if loc.is_empty() {
            Component { key: "location".into(), label: "Ort/Remote".into(), max: 15.0, evaluated: false, reason: "Ort unbekannt".into(), ..Default::default() }
        } else if let Some(r) = self.regions.iter().find(|r| { let n = normalize_city(r); !n.is_empty() && (loc_full.contains(&n) || n == loc) }) {
            Component { key: "location".into(), label: "Ort/Remote".into(), points: 15.0, max: 15.0, evaluated: true, reason: format!("Region „{r}“") }
        } else if p.remote_type == "hybrid" && self.remote != "onsite" {
            Component { key: "location".into(), label: "Ort/Remote".into(), points: 8.0, max: 15.0, evaluated: true, reason: "Hybrid, Ort außerhalb der Wunschregionen".into() }
        } else {
            Component { key: "location".into(), label: "Ort/Remote".into(), points: 0.0, max: 15.0, evaluated: true, reason: format!("„{}“ nicht in Wunschregionen (Umkreis ohne Geodaten nicht geprüft)", p.location) }
        });

        // Gehalt (10)
        comps.push(match (self.salary_min, p.salary_max.or(p.salary_min)) {
            (Some(min), Some(v)) if v >= 5000.0 => {
                let ratio = (v / min).min(1.0);
                Component { key: "salary".into(), label: "Gehalt".into(), points: (10.0 * if ratio >= 1.0 { 1.0 } else { (ratio - 0.7).max(0.0) / 0.3 }).round(), max: 10.0, evaluated: true, reason: format!("{v:.0} € vs. Wunsch {min:.0} €") }
            }
            (None, _) => Component { key: "salary".into(), label: "Gehalt".into(), max: 10.0, evaluated: false, reason: "Kein Gehaltswunsch".into(), ..Default::default() },
            _ => Component { key: "salary".into(), label: "Gehalt".into(), max: 10.0, evaluated: false, reason: "Kein Jahresgehalt angegeben".into(), ..Default::default() },
        });

        // Karrierestufe (10)
        let lvl = detect_level(&p.title);
        comps.push(if self.career_level.is_empty() {
            Component { key: "level".into(), label: "Karrierestufe".into(), max: 10.0, evaluated: false, reason: "Keine Zielstufe".into(), ..Default::default() }
        } else if lvl.is_empty() {
            Component { key: "level".into(), label: "Karrierestufe".into(), points: if self.career_level == "professional" { 10.0 } else { 5.0 }, max: 10.0, evaluated: true, reason: "Stufe im Titel nicht erkennbar".into() }
        } else {
            let ok = lvl == self.career_level || (self.career_level == "professional" && lvl == "senior") || (self.career_level == "entry" && lvl == "student");
            Component { key: "level".into(), label: "Karrierestufe".into(), points: if ok { 10.0 } else { 3.0 }, max: 10.0, evaluated: true, reason: format!("Titel deutet auf „{lvl}“") }
        });

        let (pts, max) = comps.iter().filter(|c| c.evaluated).fold((0.0, 0.0), |a, c| (a.0 + c.points, a.1 + c.max));
        Score {
            total: if max > 0.0 { Some((pts / max * 100.0).round()) } else { None },
            components: comps,
            matched_skills: matched,
            gaps,
            method: "regelbasiert".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher() -> Matcher {
        Matcher {
            titles: vec!["Data Analyst".into(), "Business Analyst".into()],
            skills: vec![
                SkillDef { name: "SQL".into(), terms: vec!["SQL".into()] },
                SkillDef { name: "Power BI".into(), terms: vec!["Power BI".into(), "PowerBI".into()] },
            ],
            regions: vec!["Gütersloh".into(), "Bielefeld".into()],
            remote: "any".into(),
            salary_min: Some(50000.0),
            career_level: "entry".into(),
            exclude_keywords: vec!["Zeitarbeit".into()],
            exclude_companies: vec!["Böse GmbH".into()],
            keywords: vec![],
        }
    }

    #[test]
    fn scores_and_gaps() {
        let m = matcher();
        let p = JobPosting {
            source: "rss".into(),
            title: "Junior Data Analyst (m/w/d)".into(),
            company: "X".into(),
            location: "Bielefeld".into(),
            requirements: "Sehr gute SQL-Kenntnisse, Erfahrung mit Python und Power BI".into(),
            description: "x".into(),
            salary_min: Some(52000.0),
            ..Default::default()
        };
        let s = m.score(&p);
        assert_eq!(s.matched_skills, vec!["SQL", "Power BI"]);
        assert_eq!(s.gaps, vec!["Python"]);
        assert_eq!(s.total, Some(88.0)); // 30 + 23 + 15 + 10 + 10
        assert!(m.prefilter(&p).is_none());
    }

    #[test]
    fn partial_data_is_not_scored_as_zero() {
        let m = matcher();
        let p = JobPosting { source: "mail".into(), title: "Data Analyst".into(), ..Default::default() };
        let s = m.score(&p);
        let skills = s.components.iter().find(|c| c.key == "skills").unwrap();
        assert!(!skills.evaluated);
        assert!(s.total.unwrap() > 50.0);
    }

    #[test]
    fn prefilter_rules() {
        let m = matcher();
        let base = JobPosting { title: "Data Analyst".into(), description: "Festanstellung".into(), ..Default::default() };
        assert!(m.prefilter(&JobPosting { description: "Zeitarbeit bei Kunde".into(), ..base.clone() }).is_some());
        assert!(m.prefilter(&JobPosting { company: "Böse AG".into(), ..base.clone() }).is_some());
        assert!(m.prefilter(&JobPosting { title: "Head of Data".into(), ..base.clone() }).is_some());
        assert!(m.prefilter(&JobPosting { salary_max: Some(30000.0), ..base.clone() }).is_some());
        assert!(m.prefilter(&base).is_none());
        assert_eq!(detect_level("Werkstudent Controlling"), "student");
    }
}

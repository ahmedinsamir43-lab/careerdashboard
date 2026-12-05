//! Quellen-Adapter: wandeln Antworten offizieller Schnittstellen, Feeds, strukturierter Seitendaten
//! und Importtexte in `JobPosting`. Parser sind netzwerkfrei und mit Fixtures getestet; die
//! Abruffunktionen nutzen ausschließlich den abgesicherten Client `net`.

use super::{html_to_text, split_sections, JobPosting};
use crate::error::{validation, AppError, AppResult};
use crate::net;
use serde_json::Value;

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn with_sections(mut p: JobPosting, html_or_text: &str) -> JobPosting {
    let text = if html_or_text.contains('<') { html_to_text(html_or_text) } else { html_or_text.trim().to_string() };
    let (t, r) = split_sections(&text);
    p.description = text;
    if p.tasks.is_empty() {
        p.tasks = t;
    }
    if p.requirements.is_empty() {
        p.requirements = r;
    }
    p
}

fn remote_from_text(text: &str) -> String {
    let t = text.to_lowercase();
    if t.contains("hybrid") {
        "hybrid".into()
    } else if t.contains("remote") || t.contains("homeoffice") || t.contains("home office") || t.contains("home-office") || t.contains("mobiles arbeiten") {
        "remote".into()
    } else {
        String::new()
    }
}

// ----------------------------------------------------------------------------- Bundesagentur für Arbeit

pub const BA_ENDPOINT: &str = "https://rest.arbeitsagentur.de/jobboerse/jobsuche-service/pc/v4/jobs";
/// Öffentlicher, in der offiziellen Dokumentation der Jobsuche-API genannter Client-Schlüssel (kein Geheimnis).
pub const BA_PUBLIC_KEY: &str = "jobboerse-jobsuche";

#[derive(Debug, Clone, Default)]
pub struct BaQuery {
    pub was: String,
    pub wo: String,
    pub umkreis: i64,
    /// 1 = Arbeit, 34 = Ausbildung/Duales Studium, 4 = Praktikum/Trainee
    pub angebotsart: Option<u8>,
    pub arbeitszeit: Option<String>, // vz, tz, ho (homeoffice), ...
    pub veroeffentlichtseit: Option<u16>,
    pub size: u16,
}

pub fn ba_url(q: &BaQuery) -> String {
    let mut u = url::Url::parse(BA_ENDPOINT).expect("konstante URL");
    {
        let mut qp = u.query_pairs_mut();
        qp.append_pair("was", &q.was);
        if !q.wo.is_empty() {
            qp.append_pair("wo", &q.wo);
            qp.append_pair("umkreis", &q.umkreis.clamp(0, 200).to_string());
        }
        if let Some(a) = q.angebotsart {
            qp.append_pair("angebotsart", &a.to_string());
        }
        if let Some(a) = &q.arbeitszeit {
            qp.append_pair("arbeitszeit", a);
        }
        if let Some(d) = q.veroeffentlichtseit {
            qp.append_pair("veroeffentlichtseit", &d.to_string());
        }
        qp.append_pair("page", "1");
        qp.append_pair("size", &q.size.clamp(1, 100).to_string());
    }
    u.into()
}

pub fn parse_ba(json: &str) -> AppResult<Vec<JobPosting>> {
    let v: Value = serde_json::from_str(json)?;
    let Some(list) = v.get("stellenangebote").and_then(Value::as_array) else {
        return Ok(vec![]); // keine Treffer: Feld fehlt in der Antwort
    };
    Ok(list
        .iter()
        .filter_map(|j| {
            let refnr = s(&j["refnr"]);
            if refnr.is_empty() {
                return None;
            }
            let ort = &j["arbeitsort"];
            let location = [s(&ort["plz"]), s(&ort["ort"])].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ");
            let title = if s(&j["titel"]).is_empty() { s(&j["beruf"]) } else { s(&j["titel"]) };
            Some(JobPosting {
                source: "ba".into(),
                url: format!("https://www.arbeitsagentur.de/jobsuche/jobdetail/{}", url::form_urlencoded::byte_serialize(refnr.as_bytes()).collect::<String>()),
                external_id: refnr,
                title,
                company: s(&j["arbeitgeber"]),
                location,
                published_at: Some(s(&j["aktuelleVeroeffentlichungsdatum"])).filter(|x| !x.is_empty()),
                ..Default::default()
            })
        })
        .collect())
}

pub fn ba_search(q: &BaQuery) -> AppResult<Vec<JobPosting>> {
    let r = net::get(&ba_url(q), &[("X-API-Key", BA_PUBLIC_KEY), ("Accept", "application/json")])?;
    match r.status {
        200 => parse_ba(&r.body),
        204 => Ok(vec![]),
        401 | 403 => Err(AppError::Internal(format!("Zugriff verweigert (HTTP {}) – API-Zugang hat sich evtl. geändert", r.status))),
        429 => Err(AppError::Internal("Zu viele Anfragen (HTTP 429) – später erneut versuchen".into())),
        s => Err(AppError::Internal(format!("HTTP {s}"))),
    }
}

// ----------------------------------------------------------------------------- ATS-Schnittstellen

pub fn ats_url(ats: &str, token: &str) -> AppResult<String> {
    let token = token.trim();
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') {
        return validation("Ungültige ATS-Kennung (erlaubt: Buchstaben, Ziffern, - _ .)");
    }
    Ok(match ats {
        "greenhouse" => format!("https://boards-api.greenhouse.io/v1/boards/{token}/jobs?content=true"),
        "lever" => format!("https://api.lever.co/v0/postings/{token}?mode=json"),
        "personio" => format!("https://{token}.jobs.personio.de/xml"),
        "smartrecruiters" => format!("https://api.smartrecruiters.com/v1/companies/{token}/postings?limit=100"),
        _ => return validation("Unbekanntes ATS"),
    })
}

pub fn parse_greenhouse(json: &str, company: &str) -> AppResult<Vec<JobPosting>> {
    let v: Value = serde_json::from_str(json)?;
    Ok(v["jobs"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|j| {
            let content = super::decode_entities(&s(&j["content"])); // Greenhouse liefert HTML entity-kodiert
            let loc = s(&j["location"]["name"]);
            let p = JobPosting {
                source: "watchlist".into(),
                external_id: format!("greenhouse:{}", s(&j["id"])),
                url: s(&j["absolute_url"]),
                title: s(&j["title"]),
                company: company.into(),
                remote_type: remote_from_text(&loc),
                location: loc,
                published_at: Some(s(&j["updated_at"])).filter(|x| !x.is_empty()),
                ..Default::default()
            };
            with_sections(p, &content)
        })
        .collect())
}

pub fn parse_lever(json: &str, company: &str) -> AppResult<Vec<JobPosting>> {
    let v: Value = serde_json::from_str(json)?;
    Ok(v.as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|j| {
            let mut body = s(&j["descriptionPlain"]);
            let (mut tasks, mut reqs) = (String::new(), String::new());
            for l in j["lists"].as_array().map(|a| a.as_slice()).unwrap_or_default() {
                let head = s(&l["text"]);
                let content = html_to_text(&s(&l["content"]));
                body.push_str(&format!("\n\n{head}\n{content}"));
                let h = head.to_lowercase();
                if h.contains("requirement") || h.contains("qualif") || h.contains("profil") || h.contains("bring") {
                    reqs.push_str(&content);
                } else if h.contains("respons") || h.contains("aufgaben") || h.contains("you'll do") || h.contains("role") {
                    tasks.push_str(&content);
                }
            }
            let cat = &j["categories"];
            let loc = s(&cat["location"]);
            let wt = s(&j["workplaceType"]);
            let p = JobPosting {
                source: "watchlist".into(),
                external_id: format!("lever:{}", s(&j["id"])),
                url: s(&j["hostedUrl"]),
                title: s(&j["text"]),
                company: company.into(),
                remote_type: match wt.as_str() {
                    "remote" => "remote".into(),
                    "hybrid" => "hybrid".into(),
                    "on-site" | "onsite" => "onsite".into(),
                    _ => remote_from_text(&loc),
                },
                location: loc,
                employment_type: s(&cat["commitment"]),
                published_at: j["createdAt"].as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.format("%Y-%m-%d").to_string()),
                tasks,
                requirements: reqs,
                ..Default::default()
            };
            with_sections(p, &body)
        })
        .collect())
}

pub fn parse_smartrecruiters(json: &str, company: &str) -> AppResult<Vec<JobPosting>> {
    let v: Value = serde_json::from_str(json)?;
    Ok(v["content"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|j| {
            let l = &j["location"];
            let loc = [s(&l["city"]), s(&l["country"]).to_uppercase()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(", ");
            let id = s(&j["id"]);
            JobPosting {
                source: "watchlist".into(),
                url: if s(&j["ref"]).is_empty() { String::new() } else { format!("https://jobs.smartrecruiters.com/{}/{}", s(&j["company"]["identifier"]), id) },
                external_id: format!("smartrecruiters:{id}"),
                title: s(&j["name"]),
                company: if s(&j["company"]["name"]).is_empty() { company.into() } else { s(&j["company"]["name"]) },
                remote_type: if l["remote"].as_bool() == Some(true) { "remote".into() } else if l["hybrid"].as_bool() == Some(true) { "hybrid".into() } else { String::new() },
                location: loc,
                employment_type: s(&j["typeOfEmployment"]["label"]),
                published_at: Some(s(&j["releasedDate"])).filter(|x| !x.is_empty()),
                ..Default::default()
            }
        })
        .collect())
}

/// Personio-XML-Feed (`/xml`): <position> mit id, name, office, employmentType, createdAt, jobDescriptions.
pub fn parse_personio(xml: &str, company: &str, token: &str) -> AppResult<Vec<JobPosting>> {
    use quick_xml::events::Event;
    let mut rd = quick_xml::Reader::from_str(xml);
    rd.config_mut().trim_text(true);
    let mut out = Vec::new();
    let mut cur: Option<JobPosting> = None;
    let mut path: Vec<String> = Vec::new();
    let mut desc = String::new();
    let mut desc_name = String::new();
    loop {
        match rd.read_event() {
            Ok(Event::Start(e)) => {
                let n = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if n == "position" {
                    cur = Some(JobPosting { source: "watchlist".into(), company: company.into(), ..Default::default() });
                    desc.clear();
                }
                path.push(n);
            }
            Ok(Event::End(e)) => {
                let n = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                path.pop();
                if n == "position" {
                    if let Some(p) = cur.take() {
                        let p = with_sections(p, &desc);
                        out.push(p);
                    }
                }
            }
            Ok(ev @ (Event::Text(_) | Event::CData(_))) => {
                let txt = match &ev {
                    Event::Text(t) => t.unescape().map(|c| c.into_owned()).unwrap_or_default(),
                    Event::CData(c) => String::from_utf8_lossy(c.as_ref()).into_owned(),
                    _ => unreachable!(),
                };
                let Some(p) = cur.as_mut() else { continue };
                match path.last().map(String::as_str) {
                    Some("id") if path.len() >= 2 && path[path.len() - 2] == "position" => {
                        p.external_id = format!("personio:{token}:{txt}");
                        p.url = format!("https://{token}.jobs.personio.de/job/{txt}");
                    }
                    Some("name") if path.iter().any(|x| x == "jobDescription") => desc_name = txt,
                    Some("name") => p.title = txt,
                    Some("office") => p.location = txt,
                    Some("employmentType") => p.employment_type = txt,
                    Some("createdAt") => p.published_at = Some(txt.chars().take(10).collect()),
                    Some("value") if path.iter().any(|x| x == "jobDescription") => {
                        desc.push_str(&format!("<h3>{}</h3>{}", desc_name, txt));
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(AppError::Validation(format!("XML-Fehler: {e}"))),
            _ => {}
        }
    }
    Ok(out)
}

pub fn ats_fetch(ats: &str, token: &str, company: &str) -> AppResult<Vec<JobPosting>> {
    let url = ats_url(ats, token)?;
    let r = net::get(&url, &[("Accept", "application/json, application/xml")])?;
    if r.status == 404 {
        return Err(AppError::Internal(format!("Kennung „{token}“ bei {ats} nicht gefunden (HTTP 404)")));
    }
    if r.status != 200 {
        return Err(AppError::Internal(format!("HTTP {}", r.status)));
    }
    match ats {
        "greenhouse" => parse_greenhouse(&r.body, company),
        "lever" => parse_lever(&r.body, company),
        "personio" => parse_personio(&r.body, company, token),
        "smartrecruiters" => parse_smartrecruiters(&r.body, company),
        _ => validation("Unbekanntes ATS"),
    }
}

// ----------------------------------------------------------------------------- schema.org JobPosting

fn collect_jobpostings<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| collect_jobpostings(x, out)),
        Value::Object(o) => {
            let is_job = match o.get("@type") {
                Some(Value::String(t)) => t == "JobPosting",
                Some(Value::Array(ts)) => ts.iter().any(|t| t == "JobPosting"),
                _ => false,
            };
            if is_job {
                out.push(v);
            } else if let Some(g) = o.get("@graph") {
                collect_jobpostings(g, out);
            } else if let Some(i) = o.get("itemListElement") {
                collect_jobpostings(i, out);
            } else if let Some(i) = o.get("item") {
                collect_jobpostings(i, out);
            }
        }
        _ => {}
    }
}

fn first(v: &Value) -> &Value {
    match v {
        Value::Array(a) => a.first().unwrap_or(&Value::Null),
        x => x,
    }
}

/// Extrahiert schema.org-JobPosting-Daten (JSON-LD) aus einer HTML-Seite.
pub fn parse_jsonld(html: &str, page_url: &str, source: &str) -> Vec<JobPosting> {
    let re = regex::Regex::new(r#"(?is)<script[^>]*type\s*=\s*["']application/ld\+json["'][^>]*>(.*?)</script>"#).unwrap();
    let mut out = Vec::new();
    for c in re.captures_iter(html) {
        let raw = c[1].trim();
        let Ok(v) = serde_json::from_str::<Value>(raw) else { continue };
        let mut jobs = Vec::new();
        collect_jobpostings(&v, &mut jobs);
        for j in jobs {
            let org = first(&j["hiringOrganization"]);
            let company = if org.is_string() { s(org) } else { s(&org["name"]) };
            let locs: Vec<String> = match &j["jobLocation"] {
                Value::Array(a) => a.iter().collect::<Vec<_>>(),
                x => vec![x],
            }
            .into_iter()
            .map(|l| {
                let a = &l["address"];
                if a.is_string() { s(a) } else { [s(&a["postalCode"]), s(&a["addressLocality"])].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ") }
            })
            .filter(|x| !x.is_empty())
            .collect();
            let remote = if s(&j["jobLocationType"]).eq_ignore_ascii_case("TELECOMMUTE") { "remote".to_string() } else { String::new() };
            let sal = &j["baseSalary"];
            let sv = &sal["value"];
            let unit = s(&sv["unitText"]).to_uppercase();
            let num = |x: &Value| x.as_f64().or_else(|| s(x).replace(['.', ' '], "").replace(',', ".").parse().ok());
            let (mut smin, mut smax) = (num(&sv["minValue"]).or_else(|| num(sv)), num(&sv["maxValue"]));
            let factor = match unit.as_str() {
                "MONTH" => 12.0,
                "YEAR" | "" => 1.0,
                _ => 0.0, // Stunden-/Tagessätze nicht in Jahresgehalt umrechnen
            };
            let salary_text = match (smin, smax) {
                (Some(a), Some(b)) => format!("{a:.0}–{b:.0} {} {}", s(&sal["currency"]), if unit.is_empty() { String::new() } else { format!("/ {unit}") }),
                (Some(a), None) => format!("{a:.0} {} {}", s(&sal["currency"]), if unit.is_empty() { String::new() } else { format!("/ {unit}") }),
                _ => String::new(),
            };
            if factor == 0.0 {
                smin = None;
                smax = None;
            } else {
                smin = smin.map(|x| x * factor);
                smax = smax.map(|x| x * factor);
            }
            let ident = &j["identifier"];
            let ext = if ident.is_object() { s(&ident["value"]) } else { s(ident) };
            let url = if s(&j["url"]).is_empty() { page_url.to_string() } else { s(&j["url"]) };
            let et = match &j["employmentType"] {
                Value::Array(a) => a.iter().map(s).collect::<Vec<_>>().join(", "),
                x => s(x),
            };
            let p = JobPosting {
                source: source.into(),
                external_id: if ext.is_empty() { url.clone() } else { format!("{}#{}", company.to_lowercase(), ext) },
                url,
                title: html_to_text(&s(&j["title"])),
                company: html_to_text(&company),
                location: locs.join("; "),
                remote_type: remote,
                employment_type: et,
                salary_min: smin,
                salary_max: smax,
                salary_text: salary_text.trim().to_string(),
                published_at: Some(s(&j["datePosted"])).filter(|x| !x.is_empty()).map(|x| x.chars().take(10).collect()),
                valid_through: Some(s(&j["validThrough"])).filter(|x| !x.is_empty()).map(|x| x.chars().take(10).collect()),
                ..Default::default()
            };
            let mut p = with_sections(p, &s(&j["description"]));
            if p.remote_type.is_empty() {
                p.remote_type = remote_from_text(&format!("{} {}", p.location, p.title));
            }
            if !s(&j["responsibilities"]).is_empty() {
                p.tasks = html_to_text(&s(&j["responsibilities"]));
            }
            let q = [s(&j["qualifications"]), s(&j["skills"]), s(&j["experienceRequirements"])].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("\n");
            if !q.is_empty() {
                p.requirements = html_to_text(&q);
            }
            out.push(p);
        }
    }
    out
}

/// Links auf mögliche Stellen-Detailseiten derselben Domain (für Karriereseiten ohne strukturierte Liste).
pub fn job_links(html: &str, base: &str) -> Vec<String> {
    let Ok(base_url) = url::Url::parse(base) else { return vec![] };
    let re = regex::Regex::new(r#"(?is)<a\b[^>]*href\s*=\s*["']([^"'#]+)["']"#).unwrap();
    let hint = regex::Regex::new(r"(?i)/(job|jobs|stelle|stellen|stellenangebot|stellenangebote|karriere|career|careers|vacanc|position|offer)[^/]*/[^/?]+").unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for c in re.captures_iter(html) {
        let Ok(u) = base_url.join(c[1].trim()) else { continue };
        if u.host_str() != base_url.host_str() || !(u.scheme() == "https" || u.scheme() == "http") {
            continue;
        }
        if hint.is_match(u.path()) && u.path() != base_url.path() {
            let mut u = u;
            u.set_fragment(None);
            seen.insert(u.to_string());
        }
    }
    seen.into_iter().collect()
}

// ----------------------------------------------------------------------------- RSS/Atom

pub fn parse_feed(xml: &str) -> AppResult<Vec<JobPosting>> {
    use quick_xml::events::Event;
    let mut rd = quick_xml::Reader::from_str(xml);
    rd.config_mut().trim_text(true);
    let mut out = Vec::new();
    let mut cur: Option<(JobPosting, String)> = None;
    let mut path: Vec<String> = Vec::new();
    loop {
        match rd.read_event() {
            Ok(Event::Start(e)) => {
                let n = String::from_utf8_lossy(e.local_name().as_ref()).to_lowercase();
                if n == "item" || n == "entry" {
                    cur = Some((JobPosting { source: "rss".into(), ..Default::default() }, String::new()));
                }
                path.push(n);
            }
            Ok(Event::Empty(e)) => {
                // Atom: <link href="..." rel="alternate"/>
                let n = String::from_utf8_lossy(e.local_name().as_ref()).to_lowercase();
                if n == "link" {
                    if let Some((p, _)) = cur.as_mut() {
                        let mut href = String::new();
                        let mut rel = String::from("alternate");
                        for a in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(a.key.local_name().as_ref()).to_string();
                            let v = a.unescape_value().map(|c| c.into_owned()).unwrap_or_default();
                            if k == "href" {
                                href = v;
                            } else if k == "rel" {
                                rel = v;
                            }
                        }
                        if rel == "alternate" && p.url.is_empty() {
                            p.url = href;
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let n = String::from_utf8_lossy(e.local_name().as_ref()).to_lowercase();
                path.pop();
                if n == "item" || n == "entry" {
                    if let Some((mut p, desc)) = cur.take() {
                        if p.external_id.is_empty() {
                            p.external_id = p.url.clone();
                        }
                        // „Titel – Unternehmen“ / „Titel bei Unternehmen“ als verbreitete Feed-Konvention
                        if p.company.is_empty() {
                            if let Some((t, c)) = p.title.rsplit_once(" bei ").or_else(|| p.title.rsplit_once(" at ")) {
                                if c.len() < 80 {
                                    p.company = c.trim().into();
                                    p.title = t.trim().into();
                                }
                            }
                        }
                        let mut p = with_sections(p, &desc);
                        p.remote_type = remote_from_text(&format!("{} {}", p.title, p.location));
                        if p.title.trim().is_empty() || p.external_id.trim().is_empty() {
                            continue;
                        }
                        out.push(p);
                    }
                }
            }
            Ok(ev @ (Event::Text(_) | Event::CData(_))) => {
                let txt = match &ev {
                    Event::Text(t) => t.unescape().map(|c| c.into_owned()).unwrap_or_default(),
                    Event::CData(c) => String::from_utf8_lossy(c.as_ref()).into_owned(),
                    _ => unreachable!(),
                };
                let tag = path.last().map(String::as_str).unwrap_or("");
                match cur.as_mut() {
                    None => {}
                    Some((p, desc)) => match tag {
                        "title" => p.title.push_str(&txt),
                        "link" => p.url = txt.trim().into(),
                        "guid" | "id" => p.external_id = txt.trim().into(),
                        "description" | "summary" | "content" | "encoded" => desc.push_str(&txt),
                        "pubdate" | "published" | "updated" | "date" => {
                            if p.published_at.is_none() {
                                p.published_at = parse_date(&txt);
                            }
                        }
                        "creator" | "author" | "name" | "company" | "hiringorganization" if p.company.is_empty() => p.company = txt.trim().into(),
                        "location" | "city" => p.location = txt.trim().into(),
                        _ => {}
                    },
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(AppError::Validation(format!("Feed ist kein gültiges XML: {e}"))),
            _ => {}
        }
    }
    Ok(out)
}

/// RFC 2822 / ISO 8601 → YYYY-MM-DD
pub fn parse_date(s: &str) -> Option<String> {
    let s = s.trim();
    if let Ok(d) = chrono::DateTime::parse_from_rfc2822(s) {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    let re = regex::Regex::new(r"^(\d{4}-\d{2}-\d{2})").unwrap();
    if let Some(c) = re.captures(s) {
        return Some(c[1].to_string());
    }
    let re = regex::Regex::new(r"^(\d{1,2})\.(\d{1,2})\.(\d{4})").unwrap();
    re.captures(s).map(|c| format!("{}-{:0>2}-{:0>2}", &c[3], &c[2], &c[1]))
}

// ----------------------------------------------------------------------------- Job-Alert-E-Mails

/// Dekodiert eine .eml-Datei oberflächlich: Header weg, Quoted-Printable/Base64 der Textteile.
pub fn decode_email(raw: &str) -> String {
    use base64::Engine;
    if !raw.contains("Content-Type:") && !raw.contains("content-type:") {
        return raw.to_string();
    }
    let mut out = String::new();
    // Teile an MIME-Grenzen bzw. als ganze Nachricht
    let parts: Vec<&str> = if let Some(c) = regex::Regex::new(r#"(?i)boundary="?([^";\r\n]+)"?"#).unwrap().captures(raw) {
        let b = format!("--{}", &c[1]);
        raw.split(b.as_str()).skip(1).collect()
    } else {
        vec![raw]
    };
    for part in parts {
        let (head, body) = part.split_once("\r\n\r\n").or_else(|| part.split_once("\n\n")).unwrap_or(("", part));
        let h = head.to_lowercase();
        if !h.contains("text/") && !head.is_empty() && h.contains("content-type") {
            continue;
        }
        let decoded = if h.contains("content-transfer-encoding: base64") {
            let clean: String = body.chars().filter(|c| !c.is_whitespace()).collect();
            base64::engine::general_purpose::STANDARD.decode(clean.trim_end_matches('-')).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
        } else if h.contains("quoted-printable") {
            decode_qp(body)
        } else {
            body.to_string()
        };
        out.push_str(&decoded);
        out.push('\n');
    }
    out
}

fn decode_qp(s: &str) -> String {
    let s = s.replace("=\r\n", "").replace("=\n", "");
    let mut bytes = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                bytes.push(v);
                i += 3;
                continue;
            }
        }
        bytes.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

struct PortalPattern {
    source: &'static str,
    re: &'static str,
    canonical: &'static str, // {id}
}

const PORTAL_PATTERNS: &[PortalPattern] = &[
    PortalPattern { source: "indeed", re: r"(?i)https?://(?:[a-z]{2}\.)?indeed\.(?:com|de)/[^\s<>]*?[?&](?:jk|vjk)=([0-9a-f]{16})", canonical: "https://de.indeed.com/viewjob?jk={id}" },
    PortalPattern { source: "linkedin", re: r"(?i)https?://(?:[a-z]{2,3}\.)?linkedin\.com/(?:comm/)?jobs/view/(?:[^\s<>/]*-)?(\d{6,})", canonical: "https://www.linkedin.com/jobs/view/{id}" },
    PortalPattern { source: "stepstone", re: r"(?i)https?://(?:www\.)?stepstone\.de/stellenangebote--[^\s<>]*?--(\d{5,})-inline\.html", canonical: "https://www.stepstone.de/stellenangebote--{id}-inline.html" },
    PortalPattern { source: "xing", re: r"(?i)https?://(?:www\.)?xing\.com/jobs/[^\s<>]*?-(\d{5,})(?:[?/\s<>]|$)", canonical: "https://www.xing.com/jobs/{id}" },
    PortalPattern { source: "stellenanzeigen", re: r"(?i)https?://(?:www\.)?stellenanzeigen\.de/job/[^\s<>]*?-(\d{5,})", canonical: "https://www.stellenanzeigen.de/job/{id}/" },
    PortalPattern { source: "ba", re: r"(?i)https?://(?:www\.)?arbeitsagentur\.de/jobsuche/jobdetail/([0-9A-Za-z-]{6,})", canonical: "https://www.arbeitsagentur.de/jobsuche/jobdetail/{id}" },
];

/// Extrahiert Stellenlinks aus Job-Alert-E-Mails (HTML oder Text). Titel aus Linktext bzw.
/// vorangehender Zeile; Unternehmen/Ort nur, wenn eindeutig erkennbar. Ergebnis ist „Teildaten“.
pub fn parse_alert_email(raw: &str) -> Vec<JobPosting> {
    let body = decode_email(raw);
    let mut out: Vec<JobPosting> = Vec::new();
    let mut push = |p: JobPosting| {
        if !out.iter().any(|x| x.source == p.source && x.external_id == p.external_id) {
            out.push(p);
        } else if let Some(x) = out.iter_mut().find(|x| x.source == p.source && x.external_id == p.external_id) {
            if x.title.is_empty() {
                x.title = p.title;
            }
        }
    };
    let is_html = body.contains("<a ") || body.contains("<A ");
    if is_html {
        let a = regex::Regex::new(r#"(?is)<a\b[^>]*href\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>"#).unwrap();
        for c in a.captures_iter(&body) {
            let href = super::decode_entities(&c[1]);
            let text = html_to_text(&c[2]).replace('\n', " ");
            for pat in PORTAL_PATTERNS {
                if let Some(m) = regex::Regex::new(pat.re).unwrap().captures(&href) {
                    let id = m[1].to_string();
                    let title = if text.len() > 3 && text.len() < 160 && !text.to_lowercase().starts_with("http") && !is_cta(&text) { text.trim().to_string() } else { String::new() };
                    push(JobPosting { source: pat.source.into(), url: pat.canonical.replace("{id}", &id), external_id: id, title, ..Default::default() });
                }
            }
        }
    } else {
        let lines: Vec<&str> = body.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            for pat in PORTAL_PATTERNS {
                for m in regex::Regex::new(pat.re).unwrap().captures_iter(line) {
                    let id = m[1].to_string();
                    let title = lines[..i]
                        .iter()
                        .rev()
                        .map(|l| l.trim())
                        .find(|l| !l.is_empty() && !l.contains("http") && !is_cta(l))
                        .filter(|l| l.len() < 160)
                        .unwrap_or("")
                        .to_string();
                    push(JobPosting { source: pat.source.into(), url: pat.canonical.replace("{id}", &id), external_id: id, title, ..Default::default() });
                }
            }
        }
    }
    out
}

fn is_cta(t: &str) -> bool {
    let l = t.to_lowercase();
    ["ansehen", "jetzt bewerben", "view job", "apply", "mehr anzeigen", "details", "alle jobs", "see all", "abmelden", "unsubscribe", "zur stelle"].iter().any(|w| l.contains(w))
}

// ----------------------------------------------------------------------------- Indeed-MCP-Export

/// Liest die Textausgabe des Indeed-MCP-Werkzeugs `search_jobs` (Markdown mit **Feld:** Wert).
pub fn parse_indeed_mcp(text: &str) -> Vec<JobPosting> {
    let mut out = Vec::new();
    let mut cur: Option<JobPosting> = None;
    let field = regex::Regex::new(r"^\s*(?:[-*]\s*)?\*\*([^*:]+):\*\*\s*(.*)$").unwrap();
    let num_re = regex::Regex::new(r"(\d{1,3}(?:[.,]\d{3})+|\d{4,})").unwrap();
    let jk_re = regex::Regex::new(r"[?&](?:jk|vjk)=([0-9a-f]{16})").unwrap();
    let flush = |cur: &mut Option<JobPosting>, out: &mut Vec<JobPosting>| {
        if let Some(p) = cur.take() {
            if !p.title.is_empty() {
                out.push(p);
            }
        }
    };
    for line in text.lines() {
        let Some(c) = field.captures(line) else { continue };
        let (k, v) = (c[1].trim().to_lowercase(), c[2].trim().to_string());
        if k == "job title" {
            flush(&mut cur, &mut out);
            cur = Some(JobPosting { source: "indeed".into(), title: v, ..Default::default() });
            continue;
        }
        let Some(p) = cur.as_mut() else { continue };
        match k.as_str() {
            "job id" => {}
            "company" => p.company = v,
            "location" => {
                p.remote_type = remote_from_text(&v);
                p.location = v;
            }
            "posted on" => p.published_at = parse_date(&v).or(Some(v)),
            "job type" => p.employment_type = v,
            "compensation" | "salary" => {
                p.salary_text = v.clone();
                let nums: Vec<f64> = num_re.captures_iter(&v).filter_map(|c| c[1].replace(['.', ','], "").parse().ok()).collect();
                let yearly = v.to_lowercase().contains("jahr") || v.to_lowercase().contains("year");
                let monthly = v.to_lowercase().contains("monat") || v.to_lowercase().contains("month");
                let f = if yearly { 1.0 } else if monthly { 12.0 } else { 0.0 };
                if f > 0.0 {
                    p.salary_min = nums.first().map(|x| x * f);
                    p.salary_max = nums.get(1).or(nums.first()).map(|x| x * f);
                }
            }
            "view job url" | "url" | "job url" => {
                // Stabile Kennung aus der Indeed-URL (jk), nicht die sitzungsbezogene MCP-ID
                if let Some(m) = jk_re.captures(&v) {
                    p.external_id = m[1].to_string();
                    p.url = format!("https://de.indeed.com/viewjob?jk={}", &m[1]);
                } else {
                    p.url = v.clone();
                    p.external_id = v;
                }
            }
            "description" | "job description" => p.description = v,
            _ => {}
        }
    }
    flush(&mut cur, &mut out);
    out.retain(|p| !p.external_id.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ba_fixture() {
        let json = r#"{"stellenangebote":[{"beruf":"Data Analyst/in","titel":"Data Analyst (m/w/d) Vertrieb","refnr":"10000-1199999999-S","arbeitsort":{"plz":"33330","ort":"Gütersloh","region":"Nordrhein-Westfalen","land":"Deutschland"},"arbeitgeber":"Muster GmbH","aktuelleVeroeffentlichungsdatum":"2026-11-30","modifikationsTimestamp":"2026-11-30T10:00:00.000"},{"titel":"","beruf":"Controller/in","refnr":"2-X"}],"maxErgebnisse":"2","page":"1","size":"50"}"#;
        let r = parse_ba(json).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].location, "33330 Gütersloh");
        assert_eq!(r[0].url, "https://www.arbeitsagentur.de/jobsuche/jobdetail/10000-1199999999-S");
        assert_eq!(r[1].title, "Controller/in");
        assert!(parse_ba("{}").unwrap().is_empty());
        let u = ba_url(&BaQuery { was: "Data Analyst".into(), wo: "Gütersloh".into(), umkreis: 25, size: 50, ..Default::default() });
        assert!(u.starts_with(BA_ENDPOINT) && u.contains("was=Data+Analyst") && u.contains("umkreis=25"));
    }

    #[test]
    fn ats_fixtures() {
        assert!(ats_url("greenhouse", "../etc").is_err());
        let gh = r#"{"jobs":[{"id":123,"title":"Data Engineer","absolute_url":"https://boards.greenhouse.io/x/jobs/123","location":{"name":"Berlin (Hybrid)"},"updated_at":"2026-11-01T00:00:00Z","content":"&lt;h3&gt;Your responsibilities&lt;/h3&gt;&lt;ul&gt;&lt;li&gt;Pipelines&lt;/li&gt;&lt;/ul&gt;&lt;h3&gt;Requirements&lt;/h3&gt;&lt;p&gt;SQL&lt;/p&gt;"}]}"#;
        let g = parse_greenhouse(gh, "X").unwrap();
        assert_eq!((g[0].remote_type.as_str(), g[0].tasks.as_str(), g[0].requirements.as_str()), ("hybrid", "- Pipelines", "SQL"));
        let lv = r#"[{"id":"abc","text":"Analyst","hostedUrl":"https://jobs.lever.co/x/abc","categories":{"location":"München","commitment":"Full-time"},"workplaceType":"onsite","createdAt":1764547200000,"descriptionPlain":"Intro","lists":[{"text":"Requirements","content":"<li>Excel</li>"}]}]"#;
        let l = parse_lever(lv, "X").unwrap();
        assert_eq!((l[0].remote_type.as_str(), l[0].requirements.as_str()), ("onsite", "- Excel"));
        assert_eq!(l[0].published_at.as_deref(), Some("2025-12-01"));
        let sr = r#"{"content":[{"id":"744","name":"Controller","ref":"https://api.smartrecruiters.com/v1/companies/acme/postings/744","company":{"identifier":"acme","name":"ACME"},"releasedDate":"2026-10-01T00:00:00.000Z","location":{"city":"Hamburg","country":"de","remote":false},"typeOfEmployment":{"label":"Vollzeit"}}]}"#;
        let r = parse_smartrecruiters(sr, "x").unwrap();
        assert_eq!((r[0].location.as_str(), r[0].company.as_str()), ("Hamburg, DE", "ACME"));
        let px = r#"<?xml version="1.0" encoding="UTF-8"?><workzag-jobs><position><id>42</id><office>Bielefeld</office><name>Werkstudent Marketing (m/w/d)</name><employmentType>working_student</employmentType><createdAt>2026-11-02T10:00:00+00:00</createdAt><jobDescriptions><jobDescription><name>Deine Aufgaben</name><value><![CDATA[<ul><li>Social Media</li></ul>]]></value></jobDescription><jobDescription><name>Dein Profil</name><value><![CDATA[<p>Studium</p>]]></value></jobDescription></jobDescriptions></position></workzag-jobs>"#;
        let p = parse_personio(px, "Firma", "firma").unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].external_id.as_str(), p[0].tasks.as_str(), p[0].requirements.as_str()), ("personio:firma:42", "- Social Media", "Studium"));
        assert_eq!(p[0].url, "https://firma.jobs.personio.de/job/42");
    }

    #[test]
    fn jsonld_fixture() {
        let html = r#"<html><head><script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"Organization","name":"x"},{"@type":"JobPosting","title":"Business Analyst (m/w/d)","identifier":{"@type":"PropertyValue","value":"BA-7"},"datePosted":"2026-11-20","validThrough":"2027-01-31T23:59","employmentType":["FULL_TIME"],"hiringOrganization":{"@type":"Organization","name":"Beispiel AG"},"jobLocation":{"@type":"Place","address":{"@type":"PostalAddress","addressLocality":"Bielefeld","postalCode":"33602"}},"baseSalary":{"@type":"MonetaryAmount","currency":"EUR","value":{"@type":"QuantitativeValue","minValue":4000,"maxValue":5000,"unitText":"MONTH"}},"description":"<p>Intro</p><h2>Ihre Aufgaben</h2><ul><li>Anforderungen aufnehmen</li></ul><h2>Ihr Profil</h2><ul><li>BPMN</li></ul>"}]}</script></head></html>"#;
        let r = parse_jsonld(html, "https://karriere.beispiel.de/job/7", "watchlist");
        assert_eq!(r.len(), 1);
        let p = &r[0];
        assert_eq!((p.company.as_str(), p.location.as_str()), ("Beispiel AG", "33602 Bielefeld"));
        assert_eq!((p.salary_min, p.salary_max), (Some(48000.0), Some(60000.0)));
        assert_eq!(p.valid_through.as_deref(), Some("2027-01-31"));
        assert_eq!((p.tasks.as_str(), p.requirements.as_str()), ("- Anforderungen aufnehmen", "- BPMN"));
        assert_eq!(p.url, "https://karriere.beispiel.de/job/7");
        let links = job_links(r#"<a href="/jobs/data-analyst-123">x</a><a href="https://evil.example/jobs/1">y</a><a href="/impressum">z</a>"#, "https://karriere.beispiel.de/jobs");
        assert_eq!(links, vec!["https://karriere.beispiel.de/jobs/data-analyst-123"]);
    }

    #[test]
    fn feed_fixture() {
        let rss = r#"<?xml version="1.0"?><rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel><title>Jobs</title><item><title>Controller (m/w/d) bei Muster GmbH</title><link>https://example.org/j/1</link><guid>j-1</guid><pubDate>Mon, 30 Nov 2026 08:00:00 +0100</pubDate><description><![CDATA[<p>Remote möglich</p>]]></description></item></channel></rss>"#;
        let r = parse_feed(rss).unwrap();
        assert_eq!((r[0].title.as_str(), r[0].company.as_str(), r[0].published_at.as_deref()), ("Controller (m/w/d)", "Muster GmbH", Some("2026-11-30")));
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>F</title><entry><title>Analyst</title><link rel="alternate" href="https://example.org/a"/><id>urn:a</id><updated>2026-11-01T00:00:00Z</updated><summary>Text</summary></entry></feed>"#;
        let a = parse_feed(atom).unwrap();
        assert_eq!((a[0].url.as_str(), a[0].external_id.as_str()), ("https://example.org/a", "urn:a"));
        assert!(parse_feed("<rss><item>").is_err() || parse_feed("<rss><item>").unwrap().is_empty());
    }

    #[test]
    fn alert_emails() {
        let html = r#"<table><tr><td><a href="https://de.indeed.com/rc/clk?jk=0123456789abcdef&amp;from=ja">Data Analyst (m/w/d)</a></td></tr><tr><td><a href="https://www.linkedin.com/comm/jobs/view/3912345678/?trackingId=x">Business Analyst</a><a href="https://www.linkedin.com/comm/jobs/view/3912345678/">Ansehen</a></td></tr><a href="https://www.stepstone.de/stellenangebote--Controller-Bielefeld-Firma--1234567-inline.html">Controller</a></table>"#;
        let r = parse_alert_email(html);
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].source.as_str(), r[0].external_id.as_str(), r[0].title.as_str()), ("indeed", "0123456789abcdef", "Data Analyst (m/w/d)"));
        assert_eq!((r[1].source.as_str(), r[1].title.as_str()), ("linkedin", "Business Analyst"));
        assert_eq!(r[2].url, "https://www.stepstone.de/stellenangebote--1234567-inline.html");
        let eml = "From: alerts@example.org\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nNeue Jobs f=C3=BCr dich\r\nProzessmanager (m/w/d)\r\nhttps://www.xing.com/jobs/bielefeld-prozessmanager-123456789?ref=mail\r\n";
        let e = parse_alert_email(eml);
        assert_eq!((e[0].source.as_str(), e[0].external_id.as_str(), e[0].title.as_str()), ("xing", "123456789", "Prozessmanager (m/w/d)"));
    }

    #[test]
    fn indeed_mcp_fixture() {
        let md = "Showing 2 results\n\n**Job Title:** Data Analyst (m/w/d)\n**Job Id:** 5-cmh1-0-1i9\n**Company:** Muster GmbH\n**Location:** Bielefeld, Nordrhein-Westfalen\n**Posted on:** 2026-11-28\n**Job Type:** Vollzeit\n**Compensation:** 50.000 € - 60.000 € pro Jahr\n**View Job URL:** https://to.indeed.com/viewjob?jk=a1b2c3d4e5f60718&from=mcp\n\n**Job Title:** Ohne URL\n**Company:** X\n";
        let r = parse_indeed_mcp(md);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].external_id.as_str(), r[0].salary_min, r[0].salary_max), ("a1b2c3d4e5f60718", Some(50000.0), Some(60000.0)));
        assert_eq!(r[0].url, "https://de.indeed.com/viewjob?jk=a1b2c3d4e5f60718");
    }
}

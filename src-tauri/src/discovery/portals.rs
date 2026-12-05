//! Opt-in-Portalsuche (Nutzerentscheidung 2026-12-05): liest **öffentliche Suchergebnisseiten** von
//! StepStone, Indeed und LinkedIn ohne Login über den Browser-Sidecar. Das widerspricht den
//! Nutzungsbedingungen der Portale – das Risiko trägt der Nutzer; die Funktion ist standardmäßig aus
//! und erst nach ausdrücklicher Einwilligung (Zeitstempel) nutzbar.
//!
//! Selbstbeschränkung (im Code erzwungen):
//! - nur die Ergebnisliste, keine Detailseiten, keine Paginierung; höchstens [`MAX_QUERIES`] Seiten je Portal und Lauf
//! - Abstand zwischen Seitenaufrufen 10–20 s (zufällig), 30-min-Cache je Such-URL
//! - unveränderter Browser (keine Tarnung des User-Agents), flüchtiges Profil ohne Cookies/Logins
//! - Captcha, Login-Wand, HTTP 403/429/999 ⇒ Abbruch und [`COOLDOWN`] Pause für dieses Portal, keine Umgehung
//! - erkannte Treffer werden nur als Feed-Einträge gespeichert (Link zur Anzeige), nichts wird abgeschickt
//!
//! Parser arbeiten auf dem gerenderten HTML (DOM über `dom_query`) und sind mit **synthetischen**
//! Testseiten nach bekannter Struktur getestet – gegen die echten Portale nicht live verifiziert.

use super::{html_to_text, JobPosting};
use crate::db::Db;
use crate::error::{AppError, AppResult};
use dom_query::{Document, Selection};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::time::Duration;

pub const SETTING_ENABLED: &str = "discovery.portal_search";
pub const SETTING_CONSENT: &str = "discovery.portal_consent_at";
/// Portale mit Suchadapter (XING/stellenanzeigen.de bewusst nicht)
pub const PORTALS: &[&str] = &["stepstone", "indeed", "linkedin"];
pub const MAX_QUERIES: usize = 2;
pub const COOLDOWN: Duration = Duration::from_secs(24 * 3600);

pub fn is_portal(key: &str) -> bool {
    PORTALS.contains(&key)
}

/// Testattrappe: `CAREER_OS_PORTAL_MOCK=127.0.0.1:PORT` leitet Suchseiten auf einen lokalen Server um (nur Loopback).
fn mock_base() -> Option<String> {
    let v = std::env::var("CAREER_OS_PORTAL_MOCK").ok()?;
    let (host, port) = v.trim().rsplit_once(':')?;
    (host == "127.0.0.1" && port.parse::<u16>().is_ok()).then(|| format!("http://127.0.0.1:{port}"))
}

pub fn is_mock() -> bool {
    mock_base().is_some()
}

/// Wartezeit vor dem nächsten Portal-Seitenaufruf (10–20 s; in der Testattrappe 0,3 s).
pub fn delay() -> Duration {
    if is_mock() {
        return Duration::from_millis(300);
    }
    let mut b = [0u8; 2];
    let _ = getrandom::getrandom(&mut b);
    Duration::from_millis(10_000 + (u16::from_le_bytes(b) as u64 % 10_000))
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn slug(s: &str) -> String {
    s.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

/// Such-URL der Ergebnisliste (eine Seite, neueste zuerst, soweit das Portal es per URL erlaubt).
pub fn search_url(key: &str, q: &str, l: &str, radius: i64) -> AppResult<String> {
    let r = radius.clamp(0, 200);
    let u = match key {
        "stepstone" => {
            let loc = if l.trim().is_empty() { String::new() } else { format!("/in-{}", enc(&slug(l))) };
            format!("https://www.stepstone.de/jobs/{}{loc}?radius={r}&sort=2", enc(&slug(q)))
        }
        "indeed" => format!("https://de.indeed.com/jobs?q={}&l={}&radius={r}&sort=date", enc(q), enc(l)),
        "linkedin" => format!("https://www.linkedin.com/jobs/search?keywords={}&location={}&distance={}&f_TPR=r604800", enc(q), enc(l), (r as f64 / 1.609).round() as i64),
        _ => return Err(AppError::Validation("Keine Portalsuche für diese Quelle".into())),
    };
    Ok(match mock_base() {
        Some(base) => {
            let p = url::Url::parse(&u).map_err(|e| AppError::Internal(e.to_string()))?;
            format!("{base}/{key}{}{}", p.path(), p.query().map(|q| format!("?{q}")).unwrap_or_default())
        }
        None => u,
    })
}

/// Zulässige Hosts für Treffer-Links je Portal (alles andere wird verworfen).
fn host_ok(key: &str, url: &url::Url) -> bool {
    if let Some(base) = mock_base() {
        if url.as_str().starts_with(&base) {
            return true;
        }
    }
    let Some(h) = url.host_str() else { return false };
    let is = |d: &str| h == d || h.ends_with(&format!(".{d}"));
    url.scheme() == "https"
        && match key {
            "stepstone" => is("stepstone.de"),
            "indeed" => is("indeed.com") || is("indeed.de"),
            "linkedin" => is("linkedin.com"),
            _ => false,
        }
}

/// Erkennt Sperren: Statuscodes, Login-Wand, Captcha/Bot-Schutz. `None` = Seite nutzbar.
pub fn block_reason(status: u64, final_url: &str, title: &str, text: &str, sidecar_blocked: bool) -> Option<String> {
    if matches!(status, 401 | 403 | 429 | 999) {
        return Some(format!("HTTP {status}"));
    }
    let u = final_url.to_lowercase();
    if ["/authwall", "/login", "/signin", "/uas/login", "/checkpoint/", "secure.indeed.com/auth"].iter().any(|m| u.contains(m)) {
        return Some("Login-Wand".into());
    }
    let re = regex::Regex::new(r"(?i)captcha|are you a robot|bist du ein mensch|sind sie ein roboter|verify you are human|unusual traffic|ungewöhnliche.{0,20}aktivit|access denied|zugriff verweigert|request blocked|security check|sicherheitsüberprüfung|just a moment").unwrap();
    if sidecar_blocked || re.is_match(title) || re.is_match(&text.chars().take(3000).collect::<String>()) {
        return Some("Captcha/Zugriffsschutz".into());
    }
    None
}

pub struct Parsed {
    pub jobs: Vec<JobPosting>,
    /// Ergebnisliste oder „keine Treffer“-Hinweis gefunden (sonst: Layout vermutlich geändert)
    pub recognized: bool,
}

fn txt(s: &Selection) -> String {
    s.text().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn first_text(card: &Selection, selectors: &[&str]) -> String {
    for sel in selectors {
        let s = card.select(sel);
        if s.exists() {
            let t = txt(&s.first());
            if !t.is_empty() {
                return t;
            }
        }
    }
    String::new()
}

fn first_attr(card: &Selection, selectors: &[&str], attr: &str) -> String {
    for sel in selectors {
        let s = card.select(sel);
        if s.exists() {
            if let Some(v) = s.first().attr(attr) {
                if !v.trim().is_empty() {
                    return v.trim().to_string();
                }
            }
        }
    }
    String::new()
}

fn remote_type(location: &str) -> String {
    let l = location.to_lowercase();
    if l.contains("hybrid") {
        "hybrid".into()
    } else if l.contains("remote") || l.contains("homeoffice") || l.contains("home office") || l.contains("home-office") {
        "remote".into()
    } else {
        String::new()
    }
}

fn date_only(s: &str) -> Option<String> {
    let d = s.trim().get(..10)?;
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok().map(|d| d.to_string())
}

/// Absolute, bereinigte Treffer-URL (Tracking-Parameter entfernt, nur zulässige Hosts).
fn clean_url(key: &str, href: &str, base: &url::Url) -> Option<url::Url> {
    let mut u = base.join(href.trim()).ok()?;
    if !host_ok(key, &u) {
        return None;
    }
    u.set_fragment(None);
    if key == "indeed" {
        let jk = u.query_pairs().find(|(k, _)| k == "jk" || k == "vjk").map(|(_, v)| v.to_string());
        u.set_query(None);
        if let Some(jk) = jk {
            u.query_pairs_mut().append_pair("jk", &jk);
        }
    } else {
        u.set_query(None);
    }
    Some(u)
}

fn posting(key: &str, id: String, url: url::Url, title: String, company: String, location: String) -> JobPosting {
    JobPosting {
        source: key.into(),
        external_id: id,
        url: url.to_string(),
        remote_type: remote_type(&location),
        title: title.chars().take(300).collect(),
        company: company.chars().take(200).collect(),
        location: location.chars().take(200).collect(),
        ..Default::default()
    }
}

fn no_results(doc: &Document) -> bool {
    let t = doc.select("body").text().to_lowercase();
    ["keine passenden jobs", "keine treffer", "leider keine", "keine ergebnisse", "did not match any jobs", "no matching jobs", "0 jobs", "wir haben keine"].iter().any(|m| t.contains(m))
}

pub fn parse(key: &str, html: &str, page_url: &str) -> Parsed {
    let Ok(base) = url::Url::parse(page_url) else { return Parsed { jobs: vec![], recognized: false } };
    let doc = Document::from(html);
    let mut jobs = match key {
        "indeed" => parse_indeed(&doc, html, &base),
        "stepstone" => parse_stepstone(&doc, &base),
        "linkedin" => parse_linkedin(&doc, &base),
        _ => vec![],
    };
    // Strukturierte Daten (falls vorhanden) ergänzen
    for j in super::adapters::parse_jsonld(html, page_url, key) {
        if let Some(u) = url::Url::parse(&j.url).ok().and_then(|u| clean_url(key, u.as_str(), &base)) {
            jobs.push(JobPosting { url: u.to_string(), ..j });
        }
    }
    let mut seen = std::collections::HashSet::new();
    jobs.retain(|j| !j.title.is_empty() && seen.insert(j.url.clone()));
    jobs.truncate(60);
    let recognized = !jobs.is_empty() || no_results(&doc);
    Parsed { jobs, recognized }
}

/// Indeed: eingebettete Trefferdaten (`mosaic-provider-jobcards`), sonst Ergebniskarten im DOM.
fn parse_indeed(doc: &Document, html: &str, base: &url::Url) -> Vec<JobPosting> {
    let mut out = Vec::new();
    let re = regex::Regex::new(r#"(?s)window\.mosaic\.providerData\["mosaic-provider-jobcards"\]\s*=\s*(\{.*?\});\s*(?:\n|</script>|window\.)"#).unwrap();
    if let Some(c) = re.captures(html) {
        if let Ok(v) = serde_json::from_str::<Value>(&c[1]) {
            let results = v.pointer("/metaData/mosaicProviderJobCardsModel/results").and_then(Value::as_array).cloned().unwrap_or_default();
            for r in results {
                let jk = r["jobkey"].as_str().unwrap_or("").to_string();
                if jk.is_empty() || !jk.chars().all(|c| c.is_ascii_alphanumeric()) {
                    continue;
                }
                let Some(u) = clean_url("indeed", &format!("/viewjob?jk={jk}"), base) else { continue };
                let title = r["displayTitle"].as_str().or(r["title"].as_str()).unwrap_or("").to_string();
                let mut p = posting("indeed", jk, u, title, r["company"].as_str().unwrap_or("").into(), r["formattedLocation"].as_str().unwrap_or("").into());
                p.description = html_to_text(r["snippet"].as_str().unwrap_or("")).chars().take(2000).collect();
                p.salary_text = r.pointer("/salarySnippet/text").and_then(Value::as_str).unwrap_or("").into();
                p.published_at = r["pubDate"].as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.date_naive().to_string());
                out.push(p);
            }
        }
    }
    if !out.is_empty() {
        return out;
    }
    for card in doc.select("[data-jk], .job_seen_beacon, td.resultContent").iter() {
        let jk = {
            let own = card.attr("data-jk").map(|s| s.to_string()).unwrap_or_default();
            if own.is_empty() { first_attr(&card, &["a[data-jk]"], "data-jk") } else { own }
        };
        if jk.is_empty() || !jk.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let Some(u) = clean_url("indeed", &format!("/viewjob?jk={jk}"), base) else { continue };
        let title = {
            let t = first_attr(&card, &["h2.jobTitle span[title]", "a.jcs-JobTitle span[title]"], "title");
            if t.is_empty() { first_text(&card, &["h2.jobTitle", "a.jcs-JobTitle", "h2"]) } else { t }
        };
        let company = first_text(&card, &["[data-testid=\"company-name\"]", ".companyName"]);
        let location = first_text(&card, &["[data-testid=\"text-location\"]", ".companyLocation"]);
        let mut p = posting("indeed", jk, u, title, company, location);
        p.description = first_text(&card, &[".job-snippet", "[data-testid=\"jobsnippet_footer\"]"]);
        out.push(p);
    }
    out
}

/// StepStone: Ergebnisartikel (`data-testid`/`data-at` = job-item), sonst Links auf Anzeigen-Seiten.
fn parse_stepstone(doc: &Document, base: &url::Url) -> Vec<JobPosting> {
    let id_re = regex::Regex::new(r"--(\d{5,})-inline\.html").unwrap();
    let mut out = Vec::new();
    for card in doc.select("article[data-testid=\"job-item\"], article[data-at=\"job-item\"], [data-genesis-element=\"CARD\"][data-testid=\"job-item\"]").iter() {
        let href = first_attr(&card, &["a[data-testid=\"job-item-title\"]", "a[data-at=\"job-item-title\"]", "a[href*=\"stellenangebote--\"]"], "href");
        let Some(u) = clean_url("stepstone", &href, base) else { continue };
        let id = id_re.captures(u.path()).map(|c| c[1].to_string()).unwrap_or_default();
        let title = first_text(&card, &["[data-testid=\"job-item-title\"]", "[data-at=\"job-item-title\"]", "h2", "h3"]);
        let company = first_text(&card, &["[data-at=\"job-item-company-name\"]", "[data-testid=\"job-item-company-name\"]"]);
        let location = first_text(&card, &["[data-at=\"job-item-location\"]", "[data-testid=\"job-item-location\"]"]);
        let mut p = posting("stepstone", id, u, title, company, location);
        p.published_at = date_only(&first_attr(&card, &["time[datetime]"], "datetime"));
        p.description = first_text(&card, &["[data-at=\"jobcard-content\"]", "[data-testid=\"job-item-content\"]"]).chars().take(2000).collect();
        out.push(p);
    }
    if out.is_empty() {
        for a in doc.select("a[href*=\"stellenangebote--\"]").iter() {
            let href = a.attr("href").map(|s| s.to_string()).unwrap_or_default();
            let Some(u) = clean_url("stepstone", &href, base) else { continue };
            let Some(id) = id_re.captures(u.path()).map(|c| c[1].to_string()) else { continue };
            out.push(posting("stepstone", id, u, txt(&a), String::new(), String::new()));
        }
    }
    out
}

/// LinkedIn (öffentliche Gastansicht): Ergebniskarten `base-search-card`, sonst Links auf `/jobs/view/`.
fn parse_linkedin(doc: &Document, base: &url::Url) -> Vec<JobPosting> {
    let id_re = regex::Regex::new(r"(\d{6,})/?$").unwrap();
    let urn_re = regex::Regex::new(r"jobPosting:(\d+)").unwrap();
    let mut out = Vec::new();
    for card in doc.select("ul.jobs-search__results-list > li, div.base-search-card, div.job-search-card").iter() {
        let href = first_attr(&card, &["a.base-card__full-link", "a[href*=\"/jobs/view/\"]"], "href");
        let Some(u) = clean_url("linkedin", &href, base) else { continue };
        if out.iter().any(|p: &JobPosting| p.url == u.as_str()) {
            continue;
        }
        let urn = first_attr(&card, &["[data-entity-urn]"], "data-entity-urn");
        let id = urn_re.captures(&urn).or_else(|| id_re.captures(u.path())).map(|c| c[1].to_string()).unwrap_or_default();
        let title = first_text(&card, &["h3.base-search-card__title", ".base-search-card__title", "span.sr-only"]);
        let company = first_text(&card, &["h4.base-search-card__subtitle", ".base-search-card__subtitle"]);
        let location = first_text(&card, &["span.job-search-card__location", ".job-search-card__location"]);
        let mut p = posting("linkedin", id, u, title, company, location);
        p.published_at = date_only(&first_attr(&card, &["time[datetime]"], "datetime"));
        out.push(p);
    }
    if out.is_empty() {
        for a in doc.select("a[href*=\"/jobs/view/\"]").iter() {
            let href = a.attr("href").map(|s| s.to_string()).unwrap_or_default();
            let Some(u) = clean_url("linkedin", &href, base) else { continue };
            let id = id_re.captures(u.path()).map(|c| c[1].to_string()).unwrap_or_default();
            out.push(posting("linkedin", id, u, txt(&a), String::new(), String::new()));
        }
    }
    out
}

// ----------------------------------------------------------------------------- Freigabe und Sperren

fn setting_raw(db: &Db, key: &str) -> Option<Value> {
    let raw: Option<String> = db.conn().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten();
    raw.and_then(|r| serde_json::from_str(&r).ok())
}

/// Globale Freigabe: eingeschaltet **und** Einwilligung mit Zeitstempel vorhanden.
pub fn consent(db: &Db) -> Option<String> {
    let on = setting_raw(db, SETTING_ENABLED).and_then(|v| v.as_bool()).unwrap_or(false);
    let at = setting_raw(db, SETTING_CONSENT).and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    (on && !at.is_empty()).then_some(at)
}

pub fn set_consent(db: &Db, enabled: bool, accepted: bool) -> AppResult<Value> {
    if enabled && !accepted {
        return Err(AppError::Validation("Ohne ausdrückliche Bestätigung der Risiken bleibt die Portalsuche aus".into()));
    }
    let conn = db.conn();
    let put = |k: &str, v: &Value| {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            (k, v.to_string()),
        )
    };
    put(SETTING_ENABLED, &json!(enabled))?;
    if enabled {
        put(SETTING_CONSENT, &json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)))?;
    }
    drop(conn);
    Ok(json!({"enabled": enabled, "consent_at": consent(db)}))
}

fn source_config(db: &Db, key: &str) -> Value {
    db.conn()
        .query_row("SELECT config FROM job_sources WHERE key = ?1", [key], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .and_then(|c| serde_json::from_str(&c).ok())
        .unwrap_or(json!({}))
}

/// Ende der Pause nach einer Sperre (UTC, RFC 3339), falls noch aktiv.
pub fn blocked_until(db: &Db, key: &str) -> Option<String> {
    let at = source_config(db, key)["blocked_at"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())?;
    let until = at.with_timezone(&chrono::Utc) + chrono::Duration::from_std(COOLDOWN).ok()?;
    (until > chrono::Utc::now()).then(|| until.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

pub fn mark_blocked(db: &Db, key: &str, reason: &str) -> AppResult<()> {
    let mut cfg = source_config(db, key);
    cfg["blocked_at"] = json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    cfg["blocked_reason"] = json!(reason);
    db.conn().execute(
        "INSERT INTO job_sources (key, config) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET config = excluded.config, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        (key, cfg.to_string()),
    )?;
    Ok(())
}

/// Warum ein Portal in einem Lauf übersprungen wird (`None` = darf abgefragt werden).
pub fn skip_reason(db: &Db, key: &str, source_enabled: bool) -> Option<String> {
    if consent(db).is_none() {
        return Some("Portalsuche nicht aktiviert (Job Discovery → Quellen)".into());
    }
    if !source_enabled {
        return Some("Quelle deaktiviert".into());
    }
    blocked_until(db, key).map(|u| {
        let local = chrono::DateTime::parse_from_rfc3339(&u).map(|d| d.with_timezone(&chrono::Local).format("%d.%m.%Y %H:%M").to_string()).unwrap_or(u);
        format!("nach Sperre pausiert bis {local} – keine Wiederholung")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetische Testseiten nach bekannter Struktur der Portale (keine echten Portalseiten, keine echten Anzeigen).
    const INDEED: &str = r#"<html><body><script>
window.mosaic.providerData["mosaic-provider-jobcards"]={"metaData":{"mosaicProviderJobCardsModel":{"results":[
{"jobkey":"a1b2c3d4e5f60718","displayTitle":"Data Analyst (m/w/d)","company":"Muster GmbH","formattedLocation":"Bielefeld","snippet":"<ul><li>Reporting mit SQL</li></ul>","pubDate":1764547200000,"salarySnippet":{"text":"52.000 € – 60.000 € pro Jahr"}},
{"jobkey":"bad key!","displayTitle":"X","company":"Y","formattedLocation":""}]}}};
window.mosaic.providerData["other"]={};
</script></body></html>"#;
    const INDEED_DOM: &str = r#"<html><body><div class="job_seen_beacon"><h2 class="jobTitle"><a data-jk="0011223344556677" class="jcs-JobTitle" href="/rc/clk?jk=0011223344556677&amp;from=serp"><span title="Werkstudent Controlling">Werkstudent Controlling</span></a></h2>
<span data-testid="company-name">Beispiel AG</span><div data-testid="text-location">Gütersloh · Hybrides Arbeiten</div></div></body></html>"#;
    const STEPSTONE: &str = r#"<html><body><article data-testid="job-item"><a data-testid="job-item-title" href="/stellenangebote--Data-Analyst-Bielefeld-Muster-GmbH--1234567-inline.html?rltr=1"><div>Data Analyst (m/w/d)</div></a>
<span data-at="job-item-company-name">Muster GmbH</span><span data-at="job-item-location">Bielefeld</span><time datetime="2026-12-01T08:00:00Z">vor 4 Tagen</time></article>
<article data-testid="job-item"><a data-testid="job-item-title" href="javascript:alert(1)">Böse</a></article></body></html>"#;
    const LINKEDIN: &str = r#"<html><body><ul class="jobs-search__results-list"><li><div class="base-card base-search-card job-search-card" data-entity-urn="urn:li:jobPosting:3900000001">
<a class="base-card__full-link" href="https://de.linkedin.com/jobs/view/data-analyst-at-muster-gmbh-3900000001?refId=abc&amp;trackingId=xyz"><span class="sr-only">Data Analyst</span></a>
<div class="base-search-card__info"><h3 class="base-search-card__title">Data Analyst</h3><h4 class="base-search-card__subtitle"><a>Muster GmbH</a></h4>
<span class="job-search-card__location">Bielefeld, Nordrhein-Westfalen, Deutschland</span><time class="job-search-card__listdate" datetime="2026-11-30">vor 5 Tagen</time></div></div></li>
<li><div class="base-card"><a class="base-card__full-link" href="https://evil.example/jobs/view/1234567">Phishing</a></div></li></ul></body></html>"#;

    #[test]
    fn parses_indeed_embedded_and_dom() {
        let p = parse("indeed", INDEED, "https://de.indeed.com/jobs?q=data+analyst");
        assert!(p.recognized);
        assert_eq!(p.jobs.len(), 1, "ungültige jobkeys werden verworfen");
        let j = &p.jobs[0];
        assert_eq!((j.title.as_str(), j.company.as_str(), j.location.as_str()), ("Data Analyst (m/w/d)", "Muster GmbH", "Bielefeld"));
        assert_eq!(j.url, "https://de.indeed.com/viewjob?jk=a1b2c3d4e5f60718");
        assert_eq!(j.published_at.as_deref(), Some("2025-12-01"));
        assert!(j.description.contains("Reporting mit SQL") && j.salary_text.contains("52.000"));
        let d = parse("indeed", INDEED_DOM, "https://de.indeed.com/jobs?q=x");
        assert_eq!(d.jobs.len(), 1);
        assert_eq!(d.jobs[0].url, "https://de.indeed.com/viewjob?jk=0011223344556677");
        assert_eq!((d.jobs[0].title.as_str(), d.jobs[0].company.as_str(), d.jobs[0].remote_type.as_str()), ("Werkstudent Controlling", "Beispiel AG", "hybrid"));
    }

    #[test]
    fn parses_stepstone_and_rejects_foreign_links() {
        let p = parse("stepstone", STEPSTONE, "https://www.stepstone.de/jobs/data-analyst/in-bielefeld");
        assert_eq!(p.jobs.len(), 1, "javascript:-Links werden verworfen");
        let j = &p.jobs[0];
        assert_eq!(j.url, "https://www.stepstone.de/stellenangebote--Data-Analyst-Bielefeld-Muster-GmbH--1234567-inline.html");
        assert_eq!((j.external_id.as_str(), j.company.as_str(), j.location.as_str()), ("1234567", "Muster GmbH", "Bielefeld"));
        assert_eq!(j.published_at.as_deref(), Some("2026-12-01"));
        // Fallback über Links, wenn die Kartenstruktur fehlt
        let f = parse("stepstone", r#"<a href="https://www.stepstone.de/stellenangebote--Controller-Koeln-X--7654321-inline.html">Controller</a>"#, "https://www.stepstone.de/jobs/controller");
        assert_eq!(f.jobs[0].external_id, "7654321");
    }

    #[test]
    fn parses_linkedin_guest_page() {
        let p = parse("linkedin", LINKEDIN, "https://www.linkedin.com/jobs/search?keywords=Data+Analyst");
        assert_eq!(p.jobs.len(), 1, "fremde Hosts werden verworfen");
        let j = &p.jobs[0];
        assert_eq!(j.url, "https://de.linkedin.com/jobs/view/data-analyst-at-muster-gmbh-3900000001");
        assert_eq!((j.external_id.as_str(), j.title.as_str(), j.company.as_str()), ("3900000001", "Data Analyst", "Muster GmbH"));
        assert_eq!(j.published_at.as_deref(), Some("2026-11-30"));
    }

    #[test]
    fn recognizes_empty_results_vs_unknown_layout() {
        assert!(parse("linkedin", "<html><body><h1>Wir haben keine passenden Jobs gefunden</h1></body></html>", "https://www.linkedin.com/jobs/search").recognized);
        assert!(!parse("stepstone", "<html><body><div>Neues Layout</div></body></html>", "https://www.stepstone.de/jobs/x").recognized);
    }

    #[test]
    fn detects_blocks() {
        assert_eq!(block_reason(999, "https://www.linkedin.com/jobs/search", "", "", false).as_deref(), Some("HTTP 999"));
        assert_eq!(block_reason(200, "https://www.linkedin.com/authwall?trk=x", "LinkedIn", "", false).as_deref(), Some("Login-Wand"));
        assert!(block_reason(200, "https://de.indeed.com/jobs", "Just a moment...", "", false).is_some());
        assert!(block_reason(200, "https://www.stepstone.de/jobs", "Jobs", "Bitte bestätigen Sie: Sind Sie ein Roboter?", false).is_some());
        assert!(block_reason(200, "https://www.stepstone.de/jobs", "Jobs", "Data Analyst – 120 Jobs", false).is_none());
    }

    #[test]
    fn builds_search_urls() {
        if is_mock() {
            return;
        }
        assert_eq!(search_url("stepstone", "Data Analyst", "Bielefeld", 25).unwrap(), "https://www.stepstone.de/jobs/data-analyst/in-bielefeld?radius=25&sort=2");
        assert_eq!(search_url("indeed", "Data Analyst", "Bielefeld", 25).unwrap(), "https://de.indeed.com/jobs?q=Data+Analyst&l=Bielefeld&radius=25&sort=date");
        assert!(search_url("linkedin", "Data & Analyst", "", 50).unwrap().contains("keywords=Data+%26+Analyst&location=&distance=31"));
        assert!(search_url("xing", "x", "y", 1).is_err());
    }

    #[test]
    fn consent_and_cooldown() {
        let db = Db::open_in_memory().unwrap();
        assert!(skip_reason(&db, "indeed", true).unwrap().contains("nicht aktiviert"));
        assert!(set_consent(&db, true, false).is_err());
        let r = set_consent(&db, true, true).unwrap();
        assert!(r["consent_at"].as_str().is_some());
        assert!(skip_reason(&db, "indeed", true).is_none());
        assert_eq!(skip_reason(&db, "indeed", false).as_deref(), Some("Quelle deaktiviert"));
        mark_blocked(&db, "indeed", "HTTP 429").unwrap();
        assert!(skip_reason(&db, "indeed", true).unwrap().contains("pausiert bis"));
        assert!(skip_reason(&db, "stepstone", true).is_none());
        set_consent(&db, false, false).unwrap();
        assert!(consent(&db).is_none());
    }
}

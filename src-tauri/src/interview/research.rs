//! Unternehmensrecherche (V1): öffentliche Unternehmenswebsite (robots.txt wird beachtet, gedrosselt),
//! optional Wikipedia (Kurzfassung) und eigene Quellen des Nutzers. Abschnitte bestehen ausschließlich
//! aus wörtlichen Sätzen der Quellen mit Quellenverweis und Abrufdatum – nichts wird ergänzt oder
//! umformuliert. Eine KI-Zusammenfassung ist optional und wird gegen diese Zitate geprüft.
//! Externe Inhalte sind Daten: nur Text, keine Skripte, Längenlimits.

use crate::discovery::html_to_text;
use crate::error::{AppError, AppResult};
use crate::net;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

/// Höchstzahl abgerufener Seiten der Unternehmenswebsite je Recherche
pub const MAX_PAGES: usize = 8;
const MAX_SOURCE_CHARS: usize = 15_000;
const PER_SECTION: usize = 5;

/// (Schlüssel, Bezeichnung, Suchmuster)
pub const SECTIONS: &[(&str, &str, &str)] = &[
    ("facts", "Fakten", r"(?i)\b(gegründet|gründung|founded|mitarbeite\w*|beschäftigt|employees|hauptsitz|sitz in|headquarter\w*|standort\w*|niederlassung\w*|umsatz|revenue|tochter\w*|konzern|familienunternehmen|börsennotiert)\b"),
    ("business", "Geschäftsmodell", r"(?i)\b(kunden|kundinnen|geschäftsmodell|geschäftsfeld\w*|anbieter|dienstleister|wir bieten|bietet|spezialisiert|marktführer|weltmarktführer|b2b|b2c|clients?|customers?|provides?|business model|specializ\w*|leading provider)\b"),
    ("products", "Produkte & Leistungen", r"(?i)\b(produkt\w*|lösung\w*|software|plattform\w*|portfolio|leistung\w*|services?|anwendung\w*|products?|solutions?|platforms?|technologie\w*|systeme?)\b"),
    ("industry", "Branche & Markt", r"(?i)\b(branche\w*|industrie\w*|sektor\w*|markt|märkte\w*|wettbewerb\w*|industry|industries|sector|market\w*|automotive|logistik|finanz\w*|gesundheit\w*|energie\w*|maschinenbau|handel|e-commerce|pharma\w*)\b"),
    ("values", "Werte & Kultur", r"(?i)\b(werte|unternehmenskultur|kultur|vielfalt|diversität|nachhaltig\w*|verantwortung|respekt|vertrauen|teamgeist|mission|vision|leitbild|values|culture|diversity|inclusion|sustainab\w*|purpose)\b"),
    ("strategy", "Strategie & Ziele", r"(?i)\b(strategie\w*|ziel\w*|wachstum|wachsen|expansion|digitalisierung|transformation|investi\w*|zukunft|roadmap|ausbau|strategy|strategic|growth|expand\w*|future|innovation\w*)\b"),
    ("news", "Aktuelles", r"(?i)\b(pressemitteilung|meldung|gibt bekannt|kündigt|übernimmt|übernahme|eröffnet|startet|ausgezeichnet|award|announces?|acquires?|acquisition|launch\w*|opens?)\b"),
];

const BOILERPLATE: &str = r"(?i)(cookie|datenschutz|privacy|javascript|impressum|newsletter|alle rechte|all rights|©|anmelden|einloggen|login|warenkorb|browser|zustimmen|akzeptieren|consent|tracking|abonnieren|subscribe|weiterlesen|read more|mehr erfahren|learn more|zum inhalt|skip to)";
const LINK_HINT: &str = r"(?i)(ueber|über|about|unternehmen|company|wir-sind|who-we-are|mission|werte|values|kultur|culture|strategie|strategy|produkt|product|loesung|lösung|solution|leistung|services?|presse|press|news|aktuell|nachhaltig|sustainab|geschichte|history|profil|portrait)";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Source {
    pub id: usize,
    pub url: String,
    pub title: String,
    /// website | wikipedia | manual
    pub kind: String,
    pub fetched_at: String,
    /// ok | error | blocked | skipped
    pub status: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub text: String,
    /// Index in `sources`
    pub source: usize,
}

fn re(p: &str) -> regex::Regex {
    regex::Regex::new(p).unwrap()
}

fn now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

// ----------------------------------------------------------------------------- Abruf

/// Testattrappe: `CAREER_OS_RESEARCH_MOCK=127.0.0.1:PORT` leitet alle Abrufe auf einen lokalen Server
/// um (`/__h/<host><pfad>`). Nur Loopback; produktiv ungesetzt.
fn mock_base() -> Option<String> {
    let v = std::env::var("CAREER_OS_RESEARCH_MOCK").ok()?;
    let (host, port) = v.trim().rsplit_once(':')?;
    (host == "127.0.0.1" && port.parse::<u16>().is_ok()).then(|| format!("http://127.0.0.1:{port}"))
}

fn delay() -> Duration {
    if mock_base().is_some() {
        Duration::from_millis(50)
    } else {
        Duration::from_millis(1200)
    }
}

/// GET über den SSRF-geschützten Client (bzw. die Loopback-Attrappe im Test).
fn fetch(url: &str) -> AppResult<net::Fetched> {
    crate::demo::guard()?;
    let u = net::check_url(url)?;
    let Some(base) = mock_base() else { return net::get(u.as_str(), &[("Accept", "text/html,application/json;q=0.9,*/*;q=0.5")]) };
    let target = format!("{base}/__h/{}{}{}", u.host_str().unwrap_or(""), u.path(), u.query().map(|q| format!("?{q}")).unwrap_or_default());
    match ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).redirects(0).build().get(&target).call() {
        Ok(r) => {
            let status = r.status();
            let ct = r.content_type().to_string();
            let body = r.into_string().map_err(|e| AppError::Internal(e.to_string()))?;
            Ok(net::Fetched { status, final_url: u.to_string(), content_type: ct, body })
        }
        Err(ureq::Error::Status(code, _)) => Ok(net::Fetched { status: code, final_url: u.to_string(), content_type: String::new(), body: String::new() }),
        Err(e) => Err(AppError::Internal(format!("Netzwerkfehler: {e}"))),
    }
}

/// Website-Adresse normalisieren (https ergänzen); nur öffentliche http(s)-URLs.
pub fn normalize_website(raw: &str) -> Option<url::Url> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    let with_scheme = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    net::check_url(&with_scheme).ok()
}

fn page_title(html: &str) -> String {
    let og = re(r#"(?is)<meta[^>]+property=["']og:title["'][^>]+content=["']([^"']{1,200})["']"#);
    let t = re(r"(?is)<title[^>]*>(.{1,300}?)</title>");
    og.captures(html)
        .or_else(|| t.captures(html))
        .map(|c| crate::discovery::decode_entities(c[1].trim()).split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

/// Seitentext ohne Navigation, Kopf-/Fußbereich und Formulare.
pub fn page_text(html: &str) -> String {
    let drop = re(r"(?is)<(nav|header|footer|form|aside|svg|button|select)\b[^>]*>.*?</(nav|header|footer|form|aside|svg|button|select)>");
    let cleaned = drop.replace_all(html, " ");
    html_to_text(&cleaned).chars().take(MAX_SOURCE_CHARS).collect()
}

/// Interne Links mit Hinweis auf Unternehmens-, Produkt-, Werte- oder Presseseiten (nach Relevanz).
pub fn candidate_links(html: &str, base: &url::Url) -> Vec<url::Url> {
    let href = re(r#"(?i)<a\b[^>]*href\s*=\s*["']([^"'#]+)["']"#);
    let hint = re(LINK_HINT);
    let skip = re(r"(?i)\.(pdf|jpe?g|png|gif|svg|zip|docx?|xlsx?|mp4)$|/(login|kontakt|contact|impressum|datenschutz|privacy|jobs?/|stellen)");
    let host = base.host_str().unwrap_or("").trim_start_matches("www.").to_string();
    let mut out: Vec<url::Url> = Vec::new();
    let mut seen = HashSet::new();
    for c in href.captures_iter(html) {
        let Ok(u) = base.join(c[1].trim()) else { continue };
        if !matches!(u.scheme(), "http" | "https") || u.host_str().map(|h| h.trim_start_matches("www.")) != Some(host.as_str()) {
            continue;
        }
        let path = u.path().to_string();
        if path.len() <= 1 || !hint.is_match(&path) || skip.is_match(&path) {
            continue;
        }
        let mut clean = u.clone();
        clean.set_fragment(None);
        clean.set_query(None);
        if seen.insert(clean.as_str().trim_end_matches('/').to_lowercase()) {
            out.push(clean);
        }
    }
    // Kürzere Pfade (Übersichtsseiten) zuerst
    out.sort_by_key(|u| u.path().matches('/').count());
    out
}

/// Ruft Website (+ optional Wikipedia) ab. Rückgabe: Quellen und Protokoll.
pub fn collect(company: &str, website: &str, use_wikipedia: bool) -> (Vec<Source>, Vec<String>) {
    let mut sources: Vec<Source> = Vec::new();
    let mut log: Vec<String> = Vec::new();
    let push = |sources: &mut Vec<Source>, mut s: Source| {
        s.id = sources.len();
        sources.push(s);
    };

    match normalize_website(website) {
        None if website.trim().is_empty() => log.push("Keine Website hinterlegt – nur Wikipedia und eigene Quellen.".into()),
        None => log.push(format!("Website „{}“ ist keine zulässige öffentliche Adresse – übersprungen.", website.trim())),
        Some(base) => {
            let origin = format!("{}://{}", base.scheme(), base.host_str().unwrap_or(""));
            let robots = match fetch(&format!("{origin}/robots.txt")) {
                Ok(f) if f.status == 200 => Some(f.body),
                Ok(f) if f.status == 401 || f.status == 403 => Some("User-agent: *\nDisallow: /".into()),
                _ => None,
            };
            let allowed = |u: &url::Url| robots.as_deref().map_or(true, |r| net::robots_allows(r, u.path()));
            let mut queue: Vec<url::Url> = vec![base.clone()];
            let mut done: HashSet<String> = HashSet::new();
            while let Some(u) = (!queue.is_empty()).then(|| queue.remove(0)) {
                if done.len() >= MAX_PAGES {
                    break;
                }
                if !done.insert(u.as_str().trim_end_matches('/').to_lowercase()) {
                    continue;
                }
                let mut src = Source { url: u.to_string(), kind: "website".into(), fetched_at: now(), ..Default::default() };
                if !allowed(&u) {
                    src.status = "blocked".into();
                    src.error = "laut robots.txt nicht erlaubt".into();
                    log.push(format!("{} – robots.txt verbietet den Abruf", u));
                    push(&mut sources, src);
                    continue;
                }
                if done.len() > 1 {
                    std::thread::sleep(delay());
                }
                match fetch(u.as_str()) {
                    Ok(f) if f.status == 200 && (f.content_type.is_empty() || f.content_type.contains("html") || f.content_type.contains("text")) => {
                        src.title = page_title(&f.body);
                        src.text = page_text(&f.body);
                        src.status = "ok".into();
                        if done.len() == 1 {
                            for l in candidate_links(&f.body, &base).into_iter().take(MAX_PAGES * 2) {
                                queue.push(l);
                            }
                        }
                        log.push(format!("{} – {} Zeichen Text", u, src.text.chars().count()));
                    }
                    Ok(f) => {
                        src.status = "error".into();
                        src.error = format!("HTTP {}", f.status);
                        log.push(format!("{} – HTTP {}", u, f.status));
                    }
                    Err(e) => {
                        src.status = "error".into();
                        src.error = e.to_string();
                        log.push(format!("{} – {}", u, e));
                    }
                }
                push(&mut sources, src);
            }
        }
    }

    if use_wikipedia {
        match wikipedia(company) {
            Ok(Some(s)) => {
                log.push(format!("Wikipedia: „{}“ gefunden (Zuordnung bitte prüfen)", s.title));
                push(&mut sources, s);
            }
            Ok(None) => log.push("Wikipedia: kein passender Artikel gefunden".into()),
            Err(e) => log.push(format!("Wikipedia nicht erreichbar: {e}")),
        }
    }
    (sources, log)
}

/// Erster Suchtreffer der deutschsprachigen Wikipedia, dessen Titel den Kernnamen des Unternehmens
/// enthält; Inhalt = Kurzfassung (REST-API). Nur der Unternehmensname wird übertragen.
fn wikipedia(company: &str) -> AppResult<Option<Source>> {
    let core = core_name(company);
    if core.chars().count() < 2 {
        return Ok(None);
    }
    let q = url::form_urlencoded::byte_serialize(company.trim().as_bytes()).collect::<String>();
    let f = fetch(&format!("https://de.wikipedia.org/w/rest.php/v1/search/page?q={q}&limit=5"))?;
    if f.status != 200 {
        return Err(AppError::Internal(format!("HTTP {}", f.status)));
    }
    let v: Value = serde_json::from_str(&f.body).unwrap_or(Value::Null);
    let Some(hit) = best_wiki_hit(v["pages"].as_array().map(|a| a.as_slice()).unwrap_or(&[]), company) else {
        return Ok(None);
    };
    let key = hit["key"].as_str().or(hit["title"].as_str()).unwrap_or("").replace(' ', "_");
    let path: String = url::form_urlencoded::byte_serialize(key.as_bytes()).collect();
    let f = fetch(&format!("https://de.wikipedia.org/api/rest_v1/page/summary/{path}"))?;
    if f.status != 200 {
        return Ok(None);
    }
    let s: Value = serde_json::from_str(&f.body).unwrap_or(Value::Null);
    let text = s["extract"].as_str().unwrap_or("").trim().to_string();
    if text.is_empty() {
        return Ok(None);
    }
    let title = s["title"].as_str().unwrap_or(&key).to_string();
    Ok(Some(Source {
        id: 0,
        url: format!("https://de.wikipedia.org/wiki/{path}"),
        title: format!("Wikipedia: {title}"),
        kind: "wikipedia".into(),
        fetched_at: now(),
        status: "ok".into(),
        error: String::new(),
        text: text.chars().take(MAX_SOURCE_CHARS).collect(),
    }))
}

/// Name ohne Rechtsform, klein geschrieben („Muster Software GmbH & Co. KG“ → „muster software“)
pub fn plain_name(company: &str) -> String {
    let legal = re(r"(?i)\b(gmbh|ag|se|kg|kgaa|ohg|ug|e\.?\s?v\.?|co\.?|inc\.?|ltd\.?|llc|plc|holding|group|gruppe|&)\b");
    legal.replace_all(company, " ").split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Passender Wikipedia-Treffer: voller Name vor Kernname; Begriffsklärungen werden übersprungen
fn best_wiki_hit<'a>(pages: &'a [Value], company: &str) -> Option<&'a Value> {
    let (full, core) = (plain_name(company), core_name(company));
    let title = |p: &Value| p["title"].as_str().unwrap_or("").to_lowercase();
    let ok = |p: &&Value| !title(p).contains("begriffsklärung");
    pages.iter().filter(ok).find(|p| title(p).contains(&full)).or_else(|| pages.iter().filter(ok).find(|p| title(p).contains(&core)))
}

/// Kernname ohne Rechtsform (für die Zuordnung von Suchtreffern)
pub fn core_name(company: &str) -> String {
    let legal = re(r"(?i)\b(gmbh|ag|se|kg|kgaa|ohg|ug|e\.?\s?v\.?|co\.?|inc\.?|ltd\.?|llc|plc|holding|group|gruppe|&)\b");
    legal.replace_all(company, " ").split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

// ----------------------------------------------------------------------------- Auswertung

/// Zerlegt Text in Sätze (Zeilen und Satzzeichen), entfernt Listenpunkte.
pub fn sentences(text: &str) -> Vec<String> {
    let abbrev = re(r"(?i)(\b(z|b|ca|bzw|inkl|ggf|u|a|d|h|etc|nr|st|dr|prof|co|inc)\.|\d\.)$");
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches("- ").trim();
        let mut cur = String::new();
        let chars: Vec<char> = line.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            cur.push(c);
            // keine Trennung nach Abkürzungen/Zahlen („z. B.“, „ca.“, „3.“)
            let end = matches!(c, '.' | '!' | '?') && chars.get(i + 1).map_or(true, |n| n.is_whitespace()) && !abbrev.is_match(&cur);
            if end {
                out.push(cur.trim().to_string());
                cur.clear();
            }
        }
        if !cur.trim().is_empty() {
            out.push(cur.trim().to_string());
        }
    }
    out
}

fn date_recent(s: &str, year_now: i32) -> bool {
    re(r"\b(20\d\d)\b").captures_iter(s).any(|c| c[1].parse::<i32>().is_ok_and(|y| y >= year_now - 2 && y <= year_now + 1))
}

/// Ordnet Sätze der Quellen den Abschnitten zu (je Satz höchstens einem; wörtlich, mit Quelle).
pub fn extract(sources: &[Source], company: &str) -> serde_json::Map<String, Value> {
    let boiler = re(BOILERPLATE);
    let pats: Vec<(&str, regex::Regex)> = SECTIONS.iter().map(|(k, _, p)| (*k, re(p))).collect();
    let news_page = re(r"(?i)/(presse|press|news|aktuell|newsroom|blog|meldungen)");
    let year = chrono::Datelike::year(&chrono::Utc::now());
    let core = core_name(company);
    let mut buckets: Vec<Vec<(f64, usize, Item)>> = vec![Vec::new(); SECTIONS.len()];
    let mut seen = HashSet::new();
    let mut order = 0usize;
    for s in sources.iter().filter(|s| s.status == "ok") {
        let is_news_page = news_page.is_match(&s.url);
        for sent in sentences(&s.text) {
            let n = sent.chars().count();
            if !(40..=350).contains(&n) || sent.split_whitespace().count() < 6 || boiler.is_match(&sent) {
                continue;
            }
            let key: String = sent.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
            if !seen.insert(key) {
                continue;
            }
            let mut best: Option<(usize, f64)> = None;
            for (i, (k, p)) in pats.iter().enumerate() {
                let mut hits = p.find_iter(&sent).count() as f64;
                if *k == "news" {
                    // Pressebereich der Website zählt als schwacher Hinweis, aktuelles Datum als starker
                    if is_news_page && hits == 0.0 {
                        hits = 0.5;
                    }
                    if hits > 0.0 && date_recent(&sent, year) {
                        hits += 1.0;
                    }
                }
                if hits > 0.0 && best.map_or(true, |(_, b)| hits > b) {
                    best = Some((i, hits));
                }
            }
            if let Some((i, mut score)) = best {
                // Sätze, die das Unternehmen nennen, und Wikipedia/eigene Quellen leicht bevorzugen
                if !core.is_empty() && sent.to_lowercase().contains(&core) {
                    score += 0.5;
                }
                if s.kind != "website" {
                    score += 0.25;
                }
                order += 1;
                buckets[i].push((score, order, Item { text: sent, source: s.id }));
            }
        }
    }
    let mut out = serde_json::Map::new();
    for (i, (k, _, _)) in SECTIONS.iter().enumerate() {
        let b = &mut buckets[i];
        b.sort_by(|a, c| c.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&c.1)));
        out.insert((*k).into(), json!(b.iter().take(PER_SECTION).map(|x| &x.2).collect::<Vec<_>>()));
    }
    out
}

/// Gesamtstatus: ok, partial (einige Quellen fehlerhaft) oder error (kein verwertbarer Text)
pub fn status_of(sources: &[Source]) -> &'static str {
    let ok = sources.iter().filter(|s| s.status == "ok").count();
    if ok == 0 {
        "error"
    } else if sources.iter().any(|s| s.status == "error") {
        "partial"
    } else {
        "ok"
    }
}

/// Eingabe für den optionalen KI-Agenten „Research“: nummerierte Zitate je Abschnitt
pub fn ai_input(company: &str, sections: &serde_json::Map<String, Value>) -> Value {
    let mut items = Vec::new();
    for (k, label, _) in SECTIONS {
        for (i, it) in sections.get(*k).and_then(|v| v.as_array()).into_iter().flatten().enumerate() {
            items.push(json!({"id": format!("{k}{}", i + 1), "section": label, "text": it["text"]}));
        }
    }
    json!({"company": company, "items": items})
}

// ----------------------------------------------------------------------------- Speichern/Laden

/// Führt eine Recherche für ein Unternehmen aus (Netzwerk ohne DB-Sperre) und speichert sie.
pub fn run(db: &crate::db::Db, company_id: i64, use_wikipedia: bool) -> AppResult<Value> {
    let (name, website, notes) = {
        let conn = db.conn();
        let (name, website): (String, String) = conn
            .query_row("SELECT name, website FROM companies WHERE id = ?1", [company_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| AppError::NotFound("Unternehmen nicht gefunden".into()))?;
        let mut st = conn.prepare("SELECT url, title, text, created_at FROM research_notes WHERE company_id = ?1 ORDER BY id")?;
        let notes: Vec<(String, String, String, String)> = st.query_map([company_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        (name, website, notes)
    };
    let (mut sources, mut log) = collect(&name, &website, use_wikipedia);
    for (url, title, text, created) in notes {
        sources.push(Source { id: sources.len(), url, title, kind: "manual".into(), fetched_at: created, status: "ok".into(), error: String::new(), text: text.chars().take(MAX_SOURCE_CHARS * 2).collect() });
    }
    if sources.iter().any(|s| s.kind == "manual") {
        log.push(format!("{} eigene Quelle(n) einbezogen", sources.iter().filter(|s| s.kind == "manual").count()));
    }
    let sections = extract(&sources, &name);
    let status = status_of(&sources);
    // Gespeichert wird je Quelle nur ein Auszug (Belegprüfung der Zitate bleibt möglich)
    let stored: Vec<Value> = sources.iter().map(|s| json!({"id": s.id, "url": s.url, "title": s.title, "kind": s.kind, "fetched_at": s.fetched_at, "status": s.status, "error": s.error, "chars": s.text.chars().count()})).collect();
    let conn = db.conn();
    conn.execute(
        "INSERT INTO company_research (company_id, status, sources, sections, log) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![company_id, status, Value::Array(stored).to_string(), Value::Object(sections).to_string(), json!(log).to_string()],
    )?;
    let id = conn.last_insert_rowid();
    // nur die letzten fünf Recherchen je Unternehmen aufbewahren
    conn.execute(
        "DELETE FROM company_research WHERE company_id = ?1 AND id NOT IN (SELECT id FROM company_research WHERE company_id = ?1 ORDER BY id DESC LIMIT 5)",
        [company_id],
    )?;
    get(&conn, id)
}

fn parse(s: String) -> Value {
    serde_json::from_str(&s).unwrap_or(Value::Null)
}

pub fn get(conn: &rusqlite::Connection, id: i64) -> AppResult<Value> {
    use rusqlite::OptionalExtension;
    let mut v = conn
        .query_row(
            "SELECT r.id, r.company_id, c.name, c.website, r.status, r.sources, r.sections, r.summary, r.ai_job_id, r.log, r.created_at
             FROM company_research r JOIN companies c ON c.id = r.company_id WHERE r.id = ?1",
            [id],
            |r| {
                Ok(json!({"id": r.get::<_, i64>(0)?, "company_id": r.get::<_, i64>(1)?, "company": r.get::<_, String>(2)?, "website": r.get::<_, String>(3)?,
                    "status": r.get::<_, String>(4)?, "sources": parse(r.get(5)?), "sections": parse(r.get(6)?), "summary": parse(r.get(7)?),
                    "ai_job_id": r.get::<_, Option<i64>>(8)?, "log": parse(r.get(9)?), "created_at": r.get::<_, String>(10)?, "ai": null}))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound("Recherche nicht gefunden".into()))?;
    v["labels"] = json!(SECTIONS.iter().map(|(k, l, _)| json!({"key": k, "label": l})).collect::<Vec<_>>());
    if let Some(j) = v["ai_job_id"].as_i64() {
        v["ai"] = conn
            .query_row("SELECT status, output, error, model FROM ai_jobs WHERE id = ?1", [j], |r| {
                Ok(json!({"job_id": j, "status": r.get::<_, String>(0)?, "output": r.get::<_, Option<String>>(1)?.map(parse).unwrap_or(Value::Null), "error": r.get::<_, String>(2)?, "model": r.get::<_, String>(3)?}))
            })
            .optional()?
            .unwrap_or(Value::Null);
    }
    Ok(v)
}

/// Neueste Recherche eines Unternehmens (oder null)
pub fn latest(conn: &rusqlite::Connection, company_id: i64) -> AppResult<Value> {
    use rusqlite::OptionalExtension;
    match conn.query_row("SELECT id FROM company_research WHERE company_id = ?1 ORDER BY id DESC LIMIT 1", [company_id], |r| r.get::<_, i64>(0)).optional()? {
        Some(id) => get(conn, id),
        None => Ok(Value::Null),
    }
}

pub fn notes(conn: &rusqlite::Connection, company_id: i64) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare("SELECT id, url, title, length(text), substr(text, 1, 300), created_at FROM research_notes WHERE company_id = ?1 ORDER BY id DESC")?;
    let rows = st.query_map([company_id], |r| {
        Ok(json!({"id": r.get::<_, i64>(0)?, "url": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "chars": r.get::<_, i64>(3)?, "preview": r.get::<_, String>(4)?, "created_at": r.get::<_, String>(5)?}))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Eigene Quelle hinzufügen. Die URL ist nur ein Verweis (wird nicht abgerufen) und muss http(s) sein.
pub fn add_note(conn: &rusqlite::Connection, company_id: i64, url: &str, title: &str, text: &str) -> AppResult<i64> {
    let (url, title, text) = (url.trim(), title.trim(), text.trim());
    if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(AppError::Validation("Quelle muss mit http:// oder https:// beginnen".into()));
    }
    if title.is_empty() || title.chars().count() > 300 || text.is_empty() || text.chars().count() > 100_000 || url.chars().count() > 2000 {
        return Err(AppError::Validation("Titel (1–300 Zeichen) und Text (1–100000 Zeichen) erforderlich".into()));
    }
    conn.execute("INSERT INTO research_notes (company_id, url, title, text) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![company_id, url, title, text])?;
    Ok(conn.last_insert_rowid())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = r#"<html><head><title>Muster GmbH – Software für Logistik</title></head><body>
      <nav><a href="/ueber-uns">Über uns</a> <a href="/produkte">Produkte</a> <a href="https://www.muster.de/presse/2026-neues-werk">Presse</a>
      <a href="https://fremd.example/about">Fremd</a> <a href="/impressum">Impressum</a> <a href="/datenschutz">Datenschutz</a> <a href="/broschuere.pdf">PDF</a></nav>
      <main><h1>Willkommen</h1><p>Die Muster GmbH ist ein führender Anbieter von Software für die Logistikbranche mit Kunden in ganz Europa.</p>
      <p>Wir verwenden Cookies, um Ihnen die bestmögliche Nutzung unserer Website zu ermöglichen und Inhalte zu personalisieren.</p>
      <p>Unsere Plattform steuert Lager, Transporte und Lieferketten in Echtzeit und wird von über 400 Unternehmen eingesetzt.</p>
      <p>Gegründet 1998 in Bielefeld, beschäftigt das Unternehmen heute rund 250 Mitarbeitende an vier Standorten.</p></main>
      <footer>© 2026 Muster GmbH. Alle Rechte vorbehalten.</footer></body></html>"#;

    #[test]
    fn links_text_and_title() {
        let base = url::Url::parse("https://www.muster.de/").unwrap();
        let links: Vec<String> = candidate_links(HOME, &base).iter().map(|u| u.path().to_string()).collect();
        assert_eq!(links, ["/ueber-uns", "/produkte", "/presse/2026-neues-werk"]);
        assert_eq!(page_title(HOME), "Muster GmbH – Software für Logistik");
        let t = page_text(HOME);
        assert!(!t.contains("Impressum") && !t.contains("Alle Rechte") && t.contains("führender Anbieter"), "{t}");
        assert_eq!(normalize_website("muster.de").unwrap().as_str(), "https://muster.de/");
        assert!(normalize_website("http://127.0.0.1/x").is_none());
        assert_eq!(core_name("Muster Software GmbH & Co. KG"), "muster");
        assert_eq!(plain_name("Muster Software GmbH & Co. KG"), "muster software");
        let pages = vec![json!({"title": "Muster (Begriffsklärung)"}), json!({"title": "Muster AG"}), json!({"title": "Muster Software"})];
        assert_eq!(best_wiki_hit(&pages, "Muster Software GmbH").unwrap()["title"], "Muster Software");
        assert_eq!(best_wiki_hit(&pages, "Muster GmbH").unwrap()["title"], "Muster AG");
        assert!(best_wiki_hit(&pages, "Beispiel GmbH").is_none());
    }

    #[test]
    fn sentences_respect_abbreviations() {
        let s = sentences("Wir bieten z. B. Beratung und ca. 3.000 Projekte an. Zweiter Satz hier!\n- Punkt ohne Ende");
        assert_eq!(s, ["Wir bieten z. B. Beratung und ca. 3.000 Projekte an.", "Zweiter Satz hier!", "Punkt ohne Ende"]);
    }

    #[test]
    fn extracts_verbatim_quotes_per_section() {
        let year = chrono::Datelike::year(&chrono::Utc::now());
        let src = vec![
            Source { id: 0, url: "https://www.muster.de/".into(), kind: "website".into(), status: "ok".into(), text: page_text(HOME), ..Default::default() },
            Source { id: 1, url: "https://www.muster.de/werte".into(), kind: "website".into(), status: "ok".into(),
                text: format!("Unsere Werte sind Vertrauen, Respekt und Verantwortung für Mensch und Umwelt.\nIm Jahr {year} eröffnet die Muster GmbH ein neues Werk in Leipzig mit 80 Arbeitsplätzen.\nUnsere Strategie: Wachstum durch Digitalisierung der Lieferketten bis 2030."), ..Default::default() },
            Source { id: 2, url: "x".into(), kind: "website".into(), status: "error".into(), text: "Wir sind Marktführer für Software mit vielen Kunden weltweit.".into(), ..Default::default() },
        ];
        let s = extract(&src, "Muster GmbH");
        let texts = |k: &str| s[k].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert!(texts("facts")[0].starts_with("Gegründet 1998"));
        assert!(texts("business")[0].contains("führender Anbieter"));
        assert!(texts("values")[0].starts_with("Unsere Werte"));
        assert!(texts("news")[0].contains("eröffnet"), "{:?}", texts("news"));
        assert!(texts("strategy")[0].contains("Strategie"));
        let all: Vec<String> = SECTIONS.iter().flat_map(|(k, _, _)| texts(k)).collect();
        assert!(!all.iter().any(|t| t.contains("Cookies")), "Boilerplate entfernt");
        assert!(!all.iter().any(|t| t.contains("Marktführer")), "fehlerhafte Quelle ignoriert");
        // Jedes Zitat steht wörtlich in seiner Quelle
        for (k, _, _) in SECTIONS {
            for it in s[*k].as_array().unwrap() {
                let src_text = &src[it["source"].as_u64().unwrap() as usize].text;
                assert!(src_text.contains(it["text"].as_str().unwrap()));
            }
        }
        assert_eq!(status_of(&src), "partial");
        assert_eq!(ai_input("Muster GmbH", &s)["items"].as_array().unwrap().len(), all.len());
    }

    #[test]
    fn run_with_own_sources_only() {
        let db = crate::db::Db::open_in_memory().unwrap();
        {
            let c = db.conn();
            c.execute("INSERT INTO companies (name, website) VALUES ('Muster GmbH', '')", []).unwrap();
            add_note(&c, 1, "https://presse.example/artikel", "Artikel", "Die Muster GmbH ist ein führender Anbieter von Software für die Logistikbranche mit Kunden in ganz Europa.").unwrap();
            assert!(add_note(&c, 1, "javascript:alert(1)", "x", "y").is_err());
            assert!(add_note(&c, 1, "", "", "y").is_err());
        }
        let r = run(&db, 1, false).unwrap();
        assert_eq!(r["status"], "ok");
        assert_eq!(r["sources"][0]["kind"], "manual");
        assert!(r["sources"][0].get("text").is_none(), "Volltext wird nicht gespeichert");
        assert!(r["sections"]["business"][0]["text"].as_str().unwrap().contains("führender Anbieter"));
        assert!(r["log"].to_string().contains("Keine Website"));
        for _ in 0..6 {
            run(&db, 1, false).unwrap();
        }
        let c = db.conn();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM company_research", [], |r| r.get::<_, i64>(0)).unwrap(), 5);
        assert_eq!(latest(&c, 1).unwrap()["company"], "Muster GmbH");
        assert!(latest(&c, 2).unwrap().is_null());
        assert_eq!(notes(&c, 1).unwrap().len(), 1);
    }
}

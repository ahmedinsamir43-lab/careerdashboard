//! Quellenregister mit Zulässigkeitsregeln (Nutzungsbedingungen).
//! Automatisierte Abrufe nur, wo sie ausdrücklich vorgesehen sind (öffentliche APIs, Feeds,
//! ATS-Schnittstellen, Karriereseiten mit erlaubender robots.txt). Für Portale, deren
//! Nutzungsbedingungen automatisierte Zugriffe untersagen oder die nicht geprüft werden konnten,
//! gibt es nur Job-Alert-/Connector-Import, manuellen Import und den assistierten Modus
//! (der Nutzer navigiert selbst; übernommen wird nur die geöffnete Seite auf Klick).

use serde::Serialize;

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Automatische Suchläufe erlaubt
    Automated,
    /// Nur Import (Job-Alert-E-Mail, Connector-Export, URL) und assistierter Modus
    ImportOnly,
    /// Nur Import; Quelle ohne Websuche
    Import,
}

#[derive(Serialize, Clone, Debug)]
pub struct SourceInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub kind: &'static str, // api | ats | rss | mail | portal | mcp | manual
    pub access: Access,
    /// Live gegen den echten Dienst geprüft (in der Entwicklungsumgebung war das Netz gesperrt)
    pub verified: bool,
    pub note: &'static str,
    /// Such-URL für den assistierten Modus ({q}, {l}, {r} werden ersetzt)
    pub assist_url: Option<&'static str>,
}

pub const SOURCES: &[SourceInfo] = &[
    SourceInfo {
        key: "ba",
        name: "Bundesagentur für Arbeit (Jobsuche-API)",
        kind: "api",
        access: Access::Automated,
        verified: false,
        note: "Öffentliche REST-API der Jobbörse (kostenlos, öffentlicher API-Schlüssel). Liefert Titel, Arbeitgeber, Ort, Datum; Beschreibung über den Link. Nicht live verifiziert: das Netzwerk der Entwicklungsumgebung blockierte den Host.",
        assist_url: None,
    },
    SourceInfo {
        key: "watchlist",
        name: "Unternehmens-Karriereseiten (Watchlist)",
        kind: "ats",
        access: Access::Automated,
        verified: false,
        note: "Offizielle öffentliche Stellen-Schnittstellen der Bewerbermanagementsysteme (Greenhouse, Lever, Personio, SmartRecruiters) oder Karriereseite mit strukturierten Daten (schema.org JobPosting). Karriereseiten nur, wenn robots.txt den Abruf erlaubt.",
        assist_url: None,
    },
    SourceInfo {
        key: "rss",
        name: "RSS-/Atom-Feeds",
        kind: "rss",
        access: Access::Automated,
        verified: true,
        note: "Eigene Feed-Adressen (z. B. Karriereseiten, Jobbörsen mit Feed). Feeds sind zum maschinellen Abruf gedacht.",
        assist_url: None,
    },
    SourceInfo {
        key: "mail",
        name: "Job-Alert-E-Mails",
        kind: "mail",
        access: Access::Import,
        verified: true,
        note: "Manueller Import von Job-Alert-E-Mails (Text, HTML oder .eml). Standardmäßig ausgeblendet; kein automatischer Import aus Gmail (Nutzerentscheidung).",
        assist_url: None,
    },
    SourceInfo {
        key: "indeed",
        name: "Indeed",
        kind: "portal",
        access: Access::ImportOnly,
        verified: false,
        note: "Nutzungsbedingungen untersagen automatisiertes Auslesen (Stand Kenntnis, nicht live geprüft). Standard: Indeed-MCP-Export, assistierter Modus, manueller Import. Optional nach Einwilligung: Portalsuche liest die öffentliche Ergebnisliste (Risiko beim Nutzer).",
        assist_url: Some("https://de.indeed.com/jobs?q={q}&l={l}&radius={r}"),
    },
    SourceInfo {
        key: "stepstone",
        name: "StepStone",
        kind: "portal",
        access: Access::ImportOnly,
        verified: false,
        note: "Automatisierte Abfragen laut Nutzungsbedingungen nicht gestattet (nicht live geprüft). Standard: assistierter Modus oder manueller Import. Optional nach Einwilligung: Portalsuche liest die öffentliche Ergebnisliste (Risiko beim Nutzer).",
        assist_url: Some("https://www.stepstone.de/jobs/{q}/in-{l}?radius={r}"),
    },
    SourceInfo {
        key: "linkedin",
        name: "LinkedIn Jobs",
        kind: "portal",
        access: Access::ImportOnly,
        verified: false,
        note: "Nutzervereinbarung untersagt Bots und Scraping (nicht live geprüft). Standard: assistierter Modus oder manueller Import. Optional nach Einwilligung: Portalsuche liest die öffentliche Gastansicht ohne Login (Risiko beim Nutzer; Konto wird nie verwendet).",
        assist_url: Some("https://www.linkedin.com/jobs/search/?keywords={q}&location={l}&distance={r}"),
    },
    SourceInfo {
        key: "xing",
        name: "XING Jobs",
        kind: "portal",
        access: Access::ImportOnly,
        verified: false,
        note: "Keine Automatisierung (automatisierte Datenerhebung laut AGB nicht gestattet, nicht live geprüft). Job-Alerts, assistierter Modus oder manueller Import.",
        assist_url: Some("https://www.xing.com/jobs/search?keywords={q}&location={l}&radius={r}"),
    },
    SourceInfo {
        key: "stellenanzeigen",
        name: "stellenanzeigen.de",
        kind: "portal",
        access: Access::ImportOnly,
        verified: false,
        note: "Nutzungsbedingungen konnten nicht geprüft werden – daher keine Automatisierung. Job-Alerts, assistierter Modus oder manueller Import.",
        assist_url: Some("https://www.stellenanzeigen.de/suche/?fulltext={q}&locationIds={l}"),
    },
    SourceInfo {
        key: "mcp",
        name: "MCP-Connector (Import)",
        kind: "mcp",
        access: Access::Import,
        verified: true,
        note: "Ergebnisse eines MCP-Connectors (z. B. Indeed in Claude Code/Claude.ai) als Text importieren. Ein direkter Indeed-MCP-Zugang der App ist nicht möglich: Authentifizierung und Nutzungsbedingungen für eigenständige Anwendungen sind ungeprüft.",
        assist_url: None,
    },
    SourceInfo {
        key: "manual",
        name: "Manuell (URL/Text)",
        kind: "manual",
        access: Access::Import,
        verified: true,
        note: "Einzelne Stellenanzeige per URL (strukturierte Daten der Seite) oder als eingefügter Text.",
        assist_url: None,
    },
];

pub fn info(key: &str) -> Option<&'static SourceInfo> {
    SOURCES.iter().find(|s| s.key == key)
}

/// Ordnet eine URL einer Portalquelle zu (für Importe).
pub fn source_for_url(url: &str) -> &'static str {
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase())).unwrap_or_default();
    let is = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    if is("indeed.com") || is("indeed.de") {
        "indeed"
    } else if is("stepstone.de") {
        "stepstone"
    } else if is("linkedin.com") {
        "linkedin"
    } else if is("xing.com") {
        "xing"
    } else if is("stellenanzeigen.de") {
        "stellenanzeigen"
    } else if is("arbeitsagentur.de") {
        "ba"
    } else {
        "manual"
    }
}

/// Darf eine einzelne Seite dieser Quelle automatisch (ohne Nutzer im Browser) abgerufen werden?
pub fn may_fetch_automatically(url: &str) -> bool {
    !matches!(info(source_for_url(url)).map(|s| s.access), Some(Access::ImportOnly))
}

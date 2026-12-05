//! Abgesicherter HTTP-Client für öffentliche Quellen (Job Discovery).
//! SSRF-Schutz: nur http(s), Standard-Ports, DNS-Auflösung wird gefiltert (keine privaten,
//! Loopback-, Link-Local- oder Multicast-Adressen) – auch für Weiterleitungen.
//! Größen- und Zeitlimits; keine Cookies; generischer User-Agent ohne personenbezogene Daten.

use crate::error::{validation, AppError, AppResult};
use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Duration;

pub const USER_AGENT: &str = "CAREER-OS/0.1 (lokale Jobsuche; respektiert robots.txt)";
pub const MAX_BODY: u64 = 6 * 1024 * 1024;

pub fn is_public_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // Benchmark
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(&IpAddr::V4(v4));
            }
            let seg = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg[0] & 0xfe00) == 0xfc00 // ULA
                || (seg[0] & 0xffc0) == 0xfe80) // Link-Local
        }
    }
}

/// Prüft eine URL formal (Schema, Host, Port, keine Zugangsdaten).
pub fn check_url(raw: &str) -> AppResult<url::Url> {
    let u = url::Url::parse(raw.trim()).map_err(|_| AppError::Validation("Ungültige URL".into()))?;
    if u.scheme() != "https" && u.scheme() != "http" {
        return validation("Nur http(s)-Adressen sind erlaubt");
    }
    if !u.username().is_empty() || u.password().is_some() {
        return validation("URLs mit Zugangsdaten sind nicht erlaubt");
    }
    let host = u.host_str().ok_or_else(|| AppError::Validation("URL ohne Host".into()))?;
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".local") || host.ends_with(".internal") {
        return validation("Lokale Adressen sind nicht erlaubt");
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        if !is_public_ip(&ip) {
            return validation("Private oder lokale IP-Adressen sind nicht erlaubt");
        }
    }
    if let Some(p) = u.port() {
        if p != 80 && p != 443 {
            return validation("Nur Standard-Ports (80/443) sind erlaubt");
        }
    }
    Ok(u)
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .redirects(5)
        .user_agent(USER_AGENT)
        .resolver(|addr: &str| -> std::io::Result<Vec<SocketAddr>> {
            let all: Vec<SocketAddr> = addr.to_socket_addrs()?.collect();
            let ok: Vec<SocketAddr> = all.into_iter().filter(|a| is_public_ip(&a.ip())).collect();
            if ok.is_empty() {
                Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Ziel ist keine öffentliche Adresse"))
            } else {
                Ok(ok)
            }
        })
        .build()
}

pub struct Fetched {
    pub status: u16,
    pub final_url: String,
    pub content_type: String,
    pub body: String,
}

/// GET mit optionalen Headern; Antwort als UTF-8-Text (verlustbehaftet), max. `MAX_BODY`.
pub fn get(url: &str, headers: &[(&str, &str)]) -> AppResult<Fetched> {
    crate::demo::guard()?;
    let u = check_url(url)?;
    let mut req = agent().get(u.as_str());
    for (k, v) in headers {
        req = req.set(k, v);
    }
    let resp = match req.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            return Ok(Fetched { status: code, final_url: r.get_url().to_string(), content_type: String::new(), body: String::new() })
        }
        Err(e) => return Err(AppError::Internal(format!("Netzwerkfehler: {e}"))),
    };
    let status = resp.status();
    let final_url = resp.get_url().to_string();
    let content_type = resp.content_type().to_string();
    let mut buf = Vec::new();
    resp.into_reader().take(MAX_BODY + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_BODY {
        return validation("Antwort ist zu groß");
    }
    Ok(Fetched { status, final_url, content_type, body: String::from_utf8_lossy(&buf).into_owned() })
}

/// POST mit JSON-Body (z. B. MCP JSON-RPC).
pub fn post_json(url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> AppResult<Fetched> {
    crate::demo::guard()?;
    let u = check_url(url)?;
    if u.scheme() != "https" {
        return validation("Nur HTTPS ist für Connectoren erlaubt");
    }
    let mut req = agent().post(u.as_str()).set("Content-Type", "application/json");
    for (k, v) in headers {
        req = req.set(k, v);
    }
    let resp = match req.send_string(&body.to_string()) {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let ct = r.content_type().to_string();
            let mut b = String::new();
            let _ = r.into_reader().take(64 * 1024).read_to_string(&mut b);
            return Ok(Fetched { status: code, final_url: url.into(), content_type: ct, body: b });
        }
        Err(e) => return Err(AppError::Internal(format!("Netzwerkfehler: {e}"))),
    };
    let status = resp.status();
    let content_type = resp.content_type().to_string();
    let mut buf = Vec::new();
    resp.into_reader().take(MAX_BODY + 1).read_to_end(&mut buf)?;
    Ok(Fetched { status, final_url: url.into(), content_type, body: String::from_utf8_lossy(&buf).into_owned() })
}

// ----------------------------------------------------------------------------- robots.txt

/// Minimaler robots.txt-Auswerter: Gruppen für "*" bzw. unseren Agenten, längste Regel gewinnt.
type RobotsGroup = (Vec<String>, Vec<(bool, String)>);

pub fn robots_allows(robots: &str, path: &str) -> bool {
    let mut groups: Vec<RobotsGroup> = Vec::new();
    let mut agents: Vec<String> = Vec::new();
    let mut rules: Vec<(bool, String)> = Vec::new();
    let mut last_was_agent = false;
    for line in robots.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
        match k.as_str() {
            "user-agent" => {
                if !last_was_agent && (!agents.is_empty() || !rules.is_empty()) {
                    groups.push((std::mem::take(&mut agents), std::mem::take(&mut rules)));
                }
                agents.push(v.to_ascii_lowercase());
                last_was_agent = true;
            }
            "allow" | "disallow" => {
                rules.push((k == "allow", v));
                last_was_agent = false;
            }
            _ => {}
        }
    }
    if !agents.is_empty() || !rules.is_empty() {
        groups.push((agents, rules));
    }
    let ours = groups.iter().find(|(a, _)| a.iter().any(|x| x.starts_with("career-os")));
    let group = ours.or_else(|| groups.iter().find(|(a, _)| a.iter().any(|x| x == "*")));
    let Some((_, rules)) = group else { return true };
    let matches = |pat: &str| -> Option<usize> {
        if pat.is_empty() {
            return None;
        }
        let anchored = pat.ends_with('$');
        let pat = pat.trim_end_matches('$');
        let re = format!("^{}{}", regex::escape(pat).replace(r"\*", ".*"), if anchored { "$" } else { "" });
        regex::Regex::new(&re).ok().filter(|r| r.is_match(path)).map(|_| pat.len())
    };
    let mut best: Option<(usize, bool)> = None;
    for (allow, pat) in rules {
        if let Some(len) = matches(pat) {
            if best.map_or(true, |(l, a)| len > l || (len == l && *allow && !a)) {
                best = Some((len, *allow));
            }
        }
    }
    best.map(|(_, a)| a).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_private_and_odd_urls() {
        for u in [
            "file:///etc/passwd",
            "http://127.0.0.1/x",
            "http://10.0.0.5/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data",
            "http://[::1]/",
            "http://localhost/",
            "https://user:pw@example.org/",
            "https://example.org:8443/",
            "ftp://example.org/",
        ] {
            assert!(check_url(u).is_err(), "{u}");
        }
        assert!(check_url("https://www.arbeitsagentur.de/jobsuche").is_ok());
        assert!(!is_public_ip(&"::ffff:10.1.2.3".parse().unwrap()));
        assert!(!is_public_ip(&"fd00::1".parse().unwrap()));
        assert!(is_public_ip(&"8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn robots_rules() {
        let r = "User-agent: *\nDisallow: /search\nAllow: /search/public\nDisallow: /*.pdf$\n\nUser-agent: BadBot\nDisallow: /";
        assert!(!robots_allows(r, "/search?q=x"));
        assert!(robots_allows(r, "/search/public/1"));
        assert!(robots_allows(r, "/jobs/123"));
        assert!(!robots_allows(r, "/files/a.pdf"));
        assert!(robots_allows("", "/anything"));
        assert!(!robots_allows("User-agent: *\nDisallow: /", "/jobs"));
    }
}

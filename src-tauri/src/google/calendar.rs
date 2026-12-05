//! Google-Kalender-Abgleich (primärer Kalender):
//! - Push: lokale Termine (nicht schreibgeschützt, ab gestern) werden angelegt/aktualisiert und
//!   über `extendedProperties.private.careerOsId` als eigene erkannt. Lokal gelöschte eigene
//!   Termine werden beim nächsten Abgleich auch in Google gelöscht.
//! - Pull: fremde Termine der nächsten 60 Tage werden schreibgeschützt übernommen (Anzeige und
//!   Konfliktprüfung); in Google gelöschte verschwinden lokal.

use super::Google;
use crate::calendar::{fmt_local, local_to_utc, parse_local, utc_to_local, DEFAULT_MINUTES};
use crate::db::Db;
use crate::error::AppResult;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct CalSync {
    pub pushed: usize,
    pub pulled: usize,
    pub removed_local: usize,
    pub removed_remote: usize,
}

struct Local {
    id: i64,
    title: String,
    starts_at: String,
    ends_at: Option<String>,
    all_day: bool,
    location: String,
    notes: String,
    google_event_id: String,
    reminder: Option<i64>,
}

fn event_body(a: &Local) -> Option<Value> {
    let s = parse_local(&a.starts_at)?;
    let (start, end) = if a.all_day {
        let e = a.ends_at.as_deref().and_then(parse_local).map(|e| e.date()).filter(|d| *d > s.date()).unwrap_or(s.date() + Duration::days(1));
        (json!({"date": s.date().to_string()}), json!({"date": e.to_string()}))
    } else {
        let e = a.ends_at.as_deref().and_then(parse_local).filter(|e| *e > s).unwrap_or(s + Duration::minutes(DEFAULT_MINUTES));
        (json!({"dateTime": local_to_utc(s).to_rfc3339()}), json!({"dateTime": local_to_utc(e).to_rfc3339()}))
    };
    let mut v = json!({
        "summary": a.title, "location": a.location, "description": a.notes, "start": start, "end": end,
        "extendedProperties": {"private": {"careerOsId": a.id.to_string()}}
    });
    if let Some(r) = a.reminder {
        v["reminders"] = json!({"useDefault": false, "overrides": [{"method": "popup", "minutes": r}]});
    }
    Some(v)
}

fn parse_time(v: &Value) -> Option<(String, bool)> {
    if let Some(d) = v["date"].as_str() {
        return NaiveDate::parse_from_str(d, "%Y-%m-%d").ok().map(|d| (format!("{d}T00:00"), true));
    }
    let dt = DateTime::parse_from_rfc3339(v["dateTime"].as_str()?).ok()?;
    Some((fmt_local(utc_to_local(dt.with_timezone(&Utc))), false))
}

fn valid_event_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 1024 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn sync(g: &Google, email: &str, db: &Db, days_ahead: i64) -> AppResult<CalSync> {
    let base = format!("{}/calendars/primary/events", g.ep.calendar);
    let mut stats = CalSync::default();
    let today = chrono::Local::now().date_naive();
    let from = today - Duration::days(1);

    // 1) Push geänderter eigener Termine (DB-Sperre nicht während Netzwerkzugriffen halten)
    let pending: Vec<Local> = {
        let c = db.conn();
        let mut st = c.prepare(
            "SELECT id, title, starts_at, ends_at, all_day, location, notes, google_event_id, reminder_minutes FROM appointments
             WHERE read_only = 0 AND source <> 'google' AND starts_at >= ?1 AND (google_event_id = '' OR synced_at IS NULL OR updated_at > synced_at)
             ORDER BY starts_at LIMIT 300",
        )?;
        let rows = st.query_map([format!("{from}T00:00")], |r| {
            Ok(Local { id: r.get(0)?, title: r.get(1)?, starts_at: r.get(2)?, ends_at: r.get(3)?, all_day: r.get(4)?, location: r.get(5)?, notes: r.get(6)?, google_event_id: r.get(7)?, reminder: r.get(8)? })
        })?;
        rows.collect::<Result<_, _>>()?
    };
    for a in pending {
        let Some(body) = event_body(&a) else { continue };
        let updated = if valid_event_id(&a.google_event_id) {
            match g.api(email, "PUT", &format!("{base}/{}", a.google_event_id), Some(&body)) {
                Ok(v) => Some(v),
                Err(e) if e.to_string().contains("nicht gefunden") => None, // in Google gelöscht → neu anlegen
                Err(e) => return Err(e),
            }
        } else {
            None
        };
        let v = match updated {
            Some(v) => v,
            None => g.api(email, "POST", &base, Some(&body))?,
        };
        let gid = v["id"].as_str().unwrap_or("").to_string();
        db.conn().execute(
            "UPDATE appointments SET google_event_id = ?2, synced_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
            params![a.id, gid],
        )?;
        stats.pushed += 1;
    }

    // 2) Pull
    let to = today + Duration::days(days_ahead.clamp(1, 365));
    let mut items: Vec<Value> = Vec::new();
    let mut page: Option<String> = None;
    for _ in 0..10 {
        let mut u = url::Url::parse(&base).expect("feste Adresse");
        u.query_pairs_mut()
            .append_pair("timeMin", &local_to_utc(from.and_hms_opt(0, 0, 0).unwrap()).to_rfc3339())
            .append_pair("timeMax", &local_to_utc(to.and_hms_opt(0, 0, 0).unwrap()).to_rfc3339())
            .append_pair("singleEvents", "true")
            .append_pair("showDeleted", "false")
            .append_pair("maxResults", "250");
        if let Some(p) = &page {
            u.query_pairs_mut().append_pair("pageToken", p);
        }
        let v = g.api(email, "GET", u.as_str(), None)?;
        items.extend(v["items"].as_array().cloned().unwrap_or_default());
        page = v["nextPageToken"].as_str().map(String::from);
        if page.is_none() {
            break;
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut orphans: Vec<String> = Vec::new();
    {
        let mut c = db.conn();
        let tx = c.transaction()?;
        for ev in &items {
            let Some(id) = ev["id"].as_str().filter(|i| valid_event_id(i)) else { continue };
            if let Some(own) = ev["extendedProperties"]["private"]["careerOsId"].as_str() {
                let exists: Option<i64> = tx.query_row("SELECT id FROM appointments WHERE id = ?1", [own.parse::<i64>().unwrap_or(-1)], |r| r.get(0)).optional()?;
                if exists.is_none() {
                    orphans.push(id.to_string());
                }
                continue;
            }
            if ev["status"] == "cancelled" {
                continue;
            }
            let (Some((start, all_day)), end) = (parse_time(&ev["start"]), parse_time(&ev["end"]).map(|x| x.0)) else { continue };
            let title: String = ev["summary"].as_str().unwrap_or("(ohne Titel)").chars().take(300).collect();
            let location: String = ev["location"].as_str().unwrap_or("").chars().take(300).collect();
            seen.push(id.to_string());
            let existing: Option<i64> = tx.query_row("SELECT id FROM appointments WHERE source = 'google' AND external_id = ?1", [id], |r| r.get(0)).optional()?;
            match existing {
                Some(lid) => {
                    tx.execute(
                        "UPDATE appointments SET title = ?2, starts_at = ?3, ends_at = ?4, all_day = ?5, location = ?6, synced_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
                        params![lid, title, start, end, all_day, location],
                    )?;
                }
                None => {
                    tx.execute(
                        "INSERT INTO appointments (title, kind, starts_at, ends_at, all_day, location, source, external_id, read_only, synced_at)
                         VALUES (?1, 'other', ?2, ?3, ?4, ?5, 'google', ?6, 1, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
                        params![title, start, end, all_day, location, id],
                    )?;
                }
            }
            stats.pulled += 1;
        }
        // In Google gelöschte fremde Termine im abgefragten Zeitraum lokal entfernen
        let mut st = tx.prepare("SELECT id, external_id FROM appointments WHERE source = 'google' AND starts_at >= ?1 AND starts_at < ?2")?;
        let local: Vec<(i64, String)> = st.query_map([format!("{from}T00:00"), format!("{to}T00:00")], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        drop(st);
        for (lid, ext) in local {
            if !seen.contains(&ext) {
                tx.execute("DELETE FROM appointments WHERE id = ?1", [lid])?;
                stats.removed_local += 1;
            }
        }
        tx.commit()?;
    }
    for id in orphans {
        if g.api(email, "DELETE", &format!("{base}/{id}"), None).is_ok() {
            stats.removed_remote += 1;
        }
    }
    db.conn().execute("UPDATE mail_accounts SET last_calendar_sync_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE email = ?1", [email])?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google::{mock, Endpoints, MemStore, Tokens};
    use std::sync::{Arc, Mutex};

    #[test]
    fn push_pull_and_deletions() {
        let day = |n: i64| (chrono::Local::now().date_naive() + Duration::days(n)).to_string();
        let (d5, d6, d7, d8, d10, d11, d3) = (day(5), day(6), day(7), day(8), day(10), day(11), day(3));
        let (e5, e6, e7, e8) = (d5.clone(), d6.clone(), d7.clone(), d8.clone());
        let created = Arc::new(Mutex::new(Vec::<Value>::new()));
        let c2 = created.clone();
        let (base, log) = mock::serve(move |m, p, body| {
            let path = p.split('?').next().unwrap();
            match (m, path) {
                ("POST", "/calendar/v3/calendars/primary/events") => {
                    c2.lock().unwrap().push(serde_json::from_str(body).unwrap());
                    (200, json!({"id": "neu1"}).to_string())
                }
                ("PUT", "/calendar/v3/calendars/primary/events/weg") => (404, json!({"error": {"message": "Not Found"}}).to_string()),
                ("GET", "/calendar/v3/calendars/primary/events") => (200, json!({"items": [
                    {"id": "fremd1", "summary": "Zahnarzt", "start": {"dateTime": format!("{e5}T09:00:00Z")}, "end": {"dateTime": format!("{e5}T10:00:00Z")}},
                    {"id": "fremd2", "summary": "Urlaub", "start": {"date": e6}, "end": {"date": e8}},
                    {"id": "eigen_alt", "summary": "x", "start": {"date": e6}, "end": {"date": e7}, "extendedProperties": {"private": {"careerOsId": "999"}}},
                    {"id": "bad/id", "summary": "x", "start": {"date": e6}}
                ]}).to_string()),
                ("DELETE", "/calendar/v3/calendars/primary/events/eigen_alt") => (204, String::new()),
                _ => (404, "{}".into()),
            }
        });
        let g = Google::new(Endpoints::mock(&base), Arc::new(MemStore::default()));
        g.save_tokens("a@b.de", &Tokens { access_token: "t".into(), refresh_token: "r".into(), expires_at: Utc::now().timestamp() + 3600, scope: String::new() }).unwrap();
        let db = Db::open_in_memory().unwrap();
        db.conn()
            .execute_batch(&format!(
                "INSERT INTO appointments (title, kind, starts_at, ends_at, prep_minutes, reminder_minutes) VALUES ('Interview Muster', 'interview', '{d5}T10:00', '{d5}T11:00', 30, 60);
                 INSERT INTO appointments (title, kind, starts_at, google_event_id, all_day) VALUES ('Frist', 'deadline', '{d10}T00:00', 'weg', 1);
                 INSERT INTO appointments (title, kind, starts_at, source, external_id, read_only) VALUES ('Alt aus Google', 'other', '{d3}T08:00', 'google', 'geloescht', 1);",
            ))
            .unwrap();
        let s = sync(&g, "a@b.de", &db, 60).unwrap();
        assert_eq!(s, CalSync { pushed: 2, pulled: 2, removed_local: 1, removed_remote: 1 });
        let c = created.lock().unwrap();
        assert_eq!(c[0]["extendedProperties"]["private"]["careerOsId"], "1");
        assert_eq!(c[0]["reminders"]["overrides"][0]["minutes"], 60);
        assert_eq!(c[1]["start"]["date"], d10);
        assert_eq!(c[1]["end"]["date"], d11);
        let n: i64 = db.conn().query_row("SELECT COUNT(*) FROM appointments WHERE source = 'google' AND read_only = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        let all_day: bool = db.conn().query_row("SELECT all_day FROM appointments WHERE external_id = 'fremd2'", [], |r| r.get(0)).unwrap();
        assert!(all_day);
        // zweiter Lauf: nichts mehr zu pushen
        let before = log.lock().unwrap().len();
        let s2 = sync(&g, "a@b.de", &db, 60).unwrap();
        assert_eq!(s2.pushed, 0);
        assert!(log.lock().unwrap().len() > before);
    }
}

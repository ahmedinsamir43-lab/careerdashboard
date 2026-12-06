//! Lokaler Kalender (I3): Zeitraumabfrage (Termine, Aufgaben, Bewerbungsfristen), Konfliktprüfung,
//! ICS-Import/-Export (RFC 5545). Termine werden als lokale Zeit `YYYY-MM-DDTHH:MM` gespeichert.

use crate::error::{validation, AppError, AppResult};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

pub const DEFAULT_MINUTES: i64 = 60;

pub fn parse_local(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    let head: String = s.chars().take(19).collect();
    NaiveDateTime::parse_from_str(&head, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(&s.chars().take(16).collect::<String>(), "%Y-%m-%dT%H:%M"))
        .ok()
        .or_else(|| NaiveDate::parse_from_str(&s.chars().take(10).collect::<String>(), "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)))
}

pub fn fmt_local(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%dT%H:%M").to_string()
}

/// Lokale Zeit → UTC (bei Zeitumstellung frühester gültiger Zeitpunkt).
pub fn local_to_utc(t: NaiveDateTime) -> DateTime<Utc> {
    Local.from_local_datetime(&t).earliest().map(|d| d.with_timezone(&Utc)).unwrap_or_else(|| Utc.from_utc_datetime(&t))
}

pub fn utc_to_local(t: DateTime<Utc>) -> NaiveDateTime {
    t.with_timezone(&Local).naive_local()
}

pub fn ensure_editable(conn: &Connection, id: i64) -> AppResult<()> {
    let ro: Option<bool> = conn.query_row("SELECT read_only FROM appointments WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    if ro == Some(true) {
        return validation("Dieser Termin stammt aus dem Google-Kalender und ist hier schreibgeschützt");
    }
    Ok(())
}

#[derive(Serialize, Debug, Clone)]
pub struct CalEvent {
    /// eindeutiger Schlüssel für das Frontend (z. B. "a12", "t3", "d7")
    pub key: String,
    /// appointment | task | deadline
    pub entry: &'static str,
    pub kind: String,
    pub title: String,
    pub start: String,
    pub end: Option<String>,
    pub all_day: bool,
    pub location: String,
    pub application_id: Option<i64>,
    pub ref_id: i64,
    pub source: String,
    pub read_only: bool,
    pub prep_minutes: Option<i64>,
    pub reminder_minutes: Option<i64>,
    pub done: bool,
}

/// Alle Einträge im Zeitraum [from, to) (Datumsangaben YYYY-MM-DD).
pub fn events(conn: &Connection, from: &str, to: &str) -> AppResult<Vec<CalEvent>> {
    let (f, t) = (NaiveDate::parse_from_str(from, "%Y-%m-%d"), NaiveDate::parse_from_str(to, "%Y-%m-%d"));
    let (Ok(f), Ok(t)) = (f, t) else { return validation("Zeitraum ungültig") };
    if t <= f || (t - f).num_days() > 400 {
        return validation("Zeitraum ungültig (max. 400 Tage)");
    }
    let (fs, ts) = (format!("{f}T00:00"), format!("{t}T00:00"));
    let mut out = Vec::new();
    let mut st = conn.prepare(
        "SELECT a.id, a.kind, a.title, a.starts_at, a.ends_at, a.all_day, a.location, a.application_id, a.source, a.read_only, a.prep_minutes,
                COALESCE(c.name, ''), a.reminder_minutes
         FROM appointments a LEFT JOIN applications ap ON ap.id = a.application_id LEFT JOIN companies c ON c.id = ap.company_id
         WHERE a.starts_at < ?2 AND COALESCE(a.ends_at, a.starts_at) >= ?1 ORDER BY a.starts_at",
    )?;
    for r in st.query_map([&fs, &ts], |r| {
        let company: String = r.get(11)?;
        let title: String = r.get(2)?;
        Ok(CalEvent {
            key: format!("a{}", r.get::<_, i64>(0)?),
            entry: "appointment",
            kind: r.get(1)?,
            title: if company.is_empty() || title.contains(&company) { title } else { format!("{title} · {company}") },
            start: r.get(3)?,
            end: r.get(4)?,
            all_day: r.get(5)?,
            location: r.get(6)?,
            application_id: r.get(7)?,
            ref_id: r.get(0)?,
            source: r.get(8)?,
            read_only: r.get(9)?,
            prep_minutes: r.get(10)?,
            reminder_minutes: r.get(12)?,
            done: false,
        })
    })? {
        out.push(r?);
    }
    let mut st = conn.prepare("SELECT id, title, due_on, application_id, done FROM tasks WHERE due_on >= ?1 AND due_on < ?2 ORDER BY due_on")?;
    for r in st.query_map([f.to_string(), t.to_string()], |r| {
        Ok(CalEvent {
            key: format!("t{}", r.get::<_, i64>(0)?),
            entry: "task",
            kind: "task".into(),
            title: r.get(1)?,
            start: r.get(2)?,
            end: None,
            all_day: true,
            location: String::new(),
            application_id: r.get(3)?,
            ref_id: r.get(0)?,
            source: "local".into(),
            read_only: false,
            prep_minutes: None,
            reminder_minutes: None,
            done: r.get(4)?,
        })
    })? {
        out.push(r?);
    }
    let mut st = conn.prepare(
        "SELECT a.id, a.position, c.name, a.deadline FROM applications a JOIN companies c ON c.id = a.company_id
         WHERE a.archived = 0 AND a.deadline >= ?1 AND a.deadline < ?2",
    )?;
    for r in st.query_map([f.to_string(), t.to_string()], |r| {
        Ok(CalEvent {
            key: format!("d{}", r.get::<_, i64>(0)?),
            entry: "deadline",
            kind: "deadline".into(),
            title: format!("Frist: {} · {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?),
            start: r.get(3)?,
            end: None,
            all_day: true,
            location: String::new(),
            application_id: Some(r.get(0)?),
            ref_id: r.get(0)?,
            source: "local".into(),
            read_only: true,
            prep_minutes: None,
            reminder_minutes: None,
            done: false,
        })
    })? {
        out.push(r?);
    }
    out.sort_by(|a, b| a.start.cmp(&b.start));
    Ok(out)
}

/// Termine, die sich mit [start, end) inkl. Vorbereitungszeit überschneiden. Fristen und ganztägige
/// Einträge blockieren nicht. Ohne Ende wird `DEFAULT_MINUTES` angenommen.
pub fn conflicts(conn: &Connection, start: &str, end: Option<&str>, prep_minutes: Option<i64>, exclude: Option<i64>) -> AppResult<Vec<Value>> {
    let s = parse_local(start).ok_or_else(|| AppError::Validation("Beginn ungültig".into()))?;
    let e = end.and_then(parse_local).filter(|e| *e > s).unwrap_or(s + Duration::minutes(DEFAULT_MINUTES));
    let s_block = s - Duration::minutes(prep_minutes.unwrap_or(0).max(0));
    let lo = fmt_local(s_block - Duration::days(2));
    let hi = fmt_local(e + Duration::days(1));
    let mut st = conn.prepare(
        "SELECT id, title, kind, starts_at, ends_at, prep_minutes, source, read_only FROM appointments
         WHERE kind <> 'deadline' AND all_day = 0 AND starts_at >= ?1 AND starts_at < ?2 AND (?3 IS NULL OR id <> ?3)",
    )?;
    let rows = st.query_map(params![lo, hi, exclude], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, Option<i64>>(5)?, r.get::<_, String>(6)?, r.get::<_, bool>(7)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, title, kind, st_s, en_s, prep, source, ro) = row?;
        let Some(os) = parse_local(&st_s) else { continue };
        let oe = en_s.as_deref().and_then(parse_local).filter(|x| *x > os).unwrap_or(os + Duration::minutes(DEFAULT_MINUTES));
        let os_block = os - Duration::minutes(prep.unwrap_or(0).max(0));
        if os_block < e && s_block < oe {
            let reason = if os < e && s < oe { "überschneidet sich" } else { "kollidiert mit Vorbereitungszeit" };
            out.push(json!({"id": id, "title": title, "kind": kind, "starts_at": st_s, "ends_at": en_s, "source": source, "read_only": ro, "reason": reason}));
        }
    }
    Ok(out)
}

// ----------------------------------------------------------------------------- ICS

fn ics_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace("\r\n", "\\n").replace('\n', "\\n")
}

fn ics_unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(x) => out.push(x),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Zeilen auf 75 Oktette falten (RFC 5545 3.1), ohne UTF-8-Zeichen zu zerteilen.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in line.chars() {
        let l = c.len_utf8();
        if n + l > 75 {
            out.push_str("\r\n ");
            n = 1;
        }
        out.push(c);
        n += l;
    }
    out.push_str("\r\n");
    out
}

pub struct IcsAppointment {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub all_day: bool,
    pub location: String,
    pub notes: String,
    pub external_id: String,
}

pub fn load_for_export(conn: &Connection, ids: Option<&[i64]>) -> AppResult<Vec<IcsAppointment>> {
    let mut st = conn.prepare("SELECT id, title, kind, starts_at, ends_at, all_day, location, notes, external_id FROM appointments WHERE read_only = 0 ORDER BY starts_at")?;
    let all = st
        .query_map([], |r| {
            Ok(IcsAppointment { id: r.get(0)?, title: r.get(1)?, kind: r.get(2)?, starts_at: r.get(3)?, ends_at: r.get(4)?, all_day: r.get(5)?, location: r.get(6)?, notes: r.get(7)?, external_id: r.get(8)? })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(match ids {
        Some(ids) => all.into_iter().filter(|a| ids.contains(&a.id)).collect(),
        None => all,
    })
}

const KIND_LABEL: &[(&str, &str)] = &[("interview", "Interview"), ("deadline", "Frist"), ("preparation", "Vorbereitung"), ("reminder", "Erinnerung"), ("other", "Termin")];

pub fn to_ics(items: &[IcsAppointment]) -> String {
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut s = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//CAREER OS//DE\r\nCALSCALE:GREGORIAN\r\n");
    for a in items {
        let Some(start) = parse_local(&a.starts_at) else { continue };
        let uid = if a.external_id.is_empty() { format!("appointment-{}@career-os.local", a.id) } else { a.external_id.clone() };
        s.push_str("BEGIN:VEVENT\r\n");
        s.push_str(&fold(&format!("UID:{}", ics_escape(&uid))));
        s.push_str(&format!("DTSTAMP:{stamp}\r\n"));
        if a.all_day {
            let end = a.ends_at.as_deref().and_then(parse_local).map(|e| e.date()).filter(|d| *d > start.date()).unwrap_or(start.date() + Duration::days(1));
            s.push_str(&format!("DTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}\r\n", start.format("%Y%m%d"), end.format("%Y%m%d")));
        } else {
            let end = a.ends_at.as_deref().and_then(parse_local).filter(|e| *e > start).unwrap_or(start + Duration::minutes(DEFAULT_MINUTES));
            s.push_str(&format!("DTSTART:{}\r\nDTEND:{}\r\n", local_to_utc(start).format("%Y%m%dT%H%M%SZ"), local_to_utc(end).format("%Y%m%dT%H%M%SZ")));
        }
        s.push_str(&fold(&format!("SUMMARY:{}", ics_escape(&a.title))));
        if !a.location.is_empty() {
            s.push_str(&fold(&format!("LOCATION:{}", ics_escape(&a.location))));
        }
        if !a.notes.is_empty() {
            s.push_str(&fold(&format!("DESCRIPTION:{}", ics_escape(&a.notes))));
        }
        let cat = KIND_LABEL.iter().find(|k| k.0 == a.kind).map(|k| k.1).unwrap_or("Termin");
        s.push_str(&format!("CATEGORIES:{cat}\r\nEND:VEVENT\r\n"));
    }
    s.push_str("END:VCALENDAR\r\n");
    s
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IcsEvent {
    pub uid: String,
    pub title: String,
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub all_day: bool,
    pub location: String,
    pub notes: String,
}

fn parse_ics_time(params: &str, value: &str) -> Option<(NaiveDateTime, bool)> {
    let v = value.trim();
    if params.to_ascii_uppercase().contains("VALUE=DATE") || v.len() == 8 {
        return NaiveDate::parse_from_str(v, "%Y%m%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|t| (t, true));
    }
    if let Some(z) = v.strip_suffix('Z') {
        let t = NaiveDateTime::parse_from_str(z, "%Y%m%dT%H%M%S").ok()?;
        return Some((utc_to_local(Utc.from_utc_datetime(&t)), false));
    }
    // TZID oder „floating“: als lokale Zeit übernommen (keine Zeitzonendatenbank im Programm)
    NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok().map(|t| (t, false))
}

/// Liest VEVENTs (max. 2000). Wiederholungsregeln (RRULE) werden nicht expandiert – nur das erste Vorkommen.
pub fn parse_ics(text: &str) -> AppResult<Vec<IcsEvent>> {
    if text.len() > 5 * 1024 * 1024 {
        return validation("ICS-Datei ist zu groß (max. 5 MB)");
    }
    if !text.contains("BEGIN:VCALENDAR") {
        return validation("Keine ICS-Kalenderdatei");
    }
    // Entfalten
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let l = raw.trim_end_matches('\r');
        if (l.starts_with(' ') || l.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&l[1..]);
        } else {
            lines.push(l.to_string());
        }
    }
    let mut out = Vec::new();
    let mut cur: Option<(IcsEvent, bool)> = None;
    let mut depth_alarm = 0;
    for l in lines {
        match l.as_str() {
            "BEGIN:VEVENT" => {
                cur = Some((IcsEvent { uid: String::new(), title: String::new(), starts_at: String::new(), ends_at: None, all_day: false, location: String::new(), notes: String::new() }, false));
                continue;
            }
            "BEGIN:VALARM" => depth_alarm += 1,
            "END:VALARM" => depth_alarm -= 1,
            "END:VEVENT" => {
                if let Some((ev, ok)) = cur.take() {
                    if ok {
                        out.push(ev);
                    }
                }
                if out.len() >= 2000 {
                    break;
                }
                continue;
            }
            _ => {}
        }
        let Some((ev, ok)) = cur.as_mut() else { continue };
        if depth_alarm > 0 {
            continue;
        }
        let Some((name_params, value)) = l.split_once(':') else { continue };
        let (name, params) = name_params.split_once(';').unwrap_or((name_params, ""));
        match name.to_ascii_uppercase().as_str() {
            "UID" => ev.uid = ics_unescape(value).chars().take(300).collect(),
            "SUMMARY" => ev.title = ics_unescape(value).chars().take(300).collect(),
            "LOCATION" => ev.location = ics_unescape(value).chars().take(300).collect(),
            "DESCRIPTION" => ev.notes = ics_unescape(value).chars().take(5000).collect(),
            "DTSTART" => {
                if let Some((t, all)) = parse_ics_time(params, value) {
                    ev.starts_at = fmt_local(t);
                    ev.all_day = all;
                    *ok = true;
                }
            }
            "DTEND" => ev.ends_at = parse_ics_time(params, value).map(|(t, _)| fmt_local(t)),
            _ => {}
        }
    }
    for ev in out.iter_mut() {
        if ev.title.trim().is_empty() {
            ev.title = "(ohne Titel)".into();
        }
    }
    Ok(out)
}

/// Importiert ICS-Termine; bekannte UIDs werden aktualisiert statt doppelt angelegt.
pub fn import_ics(conn: &mut Connection, text: &str) -> AppResult<(usize, usize)> {
    let events = parse_ics(text)?;
    let tx = conn.transaction()?;
    let (mut new, mut updated) = (0, 0);
    for ev in &events {
        let existing: Option<i64> = if ev.uid.is_empty() {
            None
        } else {
            tx.query_row("SELECT id FROM appointments WHERE source = 'ics' AND external_id = ?1", [&ev.uid], |r| r.get(0)).optional()?
        };
        match existing {
            Some(id) => {
                tx.execute(
                    "UPDATE appointments SET title = ?2, starts_at = ?3, ends_at = ?4, all_day = ?5, location = ?6, notes = ?7, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
                    params![id, ev.title, ev.starts_at, ev.ends_at, ev.all_day, ev.location, ev.notes],
                )?;
                updated += 1;
            }
            None => {
                tx.execute(
                    "INSERT INTO appointments (title, kind, starts_at, ends_at, all_day, location, notes, source, external_id) VALUES (?1, 'other', ?2, ?3, ?4, ?5, ?6, 'ics', ?7)",
                    params![ev.title, ev.starts_at, ev.ends_at, ev.all_day, ev.location, ev.notes, ev.uid],
                )?;
                new += 1;
            }
        }
    }
    tx.commit()?;
    Ok((new, updated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn ics_roundtrip_and_escaping() {
        let items = vec![
            IcsAppointment { id: 1, title: "Interview, Muster; GmbH – Ä".into(), kind: "interview".into(), starts_at: "2027-01-12T10:00".into(), ends_at: Some("2027-01-12T11:00".into()), all_day: false, location: "Raum 1\nEG".into(), notes: "x".repeat(120), external_id: String::new() },
            IcsAppointment { id: 2, title: "Frist".into(), kind: "deadline".into(), starts_at: "2027-01-31T00:00".into(), ends_at: None, all_day: true, location: String::new(), notes: String::new(), external_id: String::new() },
        ];
        let ics = to_ics(&items);
        assert!(ics.lines().all(|l| l.len() <= 76), "gefaltet");
        assert!(ics.contains("SUMMARY:Interview\\, Muster\\; GmbH – Ä"));
        assert!(ics.contains("DTSTART;VALUE=DATE:20270131\r\nDTEND;VALUE=DATE:20270201"));
        let back = parse_ics(&ics).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].title, "Interview, Muster; GmbH – Ä");
        assert_eq!(back[0].starts_at, "2027-01-12T10:00");
        assert_eq!(back[0].ends_at.as_deref(), Some("2027-01-12T11:00"));
        assert_eq!(back[0].location, "Raum 1\nEG");
        assert_eq!(back[0].notes.len(), 120);
        assert!(back[1].all_day);
        assert!(parse_ics("kein Kalender").is_err());
    }

    #[test]
    fn ics_import_dedupes_by_uid() {
        let db = Db::open_in_memory().unwrap();
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:abc@x\r\nSUMMARY:Gespräch\r\nDTSTART;TZID=Europe/Berlin:20270115T140000\r\nBEGIN:VALARM\r\nDESCRIPTION:Alarm\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:ohne Start\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        assert_eq!(import_ics(&mut db.conn(), ics).unwrap(), (1, 0));
        assert_eq!(import_ics(&mut db.conn(), &ics.replace("Gespräch", "Gespräch neu")).unwrap(), (0, 1));
        let (t, s, n): (String, String, String) = db.conn().query_row("SELECT title, starts_at, notes FROM appointments", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((t.as_str(), s.as_str(), n.as_str()), ("Gespräch neu", "2027-01-15T14:00", ""));
    }

    #[test]
    fn conflicts_with_prep_time() {
        let db = Db::open_in_memory().unwrap();
        let c = db.conn();
        c.execute_batch(
            "INSERT INTO appointments (title, kind, starts_at, ends_at, prep_minutes) VALUES ('Interview A', 'interview', '2027-01-12T10:00', '2027-01-12T11:00', 30);
             INSERT INTO appointments (title, kind, starts_at) VALUES ('Frist', 'deadline', '2027-01-12T10:30');
             INSERT INTO appointments (title, kind, starts_at, all_day) VALUES ('Urlaub', 'other', '2027-01-12T00:00', 1);",
        )
        .unwrap();
        assert_eq!(conflicts(&c, "2027-01-12T10:30", Some("2027-01-12T11:30"), None, None).unwrap().len(), 1);
        let v = conflicts(&c, "2027-01-12T09:00", Some("2027-01-12T09:45"), None, None).unwrap();
        assert_eq!(v[0]["reason"], "kollidiert mit Vorbereitungszeit");
        assert!(conflicts(&c, "2027-01-12T11:00", None, None, None).unwrap().is_empty(), "angrenzend ist kein Konflikt");
        assert_eq!(conflicts(&c, "2027-01-12T11:30", None, Some(45), None).unwrap().len(), 1, "eigene Vorbereitung zählt");
        assert!(conflicts(&c, "2027-01-12T10:00", None, None, Some(1)).unwrap().is_empty());
    }

    #[test]
    fn range_includes_tasks_and_deadlines() {
        let db = Db::open_in_memory().unwrap();
        let c = db.conn();
        c.execute_batch(
            "INSERT INTO companies (name) VALUES ('Muster GmbH');
             INSERT INTO applications (company_id, position, deadline) VALUES (1, 'Data Analyst', '2027-01-20');
             INSERT INTO tasks (title, due_on) VALUES ('Unterlagen', '2027-01-15');
             INSERT INTO appointments (application_id, title, kind, starts_at, read_only, source) VALUES (1, 'Interview', 'interview', '2027-01-12T10:00', 0, 'local');",
        )
        .unwrap();
        let ev = events(&c, "2027-01-01", "2027-02-01").unwrap();
        assert_eq!(ev.iter().map(|e| e.entry).collect::<Vec<_>>(), vec!["appointment", "task", "deadline"]);
        assert_eq!(ev[0].title, "Interview · Muster GmbH");
        assert!(events(&c, "2027-02-01", "2027-01-01").is_err());
        c.execute("UPDATE appointments SET read_only = 1", []).unwrap();
        assert!(ensure_editable(&c, 1).is_err());
    }
}

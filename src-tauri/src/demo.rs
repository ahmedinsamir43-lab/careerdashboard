//! Demo-Modus (O1): eigene Datenbank mit fiktiven Daten, produktive externe Aktionen gesperrt.
//!
//! Umschalten tauscht die Datenbankverbindung (`Db::swap`) – die echte Datenbank bleibt unberührt.
//! Der Schalter liegt als Datei `demo.flag` im App-Datenverzeichnis (gilt auch nach Neustart).
//! Externe Aktionen (Web-Abrufe, E-Mail, Google, Browser-Sidecar) prüfen `guard()`.

use crate::db::Db;
use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(not(test))]
static DEMO: AtomicBool = AtomicBool::new(false);
// In Tests je Thread, damit parallel laufende Tests mit Netzwerk-Attrappen nicht betroffen sind
#[cfg(test)]
thread_local! {
    static DEMO: AtomicBool = const { AtomicBool::new(false) };
}

pub const MAIN_DB: &str = "careeros.db";
pub const DEMO_DB: &str = "careeros-demo.db";
const FLAG: &str = "demo.flag";

#[cfg(not(test))]
pub fn enabled() -> bool {
    DEMO.load(Ordering::SeqCst)
}

#[cfg(not(test))]
pub fn set_enabled(on: bool) {
    DEMO.store(on, Ordering::SeqCst);
}

#[cfg(test)]
pub fn enabled() -> bool {
    DEMO.with(|d| d.load(Ordering::SeqCst))
}

#[cfg(test)]
pub fn set_enabled(on: bool) {
    DEMO.with(|d| d.store(on, Ordering::SeqCst));
}

/// Sperrt produktive externe Aktionen im Demo-Modus.
pub fn guard() -> AppResult<()> {
    if enabled() {
        return Err(AppError::Validation("Im Demo-Modus deaktiviert: keine externen Abrufe, kein E-Mail-Versand, keine Kontoverbindungen.".into()));
    }
    Ok(())
}

pub fn flag_set(data_dir: &Path) -> bool {
    data_dir.join(FLAG).exists()
}

pub fn db_path(data_dir: &Path, demo: bool) -> PathBuf {
    data_dir.join(if demo { DEMO_DB } else { MAIN_DB })
}

fn remove_db_files(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(p));
    }
}

/// Wechselt zwischen echter und Demo-Datenbank. `reset` legt die Demo-Daten neu an.
pub fn switch(db: &Db, data_dir: &Path, on: bool, reset: bool) -> AppResult<()> {
    let flag = data_dir.join(FLAG);
    if on {
        let demo = db_path(data_dir, true);
        if reset {
            // Erst auf die echte Datenbank wechseln, damit die Demo-Datei geschlossen ist
            db.swap(&db_path(data_dir, false))?;
            remove_db_files(&demo);
        }
        db.swap(&demo)?;
        if !crate::analytics::is_demo(&db.conn()) {
            seed(&mut db.conn())?;
        }
        // Eingebaute Workflow-Vorlagen (werden sonst nur beim App-Start angelegt)
        crate::workflow::ensure_builtins(&db.conn())?;
        std::fs::write(&flag, b"1")?;
    } else {
        db.swap(&db_path(data_dir, false))?;
        let _ = std::fs::remove_file(&flag);
    }
    set_enabled(on);
    Ok(())
}

/// Datum relativ zu heute (lokal) als `YYYY-MM-DD`.
fn day(offset: i64) -> String {
    (chrono::Local::now().date_naive() + chrono::Duration::days(offset)).format("%Y-%m-%d").to_string()
}

fn ts(offset: i64, hour: u32) -> String {
    format!("{}T{hour:02}:00:00.000Z", day(offset))
}

/// Fiktive Beispieldaten. Firmen tragen den Zusatz „(Demo)“; Personen und Zahlen sind erfunden und
/// werden in der Oberfläche als „simuliert“ gekennzeichnet.
pub fn seed(conn: &mut Connection) -> AppResult<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "UPDATE profile SET first_name = 'Alex', last_name = 'Beispiel', headline = 'Data Analyst (Demo-Profil)',
            email = 'alex.beispiel@example.org', city = 'Musterstadt', country = 'Deutschland',
            summary = 'Fiktives Demo-Profil: Datenanalyse, Reporting-Automatisierung und Dashboards.',
            career_goals = 'Rolle als BI- oder Data Analyst mit Fokus auf Automatisierung.' WHERE id = 1;
         INSERT INTO profile_experience (company, title, location, start_date, end_date, current, description, task, approach, technologies, result, sort_order) VALUES
           ('Musterhandel GmbH (Demo)', 'Data Analyst', 'Musterstadt', '2022-04-01', NULL, 1,
            'Verantwortlich für Vertriebs-Reporting und Datenqualität.', 'Manuelle Monatsberichte ablösen.',
            'Datenmodell in SQL aufgebaut, Dashboards in Power BI, Abläufe mit Python automatisiert.', 'SQL, Power BI, Python, Excel',
            'Monatsbericht von zwei Tagen auf zwei Stunden verkürzt.', 0),
           ('Beispiel Logistik AG (Demo)', 'Werkstudent Controlling', 'Musterstadt', '2020-10-01', '2022-03-31', 0,
            'Unterstützung im Controlling, Kostenanalysen.', 'Kostenstellenberichte erstellen.', 'Auswertungen in Excel und SQL.', 'Excel, SQL',
            'Abweichungsanalyse für zwölf Standorte eingeführt.', 1);
         INSERT INTO profile_education (institution, degree, field, start_date, end_date) VALUES
           ('Hochschule Musterstadt (Demo)', 'B.Sc.', 'Wirtschaftsinformatik', '2018-10-01', '2022-03-31');
         INSERT INTO profile_skills (name, category, level, keywords, sort_order) VALUES
           ('SQL', 'technical', 4, 'PostgreSQL, T-SQL', 0), ('Power BI', 'technical', 4, 'DAX, Dashboards', 1), ('Python', 'technical', 3, 'pandas', 2),
           ('Excel', 'technical', 4, 'Pivot', 3), ('Reporting', 'domain', 4, 'Berichtswesen, KPI', 4), ('Controlling', 'domain', 3, '', 5),
           ('Kommunikation', 'soft', 4, 'Präsentation', 6), ('Agile Methoden', 'method', 3, 'Scrum, Kanban', 7);
         INSERT INTO profile_languages (language, level) VALUES ('Deutsch', 'native'), ('Englisch', 'C1');
         INSERT INTO profile_certificates (name, issuer) VALUES ('Power BI Data Analyst (Demo-Zertifikat)', 'Beispielakademie');",
    )?;

    // (Firma, Branche, Position, Quelle, Tage seit Anlage, Statusverlauf [(Tag-Offset ab Anlage, Status, Quelle)], Anzeige)
    type Row<'a> = (&'a str, &'a str, &'a str, &'a str, i64, &'a [(i64, &'a str, &'a str)], &'a str);
    let job_bi = "Ihre Aufgaben:\n- Aufbau von Dashboards\n- Automatisierung von Berichten\nIhr Profil:\n- Sehr gute SQL-Kenntnisse\n- Erfahrung mit Power BI\n- Python wünschenswert\n- Kommunikationsstärke";
    let job_cloud = "Ihre Aufgaben:\n- Datenpipelines betreiben\nIhr Profil:\n- Erfahrung mit Azure Data Factory zwingend erforderlich\n- Sehr gute SQL-Kenntnisse\n- Kenntnisse in Kubernetes\n- Englisch verhandlungssicher";
    let job_ctrl = "Ihre Aufgaben:\n- Monatsabschluss und Forecast\nIhr Profil:\n- Abgeschlossenes Studium der Wirtschaftswissenschaften\n- Erfahrung im Controlling\n- Sehr gute Excel-Kenntnisse\n- SAP-Kenntnisse erforderlich";
    let rows: &[Row] = &[
        ("Nordlicht Analytics GmbH (Demo)", "Software", "BI Analyst (m/w/d)", "Job Discovery", 70, &[(1, "applied", "manual"), (9, "screening", "rule"), (16, "interview", "manual"), (27, "second_interview", "manual"), (35, "offer", "rule")], job_bi),
        ("Kranich Energie AG (Demo)", "Energie", "Data Analyst", "Karriereseite", 64, &[(2, "applied", "manual"), (12, "rejected", "rule")], job_cloud),
        ("Fjordsoft GmbH (Demo)", "Software", "Data Analyst (m/w/d)", "Job Discovery", 58, &[(1, "applied", "workflow"), (8, "screening", "rule"), (15, "interview", "manual")], job_bi),
        ("Polarstern Retail GmbH (Demo)", "Handel", "Junior Controller", "Empfehlung", 52, &[(3, "applied", "manual"), (20, "rejected", "rule")], job_ctrl),
        ("Lumen Logistik GmbH (Demo)", "Logistik", "Reporting Analyst", "Job Discovery", 47, &[(1, "applied", "manual"), (11, "interview", "rule")], job_bi),
        ("Musterbank eG (Demo)", "Finanzen", "Data Analyst Risk", "Karriereseite", 41, &[(2, "applied", "manual")], job_cloud),
        ("Brückenwerk AG (Demo)", "Industrie", "Controller (w/m/d)", "Job Discovery", 36, &[(1, "applied", "manual"), (6, "rejected", "rule")], job_ctrl),
        ("Seestern Medien GmbH (Demo)", "Medien", "BI Developer", "Job Discovery", 30, &[(2, "applied", "workflow"), (9, "screening", "manual")], job_bi),
        ("Kompass Versicherung AG (Demo)", "Finanzen", "Data Analyst", "Karriereseite", 24, &[(1, "applied", "manual"), (14, "withdrawn", "manual")], job_cloud),
        ("Fjordsoft GmbH (Demo)", "Software", "Analytics Engineer", "Job Discovery", 18, &[(1, "applied", "manual")], job_cloud),
        ("Ahornhaus GmbH (Demo)", "Handel", "Reporting Analyst", "Empfehlung", 12, &[(2, "applied", "manual")], job_bi),
        ("Lumen Logistik GmbH (Demo)", "Logistik", "Data Analyst Supply Chain", "Job Discovery", 6, &[], job_bi),
        ("Wolkenwerk GmbH (Demo)", "Software", "Junior Data Engineer", "Job Discovery", 3, &[], job_cloud),
    ];
    let mut app_ids = vec![];
    for (company, industry, position, source, age, hist, job) in rows {
        tx.execute("INSERT OR IGNORE INTO companies (name, industry, location) VALUES (?1, ?2, 'Musterstadt')", params![company, industry])?;
        let cid: i64 = tx.query_row("SELECT id FROM companies WHERE name = ?1", [company], |r| r.get(0))?;
        let status = hist.last().map(|h| h.1).unwrap_or("draft");
        let applied = hist.first().map(|h| day(h.0 - age));
        tx.execute(
            "INSERT INTO applications (company_id, position, location, source, job_description, status, applied_on, created_at, updated_at)
             VALUES (?1, ?2, 'Musterstadt', ?3, ?4, ?5, ?6, ?7, ?7)",
            params![cid, position, source, job, status, applied, ts(-age, 9)],
        )?;
        let id = tx.last_insert_rowid();
        let mut prev = "draft".to_string();
        for (off, to, src) in hist.iter() {
            tx.execute(
                "INSERT INTO application_status_history (application_id, from_status, to_status, changed_at, source) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, prev, to, ts(off - age, 10), src],
            )?;
            prev = to.to_string();
        }
        app_ids.push((id, status.to_string(), *age));
    }

    // Aufgaben, Termine, Antwortentwürfe, Dokumente
    let interview = app_ids.iter().find(|a| a.1 == "interview").map(|a| a.0).unwrap_or(app_ids[0].0);
    let offer = app_ids[0].0;
    tx.execute("INSERT INTO appointments (application_id, title, kind, starts_at, ends_at, location, prep_minutes) VALUES (?1, 'Fachinterview (Demo)', 'interview', ?2, ?3, 'Videocall', 60)",
        params![interview, format!("{}T10:00", day(3)), format!("{}T11:00", day(3))])?;
    tx.execute("INSERT INTO appointments (application_id, title, kind, starts_at, location) VALUES (?1, 'Rückmeldung zum Angebot (Demo)', 'deadline', ?2, '')",
        params![offer, format!("{}T12:00", day(5))])?;
    for (i, (app, title, due)) in [(interview, "Rückfragen an das Team notieren", 1), (offer, "Angebot mit Gehaltsvorstellung abgleichen", 2), (app_ids[5].0, "Nachfassen per E-Mail", 0)].iter().enumerate() {
        tx.execute("INSERT INTO tasks (application_id, title, due_on, priority, created_at) VALUES (?1, ?2, ?3, ?4, ?5)", params![app, title, day(*due), 1 + (i as i64 % 2), ts(-2, 8)])?;
    }
    tx.execute("INSERT INTO tasks (application_id, title, done, done_at, created_at) VALUES (?1, 'Unterlagen prüfen', 1, ?2, ?2)", params![app_ids[2].0, ts(-57, 9)])?;
    for (app, _, age) in app_ids.iter().filter(|a| a.1 != "draft") {
        tx.execute("INSERT INTO documents (title, kind, application_id, created_at, updated_at) VALUES ('Anschreiben (Demo)', 'cover_letter', ?1, ?2, ?2)", params![app, ts(-age, 11)])?;
    }
    tx.execute("INSERT INTO email_drafts (application_id, to_addr, subject, body, status, created_at) VALUES (?1, 'recruiting@example.org', 'Re: Einladung zum Interview', 'Vielen Dank für die Einladung – den Termin nehme ich gern wahr.', 'draft', ?2)",
        params![interview, ts(-1, 9)])?;

    // Simulierte aktive Zeiten der letzten 6 Wochen und Referenzzeiten (nur Demo)
    for d in 0..42 {
        if d % 7 >= 5 {
            continue;
        }
        for (area, secs) in [("discovery", 900 + (d * 37) % 600), ("documents", 1200 + (d * 53) % 900), ("inbox", 300 + (d * 11) % 300), ("applications", 420), ("interview", if d < 14 { 900 } else { 0 })] {
            if secs > 0 {
                tx.execute("INSERT INTO activity_log (day, area, seconds) VALUES (?1, ?2, ?3)", params![day(-d), area, secs])?;
            }
        }
    }
    tx.execute(
        "INSERT INTO settings (key, value) VALUES ('impact', ?1)",
        [serde_json::json!({"reference_min": {"search": 45, "documents": 120, "email": 15, "interview": 240, "tracking": 5}, "hourly_rate": 25, "monthly_costs": 0, "tracking": true}).to_string()],
    )?;
    tx.execute("INSERT INTO settings (key, value) VALUES ('onboarding.completed', 'true')", [])?;
    tx.execute("INSERT INTO settings (key, value) VALUES ('demo.seeded', ?1)", [serde_json::json!(chrono::Local::now().to_rfc3339()).to_string()])?;
    // Fiktive Anlagen (erzeugte Text-PDFs, deutlich als Demo gekennzeichnet) und eine Mappe
    let zeugnis = crate::bundle::text_pdf(
        "Arbeitszeugnis (Demo - fiktiv)",
        &["Musterhandel GmbH (Demo)", "Alex Beispiel war seit 04/2022 als Data Analyst tätig.", "Dieses Dokument ist frei erfunden und dient nur der Vorführung."],
        2,
    );
    let abschluss = crate::bundle::text_pdf(
        "Bachelorzeugnis (Demo - fiktiv)",
        &["Hochschule Musterstadt (Demo)", "B.Sc. Wirtschaftsinformatik", "Dieses Dokument ist frei erfunden und dient nur der Vorführung."],
        1,
    );
    for (title, kind, file, data) in [
        ("Arbeitszeugnis Musterhandel (Demo)", "reference", "Arbeitszeugnis_Demo.pdf", &zeugnis),
        ("Bachelorzeugnis (Demo)", "certificate", "Bachelorzeugnis_Demo.pdf", &abschluss),
    ] {
        tx.execute(
            "INSERT INTO attachments (title, kind, file_name, pages, size, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![title, kind, file, crate::bundle::inspect(data)? as i64, data.len() as i64, data],
        )?;
    }
    tx.execute(
        "INSERT INTO bundles (application_id, title, items) VALUES (?1, 'Bewerbungsmappe Nordlicht Analytics (Demo)', '[{\"type\":\"attachment\",\"id\":1},{\"type\":\"attachment\",\"id\":2}]')",
        [app_ids[0].0],
    )?;
    tx.commit()?;

    // Deterministische Auswertungen auf den Demo-Daten (Matching, Interviewfragen)
    let ids: Vec<(i64, String)> = app_ids.iter().map(|a| (a.0, a.1.clone())).collect();
    for (id, status) in ids {
        crate::matching::analyze_application(conn, id)?;
        if status == "interview" {
            crate::interview::questions::regenerate(conn, id, "de")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_seeds_separate_db_and_blocks_external_actions() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&db_path(dir.path(), false)).unwrap();
        db.conn().execute("INSERT INTO companies (name) VALUES ('Echte Firma')", []).unwrap();
        assert!(guard().is_ok());

        switch(&db, dir.path(), true, false).unwrap();
        assert!(enabled() && flag_set(dir.path()));
        assert!(guard().is_err());
        assert!(crate::net::get("https://example.org/", &[]).is_err());
        {
            let c = db.conn();
            assert!(crate::analytics::is_demo(&c));
            let real: i64 = c.query_row("SELECT COUNT(*) FROM companies WHERE name = 'Echte Firma'", [], |r| r.get(0)).unwrap();
            assert_eq!(real, 0);
            let apps: i64 = c.query_row("SELECT COUNT(*) FROM applications", [], |r| r.get(0)).unwrap();
            assert_eq!(apps, 13);
            let demo_names: i64 = c.query_row("SELECT COUNT(*) FROM companies WHERE name NOT LIKE '%(Demo)'", [], |r| r.get(0)).unwrap();
            assert_eq!(demo_names, 0, "alle Demo-Firmen sind gekennzeichnet");
            let wfs: i64 = c.query_row("SELECT COUNT(*) FROM workflows WHERE builtin_key IS NOT NULL", [], |r| r.get(0)).unwrap();
            assert!(wfs > 0, "Vorlagen auch in der Demo-Datenbank");
            let att: i64 = c.query_row("SELECT COUNT(*) FROM attachments WHERE title LIKE '%(Demo)%'", [], |r| r.get(0)).unwrap();
            assert_eq!(att, 2);
            let scored: i64 = c.query_row("SELECT COUNT(*) FROM applications WHERE match_score IS NOT NULL", [], |r| r.get(0)).unwrap();
            assert!(scored > 0);
            let r = crate::analytics::report(&c, &crate::analytics::Period::new(None, None).unwrap()).unwrap();
            assert_eq!(r["demo"], true);
            assert!(r["funnel"][0]["count"].as_i64().unwrap() >= 10);
            let imp = crate::analytics::impact(&c, &crate::analytics::Period::new(None, None).unwrap()).unwrap();
            assert!(imp["totals"]["saved_min"].is_number());
            c.execute("INSERT INTO companies (name) VALUES ('Spielerei (Demo)')", []).unwrap();
        }
        // Zurücksetzen verwirft Änderungen in der Demo-Datenbank
        switch(&db, dir.path(), true, true).unwrap();
        let n: i64 = db.conn().query_row("SELECT COUNT(*) FROM companies WHERE name = 'Spielerei (Demo)'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);

        switch(&db, dir.path(), false, false).unwrap();
        assert!(!enabled() && !flag_set(dir.path()));
        let real: i64 = db.conn().query_row("SELECT COUNT(*) FROM companies", [], |r| r.get(0)).unwrap();
        assert_eq!(real, 1, "echte Daten unverändert");
        assert!(!crate::analytics::is_demo(&db.conn()));
    }
}

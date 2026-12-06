//! Performancetest (Phase 8): großer, synthetischer Datenbestand in einer echten SQLite-Datei,
//! Laufzeit der häufigsten Lesepfade gegen großzügige Budgets. Gemessen wird im jeweiligen
//! Build-Profil (`cargo test` = Debug, ohne Optimierung) – reale Werte im Release-Build sind kleiner.
//! Ausgabe der Messwerte: `cargo test perf_ -- --nocapture`.

use std::time::{Duration, Instant};

use crate::db::Db;

const APPS: i64 = 2_000;
const EMAILS: i64 = 5_000;
const JOBS: i64 = 6_000;

fn seed(db: &Db) {
    let mut c = db.conn();
    let tx = c.transaction().unwrap();
    tx.execute_batch(&format!(
        "UPDATE profile SET headline = 'Data Analyst', first_name = 'Test', last_name = 'Person', email = 'test@example.org' WHERE id = 1;
         INSERT INTO profile_skills (name, category, level) VALUES ('SQL','technical',4),('Python','technical',3),('Power BI','technical',3),('Teamfähigkeit','soft',4);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
         INSERT INTO companies (name) SELECT 'Firma ' || i || ' GmbH' FROM n;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {APPS})
         INSERT INTO applications (company_id, position, location, status, applied_on, created_at, job_description, source, match_score)
         SELECT 1 + i % 400,
                CASE i % 4 WHEN 0 THEN 'Data Analyst' WHEN 1 THEN 'BI Developer' WHEN 2 THEN 'Controller' ELSE 'Werkstudent Data' END,
                CASE i % 3 WHEN 0 THEN 'Bielefeld' WHEN 1 THEN 'Hamburg' ELSE 'Remote' END,
                CASE i % 9 WHEN 0 THEN 'draft' WHEN 1 THEN 'applied' WHEN 2 THEN 'screening' WHEN 3 THEN 'interview'
                           WHEN 4 THEN 'second_interview' WHEN 5 THEN 'offer' WHEN 6 THEN 'accepted' WHEN 7 THEN 'rejected' ELSE 'withdrawn' END,
                CASE WHEN i % 9 = 0 THEN NULL ELSE date('2026-12-01', '-' || (i % 330) || ' days') END,
                strftime('%Y-%m-%dT%H:%M:%fZ', '2026-12-01', '-' || (i % 340) || ' days'),
                'Aufgaben: Reporting mit SQL und Power BI, Datenanalyse, Dashboards. Anforderungen: Studium, SQL, Python, Englisch, Teamfähigkeit.',
                CASE i % 3 WHEN 0 THEN 'StepStone' WHEN 1 THEN 'LinkedIn' ELSE 'Website' END,
                (i * 37) % 100
         FROM n;
         INSERT INTO application_status_history (application_id, from_status, to_status, changed_at)
         SELECT id, NULL, 'draft', created_at FROM applications;
         INSERT INTO application_status_history (application_id, from_status, to_status, changed_at)
         SELECT id, 'draft', 'applied', strftime('%Y-%m-%dT%H:%M:%fZ', applied_on) FROM applications WHERE applied_on IS NOT NULL;
         INSERT INTO application_status_history (application_id, from_status, to_status, changed_at)
         SELECT id, 'applied', status, strftime('%Y-%m-%dT%H:%M:%fZ', applied_on, '+12 days') FROM applications WHERE status NOT IN ('draft','applied');
         INSERT INTO tasks (application_id, title, due_on, done)
         SELECT id, 'Nachfassen', date(applied_on, '+14 days'), id % 2 FROM applications WHERE applied_on IS NOT NULL;
         INSERT INTO appointments (application_id, title, starts_at)
         SELECT id, 'Gespräch', strftime('%Y-%m-%dT%H:%M', applied_on, '+20 days', '+10 hours') FROM applications WHERE status IN ('interview','second_interview','offer');
         INSERT INTO documents (title, kind, application_id, mode, latex_source)
         SELECT 'Anschreiben ' || id, 'cover_letter', id, 'latex',
                '\\documentclass{{letter}}\\begin{{document}}Sehr geehrte Damen und Herren, ' || replace(hex(zeroblob(400)), '00', 'mit SQL und Power BI ') || '\\end{{document}}'
         FROM applications;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {EMAILS})
         INSERT INTO emails (source, external_id, from_addr, from_name, subject, body, received_at, category, application_id, archived)
         SELECT 'import', 'm' || i, 'hr' || (i % 400) || '@firma' || (i % 400) || '.de', 'HR',
                'Ihre Bewerbung ' || i, replace(hex(zeroblob(300)), '00', 'Text '),
                strftime('%Y-%m-%dT%H:%M:%fZ', '2026-12-01', '-' || (i % 300) || ' days'),
                CASE i % 4 WHEN 0 THEN 'confirmation' WHEN 1 THEN 'rejection' WHEN 2 THEN 'invitation' ELSE 'other' END,
                CASE WHEN i % 3 = 0 THEN NULL ELSE 1 + i % {APPS} END, i % 10 = 0
         FROM n;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {JOBS})
         INSERT INTO jobs (source, external_id, title, company, location, description, fingerprint, state, score, duplicate_of)
         SELECT CASE i % 3 WHEN 0 THEN 'ba' WHEN 1 THEN 'greenhouse' ELSE 'rss' END, 'j' || i,
                'Data Analyst ' || (i % 50), 'Firma ' || (i % 400), 'Bielefeld', replace(hex(zeroblob(500)), '00', 'SQL '),
                'fp' || i, CASE i % 5 WHEN 0 THEN 'dismissed' WHEN 1 THEN 'favorite' ELSE 'new' END, (i * 13) % 100,
                CASE WHEN i % 6 = 0 AND i > 6 THEN i - 1 ELSE NULL END
         FROM n;"
    ))
    .unwrap();
    tx.commit().unwrap();
}

/// Median aus drei Läufen.
fn measure<T>(mut f: impl FnMut() -> T) -> (Duration, T) {
    let mut times = vec![];
    let mut last = None;
    for _ in 0..3 {
        let t = Instant::now();
        last = Some(f());
        times.push(t.elapsed());
    }
    times.sort();
    (times[1], last.unwrap())
}

#[test]
fn perf_large_dataset_read_paths() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("perf.db")).unwrap();
    let t = Instant::now();
    seed(&db);
    let seeded = t.elapsed();
    let debug = cfg!(debug_assertions);
    // Budgets: Debug großzügig (CI-Rechner schwanken), Release deutlich enger.
    // Windows-CI-Runner messen im Debug-Build rund 3× langsamer als Linux (Dateisystem, Virenscanner).
    let slow = if cfg!(windows) { 3 } else { 1 };
    let budget = |ms: u64| Duration::from_millis(if debug { ms * slow } else { ms / 4 });
    let mut rows: Vec<(&str, Duration, Duration, usize)> = vec![];

    let (d, v) = measure(|| crate::db::applications::overview(&db.conn(), false).unwrap());
    rows.push(("Kanban-Übersicht (alle Bewerbungen)", d, budget(1500), v.len()));
    assert_eq!(v.len() as i64, APPS);

    let (d, v) = measure(|| crate::db::applications::get_detail(&db.conn(), APPS / 2).unwrap());
    rows.push(("Bewerbungsdetail", d, budget(200), v.as_object().map_or(0, |o| o.len())));

    let p = crate::analytics::Period::new(None, None).unwrap();
    let (d, v) = measure(|| crate::analytics::report(&db.conn(), &p).unwrap());
    rows.push(("Analytics-Bericht (gesamter Zeitraum)", d, budget(2000), 1));
    assert_eq!(v["applications"]["total"].as_i64(), Some(APPS));

    let (d, _) = measure(|| crate::analytics::dashboard_summary(&db).unwrap());
    rows.push(("Dashboard-Zusammenfassung", d, budget(1500), 1));

    let (d, v) = measure(|| crate::inbox::list(&db.conn(), &Default::default()).unwrap());
    rows.push(("Inbox-Liste", d, budget(800), v.len()));
    assert!(!v.is_empty());

    let (d, v) = measure(|| {
        crate::inbox::list(&db.conn(), &crate::inbox::ListFilter { query: Some("bewerbung 49".into()), ..Default::default() }).unwrap()
    });
    rows.push(("Inbox-Suche", d, budget(800), v.len()));

    let (d, v) = measure(|| crate::commands::discovery::feed(&db.conn(), Default::default()).unwrap());
    rows.push(("Job-Feed (ohne Dubletten)", d, budget(1000), v.len()));
    assert!(!v.is_empty() && v.len() <= 300);

    let (d, (issues, _)) = measure(|| crate::qa::check_application(&db.conn(), 7).unwrap());
    rows.push(("Regelprüfung einer Bewerbung", d, budget(300), issues.len()));

    let (d, a) = measure(|| {
        crate::inbox::assign(&db.conn(), "recruiting@example.org", "Recruiting", "Ihre Bewerbung als Controller", "Vielen Dank für Ihr Interesse an der Firma 7 GmbH.").unwrap()
    });
    rows.push(("E-Mail einer Bewerbung zuordnen", d, budget(300), usize::from(a.is_some())));
    assert!(a.is_none(), "Firma 7 hat fünf Bewerbungen – mehrdeutig, bleibt offen");

    let (d, p) = measure(|| crate::tailor::plan(&db.conn(), 7).unwrap());
    rows.push(("Anpassungsvorschau eines Anschreibens", d, budget(300), p.changes.len()));

    let (d, s) = measure(|| crate::matching::analyze_application(&mut db.conn(), 11).unwrap());
    rows.push(("Matching einer Anzeige", d, budget(300), s.report.requirements.len()));

    println!("Datenbestand: {APPS} Bewerbungen, {EMAILS} E-Mails, {JOBS} Jobs – angelegt in {seeded:?} ({})", if debug { "Debug" } else { "Release" });
    let mut over = vec![];
    for (name, d, b, n) in &rows {
        println!("{name:<40} {:>8.1} ms  (Budget {:>5} ms, {n} Einträge)", d.as_secs_f64() * 1000.0, b.as_millis());
        if d > b {
            over.push(format!("{name}: {d:?} > {b:?}"));
        }
    }
    assert!(over.is_empty(), "Budget überschritten: {over:?}");
}

#[test]
fn contains_term_word_boundaries() {
    use crate::matching::contains_term;
    assert!(contains_term("erfahrung mit sql und power bi.", "SQL"));
    assert!(contains_term("power bi", "Power BI"));
    assert!(contains_term("my-sql", "sql"));
    assert!(!contains_term("mysql", "sql"));
    assert!(!contains_term("sqlite", "sql"));
    assert!(contains_term("c++ und c#", "C++"));
    assert!(contains_term("(müller gmbh)", "Müller GmbH"));
    assert!(!contains_term("bmüller gmbh", "müller gmbh"));
    assert!(!contains_term("abc", "a"), "Begriffe unter 2 Zeichen zählen nicht");
}

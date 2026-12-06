//! Integrationstest (Phase 8): eine Bewerbung durch alle Module – ohne Ollama, MiKTeX und Konten.
//! Profil → Bewerbung mit Anzeige → Matching → Unterlagen aus Mustern anpassen → Regelprüfung →
//! Statuswechsel → Absage per E-Mail-Import zuordnen und übernehmen → Analytics → Löschen mit
//! referenzieller Integrität. Alle Namen sind fiktiv.

use serde_json::{json, Value};

use crate::db::Db;

fn p(t: &str) -> Value {
    json!({"type": "paragraph", "content": [{"type": "text", "text": t}]})
}

fn obj(v: Value) -> serde_json::Map<String, Value> {
    v.as_object().unwrap().clone()
}

const JOB: &str = "Ihre Aufgaben:\n- Aufbau von Dashboards mit Power BI\n- Datenanalyse mit SQL und Python\n- Reporting für das Controlling\n\
Ihr Profil:\n- Studium der Wirtschaftsinformatik oder vergleichbar\n- Sehr gute Kenntnisse in SQL\n- Erfahrung mit Python\n\
- Kenntnisse in Tableau wünschenswert\n- Englisch verhandlungssicher\n";

#[test]
fn application_lifecycle_across_modules() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("career.db")).unwrap();
    let mut conn = db.conn();

    // Profil (fiktiv)
    conn.execute_batch(
        "UPDATE profile SET first_name = 'Alex', last_name = 'Beispiel', email = 'alex@example.org', phone = '0000 000000', headline = 'Data Analyst' WHERE id = 1;
         INSERT INTO profile_skills (name, category, level) VALUES ('SQL','technical',4), ('Python','technical',3), ('Power BI','technical',3), ('Excel','technical',4);
         INSERT INTO profile_languages (language, level) VALUES ('Englisch', 'C1');",
    )
    .unwrap();

    // Muster: Anschreiben mit Platzhaltern, Lebenslauf mit Kenntnissen
    let letter = json!({"version": 1, "template": "builtin:letter-classic", "meta": {"language": "de", "date": "01.01.2026", "subject": "Bewerbung als {{Position}}"}, "settings": {},
        "content": {"type": "doc", "content": [p("Sehr geehrte Damen und Herren,"),
            p("mit großem Interesse habe ich Ihre Anzeige für die Stelle als {{Position}} bei {{Firma}} gelesen. In meinem Studium habe ich Daten mit SQL und Python ausgewertet und Berichte für Fachabteilungen erstellt."),
            p("Gern überzeuge ich Sie in einem persönlichen Gespräch."), p("Mit freundlichen Grüßen")]}});
    let cv = json!({"version": 1, "template": "builtin:cv-modern", "meta": {"language": "de"}, "settings": {},
        "content": {"type": "doc", "content": [
            {"type": "heading", "attrs": {"level": 2}, "content": [{"type": "text", "text": "IT-Kenntnisse"}]},
            p("Software: Excel, Python, SQL")]}});
    conn.execute("INSERT INTO documents (title, kind, is_master, model) VALUES ('Muster Anschreiben', 'cover_letter', 1, ?1)", [letter.to_string()]).unwrap();
    conn.execute("INSERT INTO documents (title, kind, is_master, model) VALUES ('Muster Lebenslauf', 'cv', 1, ?1)", [cv.to_string()]).unwrap();

    // Zwei Bewerbungen; die zweite liefert einen „fremden“ Firmennamen für die Prüfung
    let a1 = crate::db::applications::create(
        &mut conn,
        obj(json!({"company_name": "Nordlicht Analytics GmbH", "position": "Data Analyst", "location": "Bielefeld", "source": "Website", "job_description": JOB})),
    )
    .unwrap();
    let app = a1["id"].as_i64().unwrap();
    let a2 = crate::db::applications::create(&mut conn, obj(json!({"company_name": "Beispielwerk AG", "position": "Controller"}))).unwrap();
    let app2 = a2["id"].as_i64().unwrap();

    // Matching: deterministisch, mit belegten und fehlenden Anforderungen
    let m = crate::matching::analyze_application(&mut conn, app).unwrap();
    let score = m.report.score.expect("Score ohne KI");
    assert!((0.0..=100.0).contains(&score));
    assert!(m.report.requirements.len() >= 3, "{:?}", m.report.requirements.len());

    // Unterlagen aus Mustern: Platzhalter ersetzt, nichts erfunden, Version gesichert
    let r = crate::tailor::prepare(&mut conn, app).unwrap();
    let docs = r["documents"].as_array().unwrap();
    assert!(docs.iter().all(|d| d["status"] == "tailored"), "{r}");
    let letter_id = docs.iter().find(|d| d["kind"] == "cover_letter").unwrap()["document_id"].as_i64().unwrap();
    let cv_id = docs.iter().find(|d| d["kind"] == "cv").unwrap()["document_id"].as_i64().unwrap();
    let model: String = conn.query_row("SELECT model FROM documents WHERE id = ?1", [letter_id], |r| r.get(0)).unwrap();
    assert!(model.contains("Nordlicht Analytics GmbH") && model.contains("Data Analyst") && !model.contains("{{"), "{model}");
    assert!(!model.contains("Tableau"), "fehlende Anforderung wird nicht behauptet");
    let cv_model: String = conn.query_row("SELECT model FROM documents WHERE id = ?1", [cv_id], |r| r.get(0)).unwrap();
    assert!(cv_model.contains("Software: Python, SQL, Excel, Power BI"), "verlangte Kenntnisse zuerst, Profil-Kenntnis aus der Anzeige ergänzt: {cv_model}");
    let versions: i64 = conn.query_row("SELECT count(*) FROM document_versions WHERE document_id IN (?1, ?2)", [letter_id, cv_id], |r| r.get(0)).unwrap();
    assert_eq!(versions, 2);

    // Regelprüfung: keine Platzhalter, keine fremden Firmen
    let (issues, checked) = crate::qa::check_application(&conn, app).unwrap();
    assert_eq!(checked, 2);
    assert!(!issues.iter().any(|i| i.severity == "error" && i.message.contains("Platzhalter")), "{issues:?}");
    assert!(!issues.iter().any(|i| i.message.contains("Beispielwerk")), "{issues:?}");
    // … bis jemand den Namen der anderen Bewerbung hineinkopiert
    conn.execute("UPDATE documents SET model = replace(model, 'Gern überzeuge', 'Wie bei Beispielwerk überzeuge') WHERE id = ?1", [letter_id]).unwrap();
    let (issues, _) = crate::qa::check_application(&conn, app).unwrap();
    assert!(issues.iter().any(|i| i.severity == "warning" && i.quote.as_deref() == Some("Beispielwerk")), "{issues:?}");

    // Versand wird manuell erfasst (kein automatischer Versand)
    crate::db::applications::move_to(&mut conn, app, "applied", &[], "", "manual").unwrap();

    // Absage per E-Mail-Import: Klassifikation, Zuordnung, Vorschlag – Status erst nach Übernahme
    let eml = "From: Recruiting <jobs@nordlicht-analytics.example>\r\nTo: alex@example.org\r\nSubject: Ihre Bewerbung als Data Analyst\r\n\
Date: Mon, 30 Nov 2026 09:00:00 +0100\r\nMessage-ID: <abc@nordlicht-analytics.example>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
Vielen Dank für Ihre Bewerbung bei Nordlicht Analytics. Leider müssen wir Ihnen mitteilen, dass wir uns für einen anderen Kandidaten entschieden haben.\r\n";
    let st = crate::inbox::import_eml(&mut conn, eml.as_bytes(), false).unwrap().expect("gespeichert");
    assert_eq!(st.category, "rejection");
    assert_eq!(st.application_id, Some(app));
    let status: String = conn.query_row("SELECT status FROM applications WHERE id = ?1", [app], |r| r.get(0)).unwrap();
    assert_eq!(status, "applied", "ohne Bestätigung kein Statuswechsel");
    assert!(crate::inbox::import_eml(&mut conn, eml.as_bytes(), false).unwrap().is_none(), "Dublette wird erkannt");
    crate::inbox::apply_status(&mut conn, st.id).unwrap();
    let hist: Vec<String> = conn
        .prepare("SELECT to_status FROM application_status_history WHERE application_id = ?1 ORDER BY id")
        .unwrap()
        .query_map([app], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(hist, ["draft", "applied", "rejected"]);
    assert!(crate::inbox::apply_status(&mut conn, st.id).is_err(), "Vorschlag nur einmal");

    // Analytics rechnet aus der Historie
    let rep = crate::analytics::report(&conn, &crate::analytics::Period::new(None, None).unwrap()).unwrap();
    assert_eq!(rep["applications"]["total"].as_i64(), Some(2));
    assert_eq!(rep["applications"]["submitted"].as_i64(), Some(1));
    assert_eq!(rep["applications"]["rejected"].as_i64(), Some(1));

    // Löschen: Dokumente bleiben ohne Bewerbung erhalten, E-Mail verliert die Zuordnung, Integrität bleibt
    crate::db::applications::delete(&mut conn, app).unwrap();
    crate::db::applications::delete(&mut conn, app2).unwrap();
    let orphan_docs: i64 = conn.query_row("SELECT count(*) FROM documents WHERE id IN (?1, ?2) AND application_id IS NULL", [letter_id, cv_id], |r| r.get(0)).unwrap();
    assert_eq!(orphan_docs, 2);
    let email_app: Option<i64> = conn.query_row("SELECT application_id FROM emails WHERE id = ?1", [st.id], |r| r.get(0)).unwrap();
    assert_eq!(email_app, None);
    let fk: i64 = conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(fk, 0);
    let ok: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(ok, "ok");
}

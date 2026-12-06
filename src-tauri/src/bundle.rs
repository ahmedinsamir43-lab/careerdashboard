//! Bewerbungsmappe: Anlagen (PDF, z. B. Zeugnisse) verwalten und Dokumente + Anlagen in frei
//! wählbarer Reihenfolge zu einer PDF zusammenfügen (mit Lesezeichen je Teil).
//!
//! PDF-Dateien sind nicht vertrauenswürdig: Größen- und Seitenlimits, Prüfung der Signatur,
//! keine passwortgeschützten Dateien, Parser-Panics werden abgefangen. Es wird nichts ausgeführt
//! (JavaScript, Formularaktionen und Katalog-Einträge der Quellen werden nicht übernommen).

use crate::error::{validation, AppError, AppResult};
use lopdf::{dictionary, Bookmark, Document, Object, ObjectId};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const MAX_FILE: usize = 20 * 1024 * 1024;
pub const MAX_TOTAL: usize = 80 * 1024 * 1024;
pub const MAX_PAGES_FILE: usize = 200;
pub const MAX_ITEMS: usize = 30;
pub const KINDS: &[&str] = &["cover_letter", "cv", "certificate", "reference", "transcript", "other"];

/// Ablage kompilierter PDFs; im Demo-Modus getrennt, damit keine echten Dokumente erscheinen.
pub fn pdf_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(if crate::demo::enabled() { "pdf-demo" } else { "pdf" })
}

pub fn document_pdf(data_dir: &Path, id: i64) -> PathBuf {
    pdf_dir(data_dir).join(format!("doc-{id}.pdf"))
}

pub fn bundle_pdf(data_dir: &Path, id: i64) -> PathBuf {
    pdf_dir(data_dir).join(format!("bundle-{id}.pdf"))
}

/// Liest eine PDF sicher ein. Seiten müssen vorhanden sein; verschlüsselte Dateien werden abgelehnt
/// (Dateien nur mit Rechte-Passwort entschlüsselt lopdf mit leerem Kennwort selbst).
fn parse(bytes: &[u8]) -> AppResult<Document> {
    if bytes.len() > MAX_FILE {
        return validation("PDF ist zu groß (max. 20 MB)");
    }
    let head = &bytes[..bytes.len().min(1024)];
    if !head.windows(5).any(|w| w == b"%PDF-") {
        return validation("Keine PDF-Datei");
    }
    let doc = match std::panic::catch_unwind(|| Document::load_mem(bytes)) {
        Ok(Ok(d)) => d,
        Ok(Err(e)) => return validation(format!("PDF konnte nicht gelesen werden ({e})")),
        Err(_) => return validation("PDF ist beschädigt und konnte nicht gelesen werden"),
    };
    if doc.is_encrypted() {
        return validation("PDF ist passwortgeschützt – bitte eine ungeschützte Fassung verwenden");
    }
    let pages = doc.get_pages().len();
    if pages == 0 {
        return validation("PDF enthält keine Seiten");
    }
    if pages > MAX_PAGES_FILE {
        return validation(format!("PDF hat zu viele Seiten ({pages}, max. {MAX_PAGES_FILE})"));
    }
    Ok(doc)
}

/// Seitenzahl einer gültigen PDF.
pub fn inspect(bytes: &[u8]) -> AppResult<usize> {
    Ok(parse(bytes)?.get_pages().len())
}

/// Vererbte Seitenattribute direkt an die Seite schreiben, bevor der alte Seitenbaum entfällt.
fn flatten_inherited(doc: &mut Document) {
    const KEYS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for pid in pages {
        let mut add: Vec<(&[u8], Object)> = Vec::new();
        if let Ok(page) = doc.get_dictionary(pid) {
            for key in KEYS {
                if page.has(key) {
                    continue;
                }
                let mut cur = page.get(b"Parent").and_then(Object::as_reference).ok();
                let mut depth = 0;
                while let (Some(id), true) = (cur, depth < 32) {
                    depth += 1;
                    let Ok(d) = doc.get_dictionary(id) else { break };
                    if let Ok(v) = d.get(key) {
                        add.push((key, v.clone()));
                        break;
                    }
                    cur = d.get(b"Parent").and_then(Object::as_reference).ok();
                }
            }
            if !page.has(b"MediaBox") && !add.iter().any(|(k, _)| *k == b"MediaBox") {
                // Pflichtangabe fehlt: A4 annehmen
                add.push((b"MediaBox", vec![0.into(), 0.into(), 595.into(), 842.into()].into()));
            }
        }
        if let Ok(page) = doc.get_dictionary_mut(pid) {
            for (k, v) in add {
                page.set(k.to_vec(), v);
            }
        }
    }
}

pub struct Part {
    pub title: String,
    pub data: Vec<u8>,
}

/// PDF-Textstring: ASCII direkt, sonst UTF-16BE mit BOM.
fn text_string(s: &str) -> Object {
    if s.is_ascii() {
        Object::string_literal(s)
    } else {
        let mut b = vec![0xFE, 0xFF];
        b.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
        Object::string_literal(b)
    }
}

/// Fügt die Teile in Reihenfolge zusammen. Ergebnis: PDF-Bytes und Seitenzahl je Teil.
pub fn merge(title: &str, parts: &[Part]) -> AppResult<(Vec<u8>, Vec<usize>)> {
    if parts.is_empty() {
        return validation("Die Mappe enthält keine Teile");
    }
    if parts.iter().map(|p| p.data.len()).sum::<usize>() > MAX_TOTAL {
        return validation("Die Mappe ist zu groß (max. 80 MB)");
    }
    let mut docs = Vec::with_capacity(parts.len());
    for p in parts {
        docs.push(parse(&p.data).map_err(|e| AppError::Validation(format!("„{}“: {}", p.title, e.to_string().trim_start_matches("Ungültige Eingabe: "))))?);
    }
    let run = std::panic::AssertUnwindSafe(move || -> AppResult<(Vec<u8>, Vec<usize>)> {
        let mut out = Document::with_version("1.7");
        let mut next_id = 1;
        let mut kids: Vec<ObjectId> = Vec::new();
        let mut counts = Vec::new();
        let mut firsts = Vec::new();
        for mut doc in docs {
            flatten_inherited(&mut doc);
            doc.renumber_objects_with(next_id);
            next_id = doc.max_id + 1;
            let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
            counts.push(pages.len());
            firsts.push(pages[0]);
            kids.extend(&pages);
            for (id, obj) in doc.objects {
                match obj.type_name().unwrap_or(b"") {
                    // Seitenbaum, Katalog (inkl. OpenAction/JavaScript/AcroForm) und Gliederung werden neu aufgebaut
                    b"Catalog" | b"Pages" | b"Outlines" => {}
                    _ => {
                        out.objects.insert(id, obj);
                    }
                }
            }
        }
        let pages_id: ObjectId = (next_id, 0);
        let catalog_id: ObjectId = (next_id + 1, 0);
        let info_id: ObjectId = (next_id + 2, 0);
        out.max_id = next_id + 2;
        for k in &kids {
            let page = out.get_dictionary_mut(*k).map_err(|_| AppError::Validation("Seitenstruktur einer PDF ist ungültig".into()))?;
            page.set("Parent", pages_id);
            // Seitenaktionen (z. B. beim Öffnen auszuführen) nicht übernehmen
            page.remove(b"AA");
        }
        out.objects.insert(
            pages_id,
            dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids.iter().map(|k| Object::Reference(*k)).collect::<Vec<_>>() }.into(),
        );
        out.objects.insert(catalog_id, dictionary! { "Type" => "Catalog", "Pages" => pages_id, "PageMode" => "UseOutlines" }.into());
        out.objects.insert(info_id, dictionary! { "Title" => text_string(title), "Producer" => "CAREER OS" }.into());
        out.trailer.set("Root", catalog_id);
        out.trailer.set("Info", info_id);
        for (p, first) in parts.iter().zip(&firsts) {
            out.add_bookmark(Bookmark::new(p.title.clone(), [0.0, 0.0, 0.0], 0, *first), None);
        }
        if let Some(outline) = out.build_outline() {
            if let Ok(cat) = out.get_dictionary_mut(catalog_id) {
                cat.set("Outlines", outline);
            }
        }
        // Nicht mehr erreichbare Objekte (alte Seitenbäume, Gliederungen) entfernen
        out.prune_objects();
        out.compress();
        let mut buf = Vec::new();
        out.save_to(&mut buf).map_err(|e| AppError::Internal(format!("PDF konnte nicht geschrieben werden: {e}")))?;
        Ok((buf, counts))
    });
    std::panic::catch_unwind(run).unwrap_or_else(|_| validation("PDF konnte nicht zusammengefügt werden (Datei beschädigt)"))
}

/// Einfache Text-PDF (Helvetica, WinAnsi) – für fiktive Demo-Anlagen und Tests.
pub fn text_pdf(title: &str, lines: &[&str], pages: usize) -> Vec<u8> {
    use lopdf::content::{Content, Operation};
    let latin1 = |s: &str| -> Vec<u8> { s.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect() };
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let resources = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let mut kids = Vec::new();
    for n in 0..pages.max(1) {
        let mut ops = vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 18.into()]),
            Operation::new("Td", vec![60.into(), 770.into()]),
            Operation::new("Tj", vec![Object::string_literal(latin1(title))]),
            Operation::new("Tf", vec!["F1".into(), 11.into()]),
        ];
        for l in lines {
            ops.push(Operation::new("Td", vec![0.into(), (-22).into()]));
            ops.push(Operation::new("Tj", vec![Object::string_literal(latin1(l))]));
        }
        ops.push(Operation::new("Td", vec![0.into(), (-40).into()]));
        ops.push(Operation::new("Tj", vec![Object::string_literal(format!("Seite {} von {}", n + 1, pages.max(1)))]));
        ops.push(Operation::new("ET", vec![]));
        let content = doc.add_object(lopdf::Stream::new(dictionary! {}, Content { operations: ops }.encode().unwrap_or_default()));
        kids.push(doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "Contents" => content }).into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count, "Resources" => resources, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()] }.into(),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut buf = Vec::new();
    let _ = doc.save_to(&mut buf);
    buf
}

// ---------------------------------------------------------------------------------------------
// Anlagen

fn check_kind(kind: &str) -> AppResult<()> {
    if KINDS.contains(&kind) {
        Ok(())
    } else {
        validation("Unbekannte Art der Anlage")
    }
}

fn check_title(title: &str) -> AppResult<String> {
    let t = title.trim();
    if t.is_empty() || t.chars().count() > 200 {
        return validation("Titel muss 1–200 Zeichen lang sein");
    }
    Ok(t.to_string())
}

fn check_application(conn: &Connection, id: Option<i64>) -> AppResult<()> {
    if let Some(id) = id {
        conn.query_row("SELECT 1 FROM applications WHERE id = ?1", [id], |_| Ok(()))
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Bewerbung #{id}")))?;
    }
    Ok(())
}

/// Titel aus dem Dateinamen ohne Endung.
fn title_from_file(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = base.strip_suffix(".pdf").or_else(|| base.strip_suffix(".PDF")).unwrap_or(base);
    let t: String = stem.replace(['_'], " ").trim().chars().take(200).collect();
    if t.is_empty() { "Anlage".into() } else { t }
}

pub fn attachment_add(conn: &Connection, file_name: &str, data: &[u8], kind: &str, application_id: Option<i64>) -> AppResult<Value> {
    check_kind(kind)?;
    check_application(conn, application_id)?;
    let pages = inspect(data)?;
    let file_name: String = file_name.rsplit(['/', '\\']).next().unwrap_or("").chars().take(255).collect();
    conn.execute(
        "INSERT INTO attachments (title, kind, application_id, file_name, pages, size, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![title_from_file(&file_name), kind, application_id, file_name, pages as i64, data.len() as i64, data],
    )?;
    attachment_get(conn, conn.last_insert_rowid())
}

const ATT_COLS: &str = "id, title, kind, application_id, file_name, pages, size, created_at";

fn att_row(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?,
        "application_id": r.get::<_, Option<i64>>(3)?, "file_name": r.get::<_, String>(4)?,
        "pages": r.get::<_, i64>(5)?, "size": r.get::<_, i64>(6)?, "created_at": r.get::<_, String>(7)?,
    }))
}

pub fn attachment_get(conn: &Connection, id: i64) -> AppResult<Value> {
    conn.query_row(&format!("SELECT {ATT_COLS} FROM attachments WHERE id = ?1"), [id], att_row)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Anlage #{id}")))
}

pub fn attachment_list(conn: &Connection) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(&format!("SELECT {ATT_COLS} FROM attachments ORDER BY application_id IS NOT NULL, kind, title"))?;
    let rows = st.query_map([], att_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn attachment_update(conn: &Connection, id: i64, title: &str, kind: &str, application_id: Option<i64>) -> AppResult<Value> {
    let title = check_title(title)?;
    check_kind(kind)?;
    check_application(conn, application_id)?;
    let n = conn.execute("UPDATE attachments SET title = ?1, kind = ?2, application_id = ?3 WHERE id = ?4", params![title, kind, application_id, id])?;
    if n == 0 {
        return Err(AppError::NotFound(format!("Anlage #{id}")));
    }
    attachment_get(conn, id)
}

pub fn attachment_data(conn: &Connection, id: i64) -> AppResult<Vec<u8>> {
    conn.query_row("SELECT data FROM attachments WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Anlage #{id}")))
}

/// Löscht eine Anlage und entfernt sie aus allen Mappen (eine Transaktion).
pub fn attachment_delete(conn: &mut Connection, id: i64) -> AppResult<()> {
    let tx = conn.transaction()?;
    if tx.execute("DELETE FROM attachments WHERE id = ?1", [id])? == 0 {
        return Err(AppError::NotFound(format!("Anlage #{id}")));
    }
    remove_from_bundles(&tx, Item::Attachment { id })?;
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Mappen

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Item {
    Document { id: i64 },
    Attachment { id: i64 },
}

fn read_items(raw: &str) -> Vec<Item> {
    serde_json::from_str(raw).unwrap_or_default()
}

/// Entfernt einen Teil aus allen Mappen (z. B. nach dem Löschen eines Dokuments oder einer Anlage).
pub fn remove_from_bundles(conn: &Connection, item: Item) -> AppResult<()> {
    let mut st = conn.prepare("SELECT id, items FROM bundles")?;
    let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (id, raw) in rows {
        let items = read_items(&raw);
        if items.contains(&item) {
            let kept: Vec<Item> = items.into_iter().filter(|i| *i != item).collect();
            conn.execute(
                "UPDATE bundles SET items = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?2",
                params![serde_json::to_string(&kept)?, id],
            )?;
        }
    }
    Ok(())
}

fn validate_items(conn: &Connection, items: &[Item]) -> AppResult<()> {
    if items.len() > MAX_ITEMS {
        return validation(format!("Höchstens {MAX_ITEMS} Teile je Mappe"));
    }
    for (i, a) in items.iter().enumerate() {
        if items[..i].contains(a) {
            return validation("Ein Teil ist doppelt in der Mappe");
        }
        let (sql, id, what) = match a {
            Item::Document { id } => ("SELECT 1 FROM documents WHERE id = ?1", *id, "Dokument"),
            Item::Attachment { id } => ("SELECT 1 FROM attachments WHERE id = ?1", *id, "Anlage"),
        };
        conn.query_row(sql, [id], |_| Ok(())).optional()?.ok_or_else(|| AppError::NotFound(format!("{what} #{id}")))?;
    }
    Ok(())
}

pub fn bundle_save(conn: &Connection, id: Option<i64>, application_id: Option<i64>, title: &str, items: &[Item]) -> AppResult<i64> {
    let title = check_title(title)?;
    check_application(conn, application_id)?;
    validate_items(conn, items)?;
    let raw = serde_json::to_string(items)?;
    match id {
        Some(id) => {
            let n = conn.execute(
                "UPDATE bundles SET title = ?1, application_id = ?2, items = ?3, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?4",
                params![title, application_id, raw, id],
            )?;
            if n == 0 {
                return Err(AppError::NotFound(format!("Mappe #{id}")));
            }
            Ok(id)
        }
        None => {
            conn.execute("INSERT INTO bundles (title, application_id, items) VALUES (?1, ?2, ?3)", params![title, application_id, raw])?;
            Ok(conn.last_insert_rowid())
        }
    }
}

/// Titel, Art, letzte Kompilierung, Erfolg, letzte Änderung.
type DocState = (String, String, Option<String>, Option<bool>, String);
/// id, Bewerbung, Titel, Teile (JSON), zuletzt zusammengefügt, Seiten, Größe, geändert.
type BundleRow = (i64, Option<i64>, String, String, Option<String>, Option<i64>, Option<i64>, String);

/// Zustand eines Teils: Titel, Art, Seiten und ob ein aktuelles PDF vorliegt.
fn describe(conn: &Connection, data_dir: &Path, item: &Item) -> AppResult<Value> {
    Ok(match item {
        Item::Document { id } => {
            let row: Option<DocState> = conn
                .query_row(
                    "SELECT title, kind, last_compiled_at, last_compile_ok, updated_at FROM documents WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            match row {
                None => json!({ "type": "document", "id": id, "title": format!("Dokument #{id}"), "status": "missing" }),
                Some((title, kind, compiled, ok, updated)) => {
                    let has_pdf = document_pdf(data_dir, *id).is_file();
                    let status = if !has_pdf {
                        "not_compiled"
                    } else if ok == Some(false) {
                        "failed"
                    } else if compiled.as_deref().is_some_and(|c| updated.as_str() > c) {
                        "stale"
                    } else {
                        "ok"
                    };
                    json!({ "type": "document", "id": id, "title": title, "kind": kind, "status": status, "compiled_at": compiled })
                }
            }
        }
        Item::Attachment { id } => match attachment_get(conn, *id) {
            Ok(a) => json!({ "type": "attachment", "id": id, "title": a["title"], "kind": a["kind"], "pages": a["pages"], "status": "ok" }),
            Err(_) => json!({ "type": "attachment", "id": id, "title": format!("Anlage #{id}"), "status": "missing" }),
        },
    })
}

fn bundle_row(conn: &Connection, data_dir: &Path, r: BundleRow) -> AppResult<Value> {
    let items = read_items(&r.3);
    let parts = items.iter().map(|i| describe(conn, data_dir, i)).collect::<AppResult<Vec<_>>>()?;
    let built = r.4.is_some() && bundle_pdf(data_dir, r.0).is_file();
    Ok(json!({
        "id": r.0, "application_id": r.1, "title": r.2, "items": items, "parts": parts,
        "last_built_at": if built { r.4 } else { None }, "pages": r.5, "size": r.6, "updated_at": r.7,
    }))
}

pub fn bundle_list(conn: &Connection, data_dir: &Path, application_id: Option<i64>) -> AppResult<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT id, application_id, title, items, last_built_at, pages, size, updated_at FROM bundles
         WHERE ?1 IS NULL OR application_id = ?1 ORDER BY updated_at DESC",
    )?;
    let rows: Vec<_> = st
        .query_map([application_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?
        .collect::<Result<_, _>>()?;
    rows.into_iter().map(|r| bundle_row(conn, data_dir, r)).collect()
}

pub fn bundle_delete(conn: &Connection, data_dir: &Path, id: i64) -> AppResult<()> {
    if conn.execute("DELETE FROM bundles WHERE id = ?1", [id])? == 0 {
        return Err(AppError::NotFound(format!("Mappe #{id}")));
    }
    let _ = std::fs::remove_file(bundle_pdf(data_dir, id));
    Ok(())
}

/// Vorschlag für eine Bewerbung: Anschreiben/Motivation, Lebenslauf (sonst Master-Lebenslauf),
/// Projektprofil, dann zugeordnete und allgemeine Anlagen (Arbeitszeugnisse vor Abschlusszeugnissen).
pub fn suggest(conn: &Connection, application_id: i64) -> AppResult<Vec<Item>> {
    check_application(conn, Some(application_id))?;
    let mut out = Vec::new();
    // Eigene PDFs (Anlagearten „Anschreiben“/„Lebenslauf“): die der Bewerbung vor allgemeinen, neueste zuerst
    let own = |kind: &str| -> AppResult<Option<i64>> {
        Ok(conn
            .query_row(
                "SELECT id FROM attachments WHERE kind = ?1 AND (application_id = ?2 OR application_id IS NULL)
                 ORDER BY application_id IS NULL, created_at DESC, id DESC LIMIT 1",
                (kind, application_id),
                |r| r.get(0),
            )
            .optional()?)
    };
    let (own_letter, own_cv) = (own("cover_letter")?, own("cv")?);
    let mut docs = conn.prepare(
        "SELECT id, kind FROM documents WHERE application_id = ?1
         ORDER BY CASE kind WHEN 'cover_letter' THEN 0 WHEN 'motivation' THEN 1 WHEN 'cv' THEN 2 ELSE 3 END, updated_at DESC",
    )?;
    let rows: Vec<(i64, String)> = docs.query_map([application_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut seen_kind = std::collections::HashSet::new();
    if let Some(id) = own_letter {
        out.push(Item::Attachment { id });
        seen_kind.insert("cover_letter".to_string());
    }
    for (id, kind) in &rows {
        if kind == "cv" {
            if let Some(cv) = own_cv {
                if seen_kind.insert("cv".into()) {
                    out.push(Item::Attachment { id: cv });
                }
                continue;
            }
        }
        // je Art nur das zuletzt bearbeitete Dokument
        if seen_kind.insert(kind.clone()) {
            out.push(Item::Document { id: *id });
        }
    }
    if !seen_kind.contains("cv") {
        let pos = out.iter().position(|i| matches!(i, Item::Document { id } if rows.iter().any(|(d, k)| d == id && k == "project_profile"))).unwrap_or(out.len());
        if let Some(id) = own_cv {
            out.insert(pos, Item::Attachment { id });
        } else {
            let master: Option<i64> = conn
                .query_row("SELECT id FROM documents WHERE kind = 'cv' AND is_master = 1 ORDER BY updated_at DESC LIMIT 1", [], |r| r.get(0))
                .optional()?;
            if let Some(id) = master {
                out.insert(pos, Item::Document { id });
            }
        }
    }
    let mut att = conn.prepare(
        "SELECT id FROM attachments WHERE (application_id = ?1 OR application_id IS NULL) AND kind NOT IN ('cover_letter','cv')
         ORDER BY application_id IS NULL, CASE kind WHEN 'reference' THEN 0 WHEN 'certificate' THEN 1 WHEN 'transcript' THEN 2 ELSE 3 END, created_at",
    )?;
    let ids: Vec<i64> = att.query_map([application_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    out.extend(ids.into_iter().map(|id| Item::Attachment { id }));
    out.truncate(MAX_ITEMS);
    Ok(out)
}

/// Lädt alle Teile einer Mappe (unter Sperre der Datenbank; das Zusammenfügen erfolgt danach ohne Sperre).
pub fn collect_parts(conn: &Connection, data_dir: &Path, id: i64) -> AppResult<(String, Vec<Part>, Vec<String>)> {
    let (title, raw): (String, String) = conn
        .query_row("SELECT title, items FROM bundles WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Mappe #{id}")))?;
    let items = read_items(&raw);
    let mut parts = Vec::new();
    let mut warnings = Vec::new();
    let mut problems = Vec::new();
    for item in &items {
        let d = describe(conn, data_dir, item)?;
        let name = d["title"].as_str().unwrap_or_default().to_string();
        match (item, d["status"].as_str().unwrap_or("")) {
            (_, "missing") => problems.push(format!("„{name}“ existiert nicht mehr")),
            (Item::Document { .. }, "not_compiled") => problems.push(format!("„{name}“ wurde noch nicht erfolgreich kompiliert")),
            (Item::Document { id }, status) => {
                if status == "stale" {
                    warnings.push(format!("„{name}“ wurde nach der letzten Kompilierung geändert – es wird das zuletzt kompilierte PDF verwendet"));
                } else if status == "failed" {
                    warnings.push(format!("Die letzte Kompilierung von „{name}“ ist fehlgeschlagen – es wird das letzte erfolgreiche PDF verwendet"));
                }
                parts.push(Part { title: name, data: std::fs::read(document_pdf(data_dir, *id))? });
            }
            (Item::Attachment { id }, _) => parts.push(Part { title: name, data: attachment_data(conn, *id)? }),
        }
    }
    if !problems.is_empty() {
        return validation(problems.join("; "));
    }
    Ok((title, parts, warnings))
}

/// Schreibt die zusammengefügte PDF und vermerkt Seiten/Größe an der Mappe.
pub fn store_build(conn: &Connection, data_dir: &Path, id: i64, titles: &[String], pdf: &[u8], counts: &[usize], warnings: Vec<String>) -> AppResult<Value> {
    let path = bundle_pdf(data_dir, id);
    std::fs::create_dir_all(pdf_dir(data_dir))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, pdf)?;
    std::fs::rename(&tmp, &path)?;
    let pages: usize = counts.iter().sum();
    conn.execute(
        "UPDATE bundles SET last_built_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), pages = ?1, size = ?2 WHERE id = ?3",
        params![pages as i64, pdf.len() as i64, id],
    )?;
    let mut start = 1;
    let parts: Vec<Value> = titles
        .iter()
        .zip(counts)
        .map(|(t, n)| {
            let v = json!({ "title": t, "pages": n, "start_page": start });
            start += n;
            v
        })
        .collect();
    Ok(json!({ "pages": pages, "size": pdf.len(), "parts": parts, "warnings": warnings }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn page_count(bytes: &[u8]) -> usize {
        Document::load_mem(bytes).unwrap().get_pages().len()
    }

    #[test]
    fn merges_in_order_with_bookmarks_and_rejects_bad_input() {
        let a = text_pdf("Anschreiben", &["Sehr geehrte Damen und Herren"], 1);
        let b = text_pdf("Lebenslauf", &["Alex Beispiel"], 2);
        let c = text_pdf("Arbeitszeugnis", &["Herr Beispiel war stets zuverlässig."], 3);
        assert_eq!(inspect(&c).unwrap(), 3);
        let (pdf, counts) = merge(
            "Bewerbungsmappe Prüfung",
            &[Part { title: "Anschreiben".into(), data: a }, Part { title: "Lebenslauf".into(), data: b }, Part { title: "Zeugnis – Prüfung".into(), data: c }],
        )
        .unwrap();
        assert_eq!(counts, vec![1, 2, 3]);
        assert_eq!(page_count(&pdf), 6);
        let doc = Document::load_mem(&pdf).unwrap();
        // Reihenfolge: erste Seite stammt aus dem Anschreiben, letzte aus dem Zeugnis
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        let text = |p: ObjectId| String::from_utf8_lossy(&doc.get_page_content(p).unwrap()).into_owned();
        assert!(text(pages[0]).contains("Anschreiben"));
        assert!(text(pages[5]).contains("Arbeitszeugnis"));
        // Ressourcen (aus dem Seitenbaum geerbt) sind an jeder Seite vorhanden
        assert!(pages.iter().all(|p| doc.get_dictionary(*p).unwrap().has(b"Resources")));
        // Lesezeichen je Teil
        let cat = doc.catalog().unwrap();
        let outlines = doc.get_dictionary(cat.get(b"Outlines").unwrap().as_reference().unwrap()).unwrap();
        assert_eq!(outlines.get(b"Count").unwrap().as_i64().unwrap(), 3);

        assert!(inspect(b"Hallo Welt").is_err(), "keine PDF");
        assert!(inspect(b"%PDF-1.4\n kaputt").is_err(), "beschädigt");
        assert!(merge("x", &[]).is_err());
    }

    #[test]
    fn attachments_and_bundles_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("t.db")).unwrap();
        let mut conn = db.conn();
        conn.execute("INSERT INTO companies (name) VALUES ('Beispiel AG (Demo)')", []).unwrap();
        conn.execute("INSERT INTO applications (company_id, position) VALUES (1, 'Analyst')", []).unwrap();
        conn.execute("INSERT INTO documents (title, kind, application_id) VALUES ('Anschreiben Beispiel', 'cover_letter', 1)", []).unwrap();
        let att = attachment_add(&conn, "C:\\Users\\x\\Arbeitszeugnis_Beispiel.pdf", &text_pdf("Zeugnis", &[], 2), "reference", None).unwrap();
        assert_eq!(att["title"], "Arbeitszeugnis Beispiel");
        assert_eq!(att["file_name"], "Arbeitszeugnis_Beispiel.pdf");
        assert_eq!(att["pages"], 2);
        assert!(attachment_add(&conn, "x.pdf", b"kein pdf", "reference", None).is_err());
        assert!(attachment_add(&conn, "x.pdf", &text_pdf("a", &[], 1), "unbekannt", None).is_err());

        let items = suggest(&conn, 1).unwrap();
        assert_eq!(items, vec![Item::Document { id: 1 }, Item::Attachment { id: 1 }]);
        let bid = bundle_save(&conn, None, Some(1), "Mappe Beispiel AG", &items).unwrap();
        assert!(bundle_save(&conn, Some(bid), Some(1), "x", &[Item::Attachment { id: 1 }, Item::Attachment { id: 1 }]).is_err(), "doppelt");
        assert!(bundle_save(&conn, Some(bid), Some(1), "x", &[Item::Document { id: 99 }]).is_err(), "unbekannt");

        // Dokument ohne kompiliertes PDF blockiert das Zusammenfügen mit klarer Meldung
        let err = collect_parts(&conn, dir.path(), bid).err().unwrap().to_string();
        assert!(err.contains("noch nicht erfolgreich kompiliert"), "{err}");
        std::fs::create_dir_all(pdf_dir(dir.path())).unwrap();
        std::fs::write(document_pdf(dir.path(), 1), text_pdf("Anschreiben", &[], 1)).unwrap();
        conn.execute("UPDATE documents SET last_compiled_at = '2000-01-01T00:00:00.000Z', last_compile_ok = 1", []).unwrap();
        let (title, parts, warnings) = collect_parts(&conn, dir.path(), bid).unwrap();
        assert_eq!(warnings.len(), 1, "nach Kompilierung geändert");
        let titles: Vec<String> = parts.iter().map(|p| p.title.clone()).collect();
        let (pdf, counts) = merge(&title, &parts).unwrap();
        let res = store_build(&conn, dir.path(), bid, &titles, &pdf, &counts, warnings).unwrap();
        assert_eq!(res["pages"], 3);
        assert_eq!(res["parts"][1]["start_page"], 2);
        let list = bundle_list(&conn, dir.path(), Some(1)).unwrap();
        assert_eq!(list[0]["pages"], 3);
        assert!(list[0]["last_built_at"].is_string());
        assert_eq!(list[0]["parts"][0]["status"], "stale");

        // Löschen der Anlage entfernt sie aus der Mappe
        attachment_delete(&mut conn, 1).unwrap();
        let list = bundle_list(&conn, dir.path(), None).unwrap();
        assert_eq!(list[0]["items"].as_array().unwrap().len(), 1);
        bundle_delete(&conn, dir.path(), bid).unwrap();
        assert!(!bundle_pdf(dir.path(), bid).exists());
    }

    #[test]
    fn own_pdfs_for_cover_letter_and_cv_are_suggested_first() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        conn.execute("INSERT INTO companies (name) VALUES ('Beispiel AG')", []).unwrap();
        conn.execute("INSERT INTO applications (company_id, position) VALUES (1, 'Analyst')", []).unwrap();
        conn.execute("INSERT INTO applications (company_id, position) VALUES (1, 'Planer')", []).unwrap();
        let zeugnis = attachment_add(&conn, "Arbeitszeugnis.pdf", &text_pdf("Z", &[], 1), "reference", None).unwrap()["id"].as_i64().unwrap();
        let cv = attachment_add(&conn, "Lebenslauf.pdf", &text_pdf("L", &[], 1), "cv", None).unwrap()["id"].as_i64().unwrap();
        let letter = attachment_add(&conn, "Anschreiben_Beispiel.pdf", &text_pdf("A", &[], 1), "cover_letter", Some(1)).unwrap()["id"].as_i64().unwrap();
        assert_eq!(suggest(&conn, 1).unwrap(), vec![Item::Attachment { id: letter }, Item::Attachment { id: cv }, Item::Attachment { id: zeugnis }]);
        // fremdes Anschreiben wird nicht genommen, allgemeiner Lebenslauf schon
        assert_eq!(suggest(&conn, 2).unwrap(), vec![Item::Attachment { id: cv }, Item::Attachment { id: zeugnis }]);
    }
}

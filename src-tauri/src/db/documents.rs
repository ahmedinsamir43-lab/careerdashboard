//! Dokument-Assets (Fotos, Projektdateien) und ZIP-Projektimport.

use crate::error::{validation, AppError, AppResult};
use crate::latex::{safe_relative_path, WorkFile};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::io::Read;

pub const MAX_ASSET: usize = 15 * 1024 * 1024;
const MAX_ZIP_FILES: usize = 300;
const MAX_ZIP_TOTAL: u64 = 60 * 1024 * 1024;

#[derive(Serialize, Debug)]
pub struct AssetInfo {
    pub id: i64,
    pub document_id: i64,
    pub name: String,
    pub mime: String,
    pub size: i64,
}

pub fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "pdf" => "application/pdf",
        "tex" | "cls" | "sty" | "bib" | "bst" | "txt" | "cfg" | "def" | "md" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Prüft, dass Bilddaten zum angegebenen Typ passen (Magic Bytes).
pub fn check_image(mime: &str, data: &[u8]) -> AppResult<()> {
    let ok = match mime {
        "image/png" => data.starts_with(&[0x89, b'P', b'N', b'G']),
        "image/jpeg" => data.starts_with(&[0xFF, 0xD8, 0xFF]),
        _ => true,
    };
    if ok {
        Ok(())
    } else {
        validation("Dateiinhalt passt nicht zum Bildformat (nur PNG/JPEG)")
    }
}

pub fn put_asset(conn: &Connection, document_id: i64, name: &str, data: &[u8]) -> AppResult<AssetInfo> {
    safe_relative_path(name)?;
    if data.len() > MAX_ASSET {
        return validation("Datei ist zu groß (max. 15 MB)");
    }
    let mime = mime_for(name);
    check_image(mime, data)?;
    conn.execute(
        "INSERT INTO document_assets (document_id, name, mime, size, data) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(document_id, name) DO UPDATE SET mime = excluded.mime, size = excluded.size, data = excluded.data",
        (document_id, name, mime, data.len() as i64, data),
    )?;
    let id: i64 = conn.query_row(
        "SELECT id FROM document_assets WHERE document_id = ?1 AND name = ?2",
        (document_id, name),
        |r| r.get(0),
    )?;
    Ok(AssetInfo { id, document_id, name: name.to_string(), mime: mime.to_string(), size: data.len() as i64 })
}

pub fn list_assets(conn: &Connection, document_id: i64) -> AppResult<Vec<AssetInfo>> {
    let mut st = conn.prepare("SELECT id, document_id, name, mime, size FROM document_assets WHERE document_id = ?1 ORDER BY name")?;
    let rows = st.query_map([document_id], |r| {
        Ok(AssetInfo { id: r.get(0)?, document_id: r.get(1)?, name: r.get(2)?, mime: r.get(3)?, size: r.get(4)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get_asset(conn: &Connection, id: i64) -> AppResult<(String, Vec<u8>)> {
    conn.query_row("SELECT mime, data FROM document_assets WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Datei #{id}")))
}

pub fn work_files(conn: &Connection, document_id: i64) -> AppResult<Vec<WorkFile>> {
    let mut st = conn.prepare("SELECT name, data FROM document_assets WHERE document_id = ?1")?;
    let rows = st.query_map([document_id], |r| Ok(WorkFile { name: r.get(0)?, data: r.get(1)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Art eines importierten LaTeX-Dokuments: Brief (KOMA `scrlttr2`, `letter`-Umgebung) oder Lebenslauf.
pub fn detect_kind(source: &str) -> &'static str {
    let code: String = source.lines().map(|l| l.split('%').next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    if ["{scrlttr2}", "{letter}", "\\opening{", "{dinbrief}"].iter().any(|m| code.contains(m)) {
        "cover_letter"
    } else {
        "cv"
    }
}

/// Legt ein importiertes LaTeX-Projekt als Master-Dokument an (noch nicht freigegeben).
pub fn import_project(conn: &mut Connection, title: &str, kind: &str, project: &ZipProject) -> AppResult<i64> {
    if !["cv", "cover_letter", "motivation", "project_profile"].contains(&kind) {
        return validation(format!("Unbekannte Dokumentart: {kind}"));
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO documents (title, kind, is_master, mode, latex_source, trusted) VALUES (?1, ?2, 1, 'latex', ?3, 0)",
        (title, kind, &project.main_source),
    )?;
    let id = tx.last_insert_rowid();
    for (name, data) in &project.files {
        put_asset(&tx, id, name, data)?;
    }
    tx.commit()?;
    Ok(id)
}

/// Ergebnis eines ZIP-Imports: Hauptdatei + übrige Dateien.
pub struct ZipProject {
    pub main_name: String,
    pub main_source: String,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Liest ein LaTeX-Projekt aus einem ZIP-Archiv. Schutz vor ZIP-Slip (nur sichere relative
/// Pfade), ZIP-Bomben (Datei- und Gesamtgrößenlimit, tatsächliche Bytes werden gezählt).
pub fn read_zip_project<R: std::io::Read + std::io::Seek>(reader: R) -> AppResult<ZipProject> {
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| AppError::Validation(format!("Ungültiges ZIP-Archiv: {e}")))?;
    if zip.len() > MAX_ZIP_FILES {
        return validation(format!("Zu viele Dateien im Archiv (max. {MAX_ZIP_FILES})"));
    }
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| AppError::Validation(format!("ZIP-Eintrag {i}: {e}")))?;
        if f.is_dir() {
            continue;
        }
        let raw = f.name().map_err(|e| AppError::Validation(format!("ZIP-Eintrag {i}: {e}")))?.replace('\\', "/");
        if raw.starts_with("__MACOSX/") || raw.rsplit('/').next().is_some_and(|n| n.starts_with('.')) {
            continue;
        }
        if f.enclosed_name().is_none() {
            return validation(format!("Unsicherer Pfad im Archiv: {raw}"));
        }
        let mut buf = Vec::new();
        let limit = (MAX_ASSET as u64).min(MAX_ZIP_TOTAL - total) + 1;
        (&mut f).take(limit).read_to_end(&mut buf)?;
        if buf.len() as u64 >= limit {
            return validation(format!("Datei zu groß oder Archiv überschreitet {} MB: {raw}", MAX_ZIP_TOTAL / 1024 / 1024));
        }
        total += buf.len() as u64;
        entries.push((raw, buf));
    }
    // Gemeinsamen Wurzelordner entfernen (häufig bei Overleaf-Exporten)
    if let Some(first) = entries.first().and_then(|(n, _)| n.split_once('/').map(|(a, _)| a.to_string())) {
        let prefix = format!("{first}/");
        if entries.iter().all(|(n, _)| n.starts_with(&prefix)) {
            for e in entries.iter_mut() {
                e.0 = e.0[prefix.len()..].to_string();
            }
        }
    }
    for (n, _) in &entries {
        safe_relative_path(n)?;
    }
    let is_main = |n: &str, d: &[u8]| n.ends_with(".tex") && String::from_utf8_lossy(d).contains("\\documentclass");
    let main_idx = entries
        .iter()
        .position(|(n, d)| n == "main.tex" && is_main(n, d))
        .or_else(|| entries.iter().position(|(n, d)| is_main(n, d)))
        .ok_or_else(|| AppError::Validation("Keine .tex-Datei mit \\documentclass gefunden".into()))?;
    let (main_name, main_bytes) = entries.remove(main_idx);
    let main_source = String::from_utf8(main_bytes).map_err(|_| AppError::Validation("Hauptdatei ist nicht UTF-8-kodiert".into()))?;
    Ok(ZipProject { main_name, main_source, files: entries })
}

/// Windows-taugliche Dateinamen (keine reservierten Zeichen/Namen, keine Pfade).
pub fn sanitize_file_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    s = s.trim().trim_matches('.').to_string();
    if s.is_empty() {
        s = "Dokument".into();
    }
    let upper = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "COM1", "LPT1"].contains(&upper.as_str()) {
        s = format!("_{s}");
    }
    s.chars().take(150).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use std::io::{Cursor, Write};

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (n, d) in files {
                w.start_file(*n, opt).unwrap();
                w.write_all(d).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn zip_import_strips_root_and_finds_main() {
        let z = zip_of(&[
            ("cv/main.tex", b"\\documentclass{article}\\input{parts/a}"),
            ("cv/parts/a.tex", b"Hallo"),
            ("cv/foto.jpg", &[0xFF, 0xD8, 0xFF, 0x00]),
        ]);
        let p = read_zip_project(Cursor::new(z)).unwrap();
        assert_eq!(p.main_name, "main.tex");
        let names: Vec<_> = p.files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, vec!["parts/a.tex", "foto.jpg"]);
    }

    #[test]
    fn zip_slip_is_rejected() {
        let z = zip_of(&[("../evil.tex", b"\\documentclass{article}"), ("main.tex", b"\\documentclass{article}")]);
        assert!(read_zip_project(Cursor::new(z)).is_err());
    }

    #[test]
    fn zip_bomb_is_limited() {
        let big = vec![b'a'; MAX_ASSET + 10];
        let z = zip_of(&[("main.tex", b"\\documentclass{article}"), ("big.txt", &big)]);
        assert!(z.len() < 200_000, "stark komprimiert");
        assert!(read_zip_project(Cursor::new(z)).is_err());
    }

    #[test]
    fn assets_roundtrip_and_validation() {
        let db = Db::open_in_memory().unwrap();
        let conn = db.conn();
        conn.execute("INSERT INTO documents (title, kind) VALUES ('CV', 'cv')", []).unwrap();
        let png = [0x89, b'P', b'N', b'G', 1, 2, 3];
        let a = put_asset(&conn, 1, "foto.png", &png).unwrap();
        assert_eq!(a.mime, "image/png");
        assert!(put_asset(&conn, 1, "fake.png", b"<svg/>").is_err());
        assert!(put_asset(&conn, 1, "../x.png", &png).is_err());
        put_asset(&conn, 1, "foto.png", &png).unwrap(); // Upsert
        assert_eq!(list_assets(&conn, 1).unwrap().len(), 1);
        assert_eq!(get_asset(&conn, a.id).unwrap().1, png);
        conn.execute("DELETE FROM documents WHERE id = 1", []).unwrap();
        assert!(list_assets(&conn, 1).unwrap().is_empty(), "Assets werden kaskadierend gelöscht");
    }

    #[test]
    fn file_names_are_sanitized() {
        assert_eq!(sanitize_file_name("Lebenslauf_Dr. Oetker/Bielefeld?.pdf"), "Lebenslauf_Dr. Oetker_Bielefeld_.pdf");
        assert_eq!(sanitize_file_name("CON.pdf"), "_CON.pdf");
        assert_eq!(sanitize_file_name("  "), "Dokument");
    }
}

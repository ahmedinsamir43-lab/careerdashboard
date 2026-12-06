//! Excel-Übersicht (.xlsx) → Bewerbungen. Liest alle Tabellenblätter (Auswahl in der Vorschau) samt Zellfüllfarben
//! (direkt oder über Designfarben + Tönung), erkennt die Kopfzeile an den Spaltennamen und leitet
//! den Status aus Statustext und Zeilenfarbe ab (rot/braun = Absage, lila = Gespräch/Einladung).
//! Unbekannte Daten werden nicht erfunden: Schritte ohne Datum werden als „Datum unbekannt“
//! markiert und in Prozesszeiten nicht mitgezählt.

use crate::error::{validation, AppError, AppResult};
use quick_xml::events::Event;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::sync::LazyLock;

const MAX_FILE: u64 = 20 * 1024 * 1024;
const MAX_PART: u64 = 50 * 1024 * 1024;
const MAX_ROWS: usize = 5000;
/// Markierung in der Statushistorie für Schritte ohne bekanntes Datum.
pub const UNKNOWN_DATE: &str = "Datum unbekannt";

#[derive(Debug, Clone, Default)]
pub struct Cell {
    pub text: String,
    /// Füllfarbe als RGB, falls gesetzt
    pub fill: Option<(u8, u8, u8)>,
}

// ----------------------------------------------------------------------------- XLSX lesen

fn part(zip: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> AppResult<Option<String>> {
    let Ok(f) = zip.by_name(name) else { return Ok(None) };
    if f.size() > MAX_PART {
        return validation("Excel-Datei ist zu groß");
    }
    let mut s = String::new();
    f.take(MAX_PART).read_to_string(&mut s).map_err(|_| AppError::Validation(format!("{name} konnte nicht gelesen werden")))?;
    Ok(Some(s))
}

fn attr(e: &quick_xml::events::BytesStart, key: &[u8]) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == key).and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

fn local(e: &quick_xml::events::BytesStart) -> Vec<u8> {
    e.local_name().as_ref().to_vec()
}

fn hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let s = s.trim_start_matches('#');
    let s = if s.len() == 8 { &s[2..] } else { s };
    (s.len() == 6).then(|| (u8::from_str_radix(&s[0..2], 16).ok(), u8::from_str_radix(&s[2..4], 16).ok(), u8::from_str_radix(&s[4..6], 16).ok())).and_then(|(r, g, b)| Some((r?, g?, b?)))
}

/// Designfarben in Excel-Reihenfolge (0 = lt1, 1 = dk1, 2 = lt2, 3 = dk2, 4–9 = Akzente).
fn theme_colors(xml: &str) -> Vec<(u8, u8, u8)> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut raw: Vec<(String, (u8, u8, u8))> = vec![];
    let mut current = String::new();
    let mut in_scheme = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let n = local(&e);
                match n.as_slice() {
                    b"clrScheme" => in_scheme = true,
                    b"srgbClr" if in_scheme => {
                        if let Some(c) = attr(&e, b"val").and_then(|v| hex_rgb(&v)) {
                            raw.push((current.clone(), c));
                        }
                    }
                    b"sysClr" if in_scheme => {
                        if let Some(c) = attr(&e, b"lastClr").and_then(|v| hex_rgb(&v)) {
                            raw.push((current.clone(), c));
                        }
                    }
                    _ if in_scheme => current = String::from_utf8_lossy(&n).into_owned(),
                    _ => {}
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == b"clrScheme" => break,
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    let get = |k: &str| raw.iter().find(|(n, _)| n == k).map(|x| x.1).unwrap_or((255, 255, 255));
    ["lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"].iter().map(|k| get(k)).collect()
}

fn rgb_to_hsl((r, g, b): (u8, u8, u8)) -> (f64, f64, f64) {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h * 60.0, s, l)
}

fn hsl_to_rgb((h, s, l): (f64, f64, f64)) -> (u8, u8, u8) {
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return (v, v, v);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |t: f64| {
        let t = if t < 0.0 { t + 1.0 } else if t > 1.0 { t - 1.0 } else { t };
        let v = if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p };
        (v * 255.0).round() as u8
    };
    let h = h / 360.0;
    (f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

fn tinted(c: (u8, u8, u8), tint: f64) -> (u8, u8, u8) {
    let (h, s, l) = rgb_to_hsl(c);
    let l = if tint < 0.0 { l * (1.0 + tint) } else { l * (1.0 - tint) + tint };
    hsl_to_rgb((h, s, l.clamp(0.0, 1.0)))
}

struct Styles {
    /// Füllfarbe je Zellformat (cellXfs-Index)
    fill: Vec<Option<(u8, u8, u8)>>,
    /// Datumsformat je Zellformat
    date: Vec<bool>,
}

fn styles(xml: &str, theme: &[(u8, u8, u8)]) -> Styles {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut fills: Vec<Option<(u8, u8, u8)>> = vec![];
    let mut custom_dates: HashMap<u32, bool> = HashMap::new();
    let (mut xf_fill, mut xf_date) = (vec![], vec![]);
    let (mut in_fills, mut in_xfs, mut pattern_solid) = (false, false, false);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match local(&e).as_slice() {
                b"numFmt" => {
                    if let (Some(id), Some(code)) = (attr(&e, b"numFmtId").and_then(|v| v.parse().ok()), attr(&e, b"formatCode")) {
                        let c: String = code.to_lowercase().chars().filter(|ch| !matches!(ch, '"' | '\\')).collect();
                        static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]").unwrap());
                        let c = BRACKETS.replace_all(&c, "").into_owned();
                        custom_dates.insert(id, (c.contains('d') || c.contains('y') || c.contains('j') || c.contains('t')) && !c.contains('#') && !c.contains('0'));
                    }
                }
                b"fills" => in_fills = true,
                b"fill" if in_fills => {
                    fills.push(None);
                    pattern_solid = false;
                }
                b"patternFill" if in_fills => pattern_solid = attr(&e, b"patternType").is_some_and(|p| p != "none"),
                b"fgColor" if in_fills && pattern_solid => {
                    let c = if let Some(rgb) = attr(&e, b"rgb") {
                        hex_rgb(&rgb)
                    } else if let Some(t) = attr(&e, b"theme").and_then(|t| t.parse::<usize>().ok()) {
                        theme.get(t).map(|c| tinted(*c, attr(&e, b"tint").and_then(|x| x.parse().ok()).unwrap_or(0.0)))
                    } else {
                        None
                    };
                    if let Some(last) = fills.last_mut() {
                        *last = c;
                    }
                }
                b"cellXfs" => in_xfs = true,
                b"xf" if in_xfs => {
                    let fid: usize = attr(&e, b"fillId").and_then(|v| v.parse().ok()).unwrap_or(0);
                    let nid: u32 = attr(&e, b"numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0);
                    xf_fill.push(fills.get(fid).copied().flatten());
                    xf_date.push(matches!(nid, 14..=22 | 45..=47) || custom_dates.get(&nid).copied().unwrap_or(false));
                }
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"fills" => in_fills = false,
                b"cellXfs" => in_xfs = false,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    Styles { fill: xf_fill, date: xf_date }
}

fn shared_strings(xml: &str) -> Vec<String> {
    let mut r = quick_xml::Reader::from_str(xml);
    let (mut out, mut cur, mut in_t, mut in_rph) = (vec![], String::new(), false, false);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => match local(&e).as_slice() {
                b"si" => cur.clear(),
                b"t" => in_t = true,
                b"rPh" => in_rph = true,
                _ => {}
            },
            Ok(Event::Empty(e)) if local(&e) == b"si" => out.push(String::new()),
            Ok(Event::Text(t)) if in_t && !in_rph => cur.push_str(&t.unescape().map(|s| s.into_owned()).unwrap_or_default()),
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"si" => out.push(std::mem::take(&mut cur)),
                b"t" => in_t = false,
                b"rPh" => in_rph = false,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// Excel-Seriennummer → Datum (1900-System, inkl. Lotus-Schaltjahrfehler).
fn serial_date(n: f64) -> Option<String> {
    if !(1.0..2_958_466.0).contains(&n) {
        return None;
    }
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    base.checked_add_signed(chrono::Duration::days(n.floor() as i64)).map(|d| d.format("%Y-%m-%d").to_string())
}

fn col_index(r: &str) -> usize {
    r.chars().take_while(|c| c.is_ascii_alphabetic()).fold(0, |a, c| a * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1)).saturating_sub(1)
}

/// Ein Tabellenblatt: Name wie im Reiter, ausgeblendet?, Zeilen mit Zellen (Text + Füllfarbe).
#[derive(Debug, Clone)]
pub struct Sheet {
    pub name: String,
    pub hidden: bool,
    pub rows: Vec<Vec<Cell>>,
}

/// Blätter in Reiter-Reihenfolge: (Name, Pfad im Archiv, ausgeblendet).
fn sheet_list(wb: &str, rels: &str) -> Vec<(String, String, bool)> {
    static SHEET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<(?:\w+:)?sheet\b[^>]*>"#).unwrap());
    static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([\w:]+)="([^"]*)""#).unwrap());
    static REL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<(?:\w+:)?Relationship\b[^>]*>"#).unwrap());
    let attrs = |tag: &str| -> HashMap<String, String> { ATTR.captures_iter(tag).map(|c| (c[1].to_string(), c[2].to_string())).collect() };
    let targets: HashMap<String, String> = REL
        .find_iter(rels)
        .filter_map(|m| {
            let a = attrs(m.as_str());
            Some((a.get("Id")?.clone(), a.get("Target")?.clone()))
        })
        .collect();
    SHEET
        .find_iter(wb)
        .enumerate()
        .filter_map(|(i, m)| {
            let a = attrs(m.as_str());
            let name = xml_unescape(a.get("name")?);
            // Beziehungs-ID: `r:id` (Präfix je nach Programm verschieden)
            let rid = a.iter().find(|(k, _)| k.ends_with(":id")).map(|(_, v)| v);
            let path = rid
                .and_then(|rid| targets.get(rid))
                .map(|t| if let Some(abs) = t.strip_prefix('/') { abs.to_string() } else { format!("xl/{t}") })
                .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", i + 1));
            let hidden = a.get("state").is_some_and(|s| s != "visible");
            Some((name, path, hidden))
        })
        .collect()
}

fn xml_unescape(s: &str) -> String {
    quick_xml::escape::unescape(s).map(|c| c.into_owned()).unwrap_or_else(|_| s.to_string())
}

/// Alle Tabellenblätter (höchstens 50). Datumszellen als `YYYY-MM-DD`.
pub fn read_sheets(bytes: &[u8]) -> AppResult<Vec<Sheet>> {
    if bytes.len() as u64 > MAX_FILE {
        return validation("Excel-Datei ist zu groß (max. 20 MB)");
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| AppError::Validation("Keine gültige Excel-Datei (.xlsx)".into()))?;
    let wb = part(&mut zip, "xl/workbook.xml")?.ok_or_else(|| AppError::Validation("Keine gültige Excel-Datei (.xlsx)".into()))?;
    let rels = part(&mut zip, "xl/_rels/workbook.xml.rels")?.unwrap_or_default();
    let mut list = sheet_list(&wb, &rels);
    if list.is_empty() {
        list.push(("Tabelle1".into(), "xl/worksheets/sheet1.xml".into(), false));
    }
    let theme = part(&mut zip, "xl/theme/theme1.xml")?.map(|t| theme_colors(&t)).unwrap_or_default();
    let st = part(&mut zip, "xl/styles.xml")?.map(|s| styles(&s, &theme)).unwrap_or(Styles { fill: vec![], date: vec![] });
    let ss = part(&mut zip, "xl/sharedStrings.xml")?.map(|s| shared_strings(&s)).unwrap_or_default();
    let mut out = vec![];
    for (name, path, hidden) in list.into_iter().take(50) {
        // Diagramm- oder Makroblätter haben kein Arbeitsblatt-XML → leer
        let rows = match part(&mut zip, &path)? {
            Some(xml) => parse_sheet(&xml, &st, &ss)?,
            None => vec![],
        };
        out.push(Sheet { name, hidden, rows });
    }
    Ok(out)
}

/// Erstes Tabellenblatt (Tests und einfache Aufrufer).
pub fn read_xlsx(bytes: &[u8]) -> AppResult<Vec<Vec<Cell>>> {
    Ok(read_sheets(bytes)?.into_iter().next().map(|s| s.rows).unwrap_or_default())
}

fn parse_sheet(xml: &str, st: &Styles, ss: &[String]) -> AppResult<Vec<Vec<Cell>>> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut rows: Vec<Vec<Cell>> = vec![];
    let (mut row_no, mut row_style): (usize, Option<usize>) = (0, None);
    let (mut c_col, mut c_style, mut c_type, mut val, mut in_v, mut in_is_t) = (0usize, None::<usize>, String::new(), String::new(), false, false);
    let put = |rows: &mut Vec<Vec<Cell>>, row_no: usize, col: usize, cell: Cell| {
        if row_no == 0 || row_no > MAX_ROWS || col > 200 {
            return;
        }
        while rows.len() < row_no {
            rows.push(vec![]);
        }
        let row = &mut rows[row_no - 1];
        while row.len() <= col {
            row.push(Cell::default());
        }
        row[col] = cell;
    };
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if local(&e) == b"row" => {
                row_no = attr(&e, b"r").and_then(|v| v.parse().ok()).unwrap_or(row_no + 1);
                row_style = attr(&e, b"s").and_then(|v| v.parse().ok()).filter(|_| attr(&e, b"customFormat").is_some_and(|v| v == "1" || v == "true"));
                if row_no > MAX_ROWS {
                    break;
                }
            }
            Ok(Event::Start(e)) if local(&e) == b"c" => {
                c_col = attr(&e, b"r").map(|v| col_index(&v)).unwrap_or(0);
                c_style = attr(&e, b"s").and_then(|v| v.parse().ok()).or(row_style);
                c_type = attr(&e, b"t").unwrap_or_default();
                val.clear();
            }
            Ok(Event::Empty(e)) if local(&e) == b"c" => {
                let s = attr(&e, b"s").and_then(|v| v.parse::<usize>().ok()).or(row_style);
                let fill = s.and_then(|s| st.fill.get(s).copied().flatten());
                if fill.is_some() {
                    put(&mut rows, row_no, attr(&e, b"r").map(|v| col_index(&v)).unwrap_or(0), Cell { text: String::new(), fill });
                }
            }
            Ok(Event::Start(e)) if local(&e) == b"v" => in_v = true,
            Ok(Event::Start(e)) if local(&e) == b"t" && c_type == "inlineStr" => in_is_t = true,
            Ok(Event::Text(t)) if in_v || in_is_t => val.push_str(&t.unescape().map(|s| s.into_owned()).unwrap_or_default()),
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"v" => in_v = false,
                b"t" => in_is_t = false,
                b"c" => {
                    let text = match c_type.as_str() {
                        "s" => val.trim().parse::<usize>().ok().and_then(|i| ss.get(i).cloned()).unwrap_or_default(),
                        "b" => if val.trim() == "1" { "WAHR".into() } else { "FALSCH".into() },
                        "e" => String::new(),
                        "str" | "inlineStr" => val.clone(),
                        _ => {
                            let is_date = c_style.and_then(|s| st.date.get(s).copied()).unwrap_or(false);
                            match val.trim().parse::<f64>() {
                                Ok(n) if is_date => serial_date(n).unwrap_or_else(|| val.clone()),
                                Ok(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", n as i64),
                                Ok(n) => format!("{n}"),
                                Err(_) => val.clone(),
                            }
                        }
                    };
                    let fill = c_style.and_then(|s| st.fill.get(s).copied().flatten());
                    put(&mut rows, row_no, c_col, Cell { text, fill });
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return validation(format!("Tabellenblatt fehlerhaft: {e}")),
            _ => {}
        }
    }
    Ok(rows)
}

// ----------------------------------------------------------------------------- Zuordnung

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tone {
    /// rot, braun, orange
    Red,
    /// lila, violett, magenta
    Purple,
    Green,
    /// weiß, grau, keine Farbe
    Neutral,
    Other,
}

pub fn tone(c: Option<(u8, u8, u8)>) -> Tone {
    let Some(c) = c else { return Tone::Neutral };
    let (h, s, l) = rgb_to_hsl(c);
    if s < 0.12 || !(0.08..=0.94).contains(&l) {
        Tone::Neutral
    } else if (255.0..335.0).contains(&h) {
        Tone::Purple
    } else if !(42.0..335.0).contains(&h) {
        Tone::Red
    } else if (75.0..170.0).contains(&h) {
        Tone::Green
    } else {
        Tone::Other
    }
}

#[derive(Default, Clone, Copy)]
struct Cols {
    position: Option<usize>,
    company: Option<usize>,
    location: Option<usize>,
    applied: Option<usize>,
    phone: Option<usize>,
    interview: Option<usize>,
    contact: Option<usize>,
    source: Option<usize>,
    salary: Option<usize>,
    notes: Option<usize>,
    status: Option<usize>,
}

fn norm(s: &str) -> String {
    s.to_lowercase().replace('\u{ad}', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn header(row: &[Cell]) -> Option<Cols> {
    let h: Vec<String> = row.iter().map(|c| norm(&c.text)).collect();
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).map(String::from).collect::<Vec<_>>();
    let find = |pred: &dyn Fn(&str) -> bool, taken: &[Option<usize>]| h.iter().position(|x| !x.is_empty() && pred(x)).filter(|i| !taken.contains(&Some(*i)));
    let mut c = Cols::default();
    c.position = find(&|x| ["stelle", "position", "stellenbezeichnung", "job", "jobtitel", "titel"].iter().any(|k| words(x).iter().any(|w| w == k)) || x.starts_with("stelle"), &[]);
    c.company = find(&|x| ["unternehmen", "firma", "arbeitgeber", "company"].iter().any(|k| x.contains(k)), &[c.position]);
    if c.position.is_none() || c.company.is_none() {
        return None;
    }
    let t = |c: &Cols| [c.position, c.company, c.location, c.applied, c.phone, c.interview, c.contact, c.source, c.salary, c.notes, c.status];
    c.interview = find(&|x| ["vorstellungsgespräch", "vorstellungs gespräch", "vorstellungs", "interview", "gesprächstermin"].iter().any(|k| x.contains(k)), &t(&c));
    c.phone = find(&|x| x.contains("telefon") || x.contains("erstgespräch"), &t(&c));
    c.applied = find(&|x| ["bewerbungsdatum", "beworben", "versendet", "versand", "bewerbung am", "datum der bewerbung"].iter().any(|k| x.contains(k)), &t(&c)).or_else(|| find(&|x| x == "datum", &t(&c)));
    c.location = find(&|x| words(x).iter().any(|w| ["ort", "standort", "stadt", "location", "arbeitsort"].contains(&w.as_str())), &t(&c));
    c.contact = find(&|x| x.contains("ansprechpartner") || x.contains("kontakt"), &t(&c));
    c.source = find(&|x| ["portal", "quelle", "plattform", "jobbörse", "gefunden"].iter().any(|k| x.contains(k)), &t(&c));
    c.salary = find(&|x| x.contains("gehalt") || x.contains("salary"), &t(&c));
    c.status = find(&|x| x.starts_with("status") || x == "stand", &t(&c));
    c.notes = find(&|x| ["weitere infos", "infos", "notiz", "bemerkung", "kommentar", "anmerkung"].iter().any(|k| x.contains(k)), &t(&c));
    Some(c)
}

/// Datum aus Excel-Zelle (bereits `YYYY-MM-DD`) oder Text („16.06.2026“, „16.6.26“, „2026-06-16“).
pub fn parse_date(s: &str) -> Option<String> {
    static ISO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{4})-(\d{1,2})-(\d{1,2})\b").unwrap());
    static DE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})\.(\d{1,2})\.(\d{2,4})\b").unwrap());
    let (y, m, d) = if let Some(c) = ISO.captures(s) {
        (c[1].parse::<i32>().ok()?, c[2].parse::<u32>().ok()?, c[3].parse::<u32>().ok()?)
    } else {
        let c = DE.captures(s)?;
        let y: i32 = c[3].parse().ok()?;
        (if y < 100 { 2000 + y } else { y }, c[2].parse().ok()?, c[1].parse().ok()?)
    };
    chrono::NaiveDate::from_ymd_opt(y, m, d).filter(|d| (2000..=2100).contains(&chrono::Datelike::year(d))).map(|d| d.format("%Y-%m-%d").to_string())
}

/// Jahresgehalt aus Freitext: „52000“, „50000-55000“, „64000 VB“, „43.000€ - 61.000€“, „52k“.
/// Stunden- und Monatsangaben werden nicht umgerechnet (None).
pub fn parse_salary(s: &str) -> Option<(i64, i64)> {
    static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,3}(?:[.\s]\d{3})+|\d+)(?:[,]\d+)?\s*(k|tsd|t€)?").unwrap());
    let l = s.to_lowercase();
    if ["stunde", "/h", "std", "monat", "mtl", "/m"].iter().any(|k| l.contains(k)) {
        return None;
    }
    let nums: Vec<i64> = NUM
        .captures_iter(&l)
        .filter_map(|c| {
            let n: i64 = c[1].replace(['.', ' '], "").parse().ok()?;
            Some(if c.get(2).is_some() && n < 1000 { n * 1000 } else { n })
        })
        .filter(|n| (10_000..=1_000_000).contains(n))
        .collect();
    match nums.as_slice() {
        [a] => Some((*a, *a)),
        [a, b, ..] => Some(((*a).min(*b), (*a).max(*b))),
        _ => None,
    }
}

/// Ein Schritt im Verlauf: Status, Datum (falls bekannt).
pub type Step = (&'static str, Option<String>);

#[derive(Debug, Clone)]
pub struct Row {
    pub row: usize,
    pub position: String,
    pub company: String,
    pub location: String,
    pub applied_on: Option<String>,
    pub contact: String,
    pub source: String,
    pub salary: Option<(i64, i64)>,
    pub notes: String,
    pub status_text: String,
    pub tone: Tone,
    pub status: &'static str,
    pub steps: Vec<Step>,
    pub warnings: Vec<String>,
}

fn status_of(text: &str, tone: Tone, phone: bool, interview: bool) -> (&'static str, Vec<String>) {
    let t = text.to_lowercase();
    let has = |xs: &[&str]| xs.iter().any(|x| t.contains(x));
    let mut warn = vec![];
    let final_ = if has(&["angenommen", "unterschrieben", "vertrag"]) {
        "accepted"
    } else if has(&["angebot", "zusage"]) {
        "offer"
    } else if has(&["zurückgezogen", "zurueckgezogen", "abgebrochen"]) {
        "withdrawn"
    } else if has(&["absage", "abgelehnt", "abgesagt"]) || (t.trim().is_empty() && tone == Tone::Red) {
        "rejected"
    } else if interview || tone == Tone::Purple || has(&["gespräch", "interview", "einladung", "vorstellung"]) {
        if has(&["zweit", "2."]) { "second_interview" } else { "interview" }
    } else if phone {
        "screening"
    } else {
        "applied"
    };
    if tone == Tone::Red && has(&["offen"]) {
        warn.push("Zeile ist rot markiert, Status lautet „offen“ – Statustext verwendet".into());
    }
    (final_, warn)
}

fn txt(row: &[Cell], i: Option<usize>) -> String {
    i.and_then(|i| row.get(i)).map(|c| c.text.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// Liest die Bewerbungszeilen. Rückgabe: (Zeilen, Hinweise zur Datei).
pub fn rows_of(sheet: &[Vec<Cell>]) -> AppResult<(Vec<Row>, Vec<String>)> {
    let (hi, cols) = sheet.iter().take(30).enumerate().find_map(|(i, r)| header(r).map(|c| (i, c))).ok_or_else(|| {
        AppError::Validation("Keine Kopfzeile mit „Stelle“ und „Unternehmen“ gefunden (erste 30 Zeilen)".into())
    })?;
    let mut notes = vec![];
    for (name, c) in [("Bewerbungsdatum", cols.applied), ("Status", cols.status)] {
        if c.is_none() {
            notes.push(format!("Spalte „{name}“ nicht gefunden"));
        }
    }
    let mut out = vec![];
    let mut colored = 0;
    for (i, r) in sheet.iter().enumerate().skip(hi + 1) {
        let (position, company) = (txt(r, cols.position), txt(r, cols.company));
        if position.is_empty() && company.is_empty() {
            continue;
        }
        let mut warnings = vec![];
        if position.is_empty() || company.is_empty() {
            notes.push(format!("Zeile {}: {} fehlt – übersprungen", i + 1, if position.is_empty() { "Stelle" } else { "Unternehmen" }));
            continue;
        }
        // Zeilenfarbe: Stelle/Unternehmen (die Statusspalte ist oft eigens eingefärbt)
        let fill = [cols.position, cols.company, cols.location, cols.applied].iter().flatten().filter_map(|c| r.get(*c).and_then(|x| x.fill)).next();
        let tn = tone(fill);
        if tn != Tone::Neutral {
            colored += 1;
        }
        let applied_raw = txt(r, cols.applied);
        let applied_on = parse_date(&applied_raw);
        if applied_on.is_none() && !applied_raw.is_empty() {
            warnings.push(format!("Bewerbungsdatum „{applied_raw}“ nicht erkannt"));
        }
        let (phone_raw, iv_raw) = (txt(r, cols.phone), txt(r, cols.interview));
        let phone_on = parse_date(&phone_raw);
        let iv_on = parse_date(&iv_raw);
        let status_text = txt(r, cols.status);
        let (status, mut w) = status_of(&status_text, tn, !phone_raw.is_empty(), !iv_raw.is_empty());
        warnings.append(&mut w);
        // Verlauf: beworben → (Telefonat) → (Gespräch) → Ergebnis
        let mut steps: Vec<Step> = vec![("applied", applied_on.clone())];
        let reached_iv = matches!(status, "interview" | "second_interview" | "offer" | "accepted") || tn == Tone::Purple || !iv_raw.is_empty();
        if !phone_raw.is_empty() {
            steps.push(("screening", phone_on.clone()));
        }
        if reached_iv {
            steps.push(("interview", iv_on.clone()));
        }
        if (status == "second_interview" || !matches!(status, "interview" | "screening" | "applied")) && steps.last().map(|s| s.0) != Some(status) {
            steps.push((status, None));
        }
        let salary_raw = txt(r, cols.salary);
        let salary = parse_salary(&salary_raw);
        let mut note_lines = vec![];
        let info = txt(r, cols.notes);
        if !info.is_empty() {
            note_lines.push(info);
        }
        if !salary_raw.is_empty() {
            note_lines.push(format!("Gehaltsangabe: {salary_raw}"));
        }
        if !phone_raw.is_empty() && phone_on.is_none() {
            note_lines.push(format!("Telefonisches Erstgespräch: {phone_raw}"));
        }
        if !iv_raw.is_empty() && iv_on.is_none() {
            note_lines.push(format!("Vorstellungsgespräch: {iv_raw}"));
        }
        note_lines.push(format!("Aus Excel übernommen (Zeile {}{})", i + 1, if status_text.is_empty() { String::new() } else { format!(", Status „{status_text}“") }));
        out.push(Row {
            row: i + 1,
            position: position.chars().take(300).collect(),
            company: company.chars().take(300).collect(),
            location: txt(r, cols.location).chars().take(200).collect(),
            applied_on,
            contact: txt(r, cols.contact).chars().take(200).collect(),
            source: txt(r, cols.source).chars().take(200).collect(),
            salary,
            notes: note_lines.join("\n"),
            status_text,
            tone: tn,
            status,
            steps,
            warnings,
        });
    }
    if !out.is_empty() && colored == 0 {
        notes.push("Keine Zeilenfarben erkannt (z. B. bedingte Formatierung) – Status nur aus der Spalte „Status“".into());
    }
    Ok((out, notes))
}

pub fn tone_key(t: Tone) -> &'static str {
    match t {
        Tone::Red => "red",
        Tone::Purple => "purple",
        Tone::Green => "green",
        Tone::Neutral => "none",
        Tone::Other => "other",
    }
}

fn key(company: &str, position: &str, applied: Option<&str>) -> String {
    format!("{}|{}|{}", norm(company), norm(position), applied.unwrap_or(""))
}

/// Zeilen-ID über alle Blätter: Blattindex × 100 000 + Zeilennummer (MAX_ROWS < 100 000).
const SHEET_STRIDE: usize = 100_000;

/// Bewerbungszeilen aller Blätter mit Kopfzeile und je Blatt eine Beschreibung für die Auswahl.
/// (Blattindex, Blattname, Zeile)
type SheetRow = (usize, String, Row);

fn all_rows(bytes: &[u8]) -> AppResult<(Vec<SheetRow>, Vec<Value>)> {
    let sheets = read_sheets(bytes)?;
    let (mut rows, mut info) = (vec![], vec![]);
    for (i, sh) in sheets.iter().enumerate() {
        let filled = sh.rows.iter().any(|r| r.iter().any(|c| !c.text.trim().is_empty()));
        let res = if filled { rows_of(&sh.rows) } else { validation("Blatt ist leer") };
        match res {
            Ok((found, notes)) => {
                info.push(json!({ "index": i, "name": sh.name, "hidden": sh.hidden, "rows": found.len(), "usable": !found.is_empty(), "reason": if found.is_empty() { Some("Keine Bewerbungszeilen") } else { None }, "notes": notes }));
                rows.extend(found.into_iter().map(|r| (i, sh.name.clone(), r)));
            }
            Err(e) => info.push(json!({ "index": i, "name": sh.name, "hidden": sh.hidden, "rows": 0, "usable": false, "reason": e.to_string(), "notes": [] })),
        }
    }
    Ok((rows, info))
}

/// Vorschau: Blätter zur Auswahl, Zeilen mit Statusvorschlag und Kennzeichnung bereits vorhandener Bewerbungen.
pub fn preview(conn: &rusqlite::Connection, bytes: &[u8], file: &str) -> AppResult<Value> {
    let (rows, sheets) = all_rows(bytes)?;
    if rows.is_empty() {
        let why = sheets.iter().filter_map(|s| Some(format!("„{}“: {}", s["name"].as_str()?, s["reason"].as_str()?))).collect::<Vec<_>>().join(" · ");
        return validation(format!("Keine Bewerbungen gefunden. {why}"));
    }
    let existing = existing_keys(conn)?;
    let mut seen: HashMap<String, String> = HashMap::new();
    let items: Vec<Value> = rows
        .iter()
        .map(|(si, sheet, r)| {
            let k = key(&r.company, &r.position, r.applied_on.as_deref());
            let mut warnings = r.warnings.clone();
            if let Some(first) = seen.get(&k) {
                warnings.push(format!("Steht auch auf {first} – wird nur einmal angelegt"));
            } else {
                seen.insert(k.clone(), format!("Blatt „{sheet}“, Zeile {}", r.row));
            }
            json!({
                "id": si * SHEET_STRIDE + r.row, "sheet": sheet, "sheet_index": si,
                "row": r.row, "position": r.position, "company": r.company, "location": r.location,
                "applied_on": r.applied_on, "contact": r.contact, "source": r.source,
                "salary_min": r.salary.map(|s| s.0), "salary_max": r.salary.map(|s| s.1),
                "status_text": r.status_text, "color": tone_key(r.tone), "status": r.status,
                "steps": r.steps.iter().map(|(s, d)| json!({"status": s, "date": d})).collect::<Vec<_>>(),
                "warnings": warnings,
                "exists": existing.contains(&k),
            })
        })
        .collect();
    Ok(json!({ "file": file, "sheets": sheets, "rows": items }))
}

fn existing_keys(conn: &rusqlite::Connection) -> AppResult<std::collections::HashSet<String>> {
    let mut st = conn.prepare("SELECT c.name, a.position, a.applied_on FROM applications a JOIN companies c ON c.id = a.company_id")?;
    let v = st.query_map([], |r| Ok(key(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?.as_deref())))?;
    Ok(v.collect::<Result<_, _>>()?)
}

/// Übernimmt die gewählten Zeilen (IDs aus der Vorschau: Blatt × 100 000 + Zeile) in einer Transaktion; vorhandene werden übersprungen.
pub fn apply(conn: &mut rusqlite::Connection, bytes: &[u8], selected: &[usize]) -> AppResult<Value> {
    let (rows, _) = all_rows(bytes)?;
    let mut existing = existing_keys(conn)?;
    let tx = conn.transaction()?;
    let (mut created, mut skipped) = (0, 0);
    for (_, _, r) in rows.iter().filter(|(si, _, r)| selected.contains(&(si * SHEET_STRIDE + r.row))) {
        let k = key(&r.company, &r.position, r.applied_on.as_deref());
        if !existing.insert(k) {
            skipped += 1;
            continue;
        }
        let mut data = serde_json::Map::new();
        data.insert("company_name".into(), json!(r.company));
        data.insert("position".into(), json!(r.position));
        data.insert("location".into(), json!(r.location));
        data.insert("source".into(), json!(r.source));
        data.insert("contact_name".into(), json!(r.contact));
        data.insert("notes".into(), json!(r.notes));
        if let Some(d) = &r.applied_on {
            data.insert("applied_on".into(), json!(d));
        }
        if let Some((lo, hi)) = r.salary {
            data.insert("salary_min".into(), json!(lo));
            data.insert("salary_max".into(), json!(hi));
        }
        crate::db::applications::import_with_history(&tx, data, &r.steps)?;
        created += 1;
    }
    tx.commit()?;
    Ok(json!({ "created": created, "skipped": skipped }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/excel/bewerbungsstatus.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn helpers() {
        assert_eq!(parse_date("16.06.2026").as_deref(), Some("2026-06-16"));
        assert_eq!(parse_date("2026-11-17").as_deref(), Some("2026-11-17"));
        assert_eq!(parse_date("1.7.26").as_deref(), Some("2026-07-01"));
        assert_eq!(parse_date("ja"), None);
        assert_eq!(parse_salary("52000"), Some((52000, 52000)));
        assert_eq!(parse_salary("52000 VB"), Some((52000, 52000)));
        assert_eq!(parse_salary("50000-55000"), Some((50000, 55000)));
        assert_eq!(parse_salary("43.000€ - 61.000€"), Some((43000, 61000)));
        assert_eq!(parse_salary("52k"), Some((52000, 52000)));
        assert_eq!(parse_salary("18 €/Stunde"), None);
        assert_eq!(parse_salary("3.300 € – 4.500 € pro Monat"), None);
        assert_eq!(serial_date(46189.0).as_deref(), Some("2026-06-16"));
        assert_eq!(tone(Some((0xC0, 0x8C, 0x78))), Tone::Red, "braun-rot");
        assert_eq!(tone(Some((0xA6, 0x4C, 0xA6))), Tone::Purple);
        assert_eq!(tone(Some((0x70, 0x30, 0xA0))), Tone::Purple);
        assert_eq!(tone(Some((0xD9, 0xD9, 0xD9))), Tone::Neutral);
        assert_eq!(tone(Some((0x92, 0xD0, 0x50))), Tone::Green);
        assert_eq!(tone(None), Tone::Neutral);
        assert!(tinted((0x70, 0x30, 0xA0), 0.4).0 > 0x70);
    }

    #[test]
    fn fixture_rows_and_statuses() {
        let sheet = read_xlsx(&fixture()).unwrap();
        let (rows, notes) = rows_of(&sheet).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let by = |c: &str| rows.iter().find(|r| r.company == c).unwrap_or_else(|| panic!("{c} fehlt"));
        assert_eq!(rows.len(), 8);
        // rot + „absage“
        let a = by("Nordlicht Logistik GmbH");
        assert_eq!((a.status, a.tone, a.applied_on.as_deref()), ("rejected", Tone::Red, Some("2026-06-16")));
        assert_eq!(a.steps, vec![("applied", Some("2026-06-16".into())), ("rejected", None)]);
        assert_eq!(a.salary, Some((50000, 55000)));
        assert_eq!(a.position, "Trainee Logistikplanung (m/w/d)", "Zeilenumbrüche in Zellen werden zu Leerzeichen");
        // lila + „offen“ → Gespräch
        let b = by("Kranich Mobility AG");
        assert_eq!((b.status, b.tone), ("interview", Tone::Purple));
        assert_eq!(b.steps, vec![("applied", Some("2026-11-18".into())), ("interview", None)]);
        assert_eq!(b.salary, Some((52000, 52000)));
        // lila + „absage“ → Gespräch, dann Absage
        let c = by("Werkhof Logistik GmbH");
        assert_eq!(c.status, "rejected");
        assert_eq!(c.steps, vec![("applied", Some("2026-07-07".into())), ("interview", Some("2026-07-21".into())), ("rejected", None)]);
        // weiß/grau + „offen“
        let d = by("Hafenkontor AG");
        assert_eq!((d.status, d.tone), ("applied", Tone::Neutral));
        assert_eq!(d.contact, "Frau Beispiel");
        assert_eq!(d.source, "LinkedIn");
        // Designfarbe (Akzent + Tönung) als Lila
        assert_eq!(by("Theme Farben GmbH").tone, Tone::Purple);
        // Datum als Text, Telefonat ohne Datum
        let e = by("Textdatum KG");
        assert_eq!(e.applied_on.as_deref(), Some("2026-08-12"));
        assert_eq!(e.status, "screening");
        assert!(e.notes.contains("Telefonisches Erstgespräch: ja"));
        // Stundenlohn bleibt Notiz
        let f = by("Stundenlohn GmbH");
        assert_eq!(f.salary, None);
        assert!(f.notes.contains("Gehaltsangabe: 18 €/Stunde"));
        // rot ohne Statustext → Absage
        assert_eq!(by("Ohne Status GmbH").status, "rejected");
    }

    #[test]
    fn import_is_idempotent_and_history_dated() {
        let db = crate::db::Db::open_in_memory().unwrap();
        let bytes = fixture();
        let all: Vec<usize> = rows_of(&read_xlsx(&bytes).unwrap()).unwrap().0.iter().map(|r| r.row).collect();
        let r = apply(&mut db.conn(), &bytes, &all).unwrap();
        assert_eq!(r["created"], 8);
        let again = apply(&mut db.conn(), &bytes, &all).unwrap();
        assert_eq!((again["created"].as_i64(), again["skipped"].as_i64()), (Some(0), Some(8)));
        let p = preview(&db.conn(), &bytes, "x.xlsx").unwrap();
        assert!(p["rows"].as_array().unwrap().iter().all(|r| r["exists"] == true));
        let conn = db.conn();
        let id: i64 = conn.query_row("SELECT a.id FROM applications a JOIN companies c ON c.id = a.company_id WHERE c.name = 'Werkhof Logistik GmbH'", [], |r| r.get(0)).unwrap();
        let hist: Vec<(Option<String>, String, String, String, String)> = conn
            .prepare("SELECT from_status, to_status, substr(changed_at,1,10), source, note FROM application_status_history WHERE application_id = ?1 ORDER BY id")
            .unwrap()
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(hist.len(), 3);
        assert_eq!((hist[0].0.clone(), hist[0].1.as_str(), hist[0].2.as_str(), hist[0].3.as_str()), (None, "applied", "2026-07-07", "import"));
        assert_eq!((hist[1].1.as_str(), hist[1].2.as_str()), ("interview", "2026-07-21"));
        assert_eq!(hist[2].1, "rejected");
        assert!(hist[2].4.contains(UNKNOWN_DATE));
        let (status, applied, smin): (String, String, Option<i64>) = conn.query_row("SELECT status, applied_on, salary_min FROM applications WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!((status.as_str(), applied.as_str(), smin), ("rejected", "2026-07-07", None));
        // Analytics: Funnel zählt das Gespräch, Prozesszeit nur mit bekanntem Datum
        let rep = crate::analytics::report(&conn, &crate::analytics::Period { from: "2000-01-01".into(), to: "2100-01-01".into() }).unwrap();
        assert_eq!(rep["applications"]["submitted"], 8);
        assert_eq!(rep["applications"]["rejected"], 4);
        // lila + Absage (Werkhof) = Absage nach Gespräch; rot + Absage = direkte Absage
        assert_eq!((rep["applications"]["rejected_after_invite"].as_i64(), rep["applications"]["rejected_direct"].as_i64()), (Some(1), Some(3)));
        assert_eq!(rep["applications"]["interviews"], 3);
        let iv = rep["funnel"].as_array().unwrap().iter().find(|f| f["status"] == "interview").unwrap();
        assert_eq!(iv["count"], 3, "{rep:#}");
        let rejection = rep["process"].as_array().unwrap().iter().find(|p| p["key"] == "sent_to_rejection").unwrap();
        assert_eq!(rejection["n"], 0, "Absagen ohne Datum zählen nicht in Prozesszeiten: {rejection}");
        let months = rep["timeline"].as_array().unwrap();
        let nov = months.iter().find(|m| m["month"] == "2026-11").unwrap();
        assert_eq!((nov["sent"].as_i64(), nov["invited"].as_i64()), (Some(2), Some(1)));
    }

    #[test]
    fn purple_with_rejection_counts_as_interview() {
        let c = |t: &str, f: Option<(u8, u8, u8)>| Cell { text: t.into(), fill: f };
        let (lila, rot) = (Some((0xA6, 0x4C, 0xA6)), Some((0xC5, 0x9A, 0x86)));
        let sheet = vec![
            vec![c("Stelle", None), c("Unternehmen", None), c("Bewerbungsdatum", None), c("Status", None)],
            vec![c("Order Manager", lila), c("Lila GmbH", lila), c("13.12.2025", lila), c("Absage", lila)],
            vec![c("Einkäufer", rot), c("Rot GmbH", rot), c("13.12.2025", rot), c("Absage", rot)],
        ];
        let (rows, _) = rows_of(&sheet).unwrap();
        assert_eq!(rows[0].steps, vec![("applied", Some("2025-12-13".into())), ("interview", None), ("rejected", None)]);
        assert_eq!(rows[1].steps, vec![("applied", Some("2025-12-13".into())), ("rejected", None)]);
    }

    #[test]
    fn several_sheets_with_choice() {
        let bytes = std::fs::read(format!("{}/tests/fixtures/excel/mehrere_blaetter.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let sheets = read_sheets(&bytes).unwrap();
        let names: Vec<(&str, bool)> = sheets.iter().map(|s| (s.name.as_str(), s.hidden)).collect();
        assert_eq!(names, vec![("Notizen", false), ("2025", false), ("2026", false), ("Archiv alt", true)]);
        let db = crate::db::Db::open_in_memory().unwrap();
        let p = preview(&db.conn(), &bytes, "x.xlsx").unwrap();
        let info = p["sheets"].as_array().unwrap();
        assert_eq!(info[0]["usable"], false, "Notizblatt ohne Kopfzeile: {}", info[0]);
        assert!(info[0]["reason"].as_str().unwrap().contains("Kopfzeile"));
        assert_eq!((info[1]["rows"].as_i64(), info[2]["rows"].as_i64(), info[3]["rows"].as_i64()), (Some(2), Some(2), Some(1)));
        assert_eq!(info[3]["hidden"], true);
        let rows = p["rows"].as_array().unwrap();
        let ids: Vec<usize> = rows.iter().map(|r| r["id"].as_u64().unwrap() as usize).collect();
        assert_eq!(ids, vec![100_002, 100_003, 200_002, 200_003, 300_002]);
        assert_eq!(rows[1]["sheet"], "2025");
        // doppelte Bewerbung auf zwei Blättern wird gemeldet
        assert!(rows[3]["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("Blatt „2025“, Zeile 3")));
        // nur Blatt 2026 übernehmen
        let r = apply(&mut db.conn(), &bytes, &[200_002, 200_003]).unwrap();
        assert_eq!(r["created"], 2);
        // danach 2025: die Doppelte wird übersprungen
        let r = apply(&mut db.conn(), &bytes, &[100_002, 100_003]).unwrap();
        assert_eq!((r["created"].as_i64(), r["skipped"].as_i64()), (Some(1), Some(1)));
        let n: i64 = db.conn().query_row("SELECT COUNT(*) FROM applications", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 3, "ausgeblendetes Blatt nicht übernommen");
    }
}

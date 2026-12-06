// Desktop-E2E Phase 10: schlanker Modus, Excel-Übersicht übernehmen (fiktive Testdateien, Blattauswahl), Wiederholung ohne Dubletten,
// Schnellbearbeitung per Taste mit Rückgängig (Statushistorie in SQLite), Analytics-Kacheln und Monatsverlauf.
// Der Dateidialog ist unter Xvfb nicht bedienbar → der zuletzt gewählte Pfad wird direkt in SQLite gesetzt
// und über „erneut einlesen“ geladen (gleicher Rust-Pfad wie nach der Dateiauswahl).
// Start: xvfb-run tauri-driver &  ·  CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-excel.mjs
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
const BASE = 'http://127.0.0.1:4444';
const APP = process.env.CAREER_OS_BIN ?? new URL('../src-tauri/target/debug/career-os', import.meta.url).pathname;
const DATA = path.join(os.homedir(), '.local/share/de.careeros.app');
const DB = path.join(DATA, 'careeros.db');
fs.rmSync(DATA, { recursive: true, force: true });
const wd = async (method, p, body) => {
  const r = await fetch(BASE + p, { method, headers: { 'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
  const j = await r.json();
  if (j.value && j.value.error) throw new Error(p + ': ' + j.value.message);
  return j.value;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const s = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': { application: APP } } } });
const S = (p) => `/session/${s.sessionId}${p}`;
const EL = 'element-6066-11e4-a52f-4d65726c656d656e';
const find = async (xpath) => { const v = await wd('POST', S('/element'), { using: 'xpath', value: xpath }); const id = v && (v[EL] ?? Object.values(v)[0]); if (!id) throw new Error('nicht gefunden: ' + xpath); return id; };
const click = async (xpath, ms = 8000) => {
  const t0 = Date.now();
  for (;;) {
    try { return await wd('POST', S(`/element/${await find(xpath)}/click`), {}); } catch (e) { if (Date.now() - t0 > ms) throw e; await sleep(250); }
  }
};
const js = (script, args = []) => wd('POST', S('/execute/sync'), { script, args });
const waitFor = async (script, label, ms = 20000) => {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) { if (await js(script)) return; await sleep(300); }
  throw new Error('Zeitüberschreitung: ' + label);
};
const sql = (q) => execFileSync('python3', ['-I', '-c', 'import sqlite3,sys,json; c=sqlite3.connect(sys.argv[1]); r=c.execute(sys.argv[2]).fetchall(); c.commit(); print(json.dumps(r))', DB, q]).toString();
const one = (q) => JSON.parse(sql(q))[0]?.[0];
const nav = (label) => click(`//nav//button[.//span[normalize-space()='${label}']]`);
const key = (k, extra = {}) => js(`document.querySelector('[data-testid=quick-view]').dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key: arguments[0], bubbles: true }, arguments[1]))); return true;`, [k, extra]);
const shot = async (name) => {
  if (!process.env.E2E_SHOTS) return;
  fs.writeFileSync(`${process.env.E2E_SHOTS}/${name}.png`, Buffer.from(await wd('GET', S('/screenshot')), 'base64'));
};
const R = {};

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await sleep(800);
  if (await js("return !!document.querySelector('[role=dialog]')")) await click("//div[@role='dialog']//button[contains(., 'Los geht')]");
  await waitFor("return !document.querySelector('[role=dialog]')", 'Onboarding geschlossen', 8000);
  const navText = await js("return document.querySelector('nav').innerText");
  R.schlank_standard = navText.includes('Bewerbungsmappen') && !navText.includes('Job Discovery') && !navText.includes('Inbox');

  // Fiktive Excel-Datei außerhalb der App-Daten, Pfad wie nach der Dateiauswahl gespeichert
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'careeros-xlsx-'));
  const xlsx = path.join(tmp, 'Bewerbungsstatus.xlsx');
  fs.copyFileSync(new URL('../src-tauri/tests/fixtures/excel/bewerbungsstatus.xlsx', import.meta.url), xlsx);
  sql(`INSERT INTO settings (key, value) VALUES ('excel.import_path', '${JSON.stringify(xlsx)}') ON CONFLICT(key) DO UPDATE SET value = excluded.value`);
  // Frontend darf den Pfad nicht setzen
  R.pfad_frontend_gesperrt = await wd('POST', S('/execute/async'), { script: `const d = arguments[arguments.length - 1];
    window.__TAURI_INTERNALS__.invoke('settings_set', { key: 'excel.import_path', value: '/etc/passwd' }).then(() => d(false), () => d(true));`, args: [] });

  await nav('Applications');
  await click("//button[@data-testid='excel-import']");
  await click("//div[@role='dialog']//button[contains(., 'erneut einlesen')]");
  await waitFor("return !!document.querySelector('[data-testid=excel-preview]')", 'Vorschau');
  const pv = await js("return document.querySelector('[data-testid=excel-preview]').innerText");
  R.vorschau_8_zeilen = pv.includes('8 Zeilen') && pv.includes('4 Absagen');
  R.vorschau_farbe_und_status = pv.includes('Kranich Mobility AG') && pv.includes('lila') && pv.includes('rot');
  await shot('excel-preview');
  await click("//button[@data-testid='excel-apply']");
  await waitFor("return !document.querySelector('[role=dialog]')", 'Dialog geschlossen');
  R.angelegt_8 = one('SELECT COUNT(*) FROM applications') === 8;
  R.historie_import_datiert = one("SELECT COUNT(*) FROM application_status_history WHERE source = 'import' AND to_status = 'interview' AND changed_at LIKE '2026-07-21%' AND note = 'Aus Excel übernommen'") === 1
    && one("SELECT COUNT(*) FROM application_status_history WHERE note LIKE '%Datum unbekannt'") === 7;
  R.absagen_4 = one("SELECT COUNT(*) FROM applications WHERE status = 'rejected'") === 4;
  R.excel_unveraendert = fs.readFileSync(xlsx).equals(fs.readFileSync(new URL('../src-tauri/tests/fixtures/excel/bewerbungsstatus.xlsx', import.meta.url)));

  // Erneut einlesen: alles schon vorhanden, nichts doppelt
  await click("//button[@data-testid='excel-import']");
  await click("//div[@role='dialog']//button[contains(., 'erneut einlesen')]");
  await waitFor("return !!document.querySelector('[data-testid=excel-preview]')", 'Vorschau 2');
  R.wiederholung_erkannt = (await js("return document.querySelector('[data-testid=excel-preview]').innerText")).includes('8 schon vorhanden')
    && await js("return document.querySelector('[data-testid=excel-apply]').disabled");
  await click("//div[@role='dialog']//button[normalize-space()='Zurück']");
  await click("//div[@role='dialog']//button[normalize-space()='Abbrechen']");
  await waitFor("return !document.querySelector('[role=dialog]')", 'Dialog zu');

  // Schnellbearbeitung: erste laufende Bewerbung (älteste) → Telefonat, dann Strg+Z
  await waitFor("return !!document.querySelector('[data-testid=quick-view] tbody tr')", 'Schnellansicht');
  R.schnell_nur_laufende = (await js("return document.querySelectorAll('[data-testid=quick-view] tbody tr').length")) === 4;
  const firstId = await js("return Number(document.querySelector('[data-testid=quick-view] tbody tr').dataset.row)");
  const before = one(`SELECT status FROM applications WHERE id = ${firstId}`);
  const hist0 = one('SELECT COUNT(*) FROM application_status_history');
  await key(before === 'screening' ? 'o' : 't');
  await sleep(800);
  const after = one(`SELECT status FROM applications WHERE id = ${firstId}`);
  R.taste_setzt_status = after !== before && one('SELECT COUNT(*) FROM application_status_history') === hist0 + 1
    && one(`SELECT source FROM application_status_history ORDER BY id DESC LIMIT 1`) === 'manual';
  await key('z', { ctrlKey: true });
  await sleep(800);
  R.rueckgaengig = one(`SELECT status FROM applications WHERE id = ${firstId}`) === before && one('SELECT COUNT(*) FROM application_status_history') === hist0;
  // Mehrfachauswahl: zwei markieren (Leertaste), A → beide Absage
  await key(' ');
  await key(' ');
  await sleep(300);
  R.auswahl_leiste = await js("return !!document.querySelector('[data-testid=quick-bulk]')");
  await key('a');
  await sleep(1000);
  R.mehrfach_absage = one("SELECT COUNT(*) FROM applications WHERE status = 'rejected'") === 6;
  await shot('quick');
  await key('z', { ctrlKey: true });
  await sleep(800);
  R.mehrfach_rueckgaengig = one("SELECT COUNT(*) FROM applications WHERE status = 'rejected'") === 4;

  // Eigenes Datum: Statuswechsel mit Datum der Einladung
  const setDate = (v) => js(`const el = document.querySelector('[data-testid=quick-date]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, arguments[0]);
    el.dispatchEvent(new Event('input', { bubbles: true })); return true;`, [v]);
  await setDate('2026-11-20');
  await sleep(300);
  await js("document.querySelector('[data-testid=quick-view] tbody tr td:nth-child(3)').click(); return true");
  await sleep(200);
  const dId = await js("return Number(document.querySelector('[data-testid=quick-view] tbody tr').dataset.row)");
  const dBefore = one(`SELECT status FROM applications WHERE id = ${dId}`);
  await key(dBefore === 'interview' ? 't' : 'g');
  await sleep(800);
  R.datum_beim_wechsel = one(`SELECT changed_at FROM application_status_history WHERE application_id = ${dId} ORDER BY id DESC LIMIT 1`) === '2026-11-20T12:00:00.000Z';
  R.zukunft_abgelehnt = (await wd('POST', S('/execute/async'), { script: `const d = arguments[arguments.length - 1];
    window.__TAURI_INTERNALS__.invoke('applications_move_many', { ids: [arguments[0]], status: 'rejected', note: null, on: '2999-01-01' }).then(() => d(false), () => d(true));`, args: [dId] }));
  await key('z', { ctrlKey: true });
  await sleep(800);
  R.datum_rueckgaengig = one(`SELECT status FROM applications WHERE id = ${dId}`) === dBefore;
  // Datum im Verlauf nachtragen („Datum unbekannt“ aus Excel, Kranich Mobility AG → Interview)
  const hid = one("SELECT h.id FROM application_status_history h JOIN applications a ON a.id = h.application_id JOIN companies c ON c.id = a.company_id WHERE c.name = 'Kranich Mobility AG' AND h.to_status = 'interview'");
  R.verlauf_datum_setzen = (await wd('POST', S('/execute/async'), { script: `const d = arguments[arguments.length - 1];
    window.__TAURI_INTERNALS__.invoke('status_history_set_date', { id: arguments[0], date: '2026-11-28' }).then(() => d(true), (e) => d(String(e)));`, args: [hid] })) === true
    && one(`SELECT changed_at || '|' || note FROM application_status_history WHERE id = ${hid}`) === '2026-11-28T12:00:00.000Z|Aus Excel übernommen';
  await setDate(new Date().toISOString().slice(0, 10));

  // Absage nach Gespräch nachtragen: direkte Absage (Nordlicht) → Gespräch vor der Absage, Status bleibt, dann Rückgängig
  await js(`const s = [...document.querySelectorAll('select')].find((x) => x.getAttribute('aria-label') === 'Umfang');
    Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(s, 'rejected');
    s.dispatchEvent(new Event('change', { bubbles: true })); return true;`);
  await sleep(500);
  R.filter_nur_absagen = (await js("return document.querySelectorAll('[data-testid=quick-view] tbody tr').length")) === 4;
  const nId = one("SELECT a.id FROM applications a JOIN companies c ON c.id = a.company_id WHERE c.name = 'Nordlicht Logistik GmbH'");
  await js(`document.querySelector('[data-testid=quick-view] tr[data-row="${nId}"] [data-testid=quick-after-iv]').click(); return true`);
  await sleep(800);
  R.gespraech_nachgetragen = one(`SELECT status FROM applications WHERE id = ${nId}`) === 'rejected'
    && one(`SELECT COUNT(*) FROM application_status_history WHERE application_id = ${nId} AND to_status = 'interview' AND note LIKE 'Gespräch nachgetragen%'`) === 1
    && await js(`return !!document.querySelector('[data-testid=quick-view] tr[data-row="${nId}"] [data-testid=quick-after-iv][style]')`);
  await key('z', { ctrlKey: true });
  await sleep(800);
  R.gespraech_rueckgaengig = one(`SELECT COUNT(*) FROM application_status_history WHERE application_id = ${nId} AND to_status = 'interview'`) === 0
    && one(`SELECT status FROM applications WHERE id = ${nId}`) === 'rejected';
  // Absage nach 2. Gespräch: Werkhof (lila, Gespräch vorhanden) → nur 2. Gespräch nachgetragen, Taste M
  const wId = one("SELECT a.id FROM applications a JOIN companies c ON c.id = a.company_id WHERE c.name = 'Werkhof Logistik GmbH'");
  await js(`document.querySelector('[data-testid=quick-view] tr[data-row="${wId}"] td:nth-child(3)').click(); return true`);
  await sleep(200);
  await key('m');
  await sleep(800);
  R.zweitgespraech_nachgetragen = one(`SELECT COUNT(*) FROM application_status_history WHERE application_id = ${wId} AND to_status = 'second_interview'`) === 1
    && one(`SELECT COUNT(*) FROM application_status_history WHERE application_id = ${wId} AND to_status = 'interview'`) === 1
    && one(`SELECT status FROM applications WHERE id = ${wId}`) === 'rejected'
    && await js(`return !!document.querySelector('[data-testid=quick-view] tr[data-row="${wId}"] [data-testid=quick-after-iv2][style]')`);
  await shot('quick-after-iv2');

  // Analytics
  await nav('Analytics');
  await waitFor("return !!document.querySelector('[data-testid=an-sent]')", 'Analytics');
  const tile = (id) => js(`return document.querySelector('[data-testid=${id}]').innerText`);
  R.kachel_verschickt = /\b8\b/.test(await tile('an-sent'));
  R.kachel_absagen = /\b4\b/.test(await tile('an-rejected'));
  R.kachel_einladungen = /\b4\b/.test(await tile('an-invited')) && (await tile('an-invited')).includes('1 mit 2. Gespräch');
  R.verlauf_balken = (await js("return document.querySelectorAll('[data-testid=an-timeline] svg rect').length")) > 0;
  // Zeitraum-Regler: linken Griff per Tastatur zwei Monate nach rechts → Seite gefiltert, Verlauf bleibt vollständig
  const brushInfo = () => js("return document.querySelector('[data-testid=an-brush]')?.innerText ?? ''");
  R.regler_sichtbar = (await brushInfo()).includes('Juni 2026');
  for (let i = 0; i < 2; i++) {
    await js(`document.querySelector('[data-testid=an-brush-a]').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true })); return true`);
    await sleep(900);
  }
  await waitFor("return (document.querySelector('[data-testid=an-brush]')?.innerText ?? '').includes('August 2026')", 'Regler verschoben');
  await sleep(800);
  R.regler_filtert_seite = /\b6\b/.test(await tile('an-sent')) && (await js("return document.querySelector('[data-testid=an-period]').value")) === 'custom';
  R.regler_alle_monate = (await js("return document.querySelectorAll('[data-testid=an-brush] svg rect[rx=\"1\"]').length")) === 6;
  await shot('analytics-brush');
  await click("//button[@data-testid='an-brush-reset']");
  await waitFor("return document.querySelector('[data-testid=an-period]').value === 'all'", 'Regler zurückgesetzt');
  await sleep(600);
  R.regler_zuruecksetzen = /\b8\b/.test(await tile('an-sent'));
  R.erweitert_ausgeblendet = !(await js("return !!document.querySelector('[data-testid=an-auto-rate]')"));
  await shot('analytics');
  await nav('Bewerbungsmappen');
  await waitFor("return !!document.querySelector('[data-testid=slim-bundles]')", 'Mappen');
  R.mappen_ohne_studio = !(await js("return document.body.innerText.includes('Neues Dokument')"));

  // Mehrere Blätter: Auswahl der Reiter
  const xlsx2 = path.join(tmp, 'Mehrere Blätter.xlsx');
  fs.copyFileSync(new URL('../src-tauri/tests/fixtures/excel/mehrere_blaetter.xlsx', import.meta.url), xlsx2);
  sql(`UPDATE settings SET value = '${JSON.stringify(xlsx2)}' WHERE key = 'excel.import_path'`);
  await nav('Applications');
  await click("//button[@data-testid='excel-import']");
  await click("//div[@role='dialog']//button[contains(., 'erneut einlesen')]");
  await waitFor("return !!document.querySelector('[data-testid=excel-sheets]')", 'Blattauswahl');
  const sheetState = await js(`return Object.fromEntries([...document.querySelectorAll('[data-testid=excel-sheets] input[data-sheet]')].map((i) => [i.dataset.sheet, (i.disabled ? 'aus' : i.checked ? 'an' : 'nein')]))`);
  console.log('Blätter:', JSON.stringify(sheetState));
  R.blaetter_angeboten = sheetState['Notizen'] === 'aus' && sheetState['2025'] === 'an' && sheetState['2026'] === 'an' && sheetState['Archiv alt'] === 'nein';
  R.blaetter_doppelt_gemeldet = (await js("return document.querySelector('[data-testid=excel-preview]').innerText")).includes('nur einmal angelegt');
  await js("document.querySelector('[data-testid=excel-sheets] input[data-sheet=\"2025\"]').click(); return true");
  await sleep(300);
  R.blatt_abwaehlen = (await js("return document.querySelector('[data-testid=excel-apply]').innerText")).includes('2 Bewerbung');
  await shot('excel-sheets');
  await click("//button[@data-testid='excel-apply']");
  await waitFor("return !document.querySelector('[role=dialog]')", 'Dialog geschlossen (Blätter)');
  R.nur_gewaehltes_blatt = one('SELECT COUNT(*) FROM applications') === 10
    && one("SELECT COUNT(*) FROM applications a JOIN companies c ON c.id = a.company_id WHERE c.name IN ('Altjahr Handel GmbH', 'Versteckt GmbH')") === 0;
} catch (e) {
  R.fehler = String(e.message ?? e);
} finally {
  await wd('DELETE', S('')).catch(() => {});
}
const bad = Object.entries(R).filter(([k, v]) => v !== true);
console.log(JSON.stringify(R, null, 1));
console.log(`${Object.keys(R).length - bad.length}/${Object.keys(R).length} bestanden`);
process.exit(bad.length ? 1 : 0);

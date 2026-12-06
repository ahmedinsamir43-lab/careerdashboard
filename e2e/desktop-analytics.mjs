// Desktop-E2E Phase 7: echte App + Rust. Analytics (Kennzeichnung, Zeitmessung, Impact-Annahmen), Kosten,
// Dashboard-Zusammenfassung, Sprache DE/EN, Bewerbungsmappe (PDF-Anlagen, Zusammenfügen, Fehlerfälle),
// Demo-Modus (eigene Datenbank, simulierte Werte, Projektpräsentation, externe Abrufe gesperrt, echte Daten danach
// unverändert) und Anschreiben-Agent gegen Mock-Ollama (Belegprüfung entfernt erfundene Zahl und fehlende Qualifikation).
// Start: MOCK_OLLAMA_PORT=11500 node e2e/mock-ollama.mjs &  ·  CAREER_OS_OLLAMA_ADDR=127.0.0.1:11500 xvfb-run tauri-driver &
//        CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-analytics.mjs
import { fullMode } from './full-mode.mjs';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const BASE = 'http://127.0.0.1:4444';
const APP = process.env.CAREER_OS_BIN ?? new URL('../src-tauri/target/debug/career-os', import.meta.url).pathname;
const wd = async (method, path, body) => {
  const r = await fetch(BASE + path, { method, headers: { 'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
  const j = await r.json();
  if (j.value && j.value.error) throw new Error(path + ': ' + j.value.message);
  return j.value;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let s = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': { application: APP } } } });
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
const jsAsync = (script, args = []) => wd('POST', S('/execute/async'), { script, args });
const invoke = (cmd, args) => jsAsync(`const done = arguments[arguments.length - 1];
  window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1]).then((v) => done({ ok: v }), (e) => done({ err: String(e?.message ?? JSON.stringify(e)) }));`, [cmd, args]);
const waitFor = async (script, label, ms = 30000) => {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) { if (await js(script)) return; await sleep(300); }
  throw new Error('Zeitüberschreitung: ' + label);
};
const setField = (selector, value) => js(`
  const el = document.querySelector(arguments[0]);
  const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, arguments[1]);
  el.dispatchEvent(new Event('input', { bubbles: true }));
  return true;`, [selector, value]);
/** Eingabefeld über sein <label> setzen (Field-Komponente verknüpft per id). */
const setByLabel = (scope, label, value) => js(`
  const root = document.querySelector(arguments[0]) ?? document;
  const l = [...root.querySelectorAll('label')].find((x) => x.textContent.trim().startsWith(arguments[1]));
  const el = l && document.getElementById(l.htmlFor);
  if (!el) return false;
  const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, arguments[2]);
  el.dispatchEvent(new Event('input', { bubbles: true }));
  return true;`, [scope, label, value]);
const has = (sel, t) => `return (document.querySelector('${sel}')?.innerText ?? '').includes(${JSON.stringify(t)})`;
const text = () => js('return document.body.innerText');
const shot = async (name) => {
  if (!process.env.E2E_SHOTS) return;
  const b64 = await wd('GET', S('/screenshot'));
  (await import('node:fs')).writeFileSync(`${process.env.E2E_SHOTS}/${name}.png`, Buffer.from(b64, 'base64'));
};
const nav = (label) => click(`//nav//button[.//span[normalize-space()='${label}']] | //nav//a[.//span[normalize-space()='${label}']]`);
const toasts = () => js("return [...document.querySelectorAll('[role=status]')].map((t) => t.innerText).join(' | ')");
/** <select> setzen (React reagiert auf das change-Ereignis) */
const setSelect = (selector, value) => js(`
  const el = document.querySelector(arguments[0]);
  if (!el) return false;
  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(el, arguments[1]);
  el.dispatchEvent(new Event('change', { bubbles: true }));
  return true;`, [selector, value]);
const tab = (label) => click(`//*[@role='tablist']//button[contains(normalize-space(), '${label}')]`);
const DATA = path.join(os.homedir(), '.local/share/de.careeros.app');
const R = {};

/** Minimale gültige PDF (Helvetica, ASCII-Text) als Base64. */
function makePdf(title, pages = 1) {
  const objs = [];
  const kids = [];
  const pageObjs = [];
  let n = 4;
  for (let i = 0; i < pages; i++) { const pid = n++, cid = n++; kids.push(pid); pageObjs.push([pid, cid, i]); }
  objs[1] = '<< /Type /Catalog /Pages 2 0 R >>';
  objs[2] = `<< /Type /Pages /Kids [${kids.map((k) => k + ' 0 R').join(' ')}] /Count ${pages} /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> >>`;
  objs[3] = '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>';
  for (const [pid, cid, i] of pageObjs) {
    const st = `BT /F1 20 Tf 60 760 Td (${title} - Seite ${i + 1}) Tj ET`;
    objs[pid] = `<< /Type /Page /Parent 2 0 R /Contents ${cid} 0 R >>`;
    objs[cid] = `<< /Length ${st.length} >>\nstream\n${st}\nendstream`;
  }
  let out = '%PDF-1.4\n';
  const offs = [];
  for (let i = 1; i < objs.length; i++) { offs[i] = Buffer.byteLength(out); out += `${i} 0 obj\n${objs[i]}\nendobj\n`; }
  const x = Buffer.byteLength(out);
  out += `xref\n0 ${objs.length}\n0000000000 65535 f \n` + offs.slice(1).map((o) => String(o).padStart(10, '0') + ' 00000 n \n').join('');
  out += `trailer\n<< /Size ${objs.length} /Root 1 0 R >>\nstartxref\n${x}\n%%EOF\n`;
  return Buffer.from(out, 'latin1').toString('base64');
}
const ok = async (cmd, args) => { const r = await invoke(cmd, args); if (r.err) throw new Error(`${cmd}: ${r.err}`); return r.ok; };
const closeOnboarding = async () => {
  await sleep(800);
  await fullMode(wd, S, sleep);
  if (await js("return !!document.querySelector('[role=dialog]')")) await click("//div[@role='dialog']//button[contains(., 'Los geht')]").catch(() => {});
  await waitFor("return !document.querySelector('[role=dialog]')", 'Onboarding geschlossen', 8000).catch(() => {});
};

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await closeOnboarding();

  // --- Echte Daten: Bewerbung anlegen, Kennzahlen gemessen ---
  const app = await ok('application_create', { data: { company_name: 'Echtdaten GmbH', position: 'Data Analyst (m/w/d)', status: 'applied' } });
  await ok('entity_update', { entity: 'company', id: app.company_id, data: { industry: 'Software' } });
  R.zeitmessung_an = (await ok('activity_track', { area: 'applications', seconds: 120 })) === true;
  R.zeitmessung_grenze = !!(await invoke('activity_track', { area: 'applications', seconds: 999 })).err;
  R.zeitmessung_bereich = !!(await invoke('activity_track', { area: '../x', seconds: 10 })).err;
  const rep = await ok('analytics_report', {});
  R.report_gesamt = rep.applications.total === 1;
  R.report_branche = rep.industries.some((g) => g.label === 'Software');
  R.report_position_gruppiert = rep.positions.length === 1 && rep.positions[0].total === 1;
  const costs = await ok('analytics_costs', {});
  R.kosten_null = costs.total.cost_eur === 0;

  // Impact: ohne Referenzzeit keine Ersparnis; nach Eingabe berechnet
  let imp = await ok('analytics_impact', {});
  R.impact_ohne_referenz = imp.totals.saved_min == null && imp.totals.compared === 0;
  await nav('Analytics');
  await waitFor("return !!document.querySelector('[data-testid=an-overview]')", 'Analytics');
  R.ui_gesamt = await js("return (document.querySelector('[data-testid=an-total]')?.innerText ?? '').includes('1')");
  R.ui_herkunft_gemessen = await js("return !!document.querySelector('[data-testid=an-overview] [data-origin=measured]')");
  await tab('Business Impact');
  await waitFor("return !!document.querySelector('[data-testid=impact-ref-tracking]')", 'Impact');
  await setField('[data-testid=impact-ref-tracking]', '10');
  await setField('[data-testid=impact-rate]', '40');
  await click("//button[@data-testid='impact-save']");
  await waitFor(has('[role=status]', 'Annahmen gespeichert'), 'gespeichert');
  imp = await ok('analytics_impact', {});
  const tr = imp.activities.find((a) => a.key === 'tracking');
  R.impact_referenz_gespeichert = tr.reference_per_unit_min === 10 && imp.settings.hourly_rate === 40;
  R.impact_ersparnis_berechnet = imp.totals.compared === 1 && typeof imp.totals.saved_min === 'number';
  R.impact_ungueltig_abgelehnt = !!(await invoke('impact_settings_set', { settings: { reference_min: { erfunden: 5 }, hourly_rate: 0, monthly_costs: 0, tracking: true } })).err;
  await tab('Kosten');
  await waitFor("return !!document.querySelector('[data-testid=cost-budget]')", 'Kosten');
  R.ui_budget_null = await js("return (document.querySelector('[data-testid=cost-budget]')?.innerText ?? '').includes('0')");

  // Dashboard: gemessene KI-Kosten und Zeitersparnis statt Platzhaltern
  await nav('Dashboard');
  await waitFor("return !!document.querySelector('[data-testid=dash-automation]')", 'Dashboard');
  R.dashboard_kosten = await js("return (document.querySelector('[data-testid=dash-cost]')?.innerText ?? '').includes('0,00')");
  R.dashboard_keine_phase = await js("return !document.body.innerText.includes('ab Phase 7') && !document.body.innerText.includes('ab Phase 5')");

  // --- Bewerbungsmappe (echte Daten) ---
  const a1 = await ok('attachment_add', { fileName: 'Arbeitszeugnis_Echt.pdf', dataBase64: makePdf('Arbeitszeugnis', 2), kind: 'reference', applicationId: null });
  const a2 = await ok('attachment_add', { fileName: 'Bachelor.pdf', dataBase64: makePdf('Bachelorzeugnis', 1), kind: 'certificate', applicationId: app.id });
  R.anlage_seiten = a1.pages === 2 && a1.title === 'Arbeitszeugnis Echt';
  R.anlage_keine_pdf = ((await invoke('attachment_add', { fileName: 'x.pdf', dataBase64: Buffer.from('kein pdf').toString('base64'), kind: 'other', applicationId: null })).err ?? '').includes('Keine PDF');
  R.anlage_kaputt = !!(await invoke('attachment_add', { fileName: 'x.pdf', dataBase64: Buffer.from('%PDF-1.4\nkaputt').toString('base64'), kind: 'other', applicationId: null })).err;
  const cv = await ok('entity_create', { entity: 'document', data: { title: 'Lebenslauf Echt', kind: 'cv', application_id: app.id } });
  const sug = await ok('bundle_suggest', { applicationId: app.id });
  R.vorschlag_reihenfolge = JSON.stringify(sug) === JSON.stringify([{ type: 'document', id: cv.id }, { type: 'attachment', id: a2.id }, { type: 'attachment', id: a1.id }]);

  await nav('Document Studio');
  await tab('Bewerbungsmappen');
  await waitFor("return !!document.querySelector('[data-testid=bundles]')", 'Mappen');
  await click("//button[@data-testid='bundle-new']");
  await waitFor("return !!document.querySelector('[data-testid=bundle-app]')", 'Dialog');
  await setSelect('[data-testid=bundle-app]', String(app.id));
  await click("//button[@data-testid='bundle-create']");
  await waitFor("return document.querySelectorAll('[data-testid=bundle-part]').length === 3", 'Vorschlag übernommen');
  R.ui_status_nicht_kompiliert = await js("return document.querySelector('[data-testid=bundle-parts]').innerText.includes('noch nicht kompiliert')");
  // Zusammenfügen scheitert verständlich, solange der Lebenslauf nicht kompiliert ist
  await click("//button[@data-testid='bundle-build']");
  await waitFor(has('[role=status]', 'noch nicht erfolgreich kompiliert'), 'Fehlermeldung');
  R.ui_fehler_verstaendlich = true;
  // Lebenslauf entfernen, Reihenfolge ändern (Bachelor nach unten), zusammenfügen
  await click("(//li[@data-testid='bundle-part'])[1]//button[@aria-label='Entfernen']");
  await click("(//li[@data-testid='bundle-part'])[1]//button[@aria-label='Nach unten']");
  await click("//button[@data-testid='bundle-build']");
  await waitFor("return !!document.querySelector('[data-testid=bundle-result]')", 'Ergebnis', 30000);
  R.ui_ergebnis_seiten = await js("return document.querySelector('[data-testid=bundle-result]').innerText.includes('3 Seiten')");
  R.ui_reihenfolge = await js("const t = document.querySelector('[data-testid=bundle-result]').innerText; return t.indexOf('Arbeitszeugnis') < t.indexOf('Bachelor')");
  await waitFor("return !!document.querySelector('[data-testid=bundle-preview] canvas')", 'PDF-Vorschau', 30000);
  R.ui_vorschau = true;
  R.ui_export_bereit = await js("return document.querySelector('[data-testid=bundle-export]')?.disabled === false");
  const bl = await ok('bundle_list', {});
  R.mappe_gespeichert = bl.length === 1 && bl[0].pages === 3 && bl[0].items.length === 2;
  const pdfB64 = await jsAsync(`const done = arguments[arguments.length - 1];
    window.__TAURI_INTERNALS__.invoke('bundle_pdf', { id: arguments[0] }).then((b) => { const u = new Uint8Array(b); let s = ''; for (let i = 0; i < Math.min(u.length, 8); i++) s += String.fromCharCode(u[i]); done(s + '|' + u.length); }, (e) => done('ERR ' + e));`, [bl[0].id]);
  R.mappe_ist_pdf = pdfB64.startsWith('%PDF-') && Number(pdfB64.split('|')[1]) > 500;
  // Löschen einer Anlage entfernt sie aus der Mappe
  await ok('attachment_delete', { id: a2.id });
  R.anlage_aus_mappe_entfernt = (await ok('bundle_list', {}))[0].items.length === 1;
  await shot('bundle');

  // --- Sprache ---
  await nav('Settings');
  await waitFor("return !!document.querySelector('[data-testid=lang-en]')", 'Settings');
  await click("//button[@data-testid='lang-en']");
  await waitFor("return document.documentElement.lang === 'en'", 'Englisch');
  await waitFor("return document.body.innerText.includes('Interface language')", 'EN-Text');
  R.en_umfang_angezeigt = await js("return (document.querySelector('[data-testid=lang-coverage]')?.innerText ?? '').includes('fully translated')");
  await nav('Dashboard');
  await waitFor("return /Good (morning|afternoon|evening)/.test(document.body.innerText)", 'EN-Dashboard');
  R.en_dashboard = await js("return document.body.innerText.includes('Applications') && document.body.innerText.includes('Offer rate')");
  R.en_gespeichert = (await ok('settings_get_all', {}))['ui.language'] === 'en';
  await nav('Settings');
  await click("//button[@data-testid='lang-de']");
  await waitFor("return document.documentElement.lang === 'de' && document.body.innerText.includes('Sprache der Oberfläche')", 'Deutsch');
  R.de_zurueck = true;

  // --- Demo-Modus ---
  R.demo_settings_geschuetzt = !!(await invoke('settings_set', { key: 'demo.seeded', value: 'x' })).err;
  await click("//button[@data-testid='demo-on']");
  await click("//button[@data-testid='demo-confirm']");
  await waitFor("return !!document.querySelector('[data-testid=demo-banner]')", 'Demo aktiv', 60000);
  await closeOnboarding();
  R.demo_status = (await ok('demo_status', {})).enabled === true;
  const drep = await ok('analytics_report', {});
  R.demo_fiktive_daten = drep.applications.total === 13 && drep.demo === true;
  await nav('Analytics');
  await waitFor("return !!document.querySelector('[data-testid=an-overview]')", 'Analytics Demo');
  R.demo_simuliert_gekennzeichnet = await js("return !!document.querySelector('[data-origin=simulated]') && !document.querySelector('[data-testid=an-overview] [data-origin=measured]')");
  R.demo_externe_abrufe_gesperrt = ((await invoke('interview_research_run', { companyId: 1 })).err ?? JSON.stringify((await invoke('interview_research_run', { companyId: 1 })).ok)).includes('Demo-Modus');
  const dbl = await ok('bundle_list', {});
  R.demo_mappe_vorhanden = dbl.length === 1 && dbl[0].title.includes('(Demo)');
  const dbuild = await ok('bundle_build', { id: dbl[0].id });
  R.demo_mappe_zusammengefuegt = dbuild.pages === 3;
  R.demo_echte_anlagen_unsichtbar = (await ok('attachment_list', {})).every((a) => a.title.includes('(Demo)'));

  // Projektpräsentation
  await nav('Portfolio');
  await waitFor("return !!document.querySelector('[data-testid=pf-section-problem]')", 'Portfolio');
  const seen = [];
  for (let i = 0; i < 12; i++) {
    seen.push(await js("return document.querySelector('[data-testid^=pf-section-]')?.dataset.testid"));
    if (await js("return document.querySelector('[data-testid=pf-next]').disabled")) break;
    await click("//button[@data-testid='pf-next']");
    await sleep(200);
  }
  R.pf_abschnitte = seen.length === 9 && seen.includes('pf-section-workflows') && seen.includes('pf-section-lessons');
  await click("//button[@data-testid='pf-nav-workflows']");
  await waitFor("return document.querySelectorAll('[data-testid=pf-workflow] .w-40').length >= 3", 'Workflow-Diagramm', 15000);
  R.pf_workflow_echt = true;
  await click("//button[@data-testid='pf-nav-impact']");
  await waitFor("return !!document.querySelector('[data-testid=pf-impact]')", 'Impact');
  R.pf_impact_live = await js("return document.querySelector('[data-testid=pf-impact]').innerText.includes('13')");
  await shot('portfolio');

  // Anschreiben-Agent (Mock-Ollama): Bewerbung mit Kubernetes-Anforderung, die im Profil fehlt
  const apps = await ok('application_overview', { includeArchived: true });
  const kranich = apps.find((a) => a.company_name.startsWith('Kranich'));
  const job = await ok('cover_letter_enqueue', { applicationId: kranich.id, language: 'de', fresh: true });
  let j = null;
  const t0 = Date.now();
  while (Date.now() - t0 < 60000) {
    j = await ok('ai_job', { id: job.id });
    if (!['queued', 'running'].includes(j.status)) break;
    await sleep(500);
  }
  R.anschreiben_fertig = j.status === 'done' || `${j.status}: ${j.error}`;
  const out = j.output ?? {};
  const removed = (out._removed ?? []).map((r) => r.reason).join(' | ');
  R.anschreiben_zahl_entfernt = removed.includes('47');
  R.anschreiben_fehlende_qualifikation_entfernt = removed.toLowerCase().includes('kubernetes');
  R.anschreiben_belegtes_bleibt = (out.paragraphs ?? []).some((p) => p.text.includes('Power BI')) && JSON.stringify(out.paragraphs).includes('strukturiert');
  R.anschreiben_neuester = (await ok('cover_letter_latest', { applicationId: kranich.id })).id === job.id;

  // Demo beenden → echte Daten unverändert
  await nav('Settings');
  await click("//button[@data-testid='demo-off']");
  await click("//button[@data-testid='demo-confirm']");
  await waitFor("return !document.querySelector('[data-testid=demo-banner]') && !!document.querySelector('nav')", 'Demo beendet', 60000);
  await sleep(1000);
  R.echt_zurueck = (await ok('demo_status', {})).enabled === false && (await ok('analytics_report', {})).applications.total === 1;
  R.echt_anlagen_unveraendert = (await ok('attachment_list', {})).length === 1 && (await ok('bundle_list', {}))[0].pages === 3;
  R.demo_datei_getrennt = fs.existsSync(path.join(DATA, 'careeros-demo.db'));
} catch (e) {
  R.fehler = String(e.message ?? e);
  try { R.seite = (await text()).slice(0, 1500); } catch { /* ignorieren */ }
  await shot('fehler');
} finally {
  await wd('DELETE', S('')).catch(() => {});
}
console.log(JSON.stringify(R, null, 2));
const bad = Object.entries(R).filter(([, v]) => v === false || typeof v === 'string');
if (bad.length) { console.error('FEHLGESCHLAGEN:', bad.map(([k]) => k).join(', ')); process.exit(1); }

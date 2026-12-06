// Desktop-E2E Workflow Center (Phase 5): echte App + Rust-Engine. Prüft Vorlagen (W4), Ereignisauslöser
// (E-Mail → Lauf → Entwurf + Aufgabe, kein Versand), Monitoring, grafischen Editor mit Live-Validierung,
// Kreisschutz, Freigabe-Knoten, Daily Briefing und Wiederaufnahme nach Neustart. Ohne Ollama/Konten.
// Start: xvfb-run tauri-driver &  ·  CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-workflows.mjs
import { fullMode } from './full-mode.mjs';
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
const runs = async () => (await invoke('workflow_runs', { workflowId: null, limit: 50 })).ok ?? [];
const R = {};

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await sleep(3000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);
  const a1 = await invoke('application_create', { data: { company_name: 'Muster GmbH', position: 'Data Analyst', contact_email: 'hr@muster.de', status: 'applied' } });
  if (a1.err) throw new Error('Bewerbung anlegen: ' + a1.err);

  // --- 1. Vorlagen (W4): vorhanden, standardmäßig deaktiviert ---
  await nav('Workflow Center');
  await waitFor("return document.querySelectorAll('[data-testid^=workflow-]').length >= 5", 'Workflow-Liste');
  const list = (await invoke('workflow_list', {})).ok;
  R.vier_vorlagen = ['application_pipeline', 'email_pipeline', 'interview_prep', 'daily_briefing'].every((k) => list.some((w) => w.builtin_key === k));
  R.vorlagen_deaktiviert = list.every((w) => !w.enabled);
  R.interview_vorlage_ausfuehrbar = !(await js(has('[data-testid=workflow-interview_prep]', 'Phase 6')));
  await shot('wf-liste');

  // --- 2. E-Mail-Workflow aktivieren, E-Mail importieren → Lauf, Entwurf, Aufgabe ---
  await click("//*[@data-testid='workflow-email_pipeline']//button[@role='switch']");
  await waitFor("return document.querySelector('[data-testid=workflow-email_pipeline] [role=switch]')?.getAttribute('aria-checked') === 'true'", 'aktiviert');
  const raw = 'From: Frau Personal <hr@muster.de>\r\nTo: ich@example.org\r\nSubject: Rückfrage zu Ihrer Bewerbung\r\nDate: Mon, 7 Dec 2026 09:00:00 +0100\r\nMessage-ID: <wf1@muster.de>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nBitte senden Sie uns Ihre Gehaltsvorstellung.\r\n';
  const imp = await invoke('mail_import_text', { raw });
  if (imp.err) throw new Error('Import: ' + imp.err);
  const t0 = Date.now();
  while (Date.now() - t0 < 30000 && !(await runs()).some((r) => r.status === 'ok')) await sleep(500);
  const run1 = (await runs()).find((r) => r.workflow === 'E-Mail-Workflow' || r.trigger === 'email_received');
  R.lauf_durch_ereignis = run1?.status === 'ok' && run1.trigger === 'email_received';
  const drafts = (await invoke('drafts_list', { emailId: null, applicationId: null })).ok ?? [];
  R.nur_entwurf_kein_versand = drafts.length === 1 && drafts[0].status === 'draft';
  await tab('Läufe');
  await waitFor("return !!document.querySelector('[data-testid=wf-run-detail]')", 'Laufdetail');
  await waitFor(has('[data-testid=wf-run-detail]', 'erfolgreich'), 'Status erfolgreich');
  R.monitor_zeigt_schritte = await js("return !!document.querySelector('[data-testid=wf-step-draft]') && document.querySelector('[data-testid=wf-step-assign]')?.innerText.includes('übersprungen')");
  R.monitor_zeigt_ergebnisse = await js(has('[data-testid=wf-effects]', 'E-Mail-Entwurf')) && await js(has('[data-testid=wf-effects]', 'Aufgabe'));
  await shot('wf-lauf');

  // --- 3. Editor: neuer Workflow mit Freigabe, Live-Validierung ---
  await tab('Workflows');
  await click("//button[normalize-space()='Neuer Workflow']");
  await waitFor("return !!document.querySelector('[data-testid=wf-editor] .react-flow__node')", 'Editor geladen', 20000);
  R.bausteine_aktiv = await js("return document.querySelector('[data-testid=\"palette-agent.cover_letter\"]')?.disabled === false && document.querySelector('[data-testid=\"palette-agent.research\"]')?.disabled === false");
  R.zweiter_ausloeser_gesperrt = await js("return document.querySelector('[data-testid=\"palette-trigger.schedule\"]')?.disabled === true");
  await setField('[aria-label="Name des Workflows"]', 'E2E Freigabe');
  await click("//*[@data-testid='palette-approval.manual']");
  await click("//*[@data-testid='palette-action.create_task']");
  await setByLabel('[data-testid=wf-inspector]', 'Titel', 'E2E-Aufgabe nach Freigabe');
  await waitFor(has('[data-testid=wf-validation-state]', 'Problem'), 'Validierung meldet Probleme', 10000);
  R.fehler_benannt = await js(has('[data-testid=wf-validation]', 'Nicht mit dem Auslöser verbunden'));
  R.validierung_meldet_fehler = true;
  // Verbindungen über den Inspektor (tastaturbedienbar): Auslöser → Freigabe → (freigegeben) Aufgabe
  await click("//*[@data-testid='wf-node-trigger']");
  await waitFor(has('[data-testid=wf-inspector]', 'Manuell'), 'Inspektor Auslöser');
  await setSelect('[data-testid=wf-inspector] select[aria-label="Verbinden mit"]', 'manual');
  await click("//*[@data-testid='wf-node-manual']");
  await waitFor(has('[data-testid=wf-inspector]', 'freigegeben'), 'Inspektor Freigabe');
  await setSelect('[data-testid=wf-inspector] select[aria-label="Verbinden (freigegeben) mit"]', 'create_task');
  await waitFor(has('[data-testid=wf-validation-state]', 'gültig'), 'gültig', 10000);
  R.validierung_gueltig = true;
  R.kanten_gezeichnet = await js("return document.querySelectorAll('.react-flow__edge').length") === 2;
  await shot('wf-editor');
  await click("//*[@data-testid='wf-editor']//button[normalize-space()='Speichern']");
  await waitFor("return (document.body.innerText).includes('Workflow gespeichert')", 'gespeichert');
  await click("//*[@data-testid='wf-editor']//button[contains(normalize-space(),'Zurück')]");
  await waitFor("return [...document.querySelectorAll('[data-testid^=workflow-]')].some((c) => c.innerText.includes('E2E Freigabe'))", 'in Liste');
  R.editor_gespeichert = true;

  // Kreise und ungültige Graphen werden abgelehnt (Backend)
  const cyc = { nodes: [{ id: 't', type: 'trigger.manual' }, { id: 'a', type: 'action.report' }, { id: 'b', type: 'action.report' }], edges: [{ source: 't', target: 'a' }, { source: 'a', target: 'b' }, { source: 'b', target: 'a' }] };
  const v = (await invoke('workflow_validate', { graph: cyc })).ok;
  R.kreis_erkannt = !v.ok && v.errors.some((e) => e.includes('Kreis'));
  R.ungueltig_nicht_gespeichert = !!(await invoke('workflow_save', { id: null, name: 'kaputt', description: '', graph: cyc })).err;

  // --- 4. Manueller Start → wartet auf Freigabe → Freigeben → Aufgabe ---
  const wfNew = ((await invoke('workflow_list', {})).ok).find((w) => w.name === 'E2E Freigabe');
  await click(`//*[@data-testid='workflow-${wfNew.id}']//button[normalize-space()='Starten']`);
  await click("//*[@role='dialog']//button[normalize-space()='Starten']");
  await waitFor("return !!document.querySelector('[data-testid=wf-run-detail]')", 'Laufdetail');
  await waitFor(has('[data-testid=wf-run-detail]', 'wartet'), 'wartet auf Freigabe', 20000);
  await waitFor("return !!document.querySelector('[data-testid=workflow-badge]')", 'Navigationshinweis', 10000);
  R.nav_badge = true;
  await tab('Freigaben');
  await waitFor(has('[data-testid=approvals]', 'Bitte prüfen und freigeben'), 'Freigabe sichtbar');
  await click("//*[@data-testid='approvals']//button[normalize-space()='Freigeben']");
  const t1 = Date.now();
  let r2;
  while (Date.now() - t1 < 20000) { r2 = (await runs()).find((r) => r.workflow === 'E2E Freigabe'); if (r2?.status === 'ok') break; await sleep(400); }
  R.nach_freigabe_fertig = r2?.status === 'ok';
  const tasks = (await invoke('entity_list', { entity: 'task', filter: null })).ok ?? [];
  R.aufgabe_angelegt = JSON.stringify(tasks).includes('E2E-Aufgabe nach Freigabe');

  // --- 5. Daily Briefing manuell ---
  await tab('Workflows');
  const briefWf = list.find((w) => w.builtin_key === 'daily_briefing').id;
  await click("//*[@data-testid='workflow-daily_briefing']//button[normalize-space()='Starten']");
  await waitFor("return !!document.querySelector('[role=dialog]')", 'Startdialog');
  await sleep(400);
  await click("//*[@role='dialog']//button[normalize-space()='Starten']");
  await waitFor("return !document.querySelector('[role=dialog]')", 'Dialog geschlossen');
  const tb = Date.now();
  while (Date.now() - tb < 20000 && !(await runs()).some((r) => r.workflow_id === briefWf && r.status === 'ok')) await sleep(400);
  await tab('Workflows');
  await waitFor(has('[data-testid=briefing]', 'gezählt'), 'Briefing-Inhalt', 10000);
  R.briefing = true;
  await shot('wf-briefing');

  // --- 6. Wiederaufnahme nach Neustart: wartender Lauf bleibt erhalten ---
  const st = await invoke('workflow_run', { id: list.find((w) => w.builtin_key === 'email_pipeline').id, refType: null, refId: null });
  const wfE2e = ((await invoke('workflow_list', {})).ok).find((w) => w.name === 'E2E Freigabe');
  const waitRun = (await invoke('workflow_run', { id: wfE2e.id, refType: null, refId: null })).ok;
  const tw = Date.now();
  while (Date.now() - tw < 15000 && (await runs()).find((r) => r.id === waitRun)?.status !== 'waiting') await sleep(400);
  await wd('DELETE', S(''));
  s = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': { application: APP } } } });
  await waitFor("return !!document.querySelector('nav')", 'App neu geladen');
  await sleep(2000);
  R.nach_neustart_wartend = (await runs()).find((r) => r.id === waitRun)?.status === 'waiting';
  await invoke('workflow_decide', { runId: waitRun, nodeId: 'manual', approved: false, note: 'E2E' });
  const tr = Date.now();
  while (Date.now() - tr < 15000 && (await runs()).find((r) => r.id === waitRun)?.status !== 'ok') await sleep(400);
  R.nach_neustart_fortgesetzt = (await runs()).find((r) => r.id === waitRun)?.status === 'ok';
  R.ohne_bezug_fehler_sichtbar = !!st.err || ((await runs()).some((r) => r.status === 'error' && r.error.includes('Bezug')));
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

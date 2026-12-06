// Desktop-E2E „An Anzeige anpassen“: Master-Lebenslauf und -Anschreiben als Muster, Kopie je Bewerbung,
// Platzhalter/Datum/Reihenfolge/Profil-Skills, alte Firma nur auf Wunsch, Version vor Übernahme,
// bearbeitete Kopien bleiben unangetastet, LaTeX-Projekt (maskiert), Workflow-Baustein; Phase 8: Regelprüfung,
// KI-Lektorat (Zitate geprüft) und Analytics-Bericht (Zahlen geprüft) gegen Mock-Ollama.
// Start: MOCK_OLLAMA_PORT=11500 node e2e/mock-ollama.mjs &  ·  CAREER_OS_OLLAMA_ADDR=127.0.0.1:11500 xvfb-run tauri-driver &  ·  CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-tailor.mjs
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


const p = (t) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const ul = (items) => ({ type: 'bulletList', content: items.map((t) => ({ type: 'listItem', content: [p(t)] })) });
const h = (t) => ({ type: 'heading', attrs: { level: 1 }, content: [{ type: 'text', text: t }] });
const settings = { fontFamily: 'lmodern', fontSize: 11, marginTop: 20, marginBottom: 20, marginLeft: 22, marginRight: 22, lineSpacing: 1.1, paragraphSpacing: 4, accent: '1F4E79', engine: 'pdflatex', photo: null };
const JOB = `Data Analyst (m/w/d) in Hamburg
Deine Aufgaben:
- Aufbau von Dashboards und Reporting
Dein Profil:
- Sehr gute Kenntnisse in SQL und Power BI
- Erfahrung mit Datenvisualisierung
- Kenntnisse in Tableau von Vorteil`;

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await closeOnboarding();

  // --- Profil, frühere Bewerbung, neue Bewerbung ---
  for (const [name, i] of [['SQL', 0], ['Power BI', 1], ['Python', 2]]) await ok('entity_create', { entity: 'skill', data: { name, category: 'technical', level: 4, sort_order: i } });
  await ok('application_create', { data: { company_name: 'Musterhandel AG', position: 'Controller (m/w/d)', status: 'applied' } });
  const app = await ok('application_create', { data: { company_name: 'Nordlicht Analytics GmbH', position: 'Data Analyst (m/w/d)', status: 'draft', location: 'Hamburg', source: 'StepStone', job_description: JOB } });

  // --- Muster (Master-Dokumente) ---
  const cvModel = { version: 1, template: 'builtin:cv-classic', meta: { name: 'Erika Beispiel (E2E)', language: 'de' }, settings, content: { type: 'doc', content: [
    h('Berufserfahrung'),
    { type: 'cvEntry', content: [{ type: 'cvDate', content: [{ type: 'text', text: '2023 – heute' }] }, { type: 'cvTitle', content: [{ type: 'text', text: 'Werkstudentin Controlling' }] }, { type: 'cvMeta', content: [{ type: 'text', text: 'Beispiel GmbH' }] },
      ul(['Organisation von Teamevents', 'Aufbau von Power BI Dashboards für das Reporting', 'Datenabfragen mit SQL'])] },
    h('IT-Kenntnisse'),
    { type: 'paragraph', content: [{ type: 'text', text: 'Technisch: ', marks: [{ type: 'bold' }] }, { type: 'text', text: 'Excel, Python, SQL' }] },
  ] } };
  const letterModel = { version: 1, template: 'builtin:letter-classic', meta: { name: 'Erika Beispiel (E2E)', language: 'de', date: '01.03.2026', recipient: '{{Firma}}', subject: 'Bewerbung als {{Position}}', closing: 'Mit freundlichen Grüßen' }, settings, content: { type: 'doc', content: [
    p('{{Anrede}},'), p('über {{Quelle}} bin ich auf Ihre Stelle als {{Position}} in {{Ort}} aufmerksam geworden.'), p('Bei der Musterhandel AG habe ich bereits Reporting-Prozesse begleitet.'),
  ] } };
  await ok('entity_create', { entity: 'document', data: { title: 'Lebenslauf (Master)', kind: 'cv', is_master: true, mode: 'visual', model: JSON.stringify(cvModel) } });
  await ok('entity_create', { entity: 'document', data: { title: 'Anschreiben (Master)', kind: 'cover_letter', is_master: true, mode: 'visual', model: JSON.stringify(letterModel) } });

  // Master selbst ist nicht anpassbar
  const masters = await ok('entity_list', { entity: 'document', filter: { is_master: true } });
  R.master_nicht_anpassbar = (await invoke('tailor_preview', { documentId: masters[0].id })).err?.includes('keiner Bewerbung') ?? false;

  // --- UI: Bewerbung → Dokumente → „Aus Muster erstellen & anpassen“ ---
  await nav('Applications');
  await click("(//*[normalize-space()='Nordlicht Analytics GmbH'])[1]");
  await waitFor("return [...document.querySelectorAll('button')].some((b) => b.innerText.trim().startsWith('Dokumente'))", 'Detail');
  await js("[...document.querySelectorAll('button')].find((b) => b.innerText.trim().startsWith('Dokumente')).click(); return true;");
  await waitFor("return !!document.querySelector('[data-testid=tailor-prepare]')", 'Dokumente-Reiter');
  await click("//button[@data-testid='tailor-prepare']");
  await waitFor("return [...document.querySelectorAll('[role=status]')].some((t) => t.innerText.includes('Anschreiben:'))", 'Anpassung gemeldet', 15000);
  R.toast = (await toasts()).includes('Lebenslauf:');
  const docs = await ok('entity_list', { entity: 'document', filter: { application_id: app.id } });
  R.zwei_kopien = docs.length === 2;
  const cv = docs.find((d) => d.kind === 'cv');
  const letter = docs.find((d) => d.kind === 'cover_letter');
  const lm = JSON.parse(letter.model);
  const ltxt = JSON.stringify(lm.content);
  R.platzhalter_betreff = lm.meta.subject === 'Bewerbung als Data Analyst (m/w/d)';
  R.platzhalter_empfaenger = lm.meta.recipient === 'Nordlicht Analytics GmbH';
  R.platzhalter_text = ltxt.includes('über StepStone bin ich auf Ihre Stelle als Data Analyst (m/w/d) in Hamburg') && ltxt.includes('Sehr geehrte Damen und Herren,');
  R.datum_heute = lm.meta.date !== '01.03.2026' && /^\d{2}\.\d{2}\.\d{4}$/.test(lm.meta.date);
  R.alte_firma_nicht_automatisch = ltxt.includes('Musterhandel AG');
  const cm = JSON.parse(cv.model);
  const bullets = cm.content.content[1].content[3].content.map((li) => li.content[0].content[0].text);
  R.stichpunkte_sortiert = bullets[0].startsWith('Aufbau von Power BI') && bullets[2] === 'Organisation von Teamevents';
  R.kenntnisse_sortiert = cm.content.content[3].content[1].text === 'SQL, Excel, Python';
  R.nichts_erfunden = !JSON.stringify(cm).includes('Tableau');
  R.version_gesichert = (await ok('entity_list', { entity: 'document_version', filter: { document_id: letter.id } })).length === 1;

  // --- Document Studio: Reiter „Anzeige“, alte Firma bewusst ersetzen ---
  await click(`//button[.//span[normalize-space()='${letter.title}']]`);
  await waitFor("return [...document.querySelectorAll('aside button')].some((b) => b.innerText.trim() === 'Anzeige')", 'Studio');
  await click("//aside//button[normalize-space()='Anzeige']");
  await waitFor("return !!document.querySelector('[data-testid=tailor-panel]')", 'Panel');
  await shot('tailor-panel');
  R.panel_alte_firma = await js("return [...document.querySelectorAll('[data-testid=tailor-change]')].some((c) => c.dataset.kind === 'old_company' && !c.querySelector('input').checked)");
  R.panel_abdeckung = await js("return (document.querySelector('[data-testid=cov-missing]')?.innerText ?? '').includes('Tableau') && (document.querySelector('[data-testid=cov-profile]')?.innerText ?? '').includes('SQL')");
  await click("//*[@data-testid='tailor-change'][@data-kind='old_company']//input");
  await click("//button[@data-testid='tailor-apply']");
  await waitFor("return [...document.querySelectorAll('[role=status]')].some((t) => t.innerText.includes('übernommen'))", 'übernommen');
  const letter2 = await ok('entity_get', { entity: 'document', id: letter.id });
  R.alte_firma_ersetzt = letter2.model.includes('Bei der Nordlicht Analytics GmbH habe ich') && !letter2.model.includes('Musterhandel');
  R.editor_aktualisiert = await waitFor("return document.body.innerText.includes('Bei der Nordlicht Analytics GmbH habe ich')", 'Editor', 8000).then(() => true, () => false);
  R.zweite_version = (await ok('entity_list', { entity: 'document_version', filter: { document_id: letter.id } })).length === 2;
  await waitFor("return !!document.querySelector('[data-testid=tailor-empty]') || !document.querySelector('[data-testid=tailor-change]')", 'nichts mehr offen', 8000);
  R.danach_nichts_offen = true;

  // --- Bearbeitete Kopien bleiben unangetastet ---
  const again = await ok('tailor_prepare', { applicationId: app.id });
  R.bearbeitet_bleibt = again.documents.every((d) => d.status === 'kept');

  // --- LaTeX-Projekt: Werte maskiert, itemize sortiert ---
  const tex = '\\documentclass{article}\n\\begin{document}\nBewerbung bei {{Firma}}\n\\begin{itemize}\n  \\item Teamevents\n  \\item SQL und Power BI Berichte\n\\end{itemize}\n\\end{document}\n';
  await ok('entity_update', { entity: 'company', id: app.company_id, data: { name: 'Nordlicht & Partner' } });
  const texDoc = await ok('entity_create', { entity: 'document', data: { title: 'LaTeX-Projekt', kind: 'cv', application_id: app.id, mode: 'latex', latex_source: tex, model: '{}' } });
  const plan = await ok('tailor_preview', { documentId: texDoc.id });
  const applied = await ok('tailor_apply', { documentId: texDoc.id, changeIds: plan.changes.map((c) => c.id) });
  R.latex_maskiert = applied.latex_source.includes('Bewerbung bei Nordlicht \\& Partner');
  R.latex_sortiert = applied.latex_source.indexOf('SQL und Power BI') < applied.latex_source.indexOf('Teamevents');
  R.leere_auswahl_abgelehnt = !!(await invoke('tailor_apply', { documentId: texDoc.id, changeIds: [] })).err;

  // --- Workflow-Baustein ---
  const cat = await ok('workflow_catalog', {});
  R.baustein_vorhanden = JSON.stringify(cat).includes('action.tailor_documents');
  const wfs = await ok('workflow_list', {});
  R.pipeline_enthaelt_anpassung = JSON.stringify(wfs.find((w) => w.builtin_key === 'application_pipeline')).includes('action.tailor_documents');
  const app3 = await ok('application_create', { data: { company_name: 'Kranich Logistik', position: 'BI Analyst', status: 'draft', source: 'Indeed', location: 'Bremen', job_description: JOB } });
  const graph = { nodes: [{ id: 't', type: 'trigger.manual' }, { id: 'cv', type: 'action.generate_document', config: { kind: 'cv' } }, { id: 'letter', type: 'action.generate_document', config: { kind: 'cover_letter' } }, { id: 'tailor', type: 'action.tailor_documents' }],
    edges: [{ source: 't', target: 'cv' }, { source: 'cv', target: 'letter' }, { source: 'letter', target: 'tailor' }] };
  const saved = await ok('workflow_save', { id: null, name: 'E2E Anpassen', description: '', graph });
  const wfId = saved.id ?? saved;
  await ok('workflow_run', { id: wfId, refType: 'application', refId: app3.id });
  let run = null;
  for (let i = 0; i < 40; i++) {
    run = (await ok('workflow_runs', { workflowId: wfId, limit: 5 }))[0];
    if (run && !['running', 'queued', 'waiting'].includes(run.status)) break;
    await sleep(500);
  }
  R.workflow_lauf_ok = run?.status === 'ok' || `${run?.status}`;
  const d3 = await ok('entity_list', { entity: 'document', filter: { application_id: app3.id } });
  R.workflow_angepasst = d3.length === 2 && d3.every((d) => !d.model.includes('{{')) && d3.some((d) => d.model.includes('Kranich Logistik'));

  // --- Phase 8: Regelprüfung und KI-Lektorat ---
  const bad = await ok('entity_create', { entity: 'document', data: { title: 'Prüfling', kind: 'cover_letter', application_id: app.id, mode: 'visual', model: JSON.stringify({ ...letterModel,
    meta: { ...letterModel.meta, date: '01.03.2026', recipient: 'Nordlicht & Partner', subject: 'Bewerbung als Data Analyst (m/w/d)' },
    content: { type: 'doc', content: [p('Sehr geehrte Damen und Herren,'), p('mit großem Interesse habe ich die die Anzeige gelesen und bewerbe mich bei der Musterhandel AG als Data Analyst (m/w/d) bei Nordlicht & Partner.'), p('Mit freundlichen Grüßen')] } }) } });
  const rules = await ok('document_check', { documentId: bad.id });
  const rmsg = rules.map((r) => r.message).join(' | ');
  R.regel_doppelt = rmsg.includes('„die die“');
  R.regel_alte_firma = rmsg.includes('Musterhandel AG') && rmsg.includes('anderen Bewerbung');
  R.regel_datum = /Briefdatum 01\.03\.2026 liegt \d+ Tage zurück/.test(rmsg);
  const qa = await ok('qa_enqueue', { documentId: bad.id, fresh: true });
  let qj = null;
  for (let i = 0; i < 120; i++) { qj = await ok('ai_job', { id: qa.id }); if (!['queued', 'running'].includes(qj.status)) break; await sleep(500); }
  R.qa_fertig = qj.status === 'done' || `${qj.status}: ${qj.error}`;
  const qo = qj.output ?? {};
  R.qa_erfundenes_zitat_verworfen = (qo.issues ?? []).length === 2 && !JSON.stringify(qo.issues).includes('Führungserfahrung');
  R.qa_zahl_im_vorschlag_geleert = qo.issues?.[0]?.suggestion === '' && (qo._warnings ?? []).length === 2;
  // UI: Reiter „Prüfen“
  await ok('entity_update', { entity: 'company', id: app.company_id, data: { name: 'Nordlicht Analytics GmbH' } });
  await js("document.querySelector('button svg.lucide-arrow-left').closest('button').click(); return true;");
  await click("(//*[normalize-space()='Prüfling'])[1]");
  await waitFor("return [...document.querySelectorAll('aside button')].some((b) => b.innerText.trim() === 'Prüfen')", 'Studio Prüfling');
  await click("//aside//button[normalize-space()='Prüfen']");
  await waitFor("return !!document.querySelector('[data-testid=review-rules]') && document.querySelectorAll('[data-testid=qa-issue]').length === 2", 'Prüfen-Reiter', 15000);
  R.ui_regeln = await js("return document.querySelector('[data-testid=review-rules]').innerText.includes('die die')");
  await click("(//*[@data-testid='qa-issue']//button)[1]");
  await sleep(300);
  R.ui_zitat_markiert = (await js("return window.getSelection().toString()")).length > 3;
  await shot('review-panel');

  // --- Phase 8: Analytics-Bericht ---
  const an = await ok('analytics_ai_enqueue', { from: null, to: null, fresh: true });
  let aj = null;
  for (let i = 0; i < 120; i++) { aj = await ok('ai_job', { id: an.id }); if (!['queued', 'running'].includes(aj.status)) break; await sleep(500); }
  R.analytics_fertig = aj.status === 'done' || `${aj.status}: ${aj.error}`;
  const ao = aj.output ?? {};
  R.analytics_belegt_bleibt = (ao.insights ?? []).length === 1 && ao.insights[0].text.includes('3 Bewerbungen') && (ao.next_steps ?? []).length === 1;
  R.analytics_kleine_fallzahl = (ao._warnings ?? []).some((w) => w.includes('Kleine Fallzahl'));
  await nav('Analytics');
  await waitFor("return !!document.querySelector('[data-testid=an-ai-insights]')", 'KI-Bericht sichtbar', 15000);
  R.ui_analytics_bericht = true;
  R.qa_baustein = JSON.stringify(cat).includes('agent.quality_assurance');

  // --- Phase 9: eigenes LaTeX-Anschreiben (KOMA, Du-Form) → Kopf angepasst, KI-Entwurf ersetzt nur den Brieftext ---
  const tex5 = fs.readFileSync(new URL('../src-tauri/tests/fixtures/latex/muster_anschreiben.tex', import.meta.url), 'utf8');
  const app5 = await ok('application_create', { data: { company_name: 'Hafenblick GmbH', position: 'Disponent (m/w/d)', status: 'draft', location: 'Kiel', job_description: JOB } });
  const l5 = await ok('entity_create', { entity: 'document', data: { title: 'Brief Hafenblick', kind: 'cover_letter', application_id: app5.id, mode: 'latex', latex_source: tex5, trusted: true } });
  const plan5 = await ok('tailor_preview', { documentId: l5.id });
  await ok('tailor_apply', { documentId: l5.id, changeIds: plan5.changes.filter((c) => c.default).map((c) => c.id) });
  const head5 = (await ok('entity_get', { entity: 'document', id: l5.id })).latex_source;
  R.latex_brief_kopf = head5.includes('\\opening{Liebes Hafenblick-Team,}') && head5.includes('Bewerbung als Disponent (m/w/d)}') && !head5.includes('Lagerwerk');
  await nav('Document Studio');
  await sleep(800);
  await js("document.querySelector('button svg.lucide-arrow-left')?.closest('button')?.click(); return true;");
  await click("(//*[normalize-space()='Brief Hafenblick'])[1]", 15000);
  await waitFor("return [...document.querySelectorAll('aside button')].some((b) => b.innerText.trim() === 'KI')", 'KI-Reiter im LaTeX-Brief');
  await click("//aside//button[normalize-space()='KI']");
  await click("//button[@data-testid='cl-start']", 15000);
  await waitFor("return !!document.querySelector('[data-testid=cl-replace]')", 'Entwurf fertig', 60000);
  R.latex_kein_cursor_einfuegen = await js("return !document.querySelector('[data-testid=cl-insert]')");
  await click("//button[@data-testid='cl-replace']");
  let body5 = '';
  for (let i = 0; i < 40; i++) { body5 = (await ok('entity_get', { entity: 'document', id: l5.id })).latex_source; if (body5.includes('Power BI')) break; await sleep(300); }
  const mid = body5.slice(body5.indexOf('\\opening'), body5.indexOf('\\closing'));
  R.latex_brieftext_ersetzt = mid.includes('Dashboards in Power BI') && !mid.includes('Disposition ist nur so gut') && !mid.includes('47');
  R.latex_rahmen_bleibt = body5.includes('\\opening{Liebes Hafenblick-Team,}') && body5.includes('\\closing{Viele Grüße}') && body5.includes('\\setkomavar{fromname}{Jonas Beispiel}');
  R.latex_version_vorher = (await ok('entity_list', { entity: 'document_version', filter: { document_id: l5.id } })).some((v) => v.label === 'Vor KI-Brieftext' && v.latex.includes('Disposition ist nur so gut'));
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

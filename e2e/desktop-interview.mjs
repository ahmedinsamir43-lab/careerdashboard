// Desktop-E2E Interview Center (Phase 6): echte App + Rust. Prüft Recherche gegen eine lokale Attrappe
// (robots.txt, Zitate mit Quelle, Wikipedia nur mit Firmenname), eigene Quellen, Fragen mit STAR-Vorschlag
// aus dem Profil (Bearbeitungen bleiben bei Neuerzeugung), Selbstpräsentation mit Sprechzeit, Simulator mit
// Rückfrage und Auswertung (Heuristik), lokale Transkription mit whisper-Attrappe, Workflow-Vorlage.
// Start: MOCK_RESEARCH_PORT=11900 node e2e/mock-research.mjs &  ·  CAREER_OS_RESEARCH_MOCK=127.0.0.1:11900 xvfb-run tauri-driver &
//        CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-interview.mjs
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
const MOCK = `http://127.0.0.1:${process.env.MOCK_RESEARCH_PORT ?? 11900}`;
const DATA = path.join(os.homedir(), '.local/share/de.careeros.app');
const R = {};

/** 1 s Stille als 16-kHz-mono-PCM16-WAV (Base64) */
function wavB64(seconds = 1) {
  const n = 16000 * seconds;
  const b = Buffer.alloc(44 + n * 2);
  b.write('RIFF', 0); b.writeUInt32LE(36 + n * 2, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(16000, 24); b.writeUInt32LE(32000, 28);
  b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(n * 2, 40);
  return b.toString('base64');
}

const GOOD = 'Im Projekt bei meinem letzten Arbeitgeber dauerten die Monatsberichte zwei Tage. Meine Aufgabe war es, das zu beschleunigen. ' +
  'Ich habe die Datenquellen analysiert, SQL-Abfragen aufgebaut und ein Dashboard umgesetzt. Ich habe außerdem das Team geschult. ' +
  'Das Ergebnis: Der Bericht dauert jetzt 2 Stunden statt 2 Tagen und die Fehlerquote ist um 30 % gesunken.';

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await sleep(3000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);

  // --- Testdaten: Profil, Erfahrung mit STAR-Feldern, Bewerbung mit Anzeige, Unternehmenswebsite ---
  await invoke('entity_update', { entity: 'profile', id: 1, data: { first_name: 'Alex', last_name: 'Beispiel', headline: 'Datenanalyst mit Fokus Controlling' } });
  const ex = await invoke('entity_create', { entity: 'experience', data: { company: 'Alt AG', title: 'Werkstudent Controlling', start_date: '2023-04-01', current: true,
    problem: 'Die monatlichen Berichte wurden manuell in Excel erstellt und dauerten zwei Tage.', task: 'Reporting mit SQL automatisieren',
    approach: 'Datenquellen analysiert und SQL-Abfragen aufgebaut', result: 'Bericht in 2 Stunden statt 2 Tagen' } });
  if (ex.err) throw new Error('Erfahrung: ' + ex.err);
  const app = await invoke('application_create', { data: { company_name: 'Muster E2E GmbH', position: 'Data Analyst', status: 'interview',
    job_description: 'Ihre Aufgaben:\n- Reporting\n\nIhr Profil:\n- Sehr gute SQL-Kenntnisse\n- Teamfähigkeit und Kommunikationsstärke\n- Erfahrung mit Python wünschenswert' } });
  if (app.err) throw new Error('Bewerbung: ' + app.err);
  const appId = app.ok.id;
  const companyId = app.ok.company_id;
  await invoke('entity_update', { entity: 'company', id: companyId, data: { website: 'https://www.muster-e2e.de' } });

  // --- Navigation: Bereich aktiv, Einstieg aus der Bewerbungsdetailansicht ---
  R.navigation_aktiv = await js("return [...document.querySelectorAll('nav button')].some((b) => b.innerText.includes('Interview Center') && !b.disabled)");
  await nav('Applications');
  await sleep(800);
  await click("//div[contains(@class,'cursor-pointer')][.//*[contains(text(),'Muster E2E GmbH')]]").catch(() => {});
  let viaDetail = false;
  try {
    await waitFor("return !!document.querySelector('[data-testid=open-interview]')", 'Detailansicht', 6000);
    await click("//*[@data-testid='open-interview']");
    viaDetail = true;
  } catch { await nav('Interview Center'); }
  await waitFor("return !!document.querySelector('[data-testid=iv-app]')", 'Interview Center');
  R.einstieg_aus_detail = viaDetail;
  R.bewerbung_gewaehlt = await js(`return document.querySelector('[data-testid=iv-app]').value === '${appId}'`);

  // --- V1: Recherche ---
  await click("//*[@data-testid='research-run']");
  await waitFor("return !!document.querySelector('[data-testid=research-result]')", 'Recherche-Ergebnis', 60000);
  await sleep(500);
  R.zitat_geschaeftsmodell = await js(has('[data-testid=research-section-business]', 'führender Anbieter von Software'));
  R.zitat_werte = await js(has('[data-testid=research-section-values]', 'Vertrauen, Respekt'));
  R.zitat_aktuelles = await js(has('[data-testid=research-section-news]', 'Entwicklungszentrum in Leipzig'));
  R.keine_boilerplate = !(await js("return document.body.innerText.includes('Wir verwenden Cookies')"));
  R.quellen_mit_robots = await js(has('[data-testid=research-sources]', 'robots.txt'));
  R.wikipedia_quelle = await js(has('[data-testid=research-sources]', 'Wikipedia: Muster E2E GmbH'));
  const log = await (await fetch(MOCK + '/__log')).json();
  R.robots_beachtet = log.some((l) => l.endsWith('/robots.txt')) && !log.some((l) => l.includes('/intern'));
  const wikiQ = log.filter((l) => l.startsWith('de.wikipedia.org/w/rest.php'));
  R.wikipedia_nur_firmenname = wikiQ.length === 1 && decodeURIComponent(wikiQ[0].replace(/\+/g, ' ')).includes('q=Muster E2E GmbH&limit=5') && !log.some((l) => /alex|beispiel|data analyst/i.test(decodeURIComponent(l)));
  const research = (await invoke('interview_research_latest', { companyId })).ok;
  R.zitate_woertlich = Object.values(research.sections).flat().length >= 5 && research.sources.every((s) => !('text' in s));
  await shot('iv-research');

  // Eigene Quelle
  await click("//*[@data-testid='note-add']");
  await setField('[data-testid=note-title]', 'Gesprächsnotiz Recruiterin');
  await setField('[data-testid=note-text]', 'Laut Recruiterin legt die Muster E2E GmbH großen Wert auf Eigenverantwortung und Teamarbeit in kleinen Produktteams.');
  await click("//*[@data-testid='note-save']");
  await waitFor("return document.body.innerText.includes('Gesprächsnotiz Recruiterin')", 'Notiz gespeichert');
  R.eigene_quelle = true;
  R.ki_ohne_ollama_deaktiviert = await js("const b=[...document.querySelectorAll('button')].find((x)=>x.innerText.trim()==='Zusammenfassen'); return !!b && b.disabled");

  // --- V2: Fragen mit STAR ---
  await tab('Fragen & Antworten');
  await click("//*[@data-testid='q-generate']");
  await waitFor("return !!document.querySelector('[data-testid=q-list]')", 'Fragenliste', 15000);
  const qs = (await invoke('interview_questions', { applicationId: appId })).ok;
  const sql = qs.find((q) => q.question.includes('SQL-Kenntnisse'));
  R.fragen_alle_kategorien = new Set(qs.map((q) => q.category)).size === 5;
  R.star_vorschlag_aus_profil = !!sql && sql.experience_id === ex.ok.id && sql.situation.includes('manuell in Excel');
  R.rueckfrage_aus_recherche = qs.some((q) => q.category === 'reverse' && q.question.includes('Digitalisierung der Lieferketten'));
  await click(`//*[@data-testid='q-${sql.id}']/button`);
  await waitFor("return !!document.querySelector('[data-testid=q-answer]')", 'Frage geöffnet');
  R.star_felder_vorbefuellt = await js("return document.querySelector('[data-testid=q-star-situation]').value.includes('manuell in Excel')");
  await setField('[data-testid=q-star-result]', 'Bericht in 2 Stunden statt 2 Tagen; Fehlerquote deutlich gesunken.');
  await click("//*[@data-testid='q-save']");
  await sleep(800);
  const before = (await invoke('interview_questions', { applicationId: appId })).ok.length;
  await click("//*[@data-testid='q-generate']");
  await sleep(1500);
  const after = (await invoke('interview_questions', { applicationId: appId })).ok;
  R.bearbeitung_bleibt = after.length === before && after.find((q) => q.id === sql.id)?.result.includes('Fehlerquote');
  await shot('iv-questions');

  // --- V2: Selbstpräsentation ---
  await tab('Selbstpräsentation');
  await waitFor("return !!document.querySelector('[data-testid=prep-draft-pitch]')", 'Selbstpräsentation');
  await click("//*[@data-testid='prep-draft-pitch']");
  await sleep(300);
  R.pitch_entwurf = await js("return document.querySelector('[data-testid=prep-pitch] textarea').value.startsWith('Mein Name ist Alex Beispiel')");
  R.pitch_ergebnis_aus_profil = await js("return document.querySelector('[data-testid=prep-pitch] textarea').value.includes('Bericht in 2 Stunden statt 2 Tagen')");
  R.sprechzeit_angezeigt = await js(has('[data-testid=prep-time-pitch]', 'Sprechzeit'));
  R.platzhalter_markiert = await js(has('[data-testid=prep-pitch]', 'Platzhalter offen'));
  await click("//*[@data-testid='prep-save']");
  await sleep(800);
  R.pitch_gespeichert = ((await invoke('interview_prep_get', { applicationId: appId })).ok.pitch ?? '').startsWith('Mein Name ist');
  await shot('iv-prep');

  // --- V4: lokale Spracherkennung mit whisper-Attrappe (feste Argumente, Aufnahme wird gelöscht) ---
  const tools = path.join(DATA, 'tools/whisper');
  fs.mkdirSync(tools, { recursive: true });
  fs.mkdirSync(path.join(DATA, 'models/whisper'), { recursive: true });
  fs.writeFileSync(path.join(tools, 'whisper-cli'), '#!/bin/sh\ncase "$*" in *"-l de"*"-nt"*) echo " [Musik]"; echo " Ich habe das Reporting mit SQL automatisiert." ;; *) exit 3 ;; esac\n', { mode: 0o755 });
  fs.writeFileSync(path.join(DATA, 'models/whisper/ggml-base.bin'), 'x');
  const sp = (await invoke('interview_speech_status', {})).ok;
  R.sprache_erkannt = sp.available && sp.model === 'ggml-base.bin';
  const tr = await invoke('interview_transcribe', { wavBase64: wavB64(1), language: 'de' });
  R.transkription_lokal = tr.ok?.text === 'Ich habe das Reporting mit SQL automatisiert.' && tr.ok?.seconds === 1;
  R.aufnahme_geloescht = !fs.existsSync(path.join(DATA, 'tmp')) || fs.readdirSync(path.join(DATA, 'tmp')).length === 0;
  R.ungueltiges_audio_abgelehnt = !!(await invoke('interview_transcribe', { wavBase64: Buffer.from('kein audio').toString('base64'), language: 'de' })).err;

  // --- V3: Simulator ---
  await tab('Simulator');
  await waitFor("return !!document.querySelector('[data-testid=sim-start]')", 'Simulator');
  await setSelect('[data-testid=sim-count]', '3');
  // Motivation und Rückfragen abwählen → Ablauf: Einstieg, Fachfrage, Situationsfrage
  for (const label of ['Motivation', 'Rückfragen']) await click(`//button[@aria-pressed='true'][normalize-space()='${label}']`);
  await sleep(200);
  await click("//*[@data-testid='sim-start']");
  await waitFor("return !!document.querySelector('[data-testid=sim-question]')", 'erste Frage');
  R.einstiegsfrage = await js(has('[data-testid=sim-question]', 'Erzählen Sie uns etwas über sich'));
  R.spracheingabe_angeboten = await js("return !!document.querySelector('[data-testid=sim-voice]')");
  await setField('[data-testid=sim-answer]', 'Ich bin Analyst.');
  await click("//*[@data-testid='sim-submit']");
  await waitFor("return !!document.querySelector('[data-testid=sim-followup]')", 'Rückfrage');
  R.rueckfrage = true;
  R.feedback_heuristik = await js(has('[data-testid=sim-score]', 'Heuristik'));
  await setField('[data-testid=sim-answer]', 'Zum Beispiel habe ich 2024 das monatliche Reporting mit SQL automatisiert und damit viel Zeit gespart.');
  await click("//*[@data-testid='sim-submit']");
  await waitFor("return !document.querySelector('[data-testid=sim-followup]') && document.querySelector('[data-testid=sim-progress]')?.innerText.includes('Frage 2')", 'zweite Frage');
  await setField('[data-testid=sim-answer]', GOOD);
  await click("//*[@data-testid='sim-submit']");
  await sleep(1200);
  const sess = (await invoke('interview_sessions', { applicationId: appId })).ok[0];
  const detail = (await invoke('interview_session_get', { sessionId: sess.id })).ok;
  const good = detail.answers.find((a) => a.answer === GOOD);
  R.star_antwort_hoch = (!!good && good.category === 'technical' && good.analysis.score >= 70 && good.analysis.star.needed && good.analysis.star.result) || JSON.stringify(good ?? detail.plan);
  R.star_anzeige = await js("return !!document.querySelector('[data-testid=sim-feedback]')");
  await shot('iv-simulator');
  // restliche Fragen überspringen, dann auswerten
  for (let i = 0; i < 4 && (await js("return !!document.querySelector('[data-testid=sim-skip]')")); i++) {
    await click("//*[@data-testid='sim-skip']");
    await sleep(700);
  }
  await click("//*[@data-testid='sim-summary'] | //*[@data-testid='sim-finish']");
  await waitFor("return !!document.querySelector('[data-testid=sim-result]')", 'Auswertung');
  R.auswertung = await js(has('[data-testid=sim-result]', 'Heuristik'));
  R.schwerpunkte = await js("return (document.querySelector('[data-testid=sim-top]')?.innerText ?? '').length > 30");
  const qs2 = (await invoke('interview_questions', { applicationId: appId })).ok;
  R.geuebt_gezaehlt = qs2.some((q) => q.practiced > 0 && q.last_score != null);
  await shot('iv-summary');

  // --- Workflow-Vorlage „Interviewtermin → Vorbereitung“ nutzt die Recherche der letzten 24 h ---
  const wf = (await invoke('workflow_list', {})).ok.find((w) => w.builtin_key === 'interview_prep');
  const run = await invoke('workflow_run', { id: wf.id, refType: 'application', refId: appId });
  if (run.err) throw new Error('Workflow: ' + run.err);
  const t0 = Date.now();
  let rd = null;
  while (Date.now() - t0 < 30000) {
    rd = (await invoke('workflow_run_detail', { id: run.ok })).ok;
    if (['ok', 'error'].includes(rd.status)) break;
    await sleep(500);
  }
  const step = (id) => rd.steps.find((s) => s.node_id === id);
  R.workflow_ok = rd.status === 'ok' || JSON.stringify(rd.steps.map((x) => [x.node_id, x.status, x.message]));
  R.workflow_recherche_wiederverwendet = (step('research')?.message ?? '').includes('wiederverwendet');
  R.workflow_pitch_unveraendert = (step('pitch')?.message ?? '').includes('bereits vorhanden');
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

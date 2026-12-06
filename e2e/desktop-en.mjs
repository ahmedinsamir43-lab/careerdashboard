// Desktop-E2E Phase 8: englische Oberfläche. Wechselt auf EN, öffnet jede Seite (mit Beispieldaten) und meldet
// sichtbare deutsche Oberflächentexte. Daten stehen in ALLOW; Meldungen des App-Kerns sind mit data-i18n="core" markiert.
// Start: xvfb-run tauri-driver &  ·  CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-en.mjs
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
const R = {};
const ok = async (cmd, args) => { const r = await invoke(cmd, args); if (r.err) throw new Error(`${cmd}: ${r.err}`); return r.ok; };
const closeOnboarding = async () => {
  await sleep(800);
  await fullMode(wd, S, sleep);
  if (await js("return !!document.querySelector('[role=dialog]')")) await click("//div[@role='dialog']//button[contains(., 'Los geht') or contains(., 'started')]").catch(() => {});
  await waitFor("return !document.querySelector('[role=dialog]')", 'Onboarding geschlossen', 8000).catch(() => {});
};
// Deutsch erkennen: Umlaute/ß oder häufige deutsche Funktionswörter
const GERMAN = /[äöüÄÖÜß]|\b(und|oder|der|die|das|den|dem|nicht|keine?|noch|mit|für|von|ist|sind|wird|werden|bitte|Bewerbung(en)?|Speichern|Abbrechen|Löschen|Neu|Alle|Aufgaben?|Termine?|Unterlagen|Stelle|Anzeige|Einstellungen)\b/;
// Daten und Texte aus dem App-Kern (bewusst nicht übersetzt, siehe i18n-Regeln)
const ALLOW = [/Nordlicht Analytics/, /Data Analyst/, /Bielefeld/, /SQL|Power BI|Python/, /Bewerbung angelegt/, /POP3\/IMAP Abruf/, /Gütersloh/,
  // Dokumentinhalt (LaTeX-Quelltext)
  /^%/];
const pages = ['Dashboard', 'Applications', 'Job Discovery', 'My Profile', 'Document Studio', 'Inbox', 'Interview Center', 'Calendar', 'Workflow Center', 'Analytics', 'Portfolio', 'Settings'];
const found = {};
const scan = async (where) => {
  await sleep(1200);
  // Texte aus dem App-Kern (Rust) sind mit data-i18n="core" markiert und bleiben Deutsch – für den Scan ausblenden
  const raw = await js(`const core = [...document.querySelectorAll('[data-i18n=core]')];
    core.forEach((e) => { e.dataset.prev = e.style.display; e.style.display = 'none'; });
    const s = document.body.innerText;
    core.forEach((e) => { e.style.display = e.dataset.prev; });
    return s;`);
  const lines = raw.split('\n').map((l) => l.trim()).filter(Boolean);
  const bad = lines.filter((l) => GERMAN.test(l) && !ALLOW.some((a) => a.test(l)));
  if (bad.length) found[where] = [...new Set(bad)].slice(0, 25);
};

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await closeOnboarding();
  // Beispieldaten, damit Listen/Detailansichten nicht leer sind
  const app = await ok('application_create', { data: { company_name: 'Nordlicht Analytics GmbH', position: 'Data Analyst', location: 'Bielefeld', status: 'applied',
    job_description: 'Ihr Profil:\n- Sehr gute Kenntnisse in SQL\n- Erfahrung mit Power BI\n- Python von Vorteil' } });
  await ok('entity_create', { entity: 'task', data: { application_id: app.id, title: 'Follow-up', due_on: '2030-01-01' } });
  const letterModel = { version: 1, template: 'builtin:letter-classic', meta: { language: 'de', date: '01.12.2026', subject: 'Cover letter' }, settings: {},
    content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Dear Sir or Madam,' }] }] } };
  const doc = await ok('entity_create', { entity: 'document', data: { title: 'Letter EN-Test', kind: 'cover_letter', application_id: app.id, mode: 'visual', model: JSON.stringify(letterModel) } });

  await nav('Settings');
  await click("//button[@data-testid='lang-en']");
  await waitFor("return document.documentElement.lang === 'en'", 'Englisch');
  for (const p of pages) {
    await nav(p);
    await scan(p);
  }
  // Detailansicht einer Bewerbung mit allen Reitern
  await nav('Applications');
  await click(`//*[contains(@class,'cursor-pointer') or @role='button'][.//*[contains(., 'Nordlicht Analytics')]]`).catch(() => {});
  await sleep(800);
  const tabs = await js("return [...document.querySelectorAll('[role=dialog] [role=tab]')].map((t) => t.innerText.trim())");
  for (let i = 0; i < (tabs?.length ?? 0); i++) {
    await js("document.querySelectorAll('[role=dialog] [role=tab]')[arguments[0]].click(); return true", [i]);
    await scan(`Bewerbung › ${tabs[i]}`);
  }
  R.reiter_geprueft = tabs?.length ?? 0;
  await js("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); return true");
  await sleep(500);

  // Document Studio mit Dokument, alle Seitenreiter
  await nav('Document Studio');
  await click("//button[.//*[contains(., 'Letter EN-Test')]] | //button[contains(., 'Letter EN-Test')]");
  await waitFor("return !!document.querySelector('.ProseMirror')", 'Studio', 20000);
  await scan('Document Studio › Editor');
  const side = await js("return [...document.querySelectorAll('main [role=tab]')].map((t) => t.innerText.trim())");
  for (let i = 0; i < (side?.length ?? 0); i++) {
    await js("document.querySelectorAll('main [role=tab]')[arguments[0]].click(); return true", [i]);
    await scan(`Document Studio › ${side[i]}`);
  }
  R.studio_reiter = side?.length ?? 0;
  // Seitenleiste (Kopfdaten, Layout, Dateien, Versionen, Protokoll, KI, Anzeige, Prüfen)
  const panels = await js("return [...document.querySelectorAll('main button[aria-pressed]')].map((b) => b.innerText.trim()).filter(Boolean)");
  for (let i = 0; i < (panels?.length ?? 0); i++) {
    await js("const b = [...document.querySelectorAll('main button[aria-pressed]')].filter((x) => x.innerText.trim())[arguments[0]]; if (b.getAttribute('aria-pressed') !== 'true') b.click(); return true", [i]);
    await sleep(800);
    await scan(`Document Studio › ${panels[i]}`);
  }
  R.studio_seitenleisten = panels?.length ?? 0;
  R.studio_geoeffnet = doc.id > 0;
  R.seiten_geprueft = pages.length;
  R.deutsche_reste = found;
  R.keine_deutschen_reste = Object.keys(found).length === 0;
} catch (e) {
  R.fehler = String(e?.message ?? e);
} finally {
  console.log(JSON.stringify(R, null, 2));
  await wd('DELETE', `/session/${s.sessionId}`).catch(() => {});
  const failed = Object.entries(R).filter(([k, v]) => v === false || k === 'fehler');
  if (failed.length) { console.error('FEHLGESCHLAGEN:', failed.map(([k]) => k).join(', ')); process.exit(1); }
}

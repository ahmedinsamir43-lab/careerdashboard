// Desktop-E2E Phase 9 (Betrieb): „Über CAREER OS“ zeigt Version, leeres Fehlerprotokoll und Sicherungen;
// Sicherung erscheint nach „Backup erstellen“; ein zweiter Programmstart beendet sich und holt das Fenster nach vorn.
// Start (Linux braucht für die Einzelinstanz einen Session-Bus; Windows nutzt einen Mutex):
// dbus-run-session -- xvfb-run tauri-driver &  ·  CAREER_OS_BIN=src-tauri/target/debug/career-os node e2e/desktop-release.mjs
import { fullMode } from './full-mode.mjs';
import fs from 'node:fs';
import { spawn, execSync } from 'node:child_process';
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
const R = {};
const ok = async (cmd, args) => { const r = await invoke(cmd, args); if (r.err) throw new Error(`${cmd}: ${r.err}`); return r.ok; };
const nav = (label) => click(`//nav//button[.//span[normalize-space()='${label}']] | //nav//a[.//span[normalize-space()='${label}']]`);
const VERSION = JSON.parse(fs.readFileSync(new URL('../package.json', import.meta.url))).version;

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await sleep(800);
  await fullMode(wd, S, sleep);
  if (await js("return !!document.querySelector('[role=dialog]')")) await click("//div[@role='dialog']//button[contains(., 'Los geht')]").catch(() => {});
  const info = await ok('app_info');
  R.version_gleich_package_json = info.version === VERSION;
  R.protokoll_leer = Array.isArray(info.log) && info.log.length === 0;
  R.protokoll_im_datenordner = info.log_file.startsWith(info.data_dir) && info.log_file.endsWith('career-os.log');
  R.keine_sicherungen = info.backups.length === 0;

  await nav('Settings');
  await waitFor(has('[data-testid=about-card]', `Version ${VERSION}`), 'Über-Karte');
  R.ui_version = true;
  R.ui_protokoll_leer = await js(has('[data-testid=about-card]', 'Keine Einträge'));
  await click("//button[normalize-space()='Backup erstellen']");
  await waitFor("return [...document.querySelectorAll('[data-testid=about-card] li')].some((l) => l.innerText.includes('.db'))", 'Sicherung in der Liste');
  R.ui_sicherung_gelistet = true;
  R.sicherung_im_befehl = (await ok('app_info')).backups.length === 1;

  // Zweiter Start: gleiche Umgebung wie die laufende App (Display, Session-Bus, Datenordner)
  const pid = execSync('pgrep -n -x career-os').toString().trim();
  const env = Object.fromEntries(fs.readFileSync(`/proc/${pid}/environ`).toString().split('\0').filter(Boolean).map((l) => [l.slice(0, l.indexOf('=')), l.slice(l.indexOf('=') + 1)]));
  const t0 = Date.now();
  const code = await new Promise((resolve) => {
    const p = spawn(APP, [], { env, stdio: 'ignore' });
    const timer = setTimeout(() => { p.kill(); resolve('läuft weiter'); }, 15000);
    p.on('exit', (c) => { clearTimeout(timer); resolve(c); });
  });
  R.zweiter_start_beendet = code === 0;
  R.zweiter_start_ms = Date.now() - t0;
  await sleep(500);
  R.erste_instanz_laeuft = await js('return !!document.querySelector("nav")');
} catch (e) {
  R.fehler = String(e?.message ?? e);
} finally {
  console.log(JSON.stringify(R, null, 2));
  await wd('DELETE', `/session/${s.sessionId}`).catch(() => {});
  const failed = Object.entries(R).filter(([k, v]) => v === false || k === 'fehler');
  if (failed.length) { console.error('FEHLGESCHLAGEN:', failed.map(([k]) => k).join(', ')); process.exit(1); }
}

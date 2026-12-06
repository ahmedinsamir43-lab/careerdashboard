// Desktop-E2E Opt-in-Portalsuche: echte App + echter Playwright-Sidecar (Chromium) gegen eine lokale
// Portal-Attrappe (e2e/mock-portals.mjs). Prüft Einwilligung, Drosselung, Rendering, Parser, Sperr-Erkennung,
// Pause und Cache – NICHT das Verhalten der echten Portale.
// Start: MOCK_PORTAL_PORT=11700 node e2e/mock-portals.mjs &
//        CAREER_OS_PORTAL_MOCK=127.0.0.1:11700 CAREER_OS_PLAYWRIGHT_DEV=1 NODE_PATH=$(npm root -g) xvfb-run tauri-driver &
import { fullMode } from './full-mode.mjs';
const BASE = 'http://127.0.0.1:4444';
const APP = process.env.CAREER_OS_BIN ?? new URL('../src-tauri/target/debug/career-os', import.meta.url).pathname;
const MOCK = `http://127.0.0.1:${process.env.MOCK_PORTAL_PORT ?? 11700}`;
const wd = async (method, path, body) => {
  const r = await fetch(BASE + path, { method, headers: { 'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
  const j = await r.json();
  if (j.value && j.value.error) throw new Error(path + ': ' + j.value.message);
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
const mockLog = async () => (await fetch(MOCK + '/__log')).json();
const BROWSER = process.env.CAREER_OS_BROWSER_TEST_PATH ?? '/opt/pw-browsers/chromium';
const pad = (n) => String(n).padStart(2, '0');
const R = {};

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await sleep(3000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);

  // --- 1. Standard: aus; Umgehung des Dialogs über settings_set wird abgewiesen ---
  R.direkt_gesperrt = !!(await invoke('settings_set', { key: 'discovery.portal_search', value: true })).err;
  R.ohne_bestaetigung_abgewiesen = !!(await invoke('discovery_portal_consent', { enabled: true, accepted: false })).err;
  await invoke('settings_set', { key: 'discovery.browser_path', value: BROWSER });
  const p = await invoke('entity_create', { entity: 'search_profile', data: { name: 'Portal-E2E', titles: JSON.stringify(['Data Analyst', 'BI Analyst', 'Controller']), regions: JSON.stringify(['Bielefeld']), radius_km: 25, sources: JSON.stringify(['stepstone', 'indeed', 'linkedin']) } });
  if (p.err) throw new Error('Profil: ' + p.err);
  const profileId = p.ok.id;

  // Lauf ohne Einwilligung: Portale übersprungen, kein Seitenaufruf
  await invoke('discovery_run', { profileId });
  const waitRun = async (n) => {
    const t0 = Date.now();
    for (;;) {
      const runs = (await invoke('discovery_runs', { limit: 5 })).ok ?? [];
      if (runs.length >= n && runs[0].finished_at) return runs[0];
      if (Date.now() - t0 > 120000) throw new Error('Lauf endet nicht');
      await sleep(500);
    }
  };
  const r1 = await waitRun(1);
  R.ohne_einwilligung_uebersprungen = r1.sources.every((s) => s.status === 'skipped' && /nicht aktiviert/.test(s.error)) && (await mockLog()).length === 0;

  // --- 2. Einwilligungsdialog in der UI ---
  await nav('Job Discovery');
  await click("//button[@role='tab' and normalize-space()='Quellen']");
  await waitFor("return !!document.querySelector('[data-testid=portal-search-card]')", 'Portal-Karte');
  R.standard_aus = await js(has('[data-testid=portal-search-card]', 'aus'));
  await click("//*[@data-testid='portal-search-card']//button[contains(., 'Aktivieren')]");
  await waitFor("return !!document.querySelector('[data-testid=portal-consent]')", 'Einwilligungsdialog');
  R.risiken_sichtbar = await js(has('[data-testid=portal-consent]', 'Nutzungsbedingungen'));
  R.button_ohne_haken_gesperrt = await js("return [...document.querySelectorAll('[role=dialog] button')].find((b) => b.textContent.includes('Auf eigenes Risiko'))?.disabled === true");
  await click("//*[@data-testid='portal-consent']//input[@type='checkbox']");
  await click("//div[@role='dialog']//button[contains(., 'Auf eigenes Risiko aktivieren')]");
  await waitFor(has('[data-testid=portal-search-card]', 'Eingewilligt am'), 'aktiv');
  R.aktiviert = true;
  await shot('portal-sources');

  // --- 3. Lauf: StepStone (JS-gerendert) + Indeed (eingebettete Daten) + LinkedIn (Login-Wand) ---
  const t0 = Date.now();
  await invoke('discovery_run', { profileId });
  const r2 = await waitRun(2);
  const by = Object.fromEntries(r2.sources.map((s) => [s.source, s]));
  R.stepstone_gerendert = by.stepstone?.status === 'ok' && by.stepstone.found === 4; // 2 Titel × 2 Treffer (gleiche URLs → Dubletten)
  R.indeed_daten = by.indeed?.status === 'ok' && by.indeed.found === 4;
  R.linkedin_login_wand = by.linkedin?.status === 'blocked' && /Login-Wand/.test(by.linkedin.error);
  const log = await mockLog();
  const pages = log.filter((l) => !l.path.includes('authwall'));
  R.max_zwei_seiten_je_portal = ['stepstone', 'indeed'].every((k) => pages.filter((l) => l.path.startsWith('/' + k)).length === 2) && pages.filter((l) => l.path.startsWith('/linkedin')).length === 1;
  R.nur_erste_zwei_titel = !log.some((l) => /controller/i.test(l.path + l.query));
  R.keine_detailseiten = !log.some((l) => /stellenangebote--|viewjob/.test(l.path));
  R.keine_cookies = log.every((l) => l.cookie === '');
  const gaps = pages.slice(1).map((l, i) => l.t - pages[i].t);
  R.gedrosselt = gaps.every((g) => g >= 250);
  R.ua_unveraendert = log.every((l) => /HeadlessChrome|Chrome/.test(l.ua));
  const feed = (await invoke('discovery_feed', { filter: { state: 'all', limit: 100 } })).ok ?? [];
  R.feed_eintraege = feed.filter((j) => ['stepstone', 'indeed'].includes(j.source)).length;
  // „Data Analyst (m/w/d) · Muster GmbH · Bielefeld“ kommt auf beiden Portalen vor → ein Eintrag, zweite Quelle als „auch auf“
  R.dublette_erkannt = feed.filter((j) => j.title.startsWith('Data Analyst (m/w/d)')).length === 1 && feed.some((j) => /^(indeed|stepstone)\|/m.test(j.also_on ?? ''));
  R.dauer_ms = Date.now() - t0;

  // --- 4. Pause nach Sperre: LinkedIn wird im nächsten Lauf nicht erneut aufgerufen ---
  const before = (await mockLog()).length;
  await invoke('discovery_run', { profileId });
  const r3 = await waitRun(3);
  const li = r3.sources.find((s) => s.source === 'linkedin');
  R.pause_nach_sperre = li?.status === 'skipped' && /pausiert bis/.test(li.error);
  const after = (await mockLog()).slice(before);
  R.cache_genutzt = after.length === 0; // Such-URLs < 30 min alt → kein erneuter Abruf
  await nav('Dashboard');
  await nav('Job Discovery');
  await click("//button[@role='tab' and normalize-space()='Quellen']");
  await waitFor("return document.body.innerText.includes('Nach Sperre pausiert bis')", 'Pause in der UI');
  R.pause_sichtbar = true;
  await shot('portal-blocked');

  // --- 5. Deaktivieren ---
  await click("//*[@data-testid='portal-search-card']//button[normalize-space()='Deaktivieren']");
  await waitFor(has('[data-testid=portal-search-card]', 'aus'), 'deaktiviert');
  R.deaktivierbar = !(await invoke('settings_get_all', {})).ok['discovery.portal_search'];
} catch (e) {
  R.fehler = String(e.message ?? e);
  try { R.seite = (await text()).slice(0, 1500); } catch { /* ignorieren */ }
  await shot('fehler');
} finally {
  await wd('DELETE', S(''));
}
console.log(JSON.stringify(R, null, 2));
const bad = Object.entries(R).filter(([k, v]) => v === false || (typeof v === 'string' && k !== 'seite'));
if (bad.length || R.feed_eintraege !== 3) { console.error('FEHLGESCHLAGEN:', bad.map(([k]) => k).join(', ')); process.exit(1); }

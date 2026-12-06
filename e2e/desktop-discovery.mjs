// Desktop-E2E Job Discovery: echte App (WebKitGTK), echte Rust-Imports, Dublettenerkennung,
// Übernahme in Bewerbung, Suchmonitor/Laufhistorie. Kein Netzwerk nötig (Quelle RSS ohne Feeds → Fehlerstatus).
// Voraussetzungen wie e2e/desktop.mjs.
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
const s = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': { application: APP } } } });
const S = (p) => `/session/${s.sessionId}${p}`;
const EL = 'element-6066-11e4-a52f-4d65726c656d656e';
const find = async (xpath) => { const v = await wd('POST', S('/element'), { using: 'xpath', value: xpath }); const id = v && (v[EL] ?? Object.values(v)[0]); if (!id) throw new Error('nicht gefunden: ' + xpath); return id; };
// Klick mit Wiederholung (Ansichten werden lazy geladen; Dialoge schließen animiert)
const click = async (xpath, ms = 8000) => {
  const t0 = Date.now();
  for (;;) {
    try { return await wd('POST', S(`/element/${await find(xpath)}/click`), {}); } catch (e) { if (Date.now() - t0 > ms) throw e; await new Promise((r) => setTimeout(r, 250)); }
  }
};
const js = (script, args = []) => wd('POST', S('/execute/sync'), { script, args });
const waitFor = async (script, label, ms = 30000) => {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) { if (await js(script)) return; await sleep(300); }
  throw new Error('Zeitüberschreitung: ' + label);
};
// React-kontrollierte Felder setzen
const setField = (selector, value) => js(`
  const el = document.querySelector(arguments[0]);
  const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : el.tagName === 'SELECT' ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, arguments[1]);
  el.dispatchEvent(new Event(el.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true }));
  return true;`, [selector, value]);
const setByLabel = async (label, value) => {
  const id = await js(`const l=[...document.querySelectorAll('label')].find(l=>l.textContent.trim()===arguments[0]); return l && l.htmlFor;`, [label]);
  if (!id) throw new Error('Feld nicht gefunden: ' + label);
  await setField(`[id="${id}"]`, value);
};
const text = () => js('return document.body.innerText');

const MCP = `**Job Title:** Data Analyst (m/w/d)
**Job Id:** 5-cmh1-0-1
**Company:** Muster GmbH
**Location:** Bielefeld, Nordrhein-Westfalen
**Posted on:** 2026-11-28
**Compensation:** 52.000 € - 60.000 € pro Jahr
**View Job URL:** https://to.indeed.com/viewjob?jk=a1b2c3d4e5f60718

**Job Title:** Werkstudent Controlling
**Company:** Beispiel AG
**Location:** Gütersloh
**View Job URL:** https://to.indeed.com/viewjob?jk=0011223344556677
`;
const results = {};
try {
  await sleep(4000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);
  await click("//nav//button[normalize-space()='Job Discovery']");
  await waitFor("return document.body.innerText.includes('Keine Stellen')", 'Leerer Feed');

  // Suchprofil mit Quelle RSS (ohne Feeds → definierter Fehler ohne Netzwerk)
  await click("//button[@role='tab' and normalize-space()='Suchprofile']");
  await click("//button[normalize-space()='Suchprofil']");
  await sleep(400);
  await setByLabel('Name', 'E2E Analyst');
  await setField('textarea', 'Data Analyst\nBusiness Analyst');
  await setByLabel('Regionen', 'Bielefeld');
  await click("//button[normalize-space()='RSS-/Atom-Feeds']");
  await click("//button[normalize-space()='Speichern']");
  await waitFor("return document.body.innerText.includes('E2E Analyst')", 'Profil gespeichert');

  // MCP-Export importieren
  await click("//button[normalize-space()='Importieren']");
  await sleep(300);
  await click("//button[@role='tab' and normalize-space()='MCP-Export']");
  await setField('textarea[aria-label="Importinhalt"]', MCP);
  await click("//div[@role='dialog']//button[normalize-space()='Importieren']");
  await waitFor("return document.body.innerText.includes('2 erkannt, 2 neu')", 'MCP-Import');

  // Job-Alert-Import ist standardmäßig ausgeblendet → für den Test einschalten
  await js("return window.__TAURI_INTERNALS__.invoke('settings_set', { key: 'discovery.show_alert_import', value: true }).then(() => true)");
  // Job-Alert-E-Mail mit derselben Indeed-Stelle (bekannt) + LinkedIn-Link (neu, Teildaten)
  await click("//button[normalize-space()='Importieren']");
  await sleep(300);
  await click("//button[@role='tab' and normalize-space()='Job-Alert']");
  await setField('textarea[aria-label="Importinhalt"]', '<a href="https://de.indeed.com/rc/clk?jk=a1b2c3d4e5f60718&from=ja">Data Analyst (m/w/d)</a> <a href="https://www.linkedin.com/comm/jobs/view/3912345678/">Process Analyst</a>');
  await click("//div[@role='dialog']//button[normalize-space()='Importieren']");
  await waitFor("return document.body.innerText.includes('2 erkannt, 1 neu')", 'Alert-Import');

  // Manuelle Erfassung derselben Muster-Stelle → Dublette „auch Manuell“
  await click("//button[normalize-space()='Importieren']");
  await sleep(300);
  await click("//button[@role='tab' and normalize-space()='Manuell']");
  await setByLabel('Titel', 'Data Analyst m/w/d');
  await setByLabel('Unternehmen', 'Muster AG');
  await setByLabel('Ort', 'Bielefeld');
  await setByLabel('Beschreibung', 'Deine Aufgaben\n- Reports mit SQL\nDein Profil\n- Python, Power BI');
  await click("//div[@role='dialog']//button[normalize-space()='Importieren']");
  await waitFor("return document.body.innerText.includes('1 erkannt, 0 neu, 1 Dubletten')", 'Dublette');

  await click("//button[@role='tab' and normalize-space()='Feed']");
  await waitFor("return document.querySelectorAll('[data-testid=job-feed] > *').length === 3", 'Feed mit 3 Stellen');
  results.feed = await js("return document.querySelectorAll('[data-testid=job-feed] > *').length");
  results.dupBadge = (await text()).includes('auch Indeed') || (await text()).includes('auch Manuell');
  results.badge = await js("return !!document.querySelector('[aria-label$=\"neue Stellen\"]')");

  // Detail + Score-Erklärung + Übernahme als Entwurf
  await click("//button[.//span[normalize-space()='Data Analyst m/w/d' or normalize-space()='Data Analyst (m/w/d)']]");
  await waitFor("return !!document.querySelector('[data-testid=job-detail]')", 'Detail');
  const detail = await js("return document.querySelector('[data-testid=job-detail]').innerText");
  results.explained = detail.includes('Score-Erklärung') && detail.includes('Titel');
  results.gapShown = detail.includes('Lücke:');
  await click("//button[normalize-space()='Als Entwurf übernehmen']");
  await waitFor("return document.body.innerText.includes('Als Bewerbungsentwurf übernommen')", 'Übernahme');
  results.takenOver = true;

  // Suchmonitor: Lauf mit RSS ohne Feeds → Status „Fehler“ in Historie
  await js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))");
  await sleep(500);
  await click("//nav//button[normalize-space()='Workflow Center']");
  await waitFor("return !!document.querySelector('[role=tablist]')", 'Workflow Center geladen');
  await click("//*[@role='tablist']//button[contains(normalize-space(), 'Suchmonitor')]");
  await waitFor("return !!document.querySelector('[data-testid=search-monitor]')", 'Monitor');
  await click("//li[.//span[normalize-space()='E2E Analyst']]//button[normalize-space()='Starten']");
  await waitFor("return document.querySelector('[data-testid=run-history]').innerText.includes('Fehler')", 'Laufhistorie', 30000);
  const hist = await js("return document.querySelector('[data-testid=run-history]').innerText");
  results.history = { error: hist.includes('Fehler'), imports: (hist.match(/Import/g) || []).length >= 3, feedMsg: hist.includes('Keine Feed-Adressen') };
  console.log(JSON.stringify(results));
  if (!(results.feed === 3 && results.explained && results.takenOver && results.history.error && results.history.feedMsg)) process.exitCode = 1;
} catch (e) {
  console.error(e.message);
  console.error((await text()).slice(0, 2000));
  process.exitCode = 1;
} finally {
  await wd('DELETE', S(''));
}

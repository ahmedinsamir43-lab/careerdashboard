// Desktop-E2E Phase 3 (KI): echte App + echter Rust-Worker gegen einen Mock-Ollama (e2e/mock-ollama.mjs).
// Prüft Warteschlange, Streaming, Schema-/Belegprüfung und UI-Abläufe – nicht die Modellqualität.
// Start: MOCK_OLLAMA_PORT=11500 node e2e/mock-ollama.mjs & ; App mit CAREER_OS_OLLAMA_ADDR=127.0.0.1:11500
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
// Klick mit Wiederholung (Ansichten werden lazy geladen und durch KI-Ereignisse neu gerendert)
const click = async (xpath, ms = 8000) => {
  const t0 = Date.now();
  for (;;) {
    try { return await wd('POST', S(`/element/${await find(xpath)}/click`), {}); } catch (e) { if (Date.now() - t0 > ms) throw e; await sleep(250); }
  }
};
const type = async (xpath, text) => wd('POST', S(`/element/${await find(xpath)}/value`), { text });
const js = (script, args = []) => wd('POST', S('/execute/sync'), { script, args });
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
const has = (sel, t) => `return (document.querySelector('${sel}')?.innerText ?? '').includes(${JSON.stringify(t)})`;
const text = () => js('return document.body.innerText');
const shot = async (name) => {
  if (!process.env.E2E_SHOTS) return;
  const b64 = await wd('GET', S('/screenshot'));
  (await import('node:fs')).writeFileSync(`${process.env.E2E_SHOTS}/${name}.png`, Buffer.from(b64, 'base64'));
};
const esc = () => js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))");

const CV = `Max Muster – Data Analyst
Berufserfahrung
04/2023 – heute  Werkstudent Controlling, Muster GmbH, Bielefeld – Reporting mit SQL und Power BI
Ausbildung
2019 – 2023  B.Sc. Wirtschaftsinformatik, FH Bielefeld
Kenntnisse: SQL, Power BI · Sprachen: Englisch C1`;
const JOB = `Data Analyst (m/w/d) – Muster GmbH, Bielefeld (hybrid)
Deine Aufgaben
- Reports erstellen
Dein Profil
- Abgeschlossenes Studium der Wirtschaftsinformatik
- Sehr gute SQL-Kenntnisse
- Erfahrung mit Python ist von Vorteil
- Verhandlungssichere Englischkenntnisse`;
const R = {};
try {
  await sleep(4000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);
  await waitFor("return document.body.innerText.includes('KI lokal')", 'KI-Status in Kopfzeile');

  // 1) Lebenslauf-Import: Vorschau mit Belegprüfung, Übernahme in Transaktion
  await click("//nav//button[normalize-space()='My Profile']");
  await waitFor("return document.body.innerText.includes('Lebenslauf importieren')", 'Profilseite');
  await click("//button[normalize-space()='Lebenslauf importieren']");
  await sleep(300);
  await waitFor("return !!document.querySelector('textarea[aria-label=\"Lebenslauftext\"]')", 'Importdialog');
  await setField('textarea[aria-label="Lebenslauftext"]', CV);
  await click("//button[normalize-space()='Mit KI auslesen']");
  await waitFor("return !!document.querySelector('[data-testid=cv-preview]')", 'CV-Vorschau', 60000);
  const prev = await js("return document.querySelector('[data-testid=cv-preview]').innerText");
  R.cvGrounding = prev.includes('nicht im Lebenslauf gefunden') && !prev.includes('Kubernetes');
  await click("//button[contains(normalize-space(),'Einträge übernehmen')]");
  await waitFor("return document.body.innerText.includes('ins Profil übernommen')", 'CV übernommen');
  await sleep(500);
  R.cvApplied = (await text()).includes('Werkstudent Controlling') && (await text()).includes('Power BI');

  // 2) Bewerbung mit Anzeige → Job Analyst
  await click("//header//button[normalize-space()='Bewerbung']");
  await sleep(400);
  await type("//label[normalize-space()='Unternehmen *']/following-sibling::input", 'Muster GmbH');
  await type("//label[normalize-space()='Stelle *']/following-sibling::input", 'Data Analyst');
  await click("//button[normalize-space()='Anlegen']");
  await sleep(800);
  await click("//button[@role='tab' and normalize-space()='Stellenanzeige']");
  await setField('textarea[placeholder="Stellenanzeige einfügen …"]', JOB);
  await click("//button[normalize-space()='Speichern']");
  await sleep(600);
  await click("//button[normalize-space()='Mit KI strukturieren']");
  await waitFor(has('[data-testid=job-analyst]', 'Muss-Anforderungen'), 'Job Analyst', 60000);
  R.jobAnalyst = await js(has('[data-testid=job-analyst]', 'hybrid'));

  // 3) Matching: regelbasiert, dann KI-Einschätzung → Hybrid
  await click("//button[@role='tab' and normalize-space()='Matching']");
  await click("//button[normalize-space()='Matching analysieren']");
  await waitFor("return !!document.querySelector('[data-testid=requirements]')", 'Regelbericht');
  R.requirements = await js("return document.querySelectorAll('[data-testid=requirements] > li').length");
  await click("//button[normalize-space()='KI-Einschätzung']");
  await waitFor(has('[data-testid=matching]', 'Gute Passung'), 'KI-Einschätzung', 60000);
  const m = await js("return document.querySelector('[data-testid=matching]').innerText");
  R.hybrid = /Hybrid \(60\/40\)\s*\n?\s*\d+ %/.test(m);
  await shot('matching');
  R.aiEvidence = await js("return document.querySelector('[data-testid=requirements]').textContent.includes('KI: erfüllt')");
  await esc();
  await sleep(500);

  // 4) Dokument-Assistent: Auswahl kürzen → Patch → Übernehmen
  await click("//nav//button[normalize-space()='Document Studio']");
  await waitFor("return [...document.querySelectorAll('button')].some(b=>b.textContent.trim()==='Neues Dokument')", 'Document Studio');
  await click("(//button[normalize-space()='Neues Dokument'])[1]");
  await sleep(500);
  await click("//button[normalize-space()='Erstellen']");
  await waitFor("return !!document.querySelector('.ProseMirror')", 'Editor');
  await js(`const ed=document.querySelector('.ProseMirror'); ed.focus(); document.execCommand('insertText', false, 'Erster Satz bleibt. Zweiter Satz wird entfernt.');`);
  await sleep(500);
  await click("//aside//button[normalize-space()='KI']");
  await js(`document.querySelector('.ProseMirror').focus(); const w=document.createTreeWalker(document.querySelector('.ProseMirror'), NodeFilter.SHOW_TEXT); let n;
    while ((n=w.nextNode()) && !n.data.includes('Zweiter Satz'));
    const r=document.createRange(); r.setStart(n, 0); r.setEnd(n, n.data.length); const s=getSelection(); s.removeAllRanges(); s.addRange(r);
    document.dispatchEvent(new Event('selectionchange'));`);
  await waitFor(has('[data-testid=ai-panel]', 'Auswahl:'), 'Auswahl erkannt');
  await click("//div[@data-testid='ai-panel']//button[normalize-space()='Kürzen']");
  await waitFor("return !!document.querySelector('[data-testid=ai-proposal] .line-through')", 'Vorschlag', 60000);
  await shot('ai-panel');
  await click("//div[@data-testid='ai-proposal']//button[normalize-space()='Übernehmen']");
  await sleep(500);
  const ed = await js("return document.querySelector('.ProseMirror').innerText");
  R.patched = ed.includes('Erster Satz bleibt.') && !ed.includes('Zweiter Satz');

  // 5) Workflow Center: Warteschlange mit Messwerten; Settings: Modus
  await click("//nav//button[normalize-space()='Workflow Center']");
  await click("//*[@role='tablist']//button[contains(normalize-space(), 'Suchmonitor')]");
  await waitFor("return !!document.querySelector('[data-testid=ai-queue]')", 'KI-Warteschlange');
  await sleep(500);
  await shot('queue');
  const q = await js("return document.querySelector('[data-testid=ai-queue]').innerText");
  R.queue = { done: (q.match(/fertig/g) || []).length, cost: q.includes('0,00 €'), tokens: /\d+ → \d+ Token/.test(q), model: q.includes('qwen2.5:1.5b') };
  await click("//nav//button[normalize-space()='Settings']");
  await waitFor("return document.body.innerText.includes('Leistungsmodus')", 'KI-Einstellungen');
  await click("//button[@role='radio' and .//span[normalize-space()='Eco']]");
  await waitFor("return document.querySelector('[role=radio][aria-checked=true]')?.innerText.includes('Eco')", 'Eco aktiv');
  R.eco = true;
  await shot('settings');
  R.cloudDisabled = (await text()).includes('Budget 0 € – Cloud-KI deaktiviert');
  console.log(JSON.stringify(R));
  const ok = R.cvGrounding && R.cvApplied && R.jobAnalyst && R.requirements >= 4 && R.hybrid && R.aiEvidence && R.patched && R.queue.done >= 4 && R.queue.cost && R.queue.tokens && R.eco && R.cloudDisabled;
  if (!ok) process.exitCode = 1;
} catch (e) {
  console.error(e.message);
  console.error(JSON.stringify(R));
  console.error((await text()).slice(0, 2500));
  process.exitCode = 1;
} finally {
  await wd('DELETE', S(''));
}

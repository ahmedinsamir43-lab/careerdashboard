// E2E gegen die echte Desktop-App über tauri-driver (WebDriver, WebKitGTK)
import { fullMode } from './full-mode.mjs';
const BASE = 'http://127.0.0.1:4444';
const APP = process.env.CAREER_OS_BIN ?? new URL('../src-tauri/target/release/career-os', import.meta.url).pathname;
const wd = async (method, path, body) => {
  const r = await fetch(BASE + path, { method, headers: { 'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
  const j = await r.json();
  if (j.value && j.value.error) throw new Error(path + ': ' + j.value.message);
  return j.value;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const s = await wd('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': { application: APP } } } });
const sid = s.sessionId;
const S = (p) => `/session/${sid}${p}`;
const EL = 'element-6066-11e4-a52f-4d65726c656d656e';
const find = async (xpath) => { const v = await wd("POST", S("/element"), { using: "xpath", value: xpath }); const id = v && (v[EL] ?? Object.values(v)[0]); if (!id) throw new Error("nicht gefunden: " + xpath + " " + JSON.stringify(v)); return id; };
const click = async (xpath) => wd('POST', S(`/element/${await find(xpath)}/click`), {});
const type = async (xpath, text) => wd('POST', S(`/element/${await find(xpath)}/value`), { text });
const js = (script, args = []) => wd('POST', S('/execute/sync'), { script, args });
try {
  await sleep(4000);
  await fullMode(wd, S, sleep);
  await click("//button[normalize-space()='Los geht’s']");
  await sleep(500);
  for (const [c, p] of [['Arvato', 'Process Analyst'], ['Miele', 'Werkstudent Digitalisierung']]) {
    await click("//header//button[normalize-space()='Bewerbung']");
    await sleep(400);
    await type("//label[normalize-space()='Unternehmen *']/following-sibling::input", c);
    await type("//label[normalize-space()='Stelle *']/following-sibling::input", p);
    await click("//button[normalize-space()='Anlegen']");
    await sleep(800);
    // Detailansicht ist offen → Status über Auswahl ändern (application_move über IPC)
    if (c === 'Arvato') {
      await js("const s=document.querySelector('select[aria-label=\"Status ändern\"]'); s.value='interview'; s.dispatchEvent(new Event('change',{bubbles:true}));");
      await sleep(800);
    }
    await js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))");
    await sleep(500);
  }
  const text = await js("return document.body.innerText");
  console.log('Board enthält Arvato:', text.includes('Process Analyst'), '| Miele:', text.includes('Werkstudent Digitalisierung'));
  const tauri = await js("return typeof window.__TAURI_INTERNALS__");
  console.log('Tauri-IPC vorhanden:', tauri, '| Vorschau-Banner sichtbar:', text.includes('Browser-Vorschau'));
} finally {
  await wd('DELETE', S(''));
}

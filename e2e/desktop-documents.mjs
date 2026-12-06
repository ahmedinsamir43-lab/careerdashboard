// Desktop-E2E Document Studio: echte App (WebKitGTK) + echter LaTeX-Compiler + PDF.js unter der App-CSP.
// Voraussetzungen wie e2e/desktop.mjs; zusätzlich pdflatex im PATH.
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
const find = async (xpath) => { const v = await wd('POST', S('/element'), { using: 'xpath', value: xpath }); const id = v && (v[EL] ?? Object.values(v)[0]); if (!id) throw new Error('nicht gefunden: ' + xpath); return id; };
const click = async (xpath) => wd('POST', S(`/element/${await find(xpath)}/click`), {});
const js = (script, args = []) => wd('POST', S('/execute/sync'), { script, args });
const waitFor = async (script, label, ms = 60000) => {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) { if (await js(script)) return; await sleep(300); }
  throw new Error('Zeitüberschreitung: ' + label);
};
const results = {};
try {
  await sleep(4000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);
  await click("//nav//button[normalize-space()='Document Studio']");
  await sleep(800);
  await click("(//button[normalize-space()='Neues Dokument'])[1]");
  await sleep(500);
  await click("//button[normalize-space()='Erstellen']");
  await waitFor("return !!document.querySelector('.ProseMirror')", 'Editor');
  // Text eingeben (über Tiptap-DOM-Eingabe)
  await js(`const ed=document.querySelector('.ProseMirror'); ed.focus(); document.execCommand('insertText', false, 'Testabsatz mit Umlauten äöü & 100 %');`);
  await sleep(1500);
  results.engines = await js("return [...document.querySelectorAll('option')].filter(o=>o.textContent.includes('nicht gefunden')).length");
  await click("//button[normalize-space()='Kompilieren']");
  await waitFor("return !!document.querySelector('[data-testid=compile-ok],[data-testid=compile-failed]')", 'Kompilierung', 120000);
  results.compileOk = await js("return !!document.querySelector('[data-testid=compile-ok]')");
  await click("//button[@role='tab' and normalize-space()='PDF']");
  await waitFor("return Number(document.querySelector('[data-testid=pdf-pages]')?.dataset.pages||0) > 0", 'PDF-Rendering', 60000);
  results.pdfPages = await js("return Number(document.querySelector('[data-testid=pdf-pages]').dataset.pages)");
  results.pdfText = await js("return document.querySelector('.textLayer')?.textContent.includes('Testabsatz') ?? false");
  results.canvas = await js("const c=document.querySelector('.pdf-page canvas'); return c ? [c.width, c.height] : null");
  // Zurück → speichert sofort
  await click("//button[@aria-label='Zur Dokumentliste']");
  await sleep(1500);
  results.listed = await js("return document.body.innerText.includes('Lebenslauf (Master)')");
  console.log(JSON.stringify(results));
  if (!results.compileOk || !results.pdfPages || !results.pdfText) process.exitCode = 1;
} finally {
  await wd('DELETE', S(''));
}

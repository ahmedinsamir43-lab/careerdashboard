// Desktop-E2E GMX-Anbindung: echte App + echter Rust-IMAP/SMTP-Client gegen eine lokale Attrappe
// (e2e/mock-mail.mjs). Prüft Anbieter-Vorgaben, Anmeldefehler, Passwort nur im Schlüsselspeicher,
// schreibgeschützten Abruf (EXAMINE/BODY.PEEK), eingeschränkte Suche, Job-Alerts übersprungen, Zuordnung,
// inkrementellen Abruf, Versand per SMTP nur nach Freigabe, Trennen. Prüft NICHT den echten GMX-Dienst.
// Start: MOCK_MAIL_PORT=11800 node e2e/mock-mail.mjs &
//        CAREER_OS_IMAP_MOCK=127.0.0.1:11800 CAREER_OS_SMTP_MOCK=127.0.0.1:11801 xvfb-run tauri-driver &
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
const MOCK = `http://127.0.0.1:${Number(process.env.MOCK_MAIL_PORT ?? 11800) + 2}`;
const mockLog = async (p = '/__log') => (await fetch(MOCK + p)).json();
const PASSWORD = 'Gmx-App#"Pass\\ö';
const toasts = () => js("return [...document.querySelectorAll('[role=status]')].map((t) => t.innerText).join(' | ')");
const R = {};

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await sleep(3000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);

  const a1 = await invoke('application_create', { data: { company_name: 'Muster GmbH', position: 'Data Analyst', contact_email: 'hr@muster.de', contact_name: 'Frau Personal', status: 'applied' } });
  const a2 = await invoke('application_create', { data: { company_name: 'Beispiel AG', position: 'Controller', status: 'applied' } });
  if (a1.err || a2.err) throw new Error('Bewerbung anlegen: ' + (a1.err ?? a2.err));
  const muster = a1.ok.id;

  // --- 1. Einstellungen: nur feste Anbieter-Vorgaben ---
  await nav('Settings');
  await waitFor("return !!document.querySelector('[data-testid=imap-card]')", 'GMX-Karte');
  R.testmodus_sichtbar = await js(has('[data-testid=imap-card]', 'Testmodus'));
  await setByLabel('[data-testid=imap-card]', 'E-Mail-Adresse', 'erika@gmail.com');
  await setByLabel('[data-testid=imap-card]', 'Passwort', 'x');
  await sleep(300);
  const btn = "return [...document.querySelectorAll('[data-testid=imap-card] button')].find((b) => b.textContent.includes('Verbinden'))";
  R.fremde_domain_gesperrt = await js(btn + '?.disabled === true') && await js(has('[data-testid=imap-card]', 'Unterstützt: GMX'));
  R.backend_nur_vorgaben = /GMX/.test((await invoke('imap_connect', { email: 'erika@gmail.com', password: 'x' })).err ?? '');
  await setByLabel('[data-testid=imap-card]', 'E-Mail-Adresse', 'Erika@GMX.de');
  await sleep(300);
  R.vorgabe_angezeigt = await js(has('[data-testid=imap-card]', 'imap.gmx.net:993'));

  // --- 2. Falsches Passwort: verständlicher Hinweis, kein Konto ---
  await setByLabel('[data-testid=imap-card]', 'Passwort', 'falsch');
  await click("//*[@data-testid='imap-card']//button[contains(., 'Verbinden')]");
  await waitFor("return [...document.querySelectorAll('[role=status]')].some((t) => t.innerText.includes('Anmeldung fehlgeschlagen'))", 'Fehlermeldung', 15000);
  R.falsches_passwort_hinweis = /POP3\/IMAP Abruf/.test(await toasts());
  R.kein_konto_nach_fehler = !(await js("return !!document.querySelector('[data-testid=imap-account]')"));

  // --- 3. Richtiges Passwort (mit Sonderzeichen) ---
  await setByLabel('[data-testid=imap-card]', 'Passwort', PASSWORD);
  await click("//*[@data-testid='imap-card']//button[contains(., 'Verbinden')]");
  await waitFor("return !!document.querySelector('[data-testid=imap-account]')", 'Konto verbunden', 15000);
  R.verbunden = await js(has('[data-testid=imap-account]', 'erika@gmx.de')) && await js(has('[data-testid=imap-account]', 'GMX'));
  R.passwort_nicht_in_einstellungen = !JSON.stringify((await invoke('settings_get_all', {})).ok ?? {}).includes('Pass');
  R.passwort_feld_geleert = await js("return [...document.querySelectorAll('[data-testid=imap-card] input[type=password]')].every((i) => i.value === '')");
  await shot('gmx-settings');

  // --- 4. Abrufen: schreibgeschützt, eingeschränkt, Job-Alert übersprungen ---
  await nav('Inbox');
  await waitFor(has('[data-testid=inbox-page]', 'erika@gmx.de (GMX'), 'Kontoanzeige Inbox');
  R.inbox_zeigt_konto = true;
  await click("//*[@data-testid='inbox-page']//button[normalize-space()='Abrufen']", 10000);
  await waitFor("return [...document.querySelectorAll('[data-testid=mail-row]')].length >= 2", 'Abgerufene E-Mails', 30000);
  await sleep(500);
  const t1 = await toasts();
  R.abruf_meldung = /2 neue E-Mails/.test(t1);
  R.kein_kalenderabgleich_ohne_google = !/Kalender/.test(t1);
  const L = await mockLog();
  R.nur_examine = L.imap.some((c) => /EXAMINE INBOX/.test(c)) && !L.imap.some((c) => /\b(SELECT|STORE|EXPUNGE|COPY|MOVE|APPEND|DELETE)\b/i.test(c));
  R.body_peek = L.imap.some((c) => c.includes('BODY.PEEK[]'));
  const search = L.imap.find((c) => c.includes('UID SEARCH')) ?? '';
  R.suche_eingeschraenkt = search.includes('SINCE') && search.includes('"muster.de"') && search.includes('"Beispiel AG"') && search.includes('CHARSET UTF-8') && !/job.?alert|jobagent/i.test(search);
  R.anmeldung_user = L.auth.some((a) => a.user === 'erika@gmx.de' && a.ok);
  const rows = await js("return [...document.querySelectorAll('[data-testid=mail-row]')].map((r) => r.innerText)");
  R.job_alert_uebersprungen = !rows.some((r) => r.includes('neue Jobs')) && !((await invoke('inbox_list', { filter: { category: 'job_alert' } })).ok ?? []).length;
  R.absage_erkannt = rows.some((r) => r.includes('Ihre Bewerbung als Controller') && /Absage/.test(r));
  R.einladung_zugeordnet = rows.some((r) => r.includes('Einladung') && r.includes('Muster GmbH'));
  await shot('gmx-inbox');

  // --- 5. Antwort: Freigabe, dann Versand über GMX (SMTP) ---
  await click("//*[@data-testid='mail-row'][contains(., 'Einladung')]");
  await waitFor(has('[data-testid=mail-detail]', 'IMAP'), 'Detail mit Quelle IMAP');
  R.quelle_imap = true;
  await click("//*[@data-testid='mail-detail']//button[normalize-space()='Zusagen']");
  await waitFor("return !!document.querySelector('[data-testid=draft-editor] textarea')", 'Entwurf');
  const body = await js("return document.querySelector('[data-testid=draft-editor] textarea').value");
  await setField('[data-testid=draft-editor] textarea', body.replace('[Dein Name]', 'Erika Beispiel'));
  await click("//*[@data-testid='draft-editor']//button[normalize-space()='Speichern']");
  await sleep(500);
  const draftId = (await invoke('drafts_list', { emailId: null, applicationId: muster })).ok?.[0]?.id;
  R.kein_versand_ohne_freigabe = !!(await invoke('draft_send', { id: draftId })).err && (await mockLog()).data.length === 0;
  await click("//*[@data-testid='draft-editor']//button[contains(., 'Prüfen & freigeben')]");
  await waitFor("return !!document.querySelector('[data-testid=approve-dialog]')", 'Freigabe-Dialog');
  await click("//*[@data-testid='approve-dialog']//input[@type='checkbox']");
  await click("//div[@role='dialog']//button[normalize-space()='Freigeben']");
  await waitFor(has('[data-testid=draft-editor]', 'Über GMX senden'), 'Versandknopf GMX');
  await click("//*[@data-testid='draft-editor']//button[contains(., 'Über GMX senden')]");
  await waitFor(has('[data-testid=draft-editor]', 'gesendet'), 'gesendet', 20000);
  const L2 = await mockLog();
  R.smtp_umschlag = L2.smtp.includes('MAIL FROM:<erika@gmx.de>') && L2.smtp.includes('RCPT TO:<hr@muster.de>') && L2.smtp.includes('AUTH PLAIN ***');
  R.smtp_nachricht = L2.data.length === 1 && L2.data[0].includes('In-Reply-To: <imap1@muster.de>') && L2.data[0].includes('From: erika@gmx.de') && /Message-ID: <.+@gmx\.de>/.test(L2.data[0]);
  R.nur_einmal = !!(await invoke('draft_send', { id: draftId })).err && (await mockLog()).data.length === 1;
  await shot('gmx-sent');

  // --- 6. Inkrementeller Abruf: nur neue UIDs ---
  await mockLog('/__add');
  await click("//*[@data-testid='inbox-page']//button[normalize-space()='Abrufen']", 10000);
  await waitFor("return [...document.querySelectorAll('[data-testid=mail-row]')].some((r) => r.innerText.includes('Rückfrage'))", 'Neue E-Mail', 30000);
  const searches = (await mockLog()).imap.filter((c) => c.includes('UID SEARCH'));
  R.inkrementell = searches.at(-1).includes('UID 14:*');

  // --- 7. Verlauf und Trennen ---
  await click("//*[@data-testid='inbox-page']//button[normalize-space()='Verlauf']");
  await waitFor(has('[data-testid=sync-history]', 'erika@gmx.de'), 'Sync-Verlauf');
  R.sync_verlauf = true;
  await js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))");
  await nav('Settings');
  await click("//*[@data-testid='imap-account']//button[normalize-space()='Trennen']");
  await waitFor("return !document.querySelector('[data-testid=imap-account]')", 'getrennt');
  R.getrennt = (await invoke('imap_status', {})).ok?.accounts.length === 0;
  R.lokale_daten_bleiben = ((await invoke('inbox_list', { filter: {} })).ok ?? []).length >= 3;
  R.abruf_ohne_konto_verweigert = !!(await invoke('mail_sync', { trigger: 'manual' })).err;
} catch (e) {
  R.fehler = String(e.message ?? e);
  try { R.seite = (await text()).slice(0, 1500); } catch { /* ignorieren */ }
  await shot('fehler');
} finally {
  await wd('DELETE', S(''));
}
console.log(JSON.stringify(R, null, 2));
const bad = Object.entries(R).filter(([, v]) => v === false || typeof v === 'string');
if (bad.length) { console.error('FEHLGESCHLAGEN:', bad.map(([k]) => k).join(', ')); process.exit(1); }

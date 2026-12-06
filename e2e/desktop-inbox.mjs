// Desktop-E2E Phase 4 (Inbox & Kalender): echte App + echter Rust-Code gegen eine lokale Google-Attrappe
// (e2e/mock-google.mjs). Prüft Einfügen/Klassifizieren/Zuordnen, Statusvorschlag, Termin aus E-Mail mit
// Konflikt, Freigabe vor Versand, OAuth-Ablauf (PKCE), eingeschränkten Abruf, Versand, Kalenderabgleich, Trennen.
// Prüft NICHT Googles echten Dienst.
// Start: MOCK_GOOGLE_PORT=11600 node e2e/mock-google.mjs & ; tauri-driver mit CAREER_OS_GOOGLE_MOCK=127.0.0.1:11600
import { fullMode } from './full-mode.mjs';
const BASE = 'http://127.0.0.1:4444';
const APP = process.env.CAREER_OS_BIN ?? new URL('../src-tauri/target/debug/career-os', import.meta.url).pathname;
const MOCK = `http://127.0.0.1:${process.env.MOCK_GOOGLE_PORT ?? 11600}`;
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
const pad = (n) => String(n).padStart(2, '0');
const R = {};

try {
  await waitFor("return !!document.querySelector('nav')", 'App geladen');
  await sleep(3000);
  await fullMode(wd, S, sleep);
  await js("const b=[...document.querySelectorAll('button')].find(b=>b.textContent.includes('Los geht')); b && b.click();");
  await sleep(500);

  // --- Testdaten: zwei Bewerbungen (Status „beworben“) ---
  const a1 = await invoke('application_create', { data: { company_name: 'Muster GmbH', position: 'Data Analyst', contact_email: 'hr@muster.de', contact_name: 'Frau Personal', status: 'applied' } });
  const a2 = await invoke('application_create', { data: { company_name: 'Beispiel AG', position: 'Controller', status: 'applied' } });
  if (a1.err || a2.err) throw new Error('Bewerbung anlegen: ' + (a1.err ?? a2.err));
  const muster = a1.ok.id;

  // --- 1. E-Mail ohne Konto einfügen: Einladung von hr@muster.de mit Datum in 5 Tagen ---
  await nav('Inbox');
  await waitFor("return !!document.querySelector('[data-testid=inbox-page]')", 'Inbox');
  const d = new Date(); d.setDate(d.getDate() + 5);
  const de = `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`;
  const raw = `From: Frau Personal <hr@muster.de>\nSubject: Einladung zum Vorstellungsgespräch – Data Analyst\nDate: ${new Date().toUTCString()}\nMessage-ID: <inv1@muster.de>\n\nGuten Tag,\n\nwir laden Sie herzlich zu einem Vorstellungsgespräch am ${de} um 14:00 Uhr ein. Bitte bestätigen Sie den Termin.\n\nViele Grüße\nMuster GmbH`;
  await click("//button[normalize-space()='Einfügen']");
  await waitFor("return !!document.querySelector('textarea[aria-label=\"E-Mail-Quelltext\"]')", 'Einfügen-Dialog');
  await setField('textarea[aria-label="E-Mail-Quelltext"]', raw);
  await click("//button[normalize-space()='Importieren']");
  await waitFor(has('[data-testid=mail-detail]', 'Einladung zum Vorstellungsgespräch'), 'E-Mail-Detail');
  const detail = await js("return document.querySelector('[data-testid=mail-detail]').innerText");
  R.klassifiziert = /Einladung/.test(detail);
  R.zugeordnet = detail.includes('Muster GmbH');
  R.statusvorschlag = await js(has('[data-testid=status-suggestion]', 'Interview'));
  await shot('inbox-paste');

  // Statusvorschlag übernehmen → Bewerbung im Status „interview“ mit Historie (Quelle E-Mail)
  await click("//*[@data-testid='status-suggestion']//button[normalize-space()='Übernehmen']");
  await waitFor("return !document.querySelector('[data-testid=status-suggestion]')", 'Vorschlag erledigt');
  const app1 = await invoke('application_get', { id: muster });
  R.status_uebernommen = app1.ok?.status === 'interview' || app1.ok?.application?.status === 'interview';

  // --- 2. Erkannten Termin übernehmen (mit Vorbereitungszeit) ---
  await click("//*[@data-testid='mail-detail']//button[normalize-space()='Als Termin']");
  await waitFor("return !!document.querySelector('[data-testid=termin-dialog]')", 'Termin-Dialog');
  R.termin_datum = await js(`return [...document.querySelectorAll('[data-testid=termin-dialog] input[type=datetime-local]')][0].value === ${JSON.stringify(`${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T14:00`)}`);
  await click("//button[normalize-space()='Termin anlegen']");
  await waitFor(has('[data-testid=mail-detail]', 'Termin angelegt'), 'Termin angelegt');
  R.termin_angelegt = true;

  // --- 3. Antwort „Zusagen“: Platzhalter blockiert Freigabe, nach Ersetzen Freigabe nur mit Häkchen ---
  await click("//*[@data-testid='mail-detail']//button[normalize-space()='Zusagen']");
  await waitFor("return !!document.querySelector('[data-testid=draft-editor] textarea')", 'Entwurf');
  const body = await js("return document.querySelector('[data-testid=draft-editor] textarea').value");
  R.entwurf_mit_termin = body.includes(`${de} um 14:00 Uhr`);
  R.platzhalter_blockiert = await js(`const b = [...document.querySelectorAll('[data-testid=draft-editor] button')].find((x) => x.textContent.includes('Prüfen & freigeben')); return !!b && b.disabled && document.querySelector('[data-testid=draft-editor]').innerText.includes('Platzhalter')`);
  await setField('[data-testid=draft-editor] textarea', body.replace('[Dein Name]', 'Erika Beispiel'));
  await click("//*[@data-testid='draft-editor']//button[normalize-space()='Speichern']");
  await sleep(500);
  await click("//*[@data-testid='draft-editor']//button[contains(., 'Prüfen & freigeben')]");
  await waitFor("return !!document.querySelector('[data-testid=approve-dialog]')", 'Freigabe-Dialog');
  R.freigabe_braucht_haken = await js("return [...document.querySelectorAll('[role=dialog] button')].find((b) => b.textContent.trim() === 'Freigeben')?.disabled === true");
  await click("//*[@data-testid='approve-dialog']//input[@type='checkbox']");
  await click("//div[@role='dialog']//button[normalize-space()='Freigeben']");
  await waitFor(has('[data-testid=draft-editor]', 'freigegeben'), 'freigegeben');
  // Ohne Konto: Versand deaktiviert, Alternative Mailprogramm vorhanden
  R.ohne_konto_kein_versand = await js("return [...document.querySelectorAll('[data-testid=draft-editor] button')].find((b) => b.textContent.includes('Über Konto senden'))?.disabled === true");
  const draftId = (await invoke('drafts_list', { emailId: null, applicationId: muster })).ok?.[0]?.id;
  const early = await invoke('draft_send', { id: draftId });
  R.backend_verweigert_ohne_konto = !!early.err;
  await shot('inbox-draft');

  // --- 4. Konflikt: zweiter Termin überschneidet den ersten ---
  await nav('Calendar');
  await waitFor("return !!document.querySelector('[data-testid=calendar-page]')", 'Kalender');
  await click("//*[@data-testid='calendar-page']//button[normalize-space()='Termin']");
  await waitFor("return !!document.querySelector('[data-testid=appointment-dialog]')", 'Termin-Dialog Kalender');
  await setByLabel('[data-testid=appointment-dialog]', 'Titel', 'Kollisionstest');
  await setByLabel('[data-testid=appointment-dialog]', 'Beginn', `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T14:30`);
  await waitFor("return !!document.querySelector('[data-testid=conflicts]')", 'Konfliktwarnung', 8000);
  R.konflikt_erkannt = await js(has('[data-testid=conflicts]', 'überschneidet'));
  await click("//div[@role='dialog']//button[normalize-space()='Abbrechen']");

  // --- 5. Google verbinden (Mock, PKCE) ---
  await nav('Settings');
  await waitFor("return !!document.querySelector('[data-testid=integrations-card]')", 'Integrationen');
  R.testmodus_sichtbar = await js(has('[data-testid=integrations-card]', 'Testmodus'));
  await setByLabel('[data-testid=integrations-card]', 'OAuth-Client-ID', '1234-test.apps.googleusercontent.com');
  await setByLabel('[data-testid=integrations-card]', 'Client-Secret', 'geheim-test');
  await click("//*[@data-testid='integrations-card']//button[normalize-space()='Speichern']");
  await click("//*[@data-testid='integrations-card']//button[normalize-space()='Mit Google verbinden']", 10000);
  await waitFor("return !!document.querySelector('[data-testid=google-account]')", 'Konto verbunden', 30000);
  R.verbunden = await js(has('[data-testid=google-account]', 'erika.beispiel@gmail.com'));
  const auth = (await mockLog()).log.find((l) => l.path === '/auth');
  const q = new URLSearchParams(auth?.query ?? '');
  R.pkce_s256 = q.get('code_challenge_method') === 'S256' && q.get('redirect_uri')?.startsWith('http://127.0.0.1:');
  R.minimale_scopes = (q.get('scope') ?? '').split(' ').sort().join(' ') === 'https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/gmail.send';
  R.secret_nicht_in_db = !JSON.stringify((await invoke('settings_get_all', {})).ok ?? {}).includes('geheim-test');
  await shot('settings-google');

  // --- 6. Abrufen: eingeschränkte Suche, 2 neue E-Mails, Zuordnung ---
  await nav('Inbox');
  await click("//*[@data-testid='inbox-page']//button[normalize-space()='Abrufen']", 10000);
  await waitFor(`return [...document.querySelectorAll('[data-testid=mail-row]')].length >= 3`, 'Abgerufene E-Mails', 30000);
  const search = (await mockLog()).log.find((l) => l.path === '/gmail/v1/users/me/messages' && l.method === 'GET');
  const gq = new URLSearchParams(search?.query ?? '').get('q') ?? '';
  R.suche_eingeschraenkt = /(after:|newer_than:)/.test(gq) && gq.includes('muster.de') && gq.includes('-in:sent') && !/job.?alert|jobagent/i.test(gq);
  const rows = await js("return [...document.querySelectorAll('[data-testid=mail-row]')].map((r) => r.innerText)");
  R.absage_erkannt = rows.some((r) => r.includes('Ihre Bewerbung als Controller') && /Absage/.test(r));
  R.rueckfrage_zugeordnet = rows.some((r) => r.includes('Rückfrage') && r.includes('Muster GmbH'));
  await click("//*[@data-testid='mail-row'][contains(., 'Rückfrage')]");
  await waitFor(has('[data-testid=mail-detail]', 'Fragebogen.pdf'), 'Anhang-Metadaten');
  R.anhang_metadaten = true;
  await shot('inbox-synced');

  // --- 7. Freigegebenen Entwurf über Gmail senden ---
  await click("//*[@data-testid='mail-row'][contains(., 'Einladung zum Vorstellungsgespräch')]");
  await waitFor(has('[data-testid=draft-editor]', 'freigegeben'), 'Entwurf sichtbar');
  await click("//*[@data-testid='draft-editor']//button[contains(., 'Über Gmail senden')]");
  await waitFor(has('[data-testid=draft-editor]', 'gesendet'), 'gesendet', 20000);
  const sent = (await mockLog()).sent;
  R.gesendet = sent.length === 1 && sent[0].raw.includes('To: hr@muster.de') && sent[0].raw.includes('In-Reply-To: <inv1@muster.de>');
  R.nur_einmal = (await invoke('draft_send', { id: draftId })).err !== undefined && (await mockLog()).sent.length === 1;

  // --- 8. Kalender: Google-Abgleich, fremder Termin schreibgeschützt, Ansichten ---
  await nav('Calendar');
  await click("//*[@data-testid='calendar-page']//button[normalize-space()='Google abgleichen']", 10000);
  await sleep(1500);
  await click("//*[@data-testid='calendar-page']//button[normalize-space()='Liste']");
  await waitFor(has('[data-testid=calendar-page]', 'Zahnarzt'), 'Fremder Termin', 15000);
  R.fremder_termin = true;
  const ev = (await mockLog()).events;
  R.eigener_hochgeladen = ev.some((e) => (e.summary ?? '').includes('Muster GmbH') && e.extendedProperties?.private?.careerOsId);
  const from = new Date(); const to = new Date(); to.setDate(to.getDate() + 30);
  const iso = (x) => `${x.getFullYear()}-${pad(x.getMonth() + 1)}-${pad(x.getDate())}`;
  const events = (await invoke('calendar_events', { from: iso(from), to: iso(to) })).ok ?? [];
  const z = events.find((e) => e.title === 'Zahnarzt');
  R.fremd_schreibgeschuetzt = z?.read_only === true && z?.source === 'google';
  if (z?.entry === 'appointment') R.fremd_nicht_editierbar = !!(await invoke('entity_update', { entity: 'appointment', id: z.ref_id, data: { title: 'x' } })).err;
  for (const v of ['Monat', 'Woche', 'Tag']) {
    await click(`//*[@data-testid='calendar-page']//button[normalize-space()='${v}']`);
    await sleep(300);
  }
  R.ansichten = true;
  await shot('calendar');

  // --- 9. Sync-Verlauf und Trennen ---
  await nav('Inbox');
  await click("//*[@data-testid='inbox-page']//button[normalize-space()='Verlauf']");
  await waitFor(has('[data-testid=sync-history]', 'erfolgreich'), 'Sync-Verlauf');
  R.sync_verlauf = true;
  await js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))");
  await nav('Settings');
  await click("//*[@data-testid='google-account']//button[normalize-space()='Trennen']");
  await waitFor("return !document.querySelector('[data-testid=google-account]')", 'getrennt');
  R.getrennt_widerrufen = (await mockLog()).log.some((l) => l.path === '/revoke');
  R.lokale_daten_bleiben = ((await invoke('inbox_list', { filter: {} })).ok ?? []).length >= 3;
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

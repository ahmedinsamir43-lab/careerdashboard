// CAREER OS – Browser-Sidecar (Playwright). Wird von der App bei Bedarf gestartet und nach
// Leerlauf beendet. Protokoll: eine JSON-Anfrage pro Zeile auf stdin, eine JSON-Antwort pro Zeile
// auf stdout ({id, ok, ...}). Höchstens ein Browser, höchstens zwei Seiten (assistiert + Abruf).
// Keine Formularbefüllung, keine Klicks, keine Captcha-Umgehung, keine Tarnung (User-Agent unverändert):
// der Nutzer navigiert im assistierten Modus selbst; „capture“ liest nur die aktuell geöffnete Seite;
// „fetch“ lädt genau eine Seite (Karriereseite bzw. – nur nach Einwilligung – eine Portal-Ergebnisliste).
import { createRequire } from 'node:module';
import readline from 'node:readline';

const require = createRequire(import.meta.url);
let pw;
for (const name of ['playwright-core', 'playwright']) {
  try { pw = require(name); break; } catch { /* nächster Kandidat */ }
}
const MAX_HTML = 4 * 1024 * 1024;
const BLOCK_RE = /captcha|recaptcha|hcaptcha|cf-challenge|challenge-platform|access denied|zugriff verweigert|are you a robot|bist du ein mensch|unusual traffic/i;

let browser = null;
let headless = null;
let assistPage = null;

const reply = (o) => process.stdout.write(JSON.stringify(o) + '\n');

async function ensureBrowser(wantHeadless) {
  if (browser && headless === wantHeadless) return browser;
  if (browser) { await browser.close().catch(() => {}); browser = null; assistPage = null; }
  const opts = { headless: wantHeadless };
  if (process.env.CAREER_OS_BROWSER_PATH) opts.executablePath = process.env.CAREER_OS_BROWSER_PATH;
  else if (process.env.CAREER_OS_BROWSER_CHANNEL) opts.channel = process.env.CAREER_OS_BROWSER_CHANNEL;
  browser = await pw.chromium.launch(opts);
  headless = wantHeadless;
  browser.on('disconnected', () => { browser = null; assistPage = null; });
  return browser;
}

async function newContext(b) {
  // Eigenes, flüchtiges Profil: keine Cookies/Logins des Nutzers, keine Downloads
  return b.newContext({ acceptDownloads: false, locale: 'de-DE', serviceWorkers: 'block' });
}

async function snapshot(page, status) {
  let html = await page.content();
  const truncated = html.length > MAX_HTML;
  if (truncated) html = html.slice(0, MAX_HTML);
  const title = await page.title();
  const text = await page.evaluate(() => document.body ? document.body.innerText.slice(0, 20000) : '');
  const blocked = status === 403 || status === 429 || status === 999 || BLOCK_RE.test(title) || BLOCK_RE.test(text.slice(0, 3000));
  return { url: page.url(), title, html, truncated, status, blocked, text: text.slice(0, 3000) };
}

async function handle(msg) {
  switch (msg.cmd) {
    case 'ping':
      return { ready: !!pw };
    case 'open': {
      // Assistierter Modus: sichtbares Fenster, der Nutzer navigiert selbst
      const b = await ensureBrowser(false);
      if (!assistPage || assistPage.isClosed()) {
        const ctx = await newContext(b);
        assistPage = await ctx.newPage();
        // Weitere Tabs (Pop-ups) sofort schließen – höchstens eine Seite
        ctx.on('page', (p) => { if (p !== assistPage) p.close().catch(() => {}); });
      }
      const r = await assistPage.goto(msg.url, { waitUntil: 'domcontentloaded', timeout: 45000 }).catch((e) => ({ error: String(e) }));
      if (r && r.error) return { opened: false, error: r.error };
      await assistPage.bringToFront().catch(() => {});
      return { opened: true, url: assistPage.url() };
    }
    case 'capture': {
      if (!assistPage || assistPage.isClosed()) return { error: 'Kein Browserfenster geöffnet' };
      return snapshot(assistPage, 200);
    }
    case 'fetch': {
      // Headless-Abruf einer einzelnen Karriereseite (robots.txt wurde in der App geprüft)
      const b = await ensureBrowser(headless === null ? true : headless);
      const ctx = await newContext(b);
      const page = await ctx.newPage();
      try {
        if (msg.light) {
          // Speicher/Datenmenge sparen: keine Bilder, Medien, Schriften
          await page.route('**/*', (route) => (['image', 'media', 'font'].includes(route.request().resourceType()) ? route.abort() : route.continue()));
        }
        const wait = ['load', 'domcontentloaded', 'networkidle'].includes(msg.wait) ? msg.wait : 'networkidle';
        const resp = await page.goto(msg.url, { waitUntil: wait, timeout: 45000 });
        const settle = Math.min(Math.max(Number(msg.settle) || 0, 0), 5000);
        if (settle) await page.waitForTimeout(settle);
        return await snapshot(page, resp ? resp.status() : 0);
      } finally {
        await ctx.close().catch(() => {});
      }
    }
    case 'close':
      if (browser) await browser.close().catch(() => {});
      browser = null; assistPage = null;
      return { closed: true };
    default:
      return { error: 'Unbekannter Befehl' };
  }
}

if (!pw) {
  reply({ id: 0, ok: false, error: 'playwright-core ist nicht installiert' });
}
const rl = readline.createInterface({ input: process.stdin });
let queue = Promise.resolve();
rl.on('line', (line) => {
  let msg;
  try { msg = JSON.parse(line); } catch { return reply({ id: 0, ok: false, error: 'Ungültige Anfrage' }); }
  // Strikt sequenziell
  queue = queue.then(async () => {
    try {
      if (!pw) throw new Error('playwright-core ist nicht installiert');
      const r = await handle(msg);
      reply({ id: msg.id, ok: !r.error, ...r });
    } catch (e) {
      reply({ id: msg.id, ok: false, error: String(e && e.message || e) });
    }
  });
});
rl.on('close', async () => { if (browser) await browser.close().catch(() => {}); process.exit(0); });

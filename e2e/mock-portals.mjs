// Portal-Attrappe für das Desktop-E2E der Opt-in-Portalsuche (nur 127.0.0.1). Synthetische Seiten nach
// bekannter Struktur – KEINE echten Portalseiten oder Anzeigen. Prüft Sidecar-Rendering, Parser,
// Drosselung, Sperr-Erkennung und Pause – nicht das Verhalten der echten Portale.
// /stepstone: Treffer werden per JavaScript nachgerendert · /indeed: eingebettete Trefferdaten ·
// /linkedin: Weiterleitung auf eine Login-Wand (muss als Sperre erkannt werden).
// Start: MOCK_PORTAL_PORT=11700 node e2e/mock-portals.mjs ; App mit CAREER_OS_PORTAL_MOCK=127.0.0.1:11700
import http from 'node:http';

const PORT = Number(process.env.MOCK_PORTAL_PORT ?? 11700);
const log = [];
const page = (body, script = '') => `<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Jobs</title></head><body>${body}${script ? `<script>${script}</script>` : ''}</body></html>`;

const stepstoneScript = `
setTimeout(() => {
  const l = document.getElementById('results');
  l.innerHTML = '<article data-testid="job-item"><a data-testid="job-item-title" href="/stepstone/stellenangebote--Data-Analyst-Bielefeld-Muster-GmbH--1234567-inline.html?rltr=1">Data Analyst (m/w/d)</a>' +
    '<span data-at="job-item-company-name">Muster GmbH</span><span data-at="job-item-location">Bielefeld</span><time datetime="2026-12-01T08:00:00Z">vor 4 Tagen</time></article>' +
    '<article data-testid="job-item"><a data-testid="job-item-title" href="/stepstone/stellenangebote--BI-Analyst-Guetersloh-Beispiel-AG--2345678-inline.html">BI Analyst</a>' +
    '<span data-at="job-item-company-name">Beispiel AG</span><span data-at="job-item-location">Gütersloh (Hybrid)</span></article>';
}, 400);`;

const indeedData = {
  metaData: { mosaicProviderJobCardsModel: { results: [
    { jobkey: 'a1b2c3d4e5f60718', displayTitle: 'Data Analyst (m/w/d)', company: 'Muster GmbH', formattedLocation: 'Bielefeld', snippet: '<li>Reporting mit SQL und Power BI</li>', pubDate: Date.now() - 86400000 },
    { jobkey: 'ffeeddccbbaa9988', displayTitle: 'Junior Data Analyst', company: 'Nord Logistik GmbH', formattedLocation: 'Remote', snippet: '<li>Python, SQL</li>', pubDate: Date.now() - 2 * 86400000 },
  ] } },
};

const server = http.createServer((req, res) => {
  const u = new URL(req.url, 'http://127.0.0.1');
  if (u.pathname === '/__log') { res.writeHead(200, { 'content-type': 'application/json' }); return res.end(JSON.stringify(log)); }
  if (!/\.(ico|png|css|woff2?)$/.test(u.pathname)) log.push({ t: Date.now(), path: u.pathname, query: u.search, ua: req.headers['user-agent'] ?? '', cookie: req.headers.cookie ?? '' });
  const html = (s, code = 200) => { res.writeHead(code, { 'content-type': 'text/html; charset=utf-8' }); res.end(s); };
  if (u.pathname.startsWith('/stepstone/jobs/')) return html(page('<h1>Jobs</h1><div id="results"></div>', stepstoneScript));
  if (u.pathname === '/indeed/jobs') return html(page('<h1>Jobs</h1>', `window.mosaic = { providerData: {} };\nwindow.mosaic.providerData["mosaic-provider-jobcards"]=${JSON.stringify(indeedData)};\nwindow.mosaic.providerData["other"]={};`));
  if (u.pathname === '/linkedin/jobs/search') { res.writeHead(302, { location: '/linkedin/authwall?trk=guest' }); return res.end(); }
  if (u.pathname === '/linkedin/authwall') return html(page('<h1>Melden Sie sich an, um weiterzulesen</h1>'));
  html(page('nicht gefunden'), 404);
});
server.listen(PORT, '127.0.0.1', () => console.log(`Portal-Attrappe auf 127.0.0.1:${PORT}`));

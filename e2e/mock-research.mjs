// Recherche-Attrappe für das Desktop-E2E des Interview Centers (nur 127.0.0.1). Synthetische Seiten
// eines fiktiven Unternehmens und eine Wikipedia-API-Attrappe – KEINE echten Inhalte. Die App leitet
// mit CAREER_OS_RESEARCH_MOCK=127.0.0.1:PORT alle Abrufe auf /__h/<host><pfad> um.
// GET /__log liefert die angefragten Pfade (Prüfung: robots.txt beachtet, an Wikipedia nur der Firmenname).
// Start: MOCK_RESEARCH_PORT=11900 node e2e/mock-research.mjs
import http from 'node:http';

const PORT = Number(process.env.MOCK_RESEARCH_PORT ?? 11900);
const YEAR = new Date().getFullYear();
const log = [];
const html = (title, body) => `<!doctype html><html lang="de"><head><meta charset="utf-8"><title>${title}</title></head><body>
<nav><a href="/ueber-uns">Über uns</a> <a href="/produkte">Produkte</a> <a href="/presse/meldungen">Presse</a> <a href="/intern/werte">Werte intern</a> <a href="/impressum">Impressum</a></nav>
<main>${body}</main><footer>© ${YEAR} Muster E2E GmbH · Alle Rechte vorbehalten · Wir verwenden Cookies.</footer></body></html>`;

const SITE = {
  '/robots.txt': ['text/plain', 'User-agent: *\nDisallow: /intern\n'],
  '/': ['text/html', html('Muster E2E GmbH – Software für Logistik', `<h1>Willkommen</h1>
    <p>Die Muster E2E GmbH ist ein führender Anbieter von Software für die Logistikbranche mit Kunden in ganz Europa.</p>
    <p>Gegründet 2004 in Bielefeld, beschäftigt das Unternehmen heute rund 180 Mitarbeitende an drei Standorten.</p>`)],
  '/ueber-uns': ['text/html', html('Über uns – Muster E2E GmbH', `<p>Unsere Werte sind Vertrauen, Respekt und Verantwortung für Mensch und Umwelt.</p>
    <p>Unsere Strategie: Wachstum durch die Digitalisierung der Lieferketten unserer Kunden bis 2030.</p>`)],
  '/produkte': ['text/html', html('Produkte – Muster E2E GmbH', `<p>Unsere Plattform steuert Lager, Transporte und Lieferketten in Echtzeit und wird von über 400 Unternehmen eingesetzt.</p>`)],
  '/presse/meldungen': ['text/html', html('Presse – Muster E2E GmbH', `<p>Im März ${YEAR} eröffnet die Muster E2E GmbH ein neues Entwicklungszentrum in Leipzig mit 40 Arbeitsplätzen.</p>`)],
  '/intern/werte': ['text/html', html('Intern', '<p>Diese Seite darf laut robots.txt nicht abgerufen werden und enthält geheime Werte des Unternehmens.</p>')],
};

const server = http.createServer((req, res) => {
  const u = new URL(req.url, 'http://127.0.0.1');
  if (u.pathname === '/__log') {
    res.writeHead(200, { 'content-type': 'application/json' });
    return res.end(JSON.stringify(log));
  }
  const m = /^\/__h\/([^/]+)(\/.*)?$/.exec(u.pathname);
  if (!m) { res.writeHead(404); return res.end(); }
  const [, host, path = '/'] = m;
  log.push(`${host}${path}${u.search}`);
  if (host === 'www.muster-e2e.de' && SITE[path]) {
    res.writeHead(200, { 'content-type': `${SITE[path][0]}; charset=utf-8` });
    return res.end(SITE[path][1]);
  }
  if (host === 'de.wikipedia.org' && path === '/w/rest.php/v1/search/page') {
    res.writeHead(200, { 'content-type': 'application/json' });
    return res.end(JSON.stringify({ pages: [
      { key: 'Muster_(Begriffsklärung)', title: 'Muster (Begriffsklärung)' },
      { key: 'Muster_E2E_GmbH', title: 'Muster E2E GmbH' },
    ] }));
  }
  if (host === 'de.wikipedia.org' && path === '/api/rest_v1/page/summary/Muster_E2E_GmbH') {
    res.writeHead(200, { 'content-type': 'application/json' });
    return res.end(JSON.stringify({ title: 'Muster E2E GmbH', extract: 'Die Muster E2E GmbH ist ein deutsches Softwareunternehmen mit Sitz in Bielefeld, das Lösungen für Logistik und Handel entwickelt.' }));
  }
  res.writeHead(404, { 'content-type': 'text/plain' });
  res.end('nicht gefunden');
});
server.listen(PORT, '127.0.0.1', () => console.log(`mock-research auf ${PORT}`));

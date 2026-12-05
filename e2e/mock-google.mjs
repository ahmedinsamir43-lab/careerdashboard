// Google-Attrappe für Desktop-E2E (nur 127.0.0.1): OAuth (Auth-Weiterleitung, Token, Revoke),
// Gmail (Profil, Suche, Nachricht, Versand) und Kalender (Ereignisse). Feste Testdaten – prüft die
// App-Logik (PKCE-Ablauf, eingeschränkte Suche, Freigabe vor Versand, Abgleich), NICHT Googles Dienst.
// Start: MOCK_GOOGLE_PORT=11600 node e2e/mock-google.mjs ; App mit CAREER_OS_GOOGLE_MOCK=127.0.0.1:11600
import http from 'node:http';

const PORT = Number(process.env.MOCK_GOOGLE_PORT ?? 11600);
const log = [];
const sent = [];
const events = new Map();
const b64url = (s) => Buffer.from(s, 'utf8').toString('base64url');

const day = (n, h = 0) => {
  const d = new Date();
  d.setDate(d.getDate() + n);
  d.setHours(h, 0, 0, 0);
  return d;
};

function messages() {
  const inv = day(5, 10);
  const de = `${String(inv.getDate()).padStart(2, '0')}.${String(inv.getMonth() + 1).padStart(2, '0')}.${inv.getFullYear()}`;
  return {
    g1: { from: 'Beispiel AG Recruiting <jobs@beispiel-ag.de>', subject: 'Ihre Bewerbung als Controller', body: 'Sehr geehrte Frau Beispiel,\n\nvielen Dank für Ihre Bewerbung. Leider müssen wir Ihnen mitteilen, dass wir uns für eine andere Kandidatin entschieden haben.\n\nMit freundlichen Grüßen' },
    g2: { from: 'Muster GmbH <talent@muster.de>', subject: 'Rückfrage zu Ihrer Bewerbung', body: `Guten Tag,\n\nbitte senden Sie uns noch Ihre Gehaltsvorstellung. Ein Gespräch wäre am ${de} um 14:00 Uhr möglich.\n\nViele Grüße` },
  };
}

function gmailMessage(id) {
  const m = messages()[id];
  if (!m) return null;
  return {
    id, threadId: `t-${id}`, internalDate: String(Date.now() - 3600_000),
    payload: {
      mimeType: 'multipart/mixed',
      headers: [{ name: 'From', value: m.from }, { name: 'Subject', value: m.subject }, { name: 'Message-ID', value: `<${id}@mock>` }],
      parts: [
        { mimeType: 'text/plain', headers: [{ name: 'Content-Type', value: 'text/plain; charset=UTF-8' }], body: { size: m.body.length, data: b64url(m.body) } },
        ...(id === 'g2' ? [{ mimeType: 'application/pdf', filename: 'Fragebogen.pdf', body: { size: 48213, attachmentId: 'att1' } }] : []),
      ],
    },
  };
}

function json(res, code, body) {
  const s = JSON.stringify(body ?? {});
  res.writeHead(code, { 'content-type': 'application/json' });
  res.end(s);
}

const server = http.createServer((req, res) => {
  let body = '';
  req.on('data', (c) => (body += c));
  req.on('end', () => {
    const u = new URL(req.url, 'http://127.0.0.1');
    log.push({ method: req.method, path: u.pathname, query: u.search, auth: req.headers.authorization ? 'Bearer …' : '', body: body.slice(0, 2000) });
    const p = u.pathname;
    if (p === '/__log') return json(res, 200, { log, sent, events: [...events.values()] });
    if (p === '/auth') {
      // Simuliert Googles Zustimmungsseite: sofortige Weiterleitung mit Code und unverändertem state
      const ok = u.searchParams.get('code_challenge_method') === 'S256' && u.searchParams.get('code_challenge')?.length === 43;
      const target = new URL(u.searchParams.get('redirect_uri'));
      if (ok) target.searchParams.set('code', 'mock-code');
      else target.searchParams.set('error', 'invalid_request');
      target.searchParams.set('state', u.searchParams.get('state'));
      res.writeHead(302, { location: target.toString() });
      return res.end();
    }
    if (p === '/token') {
      const f = new URLSearchParams(body);
      if (f.get('grant_type') === 'authorization_code' && (f.get('code') !== 'mock-code' || !f.get('code_verifier'))) return json(res, 400, { error: 'invalid_grant' });
      return json(res, 200, { access_token: 'at-' + Date.now(), refresh_token: 'rt-mock', expires_in: 3599, scope: 'gmail.readonly gmail.send calendar.events', token_type: 'Bearer' });
    }
    if (p === '/revoke') return json(res, 200, {});
    if (!req.headers.authorization?.startsWith('Bearer at-')) return json(res, 401, { error: { message: 'unauthenticated' } });
    if (p === '/gmail/v1/users/me/profile') return json(res, 200, { emailAddress: 'erika.beispiel@gmail.com' });
    if (p === '/gmail/v1/users/me/messages') return json(res, 200, { messages: [{ id: 'g1', threadId: 't-g1' }, { id: 'g2', threadId: 't-g2' }] });
    const mm = p.match(/^\/gmail\/v1\/users\/me\/messages\/(\w+)$/);
    if (mm && req.method === 'GET') {
      const m = gmailMessage(mm[1]);
      return m ? json(res, 200, m) : json(res, 404, { error: { message: 'Not Found' } });
    }
    if (p === '/gmail/v1/users/me/messages/send' && req.method === 'POST') {
      const v = JSON.parse(body);
      sent.push({ threadId: v.threadId ?? '', raw: Buffer.from(v.raw, 'base64url').toString('utf8') });
      return json(res, 200, { id: 'sent-' + sent.length });
    }
    if (p === '/calendar/v3/calendars/primary/events') {
      if (req.method === 'POST') {
        const id = 'ev' + (events.size + 1);
        events.set(id, { id, ...JSON.parse(body) });
        return json(res, 200, { id });
      }
      const foreign = { id: 'fremd1', summary: 'Zahnarzt', start: { dateTime: day(5, 13).toISOString() }, end: { dateTime: day(5, 14).toISOString() } };
      return json(res, 200, { items: [foreign, ...events.values()] });
    }
    const em = p.match(/^\/calendar\/v3\/calendars\/primary\/events\/(\w+)$/);
    if (em) {
      if (req.method === 'DELETE') { events.delete(em[1]); res.writeHead(204); return res.end(); }
      if (req.method === 'PUT') {
        if (!events.has(em[1])) return json(res, 404, { error: { message: 'Not Found' } });
        events.set(em[1], { id: em[1], ...JSON.parse(body) });
        return json(res, 200, { id: em[1] });
      }
    }
    json(res, 404, { error: { message: 'Not Found' } });
  });
});

server.listen(PORT, '127.0.0.1', () => console.log(`Mock-Google auf 127.0.0.1:${PORT}`));

// IMAP-/SMTP-Attrappe für das Desktop-E2E der GMX-Anbindung (nur 127.0.0.1, Klartext). Feste, synthetische
// Nachrichten – prüft die App-Logik (Anmeldung, schreibgeschützter Abruf, eingeschränkte Suche, inkrementelle
// UIDs, Versand nur nach Freigabe), NICHT den echten GMX-Dienst.
// Start: MOCK_MAIL_PORT=11800 node e2e/mock-mail.mjs   (IMAP :11800, SMTP :11801, Protokoll HTTP :11802)
// App mit CAREER_OS_IMAP_MOCK=127.0.0.1:11800 CAREER_OS_SMTP_MOCK=127.0.0.1:11801
import http from 'node:http';
import net from 'node:net';

const PORT = Number(process.env.MOCK_MAIL_PORT ?? 11800);
const PASSWORD = process.env.MOCK_MAIL_PASSWORD ?? 'Gmx-App#"Pass\\ö';
const log = { imap: [], smtp: [], data: [], auth: [] };
const pad = (n) => String(n).padStart(2, '0');
const inFive = new Date(Date.now() + 5 * 86400000);
const de = `${pad(inFive.getDate())}.${pad(inFive.getMonth() + 1)}.${inFive.getFullYear()}`;
const now = () => new Date().toUTCString().replace('GMT', '+0000');
const messages = [
  { uid: 11, raw: `From: Frau Personal <hr@muster.de>\r\nTo: erika@gmx.de\r\nSubject: Einladung zum Vorstellungsgespräch – Data Analyst\r\nDate: ${now()}\r\nMessage-ID: <imap1@muster.de>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nGuten Tag,\r\n\r\nwir laden Sie herzlich zu einem Vorstellungsgespräch am ${de} um 14:00 Uhr ein.\r\n\r\nViele Grüße\r\nMuster GmbH\r\n` },
  { uid: 12, raw: `From: Indeed <alert@indeed.com>\r\nTo: erika@gmx.de\r\nSubject: 12 neue Jobs für Data Analyst\r\nDate: ${now()}\r\nMessage-ID: <alert1@indeed.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nNeue Jobs für dich: https://de.indeed.com/viewjob?jk=abc\r\n` },
  { uid: 13, raw: `From: Beispiel AG <jobs@beispiel-ag.de>\r\nTo: erika@gmx.de\r\nSubject: Ihre Bewerbung als Controller\r\nDate: ${now()}\r\nMessage-ID: <imap3@beispiel-ag.de>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSehr geehrte Frau Beispiel,\r\n\r\nleider müssen wir Ihnen mitteilen, dass wir uns für eine andere Kandidatin entschieden haben.\r\n\r\nMit freundlichen Grüßen\r\n` },
];
const later = { uid: 14, raw: `From: Muster GmbH <hr@muster.de>\r\nTo: erika@gmx.de\r\nSubject: Rückfrage zu Ihrer Bewerbung\r\nDate: ${now()}\r\nMessage-ID: <imap4@muster.de>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nGuten Tag,\r\n\r\nbitte senden Sie uns noch Ihre Gehaltsvorstellung.\r\n\r\nViele Grüße\r\n` };

// --- IMAP ---
net.createServer((sock) => {
  let buf = Buffer.alloc(0);
  let pending = null; // { head, need, rest }
  let authTag = null;
  const send = (s) => sock.write(s);
  send('* OK Testattrappe bereit\r\n');
  const handle = (line) => {
    if (authTag) {
      const dec = Buffer.from(line.trim(), 'base64').toString('utf8').split('\0');
      const ok = dec[2] === PASSWORD;
      log.auth.push({ user: dec[1], ok });
      send(ok ? `${authTag} OK Angemeldet\r\n` : `${authTag} NO [AUTHENTICATIONFAILED] Ungültige Zugangsdaten\r\n`);
      authTag = null;
      return;
    }
    log.imap.push(line);
    const [tag, ...rest] = line.split(' ');
    const cmd = rest.join(' ');
    const up = cmd.toUpperCase();
    if (up.startsWith('AUTHENTICATE PLAIN')) { authTag = tag; send('+ \r\n'); }
    else if (up.startsWith('EXAMINE')) send(`* ${messages.length} EXISTS\r\n* OK [UIDVALIDITY 777] ok\r\n* OK [UIDNEXT ${messages.at(-1).uid + 1}] ok\r\n${tag} OK [READ-ONLY] EXAMINE fertig\r\n`);
    else if (up.startsWith('UID SEARCH')) {
      const min = Number(/UID (\d+):\*/.exec(cmd)?.[1] ?? 1);
      send(`* SEARCH ${messages.filter((m) => m.uid >= min).map((m) => m.uid).join(' ')}\r\n${tag} OK SEARCH fertig\r\n`);
    } else if (up.startsWith('UID FETCH')) {
      const set = cmd.split(' ')[2].split(',');
      messages.forEach((m, i) => {
        if (!set.includes(String(m.uid))) return;
        const b = Buffer.from(m.raw, 'utf8');
        send(`* ${i + 1} FETCH (UID ${m.uid} INTERNALDATE "05-Dec-2026 09:15:00 +0100" BODY[]<0> {${b.length}}\r\n`);
        sock.write(b);
        send(')\r\n');
      });
      send(`${tag} OK FETCH fertig\r\n`);
    } else if (up.startsWith('LOGOUT')) { send(`* BYE\r\n${tag} OK tschuess\r\n`); sock.end(); }
    else send(`${tag} BAD nicht unterstützt\r\n`);
  };
  sock.on('data', (chunk) => {
    buf = Buffer.concat([buf, chunk]);
    for (;;) {
      if (pending && pending.need > 0) {
        if (buf.length < pending.need) return;
        pending.head += `"${buf.subarray(0, pending.need).toString('utf8')}"`;
        buf = buf.subarray(pending.need);
        pending.need = 0;
      }
      const nl = buf.indexOf('\r\n');
      if (nl < 0) return;
      const line = buf.subarray(0, nl).toString('utf8');
      buf = buf.subarray(nl + 2);
      const full = (pending ? pending.head : '') + line;
      const lit = /\{(\d+)\}$/.exec(full);
      if (lit) { pending = { head: full.slice(0, lit.index), need: Number(lit[1]) }; send('+ weiter\r\n'); continue; }
      pending = null;
      handle(full);
    }
  });
  sock.on('error', () => {});
}).listen(PORT, '127.0.0.1');

// --- SMTP ---
net.createServer((sock) => {
  let buf = '';
  let inData = false;
  let data = '';
  sock.write('220 attrappe ESMTP\r\n');
  sock.on('data', (chunk) => {
    buf += chunk.toString('utf8');
    let nl;
    while ((nl = buf.indexOf('\r\n')) >= 0) {
      const line = buf.slice(0, nl);
      buf = buf.slice(nl + 2);
      if (inData) {
        if (line === '.') { inData = false; log.data.push(data); data = ''; sock.write('250 angenommen\r\n'); }
        else data += line + '\r\n';
        continue;
      }
      const up = line.toUpperCase();
      if (up.startsWith('AUTH PLAIN')) {
        const ok = Buffer.from(line.slice(11).trim(), 'base64').toString('utf8').split('\0')[2] === PASSWORD;
        log.smtp.push('AUTH PLAIN ***');
        sock.write(ok ? '235 ok\r\n' : '535 abgelehnt\r\n');
        continue;
      }
      log.smtp.push(line);
      if (up.startsWith('EHLO')) sock.write('250-attrappe\r\n250 AUTH PLAIN\r\n');
      else if (up.startsWith('MAIL') || up.startsWith('RCPT')) sock.write('250 ok\r\n');
      else if (up === 'DATA') { inData = true; sock.write('354 los\r\n'); }
      else if (up === 'QUIT') { sock.write('221 tschuess\r\n'); sock.end(); }
      else sock.write('500 ?\r\n');
    }
  });
  sock.on('error', () => {});
}).listen(PORT + 1, '127.0.0.1');

// --- Protokoll / Steuerung ---
http.createServer((req, res) => {
  if (req.url === '/__add') messages.push(later);
  res.writeHead(200, { 'content-type': 'application/json' });
  res.end(JSON.stringify(log));
}).listen(PORT + 2, '127.0.0.1', () => console.log(`Mail-Attrappe: IMAP 127.0.0.1:${PORT}, SMTP :${PORT + 1}, Protokoll :${PORT + 2}`));

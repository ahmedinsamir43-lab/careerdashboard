// Mock-Ollama für Desktop-E2E (nur 127.0.0.1). Antworten sind fest hinterlegte Testdaten –
// sie prüfen Warteschlange, Streaming, Schema-Validierung und UI, NICHT die Modellqualität.
import http from 'node:http';

const PORT = Number(process.env.MOCK_OLLAMA_PORT ?? 11500);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const calls = [];

function dataBlock(content, label) {
  const i = content.indexOf(label + ':\n<<<DATEN\n');
  if (i < 0) return '';
  const s = content.slice(i + label.length + 10);
  return s.slice(0, s.indexOf('\nDATEN>>>'));
}

function reply(body) {
  const req = body.format?.required ?? [];
  const user = body.messages?.[1]?.content ?? '';
  if (req.includes('paragraphs')) {
    // Anschreiben: ein belegter Absatz, ein Satz mit erfundener Zahl, ein Satz mit fehlender Qualifikation
    return {
      subject: 'Bewerbung als BI Analyst',
      salutation: 'Sehr geehrte Damen und Herren,',
      paragraphs: [
        { text: 'Als Data Analyst baue ich Dashboards in Power BI und automatisiere Berichte mit SQL.', refs: ['F1', 'F2'] },
        { text: 'Dabei habe ich den Umsatz um 47 % gesteigert. Meine Arbeit ist strukturiert.', refs: ['F2'] },
        { text: 'Außerdem betreibe ich seit Jahren Cluster mit Kubernetes.', refs: ['F3'] },
      ],
      closing: 'Mit freundlichen Grüßen',
    };
  }
  if (req.includes('assessments')) {
    const reqs = [...dataBlock(user, 'Anforderungen').matchAll(/^(\d+)\. \[(Pflicht|Kann)\] (.*)$/gm)];
    return {
      assessments: reqs.map(([, id, , t]) =>
        /SQL/i.test(t) ? { id: +id, status: 'met', evidence: 'SQL (3/5)' }
          : /Englisch/i.test(t) ? { id: +id, status: 'met', evidence: 'Englisch C1' }
          : /Studium/i.test(t) ? { id: +id, status: 'met', evidence: 'B.Sc. Wirtschaftsinformatik, FH Bielefeld' }
          : { id: +id, status: 'missing', evidence: '' }),
      overall: 72,
      summary: 'Gute Passung bei SQL und Ausbildung; Python fehlt.',
    };
  }
  if (req.includes('experience')) {
    return {
      headline: 'Data Analyst',
      experience: [{ company: 'Muster GmbH', title: 'Werkstudent Controlling', start_date: '2023-04', end_date: null, current: true, description: 'Reporting mit SQL' }],
      education: [{ institution: 'FH Bielefeld', degree: 'B.Sc.', field: 'Wirtschaftsinformatik', start_date: '2019', end_date: '2023' }],
      skills: [{ name: 'SQL', category: 'technical' }, { name: 'Power BI', category: 'technical' }, { name: 'Kubernetes', category: 'technical' }],
      languages: [{ language: 'Englisch', level: 'C1' }],
      certificates: [],
    };
  }
  if (req.includes('must_have')) {
    return {
      title: 'Data Analyst', company: 'Muster GmbH', location: 'Bielefeld', remote: 'hybrid',
      tasks: ['Reports erstellen'], must_have: ['Sehr gute SQL-Kenntnisse', 'Studium der Wirtschaftsinformatik'],
      nice_to_have: ['Python'], skills: ['SQL', 'Python'], languages: ['Englisch'],
    };
  }
  const text = dataBlock(user, 'Text');
  return { text: text.split(/(?<=\.)\s/)[0], notes: 'Auf den ersten Satz gekürzt.' };
}

const server = http.createServer(async (req, res) => {
  let raw = '';
  for await (const c of req) raw += c;
  if (req.url === '/api/version') return res.end(JSON.stringify({ version: '0.0-mock' }));
  if (req.url === '/api/tags') return res.end(JSON.stringify({ models: [{ name: 'qwen2.5:1.5b', size: 986000000 }] }));
  if (req.url === '/api/generate') return res.end('{}');
  if (req.url !== '/api/chat') {
    res.statusCode = 404;
    return res.end('{}');
  }
  const body = JSON.parse(raw);
  calls.push(body);
  const content = JSON.stringify(reply(body));
  res.setHeader('Content-Type', 'application/x-ndjson');
  for (let i = 0; i < content.length; i += 12) {
    res.write(JSON.stringify({ message: { role: 'assistant', content: content.slice(i, i + 12) }, done: false }) + '\n');
    await sleep(15);
  }
  res.end(JSON.stringify({ message: { role: 'assistant', content: '' }, done: true, prompt_eval_count: 180, eval_count: Math.ceil(content.length / 4) }) + '\n');
});
server.listen(PORT, '127.0.0.1', () => console.error(`mock-ollama auf 127.0.0.1:${PORT}`));

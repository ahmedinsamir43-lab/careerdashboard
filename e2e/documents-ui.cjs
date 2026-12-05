// Browser-E2E für das Document Studio gegen die Vorschau (npm run dev).
// Aufruf: node e2e/documents-ui.cjs   (SHOT_DIR=… für Screenshots)
const { chromium } = require('playwright');
const assert = (c, m) => { if (!c) throw new Error('Assertion: ' + m); };
const shot = (p, n) => p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/' + n });

const seed = {
  seq: 20,
  settings: { 'onboarding.completed': true },
  tables: {
    profile: [{ id: 1, first_name: 'Erika', last_name: 'Mustermann', headline: 'Prozessanalystin', email: 'erika@example.org', phone: '+49 5241 000000',
      street: 'Musterweg 1', postal_code: '33330', city: 'Gütersloh', country: 'DE', birth_date: null, website: '', linkedin: '', github: '',
      summary: 'Analytische Wirtschaftsinformatikerin mit Fokus auf Prozessdaten.', career_goals: '', interests: '', salary_min: null, salary_max: null,
      salary_currency: 'EUR', preferred_regions: '', remote_preference: 'any', updated_at: '2026-01-01T00:00:00Z' }],
    experience: [
      { id: 2, sort_order: 0, company: 'Muster AG', title: 'Werkstudentin Controlling', location: 'Gütersloh', employment_type: '', start_date: '2023-04-01', end_date: null, current: true,
        description: '- Monatsreporting automatisiert\n- Datenqualität geprüft', problem: '', task: '', approach: '', methods: '', technologies: '', result: '', impact: '' },
      { id: 3, sort_order: 1, company: 'Beispiel GmbH', title: 'Praktikantin Einkauf', location: 'Bielefeld', employment_type: '', start_date: '2022-03-01', end_date: '2022-08-01', current: false,
        description: 'Lieferantenanalyse', problem: '', task: '', approach: '', methods: '', technologies: '', result: '', impact: '' },
    ],
    education: [{ id: 4, sort_order: 0, institution: 'Universität Bielefeld', degree: 'B.Sc.', field: 'Wirtschaftsinformatik', location: 'Bielefeld', start_date: '2020-10-01', end_date: null, current: true, grade: '', description: '' }],
    skill: [{ id: 5, sort_order: 0, name: 'SQL', category: 'technical', level: 4, years: 2, keywords: '' }, { id: 6, sort_order: 1, name: 'Python', category: 'technical', level: 3, years: 1, keywords: '' }],
    language: [{ id: 7, sort_order: 0, language: 'Deutsch', level: 'native' }, { id: 8, sort_order: 1, language: 'Englisch', level: 'C1' }],
    project: [], certificate: [],
  },
};

(async () => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1600, height: 1000 } });
  const errors = [];
  p.on('pageerror', (e) => errors.push('pageerror: ' + e.message));
  p.on('console', (m) => m.type() === 'error' && errors.push('console: ' + m.text()));
  await p.addInitScript((s) => { if (!localStorage.getItem('careeros.preview.v1')) localStorage.setItem('careeros.preview.v1', JSON.stringify(s)); }, seed);
  await p.goto('http://localhost:1420');
  await p.getByRole('button', { name: 'Document Studio' }).click();
  await p.getByRole('button', { name: 'Neues Dokument' }).first().click();
  await p.getByRole('button', { name: 'Erstellen' }).click();

  const editor = p.locator('.ProseMirror');
  await editor.waitFor();
  await p.waitForTimeout(600);
  const text = await editor.innerText();
  assert(text.includes('Berufserfahrung') && text.includes('Werkstudentin Controlling') && text.includes('Monatsreporting automatisiert'), 'CV aus Profil');
  assert(await p.getByText('Erika Mustermann').first().isVisible(), 'Kopfbereich');
  await shot(p, 'doc-01-visual.png');

  // Tippen + Fett
  await p.getByText('Datenqualität geprüft').click();
  await p.keyboard.press('End');
  await p.keyboard.type(' und dokumentiert');
  await p.keyboard.press('Shift+Home');
  await p.getByRole('button', { name: 'Fett' }).click();
  assert((await editor.locator('strong', { hasText: 'und dokumentiert' }).count()) === 1, 'Fett angewendet');
  await p.waitForSelector('[data-testid=save-state][data-state=saved]');
  await p.waitForTimeout(1200);
  await p.waitForSelector('[data-testid=save-state][data-state=saved]');

  // Station einfügen
  await p.getByRole('button', { name: 'Einfügen' }).click();
  await p.getByRole('menuitem', { name: /Station/ }).click();
  await p.keyboard.type('2021');
  await p.keyboard.press('Enter');
  await p.keyboard.type('Ehrenamt Kassenwartin');
  await p.keyboard.press('Enter');
  await p.keyboard.type('Sportverein');
  await p.keyboard.press('Enter');
  await p.keyboard.type('Kassenprüfung');
  const entry = editor.locator('.cv-entry', { hasText: 'Ehrenamt' });
  assert((await entry.locator('.cv-date').innerText()) === '2021' && (await entry.locator('.cv-meta').innerText()) === 'Sportverein' && (await entry.locator('p').innerText()) === 'Kassenprüfung', 'Enter navigiert durch Station');
  assert((await editor.locator('.cv-entry').count()) === 4, 'Station eingefügt (3 + 1)');

  // Struktur: Abschnitt nach unten verschieben
  await shot(p, 'doc-dbg.png');
  await editor.locator('h1', { hasText: 'Profil' }).click();
  await p.getByRole('button', { name: 'Block und Abschnitt' }).click();
  await p.getByRole('menuitem', { name: 'Abschnitt nach unten' }).click();
  const headings = await editor.locator('h1').allInnerTexts();
  assert(headings[0] === 'Berufserfahrung' && headings[1] === 'Profil', 'Abschnitt verschoben: ' + headings.join(','));

  // Suchen & Ersetzen
  await editor.click();
  await p.keyboard.press('Control+f');
  await p.getByLabel('Suchen', { exact: true }).fill('Bielefeld');
  await p.getByText('1 von 3').waitFor();
  await p.getByLabel('Ersetzen durch').fill('Detmold');
  await p.getByRole('button', { name: 'Alle ersetzen' }).click();
  assert((await editor.innerText()).includes('Detmold') && !(await editor.innerText()).includes('Bielefeld'), 'Ersetzen');
  await p.getByRole('button', { name: 'Schließen', exact: true }).click();

  // Seitenaufteilung: viele Absätze → mehrere Seiten
  await editor.getByText('Deutsch (Muttersprache)').click();
  await p.keyboard.press('End');
  for (let i = 0; i < 40; i++) { await p.keyboard.press('Enter'); await p.keyboard.type('Zeile ' + i); }
  await p.waitForTimeout(500);
  const pages = await p.locator('.page-gap').count();
  assert(pages >= 1, 'Seitenumbruch im Editor');
  assert(await p.getByText(/\d Seiten \(Editor\)/).isVisible(), 'Seitenzähler');
  await shot(p, 'doc-02-pages.png');

  // Version speichern
  await p.getByRole('button', { name: 'Versionen', exact: true }).click();
  await p.getByLabel('Versionsbezeichnung').fill('Vor Kürzung');
  await p.getByRole('button', { name: 'Speichern' }).click();
  await p.getByRole('button', { name: /Vor Kürzung/ }).waitFor();

  // Undo der 40 Zeilen (Strg+Z mehrmals) und Diff prüfen
  await editor.click();
  for (let i = 0; i < 120; i++) await p.keyboard.press('Control+z');
  await p.waitForTimeout(300);
  await p.getByRole('button', { name: /Vor Kürzung/ }).click();
  await p.getByText(/geänderte Zeilen gegenüber jetzt/).waitFor();
  await shot(p, 'doc-03-versions.png');

  // Source-Modus: Quelltext enthält Station, Änderung wird übernommen
  await p.getByRole('tab', { name: 'LaTeX' }).click();
  const cm = p.locator('.cm-content');
  await cm.waitFor();
  const src = await cm.innerText();
  assert(src.includes('\\cventry{') && src.includes('\\cvsection{Berufserfahrung}') && src.includes('\\newcommand{\\metaname}{Erika Mustermann}'), 'Quelltext');
  await p.locator('.cm-line', { hasText: 'Lieferantenanalyse' }).click();
  await p.keyboard.press('End');
  // Zeile endet mit "}" der Station → vor dem letzten Zeichen einfügen
  await p.keyboard.press('ArrowLeft');
  await p.keyboard.type(' im Team');
  await p.waitForTimeout(900);
  await p.getByRole('tab', { name: 'Visuell', exact: true }).click();
  await editor.waitFor();
  assert((await editor.innerText()).includes('Lieferantenanalyse im Team'), 'Source → Visuell übernommen');

  // Layout-Einstellungen
  await p.getByRole('button', { name: 'Layout', exact: true }).click();
  await p.getByLabel('Rand links (mm)').fill('30');
  await p.waitForTimeout(300);
  // Kopfdaten
  await p.getByRole('button', { name: 'Kopfdaten', exact: true }).click();
  await p.getByLabel('Berufsbezeichnung').fill('Business Analystin');
  assert(await p.locator('.doc-page').getByText('Business Analystin').isVisible(), 'Kopfdaten live');
  // PDF-Modus ohne Compiler: Hinweis
  await p.getByRole('tab', { name: 'PDF', exact: true }).click();
  await p.getByText('Kein LaTeX-Compiler gefunden').waitFor();
  await shot(p, 'doc-04-pdf-hint.png');

  // Zurück zur Liste, Dokument ist gespeichert
  await p.getByRole('button', { name: 'Zur Dokumentliste' }).click();
  await p.getByText('Lebenslauf (Master)').waitFor();
  await p.reload();
  await p.getByRole('button', { name: 'Document Studio' }).click();
  await p.getByText('Lebenslauf (Master)').click();
  await editor.waitFor();
  assert((await editor.innerText()).includes('Lieferantenanalyse im Team'), 'Persistenz nach Reload');
  await shot(p, 'doc-05-reloaded.png');

  await b.close();
  if (errors.length) { console.error(errors.join('\n')); process.exit(1); }
  console.log('Document-Studio-E2E OK');
})().catch((e) => { console.error(e); process.exit(1); });

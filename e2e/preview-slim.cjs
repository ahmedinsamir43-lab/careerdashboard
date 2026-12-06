// Browser-Vorschau: schlanker Modus, Schnellbearbeitung per Tastatur, Analytics-Kacheln.
// Start: npm run dev, dann node e2e/preview-slim.cjs
const { chromium } = require('playwright');
const assert = (ok, msg) => { console.log((ok ? '✓ ' : '✗ ') + msg); if (!ok) process.exitCode = 1; };
(async () => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', e => errors.push('pageerror: ' + e.message));
  p.on('console', m => m.type() === 'error' && errors.push('console: ' + m.text()));
  await p.goto('http://localhost:1420');
  await p.waitForTimeout(800);
  await p.getByRole('button', { name: 'Los geht’s' }).click();
  const nav = p.getByRole('navigation');
  assert(await nav.getByRole('button', { name: 'Bewerbungsmappen' }).count() === 1, 'Navigation zeigt „Bewerbungsmappen“');
  assert(await nav.getByRole('button', { name: 'Job Discovery' }).count() === 0, 'Discovery im schlanken Modus ausgeblendet');
  const jobs = [
    ['Firma Eins', 'Analyst A', '2026-08-03', 'applied'],
    ['Firma Zwei', 'Analyst B', '2026-09-14', 'applied'],
    ['Firma Drei', 'Analyst C', '2026-10-20', 'applied'],
    ['Firma Vier', 'Analyst D', '2026-11-25', 'applied'],
  ];
  for (const [c, pos, , st] of jobs) {
    await p.getByRole('button', { name: 'Bewerbung', exact: true }).click();
    await p.getByLabel('Unternehmen *').fill(c);
    await p.getByLabel('Stelle *').fill(pos);
    await p.getByLabel('Status').selectOption(st);
    await p.getByRole('button', { name: 'Anlegen' }).click();
    await p.waitForTimeout(300);
    await p.keyboard.press('Escape');
    await p.waitForTimeout(200);
  }
  const qv = p.getByTestId('quick-view');
  await qv.waitFor();
  assert(await qv.locator('tbody tr').count() === 4, 'Schnellansicht ist Standard und zeigt 4 Bewerbungen');
  await qv.focus();
  // erste Zeile → Absage, zweite → Gespräch (Cursor springt weiter, „Laufende“ blendet Absage aus)
  await p.keyboard.press('a');
  await p.waitForTimeout(500);
  await p.keyboard.press('g');
  await p.waitForTimeout(500);
  assert(await qv.locator('tbody tr').count() === 3, 'Absage verschwindet aus „Laufende Bewerbungen“');
  // Mehrfachauswahl: zwei markieren, T
  // Cursor steht auf der 2. Zeile (Gespräch) → hoch zur 1. laufenden Zeile, dann zwei markieren
  await qv.locator('tbody tr').nth(1).locator('td').nth(2).click();
  await p.keyboard.press(' ');
  await p.keyboard.press(' ');
  assert(await p.getByTestId('quick-bulk').isVisible(), 'Leiste für Mehrfachauswahl erscheint');
  await p.keyboard.press('t');
  await p.waitForTimeout(600);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/slim-quick.png' });
  await p.getByRole('combobox', { name: 'Umfang' }).selectOption('all');
  await p.waitForTimeout(300);
  const statuses = await qv.locator('tbody tr').evaluateAll((rows) => rows.map((r) => r.querySelector('button.font-medium[style]')?.textContent ?? ''));
  console.log('Status je Zeile:', statuses.join(', '));
  assert(statuses.filter((s) => s === 'Absage').length === 1 && statuses.filter((s) => s === 'Telefonat').length === 2, 'Status per Taste und Mehrfachauswahl gesetzt');
  // Analytics rechnet in Rust (Desktop) – hier nur Navigation prüfen; Werte: e2e/desktop-analytics.mjs + cargo test
  await nav.getByRole('button', { name: 'Analytics' }).click();
  await p.waitForTimeout(500);
  await nav.getByRole('button', { name: 'Bewerbungsmappen' }).click();
  await p.getByTestId('slim-bundles').waitFor({ timeout: 5000 }).catch(() => {});
  assert(await p.getByTestId('slim-bundles').isVisible() && await p.getByText('Document Studio').count() === 0, 'Bewerbungsmappen ohne Document Studio');
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/slim-bundles.png' });
  assert(errors.length === 0, 'keine Konsolenfehler' + (errors.length ? ': ' + errors.join(' | ') : ''));
  await b.close();
})();

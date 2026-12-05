const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', e => errors.push('pageerror: ' + e.message));
  p.on('console', m => m.type() === 'error' && errors.push('console: ' + m.text()));
  await p.goto('http://localhost:1420');
  await p.waitForTimeout(800);
  // Onboarding schließen
  await p.getByRole('button', { name: 'Los geht’s' }).click();
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/01-dashboard-empty.png' });
  const jobs = [
    ['Arvato', 'Process Analyst Digitalisierung', 'Gütersloh', 'applied'],
    ['Miele', 'Werkstudent Prozessoptimierung', 'Gütersloh', 'draft'],
    ['Bertelsmann', 'Junior Consultant Data & AI', 'Hamburg', 'interview'],
    ['Dr. Oetker', 'Supply Chain Analyst', 'Bielefeld', 'screening'],
    ['Claas', 'Trainee Digital Operations', 'Harsewinkel', 'rejected'],
  ];
  for (const [c, pos, loc, st] of jobs) {
    await p.getByRole('button', { name: 'Bewerbung', exact: true }).click();
    await p.getByLabel('Unternehmen *').fill(c);
    await p.getByLabel('Stelle *').fill(pos);
    await p.getByLabel('Standort / Region').fill(loc);
    await p.getByLabel('Status').selectOption(st);
    await p.getByRole('button', { name: 'Anlegen' }).click();
    await p.waitForTimeout(300);
    await p.keyboard.press('Escape');
    await p.waitForTimeout(200);
  }
  await p.waitForTimeout(400);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/02-board.png' });
  // Drag: Miele (draft) -> Beworben
  const card = p.getByLabel('Werkstudent Prozessoptimierung bei Miele');
  const target = p.getByRole('region', { name: 'Beworben' });
  const cb = await card.boundingBox(); const tb = await target.boundingBox();
  await p.mouse.move(cb.x + 40, cb.y + 20); await p.mouse.down();
  await p.mouse.move(cb.x + 60, cb.y + 40, { steps: 5 });
  await p.mouse.move(tb.x + 100, tb.y + 200, { steps: 15 });
  await p.mouse.up();
  await p.waitForTimeout(600);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/03-board-after-drag.png' });
  const inApplied = await target.getByText('Werkstudent Prozessoptimierung').count();
  console.log('Miele in Beworben nach Drag:', inApplied);
  // Detail öffnen, Aufgabe + Termin
  await p.getByText('Junior Consultant Data & AI').click();
  await p.waitForTimeout(400);
  await p.getByRole('tab', { name: /Aufgaben/ }).click();
  await p.getByLabel('Aufgabe').fill('Fallstudie vorbereiten');
  await p.getByLabel('Fällig am').fill('2026-12-01');
  await p.keyboard.press('Enter');
  await p.waitForTimeout(300);
  await p.getByRole('tab', { name: /Termine/ }).click();
  // Termine werden seit Phase 4 im Termin-Dialog angelegt
  await p.getByRole('button', { name: 'Termin hinzufügen' }).click();
  await p.getByLabel('Titel', { exact: true }).fill('Fachinterview');
  await p.getByLabel('Beginn').fill('2026-12-06T10:00');
  await p.getByRole('button', { name: 'Speichern' }).click();
  await p.waitForTimeout(300);
  await p.getByRole('tab', { name: /Verlauf/ }).click();
  await p.waitForTimeout(300);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/04-detail-history.png' });
  await p.keyboard.press('Escape');
  await p.waitForTimeout(300);
  await p.getByRole('button', { name: 'Dashboard' }).click();
  await p.waitForTimeout(800);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/05-dashboard.png' });
  await p.getByRole('button', { name: 'Applications' }).click();
  await p.getByRole('tab', { name: /Liste/ }).click();
  await p.waitForTimeout(300);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/06-list.png' });
  await p.getByRole('button', { name: 'My Profile' }).click();
  await p.waitForTimeout(500);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/07-profile.png' });
  await p.getByRole('button', { name: 'Settings' }).click();
  await p.waitForTimeout(500);
  await p.screenshot({ path: (process.env.SHOT_DIR ?? '.') + '/08-settings.png' });
  // Reload: Persistenz
  await p.reload(); await p.waitForTimeout(800);
  await p.getByRole('button', { name: 'Applications' }).click();
  await p.waitForTimeout(400);
  console.log('Karten nach Reload:', await p.locator('[aria-label$=" bei Miele"], [aria-label*=" bei "]').count());
  console.log('Fehler:', errors.length ? errors.join('\n') : 'keine');
  await b.close();
})();

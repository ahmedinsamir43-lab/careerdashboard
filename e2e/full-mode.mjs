// Seit Phase 10 startet die App im schlanken Modus (nur Bewerbungen, Mappen, Analytics) und zeigt
// Bewerbungen zuerst in der Schnellansicht. Die Desktop-E2E prüfen alle Module → vorher umschalten.
export async function fullMode(wd, S, sleep) {
  const r = await wd('POST', S('/execute/async'), {
    script: `const done = arguments[arguments.length - 1];
      localStorage.setItem('careeros.apps.view', 'board');
      window.__TAURI_INTERNALS__.invoke('settings_set', { key: 'ui.modules', value: 'full' }).then(() => done(true), (e) => done(String(e?.message ?? e)));`,
    args: [],
  });
  if (r !== true) throw new Error('Funktionsumfang nicht umgeschaltet: ' + r);
  await wd('POST', S('/execute/sync'), { script: 'location.reload(); return true', args: [] });
  for (let i = 0; i < 60; i++) {
    await sleep(250);
    const ok = await wd('POST', S('/execute/sync'), { script: "return document.readyState === 'complete' && !!document.querySelector('nav button')", args: [] }).catch(() => false);
    if (ok) break;
  }
  await sleep(800);
}

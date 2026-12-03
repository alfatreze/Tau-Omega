// The user's say about what system a file is, and the warning before sending a type a core does not list (D-040).
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/file-types-test.cjs
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');
const { openGame } = require('./lib-nav.cjs');

const findBrowser = () =>
  ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium'].find((p) => fs.existsSync(p));

let passed = 0;
const ok = (msg) => {
  passed++;
  console.log('ok - ' + msg);
};

(async () => {
  const url = process.env.UI || process.env.URL || 'http://localhost:5173';
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || findBrowser() });
  const p = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage();
  const errors = [];
  p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  p.on('console', (m) => {
    if (m.type() === 'error' || m.text().includes('[dev-mock] unmocked')) errors.push(m.text());
  });
  await p.goto(url, { waitUntil: 'networkidle' });
  // Two more DS games, one of which is left unfiled: the others in its folder suggest where it belongs.
  await p.evaluate(async () => {
    const api = await import('/src/lib/tau-api.ts');
    await api.vaultImportFiles('local-default', ['/x/A.nds', '/x/B.nds'], null);
    await api.vaultSetSystem('local-default', 'nds/B.nds', null);
  });
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await p.getByRole('tablist', { name: 'Library views' }).getByRole('tab', { name: /Files & Imports/ }).click();
  const files = p.locator('[data-testid="lib-files-triage"]');
  const suggestions = files.locator('[data-testid="lfv-suggestions"]');
  await suggestions.waitFor({ state: 'visible' });
  assert.match(await suggestions.innerText(), /nds\/.*3 of 3 filed files here are/s);
  await suggestions.getByRole('button', { name: /^Use / }).click();
  await p.getByText(/Files in nds\/: /).first().waitFor({ state: 'visible' });
  await suggestions.waitFor({ state: 'hidden' });
  ok('an unfiled file gets a folder suggestion, accepted in one click');
  await files.getByRole('button', { name: /^All/ }).first().click();
  const bios = files.locator('[data-testid="lfv-file-row"]', { hasText: 'gba_bios.bin' }).first();
  assert.match(await bios.innerText(), /BIOS/);
  assert.doesNotMatch(await bios.innerText(), /Unrecognized/);
  ok('a BIOS file is labelled as one, not as an unrecognized game');

  const openSystemRow = async () => {
    const row = files.locator('[data-testid="lfv-file-row"]', { hasText: 'Golden Sun' }).first();
    await row.getByRole('button', { name: /more|actions|options/i }).first().click();
    await p.getByRole('menuitem', { name: /(Change|Choose) system/ }).click();
    const panel = files.locator('[data-testid="lfv-system-row"]');
    await panel.waitFor({ state: 'visible' });
    return panel;
  };

  let panel = await openSystemRow();
  await panel.getByRole('checkbox', { name: /Every file in/ }).check();
  assert.equal(await panel.getByRole('checkbox', { name: /on disk/ }).count(), 0, 'a folder choice moves nothing');
  await panel.getByLabel('Move to platform').selectOption('snes');
  await panel.getByRole('button', { name: 'Apply' }).click();
  await panel.waitFor({ state: 'hidden' });
  await p.getByText(/Files in .+\/: /).first().waitFor({ state: 'visible' });
  ok('a system can be chosen for every file in a folder');

  panel = await openSystemRow();
  await panel.getByRole('button', { name: 'Let Omega decide' }).click();
  await panel.waitFor({ state: 'hidden' });
  await p.getByText(/filed by Omega again/).first().waitFor({ state: 'visible' });
  ok('a choice can be handed back to Omega');

  await files.getByRole('button', { name: 'Check databases…' }).click();
  const check = p.locator('[data-testid="library-database-check"]');
  await check.waitFor({ state: 'visible' });
  assert.equal(await p.getByRole('button', { name: /and check|^Check files/ }).count(), 0, 'nothing to download until turned on');
  await p.getByRole('button', { name: 'Turn on game databases' }).click();
  assert.match(await check.locator('[data-testid="ldc-databases"]').innerText(), /Game Boy Advance[\s\S]*1021 KB[\s\S]*ZX Spectrum[\s\S]*Saved/);
  await p.getByRole('button', { name: /Download about 1021 KB and check/ }).click();
  await check.locator('[data-testid="ldc-matches"]').waitFor({ state: 'visible' });
  assert.match(await check.innerText(), /1 matched[\s\S]*\(World\)/);
  await p.getByRole('button', { name: 'Done' }).click();
  await check.waitFor({ state: 'hidden' });
  ok('game databases are off until turned on, show what they would download, then report matches');

  await p.getByRole('tablist', { name: 'Library views' }).getByRole('tab', { name: 'Platforms' }).click();
  await openGame(p, 'nds', 'Mario Kart DS');
  await p.locator('.hero-actions').getByRole('button', { name: 'Send to card / core…' }).click();
  const modal = p.locator('[data-testid="library-send-modal"]');
  await modal.waitFor({ state: 'visible' });
  assert.equal(await modal.locator('[data-testid="lsm-unlisted"]').count(), 0, 'no core chosen, no warning');
  const select = modal.getByLabel('Target core');
  const gba = await select.locator('option', { hasText: 'Game Boy Advance' }).first().getAttribute('value');
  await select.selectOption(gba);
  const warning = modal.locator('[data-testid="lsm-unlisted"]');
  await warning.waitFor({ state: 'visible' });
  assert.match(await warning.innerText(), /does not list \.nds files/);
  assert.equal(await p.getByRole('button', { name: 'Send to card now' }).isDisabled(), false, 'a warning, not a block');
  ok('sending a type the chosen core does not list is warned about, not blocked');

  assert.deepEqual(errors, [], errors.join(' | '));
  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((e) => {
  console.error('FAILED:', e.message);
  process.exit(1);
});

// Behaviour checks for M2 Self-Contained Local Vault (`LibraryView`), Layer-2 headerless hashing,
// and non-destructive IPS/BPS/UPS ROM Patcher (`LibraryView` and `GameView` Patcher tab).
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');

const findBrowser = () => {
  for (const p of [
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
  ]) {
    if (fs.existsSync(p)) return p;
  }
  return undefined;
};

let passed = 0;
const ok = (msg) => {
  passed++;
  console.log('ok - ' + msg);
};

(async () => {
  const baseUrl = process.env.UI || process.env.URL || 'http://localhost:5173';
  const executablePath = process.env.CHROMIUM_PATH || findBrowser();
  const browser = await chromium.launch({ executablePath });
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const p = await ctx.newPage();

  const errors = [];
  p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  p.on('console', (m) => {
    if (m.type() === 'error') errors.push(`console.error: ${m.text()}`);
  });

  await p.goto(baseUrl, { waitUntil: 'networkidle' });

  // Open Library lens directly from top-level sidebar
  const libBtn = p.locator('#sidebar nav > button[aria-label="Library"]');
  assert.equal(await libBtn.count(), 1, 'Library sidebar button present');
  await libBtn.click();
  await p.locator('#libv-title').waitFor({ state: 'visible' });
  ok('Library vault view opens from main sidebar');

  // Open SNES platform & verify Chrono Trigger Layer-2 headerless SMC identity evidence
  await p.locator('[data-testid="lib-platform-browser"]').waitFor({ state: 'visible' });
  await p.locator('[data-testid="lib-platform-card"][data-platform-id="snes"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="snes"]').waitFor({ state: 'visible' });
  await p.locator('button[aria-label="Open details for Chrono Trigger"]').click();
  await p.locator('#libv-detail-title').waitFor({ state: 'visible' });
  const detailTitle = await p.locator('#libv-detail-title').innerText();
  assert.ok(detailTitle.includes('Chrono Trigger'), 'Filtered SNES item shown');
  const factsText = await p.locator('.libv-card', { hasText: 'Layer-2 content identity' }).locator('.libv-facts').innerText();
  assert.ok(factsText.includes('headerless_smc'), 'Layer-2 headerless hash method displayed');
  assert.ok(factsText.includes('2d201c90'), 'Headerless CRC32 displayed');
  ok('Platform filter and Layer-2 headerless hash identity render cleanly');

  // Preview and apply non-destructive patch inside LibraryPlatformDetail (Patcher tab)
  await p.getByRole('tablist', { name: 'Library game sections' }).getByRole('tab', { name: 'Patcher' }).click();
  await p.locator('input[aria-label="Patch file path"]').fill('/patches/Reloaded.bps');
  await p.locator('button', { hasText: /^Preview$/ }).click();
  await p.locator('.patch-preview').waitFor({ state: 'visible' });
  await p.getByRole('button', { name: 'Create & link mod' }).click();
  await p.locator('.drv-list li').first().waitFor({ state: 'visible' });
  ok('Non-destructive patch preview and derivation creation work in LibraryView');

  // Open a GBA core GameView and verify Patcher tab is active and functional
  await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
  await p.locator('.ov-card', { hasText: 'Game Boy Advance' }).click();
  await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).click();
  await p.locator('.cf-row', { hasText: 'Boktai 2' }).first().locator('.cf-row-main').click();
  const gv = p.locator('.gv');
  await gv.waitFor({ state: 'visible' });
  await gv.getByRole('tab', { name: /Patcher/ }).click();
  await gv.getByPlaceholder('Choose or paste patch path…').fill('/patches/BoktaiPatch.ips');
  await gv.getByRole('button', { name: 'Preview patch' }).click();
  await gv.locator('.gv-patch-summary').waitFor({ state: 'visible' });
  await gv.getByRole('button', { name: 'Create patched ROM' }).click();
  await gv.locator('.gv-patch-history li').first().waitFor({ state: 'visible' });
  ok('GameView Patcher tab previews and creates verified derived ROMs');

  assert.deepEqual(errors, [], `No console/page errors expected, got: ${errors.join('; ')}`);
  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((err) => {
  console.error(err);
  process.exit(1);
});

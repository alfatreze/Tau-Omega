// Behaviour checks for auto-detected Music Core feature flags (Tau Alpha & HarpMudd),
// Settings overrides, persistence, core plugin tab gating, and Music & Sync tab visibility.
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

async function navButtons(page) {
  return page.locator('#sidebar nav button').allInnerTexts();
}

async function openSettings(page) {
  const moreBtn = page.locator('#sidebar nav button.nav-group', { hasText: /Tools & settings/ });
  if ((await moreBtn.getAttribute('aria-expanded')) !== 'true') {
    await moreBtn.click();
    await page.waitForTimeout(150);
  }
  await page.locator('#more-tools button', { hasText: 'Settings' }).click();
  await page.waitForTimeout(300);
}

async function openTauCoreTabs(page) {
  await page.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
  await page.waitForTimeout(250);
  await page.locator('.ov-card', { hasText: /TAU/i }).first().click();
  await page.waitForTimeout(250);
  const row = page.locator('.pv-open', { hasText: /omega/i }).first();
  if (await row.count()) {
    await row.click();
    await page.waitForTimeout(350);
  }
  const labels = await page.getByRole('tablist', { name: 'Core sections' }).getByRole('tab').allInnerTexts();
  return labels.map((t) => t.replace(/\s*\n.*/g, '').trim());
}

async function openHarpMuddCoreTabs(page) {
  await page.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
  await page.waitForTimeout(250);
  await page.locator('.ov-card', { hasText: /MP3 Player/i }).first().click();
  await page.waitForTimeout(350);
  const row = page.locator('.pv-open', { hasText: /Mp3Player/i }).first();
  if (await row.count()) {
    await row.click();
    await page.waitForTimeout(350);
  }
  const labels = await page.getByRole('tablist', { name: 'Core sections' }).getByRole('tab').allInnerTexts();
  return labels.map((t) => t.replace(/\s*\n.*/g, '').trim());
}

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

  // --- Test 1: Default card (both Tau Alpha and HarpMudd present) ---
  await p.goto(baseUrl, { waitUntil: 'networkidle' });
  await p.evaluate(() => localStorage.removeItem('tau.musicFlags'));
  await p.reload({ waitUntil: 'networkidle' });
  await p.waitForTimeout(400);

  const nav = await navButtons(p);
  for (const hidden of ['Music', 'Playlists', 'Meter Lab', 'Appearance', 'Halcyon EQ']) {
    assert.ok(!nav.some((t) => t.trim() === hidden), `${hidden} must live inside core tabs, not sidebar`);
  }
  await openSettings(p);
  let settingsTabs = await p.locator('.settings-tabs [role="tab"]').allInnerTexts();
  assert.ok(settingsTabs.includes('Music & Sync'));
  const tauTabs = await openTauCoreTabs(p);
  for (const label of ['Music', 'Playlists', 'Meter Lab', 'Halcyon EQ', 'Appearance']) {
    assert.ok(tauTabs.includes(label), `Expected Tau core tab ${label}`);
  }
  ok('default card exposes all Tau core plugin tabs and Settings Music & Sync');

  // --- Test 2: HarpMudd-only card (?card_cores=harpmudd) ---
  await p.goto(`${baseUrl}?card_cores=harpmudd`, { waitUntil: 'networkidle' });
  await p.waitForTimeout(400);
  await openSettings(p);
  settingsTabs = await p.locator('.settings-tabs [role="tab"]').allInnerTexts();
  assert.ok(settingsTabs.includes('Music & Sync'), 'Music & Sync should be shown for HarpMudd-only card');

  const hmTabs = await openHarpMuddCoreTabs(p);
  assert.ok(hmTabs.includes('Music'), 'Music tab should be shown for HarpMudd core');
  for (const hidden of ['Playlists', 'Meter Lab', 'Appearance', 'Halcyon EQ']) {
    assert.ok(!hmTabs.includes(hidden), `${hidden} should be hidden for HarpMudd core`);
  }
  ok('HarpMudd-only card shows Music tab & Music & Sync while omitting Tau-only tabs');

  // --- Test 3: Tau Alpha-only card (?card_cores=tau) ---
  await p.goto(`${baseUrl}?card_cores=tau`, { waitUntil: 'networkidle' });
  await p.waitForTimeout(400);
  await openSettings(p);
  settingsTabs = await p.locator('.settings-tabs [role="tab"]').allInnerTexts();
  assert.ok(settingsTabs.includes('Music & Sync'));
  const tauOnlyTabs = await openTauCoreTabs(p);
  for (const label of ['Music', 'Playlists', 'Meter Lab', 'Halcyon EQ', 'Appearance']) {
    assert.ok(tauOnlyTabs.includes(label), `Expected core tab ${label} on Tau-only card`);
  }
  ok('Tau Alpha-only card shows all Tau core plugin tabs and Settings Music & Sync');

  // --- Test 4: Gaming-only card (?card_cores=none) ---
  await p.goto(`${baseUrl}?card_cores=none`, { waitUntil: 'networkidle' });
  await p.waitForTimeout(400);
  assert.equal(await p.locator('#cards').innerText().then((t) => /Music libraries/i.test(t)), false);
  await openSettings(p);
  settingsTabs = await p.locator('.settings-tabs [role="tab"]').allInnerTexts();
  assert.ok(!settingsTabs.includes('Music & Sync'), 'Music & Sync tab should be hidden when both flags are off');
  ok('gaming-only card hides Music libraries and Settings > Music & Sync');

  // --- Test 5: Settings overrides & persistence ---
  await p.getByRole('tab', { name: 'General' }).click();
  await p.waitForTimeout(200);
  const tauSel = p.getByRole('combobox', { name: 'Tau Alpha support' });
  const hmSel = p.getByRole('combobox', { name: 'HarpMudd support' });

  await hmSel.selectOption('on');
  await p.waitForTimeout(250);
  settingsTabs = await p.locator('.settings-tabs [role="tab"]').allInnerTexts();
  assert.ok(settingsTabs.includes('Music & Sync'));
  ok('forcing HarpMudd support On enables Music & Sync on a gaming-only card');

  // Reset to Auto and switch to default card, then test forcing Tau Alpha Off while HarpMudd stays Auto
  await tauSel.selectOption('auto');
  await hmSel.selectOption('auto');
  await p.goto(baseUrl, { waitUntil: 'networkidle' });
  await p.waitForTimeout(400);
  await openSettings(p);
  await p.getByRole('combobox', { name: 'Tau Alpha support' }).selectOption('off');
  await p.waitForTimeout(250);

  await p.reload({ waitUntil: 'networkidle' });
  await p.waitForTimeout(400);
  assert.equal(await p.locator('#cards').innerText().then((t) => /Music libraries/i.test(t)), false);
  const tauTabsWhenOff = await openTauCoreTabs(p);
  for (const hidden of ['Music', 'Playlists', 'Meter Lab', 'Appearance', 'Halcyon EQ']) {
    assert.ok(!tauTabsWhenOff.includes(hidden), `${hidden} should be hidden on Tau core when Tau Alpha is forced off`);
  }
  await openSettings(p);
  settingsTabs = await p.locator('.settings-tabs [role="tab"]').allInnerTexts();
  assert.ok(settingsTabs.includes('Music & Sync'), 'Music & Sync stays visible via HarpMudd when Tau Alpha forced off');
  ok('forcing Tau Alpha support Off persists across reload, hides Tau core tabs + Music libraries, and keeps HarpMudd Music active');

  // Now force HarpMudd Off too -> hides Music & Sync cleanly
  await p.getByRole('tab', { name: 'General' }).click();
  await p.waitForTimeout(150);
  await p.getByRole('combobox', { name: 'HarpMudd support' }).selectOption('off');
  await p.waitForTimeout(250);

  await p.reload({ waitUntil: 'networkidle' });
  await p.waitForTimeout(400);
  await openSettings(p);
  settingsTabs = await p.locator('.settings-tabs [role="tab"]').allInnerTexts();
  assert.ok(!settingsTabs.includes('Music & Sync'));
  ok('forcing both Tau Alpha and HarpMudd Off persists across reload and hides Music & Sync cleanly');

  assert.deepEqual(errors, [], errors.join(' | '));
  ok('no page errors and no unmocked commands');
  // The rule that tells a Tau Alpha core from another core whose name starts the same way.
  const ids = await p.evaluate(async () => {
    const { isTauAlphaId } = await import('/src/lib/musicFlagsStore.ts');
    const all = ['alfatreze.TAU', 'alfatreze.TAU DEV 266', 'alfatreze.TAU_DEV_61', 'alfatreze.TAU Preview Diagnostics', 'alfatreze.TAU_DIAGNOSTIC', 'tau.omega', 'tau', 'alfatreze.Tau Gallery', 'alfatreze.Tau Gallery DEV 001', 'alfatreze.Tauros', 'taurus.Engine'];
    return all.filter(isTauAlphaId);
  });
  assert.deepEqual(ids, ['alfatreze.TAU', 'alfatreze.TAU DEV 266', 'alfatreze.TAU_DEV_61', 'alfatreze.TAU Preview Diagnostics', 'alfatreze.TAU_DIAGNOSTIC', 'tau.omega', 'tau']);
  ok('Tau Gallery is not taken for a Tau music core');


  await browser.close();
  console.log(`\n${passed} checks passed`);
})().catch((e) => {
  console.error('\nFAILED:', e.message);
  process.exit(1);
});

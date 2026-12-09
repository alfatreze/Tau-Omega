// Behaviour checks for one-time Library setup (`library-first-use-setup`),
// full-view streaming initial scan with ETA + Pause / Resume / Cancel (`vault-scan-fullview`),
// and `Settings -> Library` (`library-providers-settings`) source removal + RomM onboarding.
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
    const text = m.text();
    if (m.type() === 'error') errors.push(`console.error: ${text}`);
    else if (text.includes('[dev-mock] unmocked')) errors.push(`console.warn: ${text}`);
  });

  // a) Empty Library shows one-time setup cards without RomM Server Adapter / D-030 banner
  await p.goto(`${baseUrl}?emptyLibrary=1&scanDelayMs=180`, { waitUntil: 'networkidle' });
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();

  const setup = p.locator('[data-testid="library-first-use-setup"]');
  await setup.waitFor({ state: 'visible' });
  const setupText = await setup.innerText();
  assert.ok(setupText.includes('Set up your Library'), 'Expected "Set up your Library" heading');
  await setup.locator('[data-testid="setup-local-card"]').waitFor({ state: 'visible' });
  await setup.locator('[data-testid="setup-romm-card"]').waitFor({ state: 'visible' });

  const libBodyText = await p.locator('.libv').innerText();
  assert.ok(!libBodyText.includes('RomM Server Adapter'), 'No RomM Server Adapter banner in setup');
  assert.ok(!libBodyText.includes('D-030'), 'No D-030 banner in setup');
  ok('Empty Library shows one-time setup with Local and RomM cards and no RomM Server Adapter / D-030 banner');

  // b) Local folder scan enters full-view streaming progress with Pause / Resume -> populates Library
  await setup.locator('[data-testid="setup-local-card"]').getByRole('button', { name: 'Choose local folder' }).click();

  const scanFull = p.locator('[data-testid="vault-scan-fullview"]');
  await scanFull.waitFor({ state: 'visible' });
  await scanFull.locator('[role="progressbar"]').waitFor({ state: 'visible' });
  await scanFull.locator('[aria-label="Scan stages"]').waitFor({ state: 'visible' });

  const liveText = await scanFull.textContent();
  for (const label of [
    'Folders scanned',
    'Files inspected',
    'ROMs found',
    'Data size',
    'Elapsed',
    'Estimated remaining',
  ]) {
    assert.ok(liveText && liveText.includes(label), `Expected live metric "${label}" in full-view scan`);
  }
  ok('Full-view initial scan renders progress bar, stage stepper, and live ETA/metrics');

  await scanFull.getByRole('button', { name: 'Pause scan' }).click();
  await scanFull.getByRole('button', { name: 'Resume scan' }).waitFor({ state: 'visible' });
  const pausedText = await scanFull.innerText();
  assert.ok(pausedText.includes('Paused'), 'Paused badge/status appears when scan is paused');
  ok('Pause scan transitions full-view scan to Paused state with Resume scan control');

  await scanFull.getByRole('button', { name: 'Resume scan' }).click();
  const platBrowser = p.locator('[data-testid="lib-platform-browser"]');
  await platBrowser.waitFor({ state: 'visible', timeout: 8000 });
  assert.equal(await platBrowser.locator('[data-testid="lib-platform-card"]').count(), 3, 'Expected 3 populated platform cards');
  await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="gba"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="gba"]').waitFor({ state: 'visible' });
  assert.ok((await p.locator('.cf-card').first().innerText()).includes('Golden Sun'), 'Resumed scan finishes and populates GBA Golden Sun');
  await p.locator('[data-testid="lib-back-to-platforms"]').click();
  await platBrowser.waitFor({ state: 'visible' });
  ok('Resume scan completes cleanly into populated Library (3 platforms / Golden Sun)');

  // b2) Searchable Platforms overview
  const platSearch = p.locator('[data-testid="lp-search"]');
  await platSearch.fill('snes');
  await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="snes"]').waitFor({ state: 'visible' });
  assert.equal(await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="gba"]').count(), 0, 'Search filters out non-matching platforms');
  await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="snes"]').click();
  await p.locator('button[aria-label="Open details for Chrono Trigger"]').click();
  await p.locator('#libv-detail-title', { hasText: 'Chrono Trigger' }).waitFor({ state: 'visible' });
  await p.locator('[data-testid="lib-back-to-platforms"]').click();
  await platBrowser.waitFor({ state: 'visible' });
  await platSearch.fill('');
  assert.equal(await platBrowser.locator('[data-testid="lib-platform-card"]').count(), 3, 'Clearing search restores all 3 platforms');
  ok('Searchable Platforms browser filters platforms, opens SNES Chrono Trigger, and restores all platforms');

  // b3) Automatic title/variant detection & provider art/metadata
  await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="nds"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="nds"]').waitFor({ state: 'visible' });
  const mkCard = p.locator('.cf-card', { hasText: 'Mario Kart DS' });
  await mkCard.waitFor({ state: 'visible' });
  assert.ok((await mkCard.innerText()).includes('2 variants'), 'Mario Kart DS card shows 2 variants badge');
  await p.waitForFunction(() => {
    const imgs = [...document.querySelectorAll('.cf-card img')];
    return imgs.length > 0 && imgs.every((img) => img instanceof HTMLImageElement && img.complete && img.naturalWidth > 0);
  });
  await p.locator('button[aria-label="Open details for Mario Kart DS"]').click();
  await p.locator('#libv-detail-title', { hasText: 'Mario Kart DS' }).waitFor({ state: 'visible' });

  await p.getByRole('tablist', { name: 'Library game sections' }).getByRole('tab', { name: /Variants/ }).click();
  const variantsCard = p.locator('[data-testid="libv-variants"]');
  await variantsCard.waitFor({ state: 'visible' });
  const usaVariant = variantsCard.locator('button.variant-row', { hasText: 'USA' });
  const japanVariant = variantsCard.locator('button.variant-row', { hasText: 'Japan' });
  assert.equal(await usaVariant.count(), 1, 'USA variant button present');
  assert.equal(await japanVariant.count(), 1, 'Japan variant button present');
  await japanVariant.click();
  await p.locator('.sub-path', { hasText: 'nds/Mario Kart DS (Japan).nds' }).waitFor({ state: 'visible' });

  await p.waitForFunction(() => {
    const heroImg = document.querySelector('.hero-cover img');
    return heroImg instanceof HTMLImageElement && heroImg.complete && heroImg.naturalWidth > 0;
  });
  const heroPillsText = await p.locator('.hero-pills').innerText();
  assert.ok(heroPillsText.includes('Racing') && heroPillsText.includes('Nintendo EAD'), `Expected provider metadata in hero-pills, got: ${heroPillsText}`);
  ok('Automatic title/variant grouping switches variants and renders provider cover art & metadata');

  // c) Cancel scan stops cleanly without populating Library
  await p.goto(`${baseUrl}?emptyLibrary=1&scanDelayMs=250`, { waitUntil: 'networkidle' });
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await setup.waitFor({ state: 'visible' });
  await setup.locator('[data-testid="setup-local-card"]').getByRole('button', { name: 'Choose local folder' }).click();

  await scanFull.waitFor({ state: 'visible' });
  await scanFull.getByRole('button', { name: 'Cancel scan' }).click();
  await scanFull.waitFor({ state: 'hidden', timeout: 5000 });
  assert.equal(await p.locator('[data-testid="lib-platform-browser"]').count(), 0, 'Cancelled scan does not populate Library platforms');
  ok('Cancel scan aborts full-view scan cleanly without populating Library items');

  // d) Manage sources -> remove source in Settings -> Library -> back to setup -> Connect RomM
  await p.locator('.libv-head').getByRole('button', { name: 'Manage sources' }).click();
  const libProviders = p.locator('[data-testid="library-providers-settings"]');
  await libProviders.waitFor({ state: 'visible' });
  await libProviders.locator('[data-testid="lps-source-row"] button[aria-label^="Remove "]').first().click();
  await libProviders.locator('[data-testid="lps-empty-sources"]').waitFor({ state: 'visible' });
  ok('Settings -> Library removes registered source and displays lps-empty-sources');

  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await setup.waitFor({ state: 'visible' });
  const rommCard = setup.locator('[data-testid="setup-romm-card"]');
  await rommCard.getByRole('button', { name: 'Connect RomM' }).click();
  await rommCard.getByLabel('RomM server URL').fill('http://romm.local:8080');
  await rommCard.getByRole('button', { name: 'Sync RomM library' }).click();

  await platBrowser.waitFor({ state: 'visible', timeout: 5000 });
  await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="nds"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="nds"]').waitFor({ state: 'visible' });
  assert.ok(
    (await p.locator('.cf-grid').innerText()).includes('Pokemon HeartGold Version'),
    'RomM setup transitions into populated Library showing Pokemon HeartGold Version',
  );
  ok('One-time RomM setup syncs and transitions cleanly into populated Library');

  // e) Collapsible rail navigation + localStorage persistence across reload
  await p.locator('[data-testid="nav-rail-toggle"]').click();
  assert.equal(await p.locator('aside#sidebar.collapsed').count(), 1, 'Sidebar acquires collapsed class');
  assert.equal(await p.locator('main.rail-collapsed').count(), 1, 'Main acquires rail-collapsed class');
  assert.equal(await p.evaluate(() => localStorage.getItem('tau.nav.railCollapsed')), '1');

  await p.reload({ waitUntil: 'networkidle' });
  assert.equal(await p.locator('aside#sidebar.collapsed').count(), 1, 'Collapsed sidebar persists across reload');
  assert.equal(await p.locator('main.rail-collapsed').count(), 1, 'Collapsed main layout persists across reload');

  await p.locator('[data-testid="nav-rail-toggle"]').click();
  assert.equal(await p.locator('aside#sidebar.collapsed').count(), 0, 'Sidebar expands back cleanly');
  assert.equal(await p.locator('main.rail-collapsed').count(), 0, 'Main expands back cleanly');
  assert.equal(await p.evaluate(() => localStorage.getItem('tau.nav.railCollapsed')), '0');
  ok('Collapsible rail navigation toggles cleanly and persists tau.nav.railCollapsed across reload');

  assert.deepEqual(errors, [], `No console/page/unmocked errors expected, got: ${errors.join('; ')}`);
  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((err) => {
  console.error(err);
  process.exit(1);
});

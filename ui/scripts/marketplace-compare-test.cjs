// Behaviour checks for Marketplace Compare Mode (CoreCompareModal) and Jotego clean names / game-list search against the dev mock.
// Usage: NODE_PATH="$(npm root -g)" CHROMIUM_PATH="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" node scripts/marketplace-compare-test.cjs
// Starts its own Vite dev server on a free port unless URL=... points at one that is already running.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const net = require('node:net');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { chromium } = require('playwright');

const findBrowser = () => ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium'].find((p) => fs.existsSync(p));
let passed = 0;
const ok = (name) => { passed++; console.log(`ok - ${name}`); };
const freePort = () => new Promise((resolve, reject) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => resolve(port)); }); s.on('error', reject); });
const waitFor = async (url, ms = 60000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { try { const r = await fetch(url); if (r.ok) return; } catch { /* not up yet */ } await new Promise((r) => setTimeout(r, 300)); }
  throw new Error(`dev server did not start at ${url}`);
};

(async () => {
  let server = null;
  let url = process.env.URL;
  if (!url) {
    const port = await freePort();
    server = spawn('npx', ['vite', '--port', String(port), '--strictPort', '--host', '127.0.0.1'], { cwd: path.resolve(__dirname, '..'), stdio: 'ignore' });
    url = `http://127.0.0.1:${port}`;
    await waitFor(url);
  }
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || findBrowser() });
  try {
    const p = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const errors = [];
    p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
    p.on('console', (m) => {
      if (m.type() === 'error') errors.push(`console.error: ${m.text()}`);
      else if (m.text().includes('[dev-mock] unmocked')) errors.push(`console.warn: ${m.text()}`);
    });
    const search = (text) => p.getByRole('searchbox', { name: 'Search cores' }).fill(text);
    const rows = () => p.locator('.mk-card');
    const dialog = () => p.getByRole('dialog');

    await p.goto(url); await p.evaluate(() => localStorage.clear()); await p.goto(url); await p.waitForTimeout(900);
    await p.locator('nav button', { hasText: 'Marketplace' }).first().click();
    await p.locator('.mk-card').first().waitFor();

    // 1. Jotego clean names with the upstream slug beside them.
    const bionic = rows().filter({ hasText: 'Bionic Commando' }).first();
    assert.equal((await bionic.locator('.mk-title').innerText()).trim(), 'Bionic Commando');
    assert.equal((await bionic.locator('.mk-slug').innerText()).trim(), 'jtbiocom');
    const slugs = await p.locator('.mk-slug').allInnerTexts();
    for (const s of ['jtbiocom', 'jtcps1', 'jtkicker']) assert.ok(slugs.includes(s), `slug badge ${s}`);
    assert.equal(await rows().filter({ hasText: 'Game Boy Advance' }).first().locator('.mk-slug').count(), 0);
    ok('Jotego cores show their clean name with the raw slug badge, other cores show none');

    // 2. Searching by slug and by game title.
    await search('jtbiocom'); await p.waitForTimeout(200);
    assert.equal(await rows().count(), 1); assert.match(await rows().first().innerText(), /Bionic Commando/);
    await search('Final Fight'); await p.waitForTimeout(200);
    assert.equal(await rows().count(), 1);
    assert.match(await rows().first().locator('.mk-title').innerText(), /Capcom CPS1/);
    assert.match(await rows().first().getByTestId('mk-includes').innerText(), /^Includes: Final Fight$/);
    await search('capcom'); await p.waitForTimeout(200);
    assert.equal(await p.getByTestId('mk-includes').count(), 0);
    ok('a slug or a game title finds the core, and a game match says "Includes: Final Fight" (no hint when the name matched)');

    // 3a. Compare tray from the cards.
    await search(''); await p.waitForTimeout(200);
    await rows().filter({ hasText: 'GBA (mincer_ray)' }).getByRole('button', { name: /to the comparison/ }).click();
    assert.equal(await p.getByTestId('mk-tray').count(), 1);
    assert.equal(await p.getByTestId('mk-tray').getByRole('button', { name: /^Compare \(1\)$/ }).isDisabled(), true);
    await rows().filter({ hasText: 'GBA (BitBird)' }).getByRole('button', { name: /to the comparison/ }).click();
    const tray = p.getByTestId('mk-tray');
    assert.equal(await tray.getByRole('button', { name: 'Compare (2)' }).isEnabled(), true);
    await tray.getByRole('button', { name: /Remove GBA \(BitBird\)/ }).click();
    assert.equal(await tray.getByRole('button', { name: 'Compare (1)' }).isDisabled(), true);
    await tray.getByRole('button', { name: 'Clear' }).click();
    assert.equal(await p.getByTestId('mk-tray').count(), 0);
    ok('the compare tray queues cores, enables Compare at 2, removes a core and clears');

    // 3b. Toolbar entry point when a search narrows to one platform.
    await search('gba'); await p.waitForTimeout(250);
    assert.equal(await rows().count(), 4);
    const toolbar = p.getByTestId('mk-compare-toolbar');
    assert.match(await toolbar.innerText(), /4 Game Boy Advance cores shown/);
    await toolbar.getByRole('button', { name: 'Compare Game Boy Advance cores' }).click();
    const modal = dialog();
    await modal.getByRole('heading', { name: 'Compare cores' }).waitFor();
    await modal.getByTestId('cmp-table').waitFor();
    assert.match(await modal.innerText(), /4 Game Boy Advance cores/);
    assert.equal(await modal.locator('thead th.cmp-col').count(), 4);
    ok('the toolbar offers "Compare Game Boy Advance cores" and opens the comparison');

    // Column headers: author, version, provenance, per-column install.
    const colText = await modal.locator('thead').innerText();
    assert.match(colText, /Spiritualized/); assert.match(colText, /1\.2\.0/); assert.match(colText, /Read from release v1\.2\.0/); assert.match(colText, /Catalog data only/);
    assert.equal(await modal.locator('thead').getByRole('button', { name: /^Install / }).count(), 4);
    ok('each column names the core, author, version, where its facts came from, and has an Install button');

    // Differences first.
    for (const id of ['bios', 'rtc', 'display_modes', 'menu_features', 'last_release']) assert.equal(await modal.getByTestId(`cmp-row-${id}`).count(), 1, `${id} differs`);
    for (const id of ['dock', 'save_states', 'link_port', 'sleep']) assert.equal(await modal.getByTestId(`cmp-row-${id}`).count(), 0, `${id} is hidden`);
    const same = await modal.getByTestId('cmp-same').innerText();
    assert.match(same, /^Same in all:/); for (const l of ['Analogue Dock', 'Link port', 'Save states', 'Sleep']) assert.ok(same.includes(l), `Same in all lists ${l}`);
    assert.match(await modal.getByTestId('cmp-row-bios').innerText(), /Optional: gba_bios\.bin[\s\S]*data\.json/);
    assert.match(await modal.getByTestId('cmp-row-menu_features').innerText(), /Fast Forward, Turbo A\/B/);
    assert.match(await modal.getByTestId('cmp-row-display_modes').innerText(), /8 display modes[\s\S]*video\.json/);
    assert.ok((await modal.getByTestId('cmp-row-bios').locator('td').first().getAttribute('title')).startsWith('Source: '));
    ok('only differing rows show by default, identical ones sit in a "Same in all" bar, every value carries its source');

    // README quotes, separate from facts.
    const quotes = modal.getByTestId('cmp-quotes');
    assert.match(await quotes.innerText(), /Release Notes & README Quotes/i);
    assert.match(await quotes.innerText(), /README @ v1\.2\.0/); assert.match(await quotes.innerText(), /“A GBA BIOS is optional/);
    assert.equal(await modal.getByTestId('cmp-table').getByText('A GBA BIOS is optional').count(), 0);
    ok('README excerpts are shown as quotes with their release tag, apart from the table');

    // Toggle all rows.
    await modal.getByRole('button', { name: 'Show all rows' }).click();
    for (const id of ['dock', 'save_states', 'link_port', 'sleep']) assert.equal(await modal.getByTestId(`cmp-row-${id}`).count(), 1, `${id} shown`);
    assert.equal(await modal.getByTestId('cmp-same').count(), 0);
    await modal.getByRole('button', { name: 'Differences only' }).click();
    assert.equal(await modal.getByTestId('cmp-row-dock').count(), 0);
    ok('Show all rows / Differences only toggles the identical rows');

    // Summarize on demand only.
    assert.equal(await modal.getByTestId('cmp-summary').count(), 0);
    await modal.getByRole('button', { name: /Summarize with Bit/ }).click();
    const card = modal.getByTestId('cmp-summary');
    await card.waitFor();
    assert.equal(await card.locator('li').count(), 3);
    assert.match(await card.innerText(), /Built-in summary/); assert.match(await card.innerText(), /Most recent: Game Boy Advance/);
    ok('Summarize with Bit runs only on click and shows a three-point summary with its provider');

    // Refresh keeps working and clears the summary.
    await modal.getByRole('button', { name: 'Refresh' }).click(); await modal.getByTestId('cmp-table').waitFor();
    assert.equal(await modal.getByTestId('cmp-summary').count(), 0);
    ok('Refresh reloads the facts');

    // Install from a column opens that core's page.
    await modal.locator('thead').getByRole('button', { name: 'Install GBA (K3V)' }).click(); await p.waitForTimeout(500);
    assert.equal(await modal.getByTestId('cmp-table').count(), 0);
    assert.match(await dialog().locator('#mk-title').innerText(), /GBA \(K3V\)/);
    assert.match(await dialog().innerText(), /Install K3V\.GBA/);
    await p.keyboard.press('Escape'); await p.waitForTimeout(250);
    ok('a column Install button closes the comparison and starts the install review of that core');

    // Error state with retry.
    await search('gba'); await p.waitForTimeout(250);
    await p.evaluate(() => { globalThis.__compare = 'fail'; });
    await p.getByTestId('mk-compare-toolbar').getByRole('button', { name: /Compare Game Boy Advance cores/ }).click();
    await p.getByTestId('cmp-error').waitFor();
    assert.match(await p.getByTestId('cmp-error').innerText(), /could not be loaded[\s\S]*Could not download/);
    await p.evaluate(() => { globalThis.__compare = ''; });
    await p.getByTestId('cmp-error').getByRole('button', { name: 'Try again' }).click(); await p.getByTestId('cmp-table').waitFor();
    await p.keyboard.press('Escape'); await p.waitForTimeout(250);
    assert.equal(await dialog().count(), 0);
    ok('a failed comparison says so and Try again recovers; Escape closes the comparison');

    // 3c. Drawer entry point.
    await search('Spiritualized'); await p.waitForTimeout(250);
    await rows().filter({ hasText: 'Game Boy Advance' }).locator('.mk-open').click(); await p.waitForTimeout(500);
    assert.equal(await p.locator('.mk-slug').count() >= 0, true);
    const cta = dialog().getByTestId('mk-compare-cta');
    await cta.waitFor();
    await cta.getByRole('button', { name: 'Compare all 4 Game Boy Advance cores' }).click();
    await p.getByTestId('cmp-table').waitFor();
    assert.equal(await p.locator('thead th.cmp-col').count(), 4);
    assert.equal(await p.locator('.mk-sheet').count(), 0);
    ok('an open core\'s page offers "Compare all 4 Game Boy Advance cores" and opens them side by side');
    await p.keyboard.press('Escape'); await p.waitForTimeout(250);

    // Jotego detail shows slug and has no comparison (no platform mates).
    await search('jtcps1'); await p.waitForTimeout(250);
    await rows().first().locator('.mk-open').click(); await p.waitForTimeout(500);
    assert.equal((await dialog().getByTestId('mk-slug').innerText()).trim(), 'jtcps1');
    assert.equal(await dialog().getByTestId('mk-compare-cta').count(), 0);
    ok('the detail header shows the slug; a core with no platform mates has no compare offer');
    await p.keyboard.press('Escape');

    // 4. Bit Assistant core comparison flow.
    await p.getByRole('button', { name: 'Bit Assistant' }).click();
    const bitRegion = p.getByRole('region', { name: 'Bit Assistant' });
    await bitRegion.waitFor();
    await bitRegion.locator('input[type="text"]').fill('what\u2019s the best GBA core to play all my cool GBA games');
    await bitRegion.getByRole('button', { name: 'Ask' }).click();
    await bitRegion.getByRole('region', { name: 'Core comparison prompt' }).waitFor();
    assert.equal(await bitRegion.getByText(/couldn't find any indexed ROMs/i).count(), 0);
    await bitRegion.getByRole('button', { name: 'Compare 4 cores side-by-side' }).click();
    await dialog().getByTestId('cmp-table').waitFor();
    assert.equal(await dialog().locator('thead th.cmp-col').count(), 4);
    ok('Bit routes best-core questions to Core Comparison and opens CoreCompareModal');
    await dialog().getByRole('button', { name: 'Close comparison' }).click(); await p.waitForTimeout(200);
    await bitRegion.getByRole('button', { name: 'Close Bit' }).click();

    assert.deepEqual(errors, [], `page errors:\n${errors.join('\n')}`);
    ok('no console errors or uncaught page errors');
    console.log(`${passed} checks passed`);
  } finally {
    await browser.close();
    if (server) server.kill('SIGTERM');
  }
})().catch((e) => { console.error(e); process.exit(1); });

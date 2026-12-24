// Verifies that different hardware systems (e.g. Game Bub) share the single unified CoresView driven by CoreCapabilities.
// Usage: UI=http://localhost:5173 NODE_PATH=$(npm root -g) node ui/scripts/unified-core-test.cjs
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const url = process.env.UI || process.env.URL || 'http://localhost:5173';
let passed = 0;
const ok = (name) => { passed++; console.log(`ok - ${name}`); };

(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.text().startsWith('[dev-mock] unmocked') && errors.push(m.text()));

  await p.addInitScript(() => {
    window.__device = 'game_bub';
  });

  await p.goto(url);
  await p.waitForTimeout(900);

  // 1. A Game Bub core is reached the same way as a Pocket core and opens in the unified CoresView
  await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
  await p.locator('.ov-card', { hasText: 'Game Bub' }).click();
  await p.waitForTimeout(600);

  assert.match(await p.locator('.cp-head-card h1').innerText(), /^SNES$/);
  assert.match(await p.locator('.cp-head-card .cp-creator-name').innerText(), /elipsitz/);
  assert.match(await p.locator('.cp-head-card .cp-tags').innerText(), /Game Bub/);
  ok('unified header shows core name, creator, and Game Bub platform tag');

  // 2. Tabs adapt to CoreCapabilities (Screenshots hidden, Saves counter rendered)
  const tabs = (await p.getByRole('tab').allInnerTexts()).map((t) => t.replace(/\s+/g, ' ').trim());
  assert.deepEqual(tabs.map((t) => t.replace(/\s*\d+$/, '')), ['Files', 'Saves', 'Settings', 'Core']);
  assert.match(await p.getByRole('tab', { name: /^Saves/ }).innerText(), /Saves\s*1/);
  ok('tabs adapt cleanly to CoreCapabilities (Screenshots omitted, Saves shows counter)');

  // 3. Files tab shows ROM, icon-only ViewToggle, Add files…, and Pin folder… under ⋯ overflow menu
  const panel = () => p.getByRole('tabpanel');
  assert.equal(await panel().getByText(/^On this card$/i).count(), 0);
  assert.match(await panel().innerText(), /Super Metroid\.sfc/);
  const toggle = panel().getByRole('group', { name: 'View mode' });
  assert.equal(await toggle.locator('svg').count(), 2);
  await panel().getByRole('button', { name: /More options/ }).first().click();
  await p.waitForTimeout(120);
  assert.equal(await p.getByRole('menuitem', { name: 'Pin folder…' }).count(), 1);
  assert.equal(await p.getByRole('menuitem', { name: 'Select files' }).count(), 1);
  assert.equal(await p.getByRole('menuitem', { name: 'Add folder…' }).count(), 0);
  await p.keyboard.press('Escape');
  ok('Files tab shares icon toggle and tailors overflow menu to user_chosen_dir');

  // 4. Clicking ROM opens the shared GameView
  await panel().locator('.cf-row', { hasText: 'Super Metroid' }).locator('.cf-row-main').click();
  await p.waitForTimeout(350);
  assert.match(await p.locator('.gv-title').innerText(), /Super Metroid/);
  await p.locator('.gv').getByRole('button', { name: /Back to Files/ }).click();
  await p.waitForTimeout(250);
  ok('GameView opens cleanly from unified Game Bub Files tab');

  // 5. Settings tab hides Pocket visibility/Saved settings and shows Declared settings
  await p.getByRole('tab', { name: 'Settings' }).click();
  await p.waitForTimeout(250);
  const st = await panel().innerText();
  assert.ok(!/Pocket visibility/i.test(st), 'Expected Pocket visibility to stay hidden');
  assert.ok(!/Saved settings/i.test(st), 'Expected Saved settings to stay hidden');
  assert.match(st, /Declared settings[\s\S]*Video Aspect[\s\S]*Audio Boost/i);
  ok('Settings tab gates sections strictly by CoreCapabilities');

  // 6. Core tab renders hardware targets (bitstreams), cartridge slot, and Remove core without Pocket-only chips
  await p.getByRole('tab', { name: 'Core' }).click();
  await p.waitForTimeout(300);
  const coreText = await panel().innerText();
  assert.match(coreText, /Hardware targets[\s\S]*Game Bub rev4[\s\S]*snes-rev4\.bit[\s\S]*Ready/i);
  assert.match(coreText, /Cartridge slot[\s\S]*Mode: auto · selectable/i);
  assert.ok(!/Dock:|Link port:|Sleep:/i.test(coreText), 'Expected Pocket-only chips hidden');
  assert.equal(await panel().getByRole('button', { name: /Remove core/ }).count(), 1);
  ok('Core tab renders Game Bub hardware targets, extra facts, and removal plan inside shared layout');

  assert.deepEqual(errors, [], errors.join(' | '));
  ok('no page errors and no unmocked commands');
  console.log(`\n${passed} checks passed`);
  await b.close();
})().catch((e) => {
  console.error('\nFAILED:', e.message);
  process.exit(1);
});

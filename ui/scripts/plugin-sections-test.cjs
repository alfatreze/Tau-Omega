// Plugin sections (D-034): where each one shows, the main-menu page, the collapsed rail, no card, several cores, and the
// move from the earlier music setting.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/plugin-sections-test.cjs
const assert = require('node:assert/strict');
const { chromium } = require('playwright');
const { openCoreTab } = require('./core-nav.cjs');

const url = process.env.URL || 'http://localhost:5173';
let passed = 0;
const ok = (n) => { passed++; console.log(`ok - ${n}`); };

(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.text().startsWith('[dev-mock] unmocked') && errors.push(m.text()));

  const fresh = async (query = '', stored = {}) => {
    await p.goto(url + query);
    await p.evaluate((s) => { localStorage.clear(); for (const [k, v] of Object.entries(s)) localStorage.setItem(k, JSON.stringify(v)); }, stored);
    await p.goto(url + query);
    await p.waitForTimeout(800);
  };
  const entry = () => p.getByTestId('nav-section-music');
  const section = () => p.getByTestId('plugin-section');
  const tabs = async (name) => (await p.getByRole('tablist', { name }).getByRole('tab').allInnerTexts()).map((t) => t.trim());
  const openPluginSettings = async () => {
    const more = p.locator('#sidebar nav button.nav-group', { hasText: /Tools & settings/ });
    if ((await more.getAttribute('aria-expanded')) !== 'true') await more.click();
    await p.locator('#more-tools button', { hasText: 'Settings' }).click();
    await p.getByRole('tab', { name: 'Plugins' }).click();
    await p.waitForTimeout(200);
  };
  const place = async (value) => { await openPluginSettings(); await p.getByLabel('Where Tau Music shows').selectOption(value); await p.waitForTimeout(200); };
  const musicTabs = ['Music', 'Favorites', 'Playlists', 'Meter Lab', 'Halcyon EQ', 'Appearance'];

  await fresh();
  assert.equal(await entry().count(), 0); ok('by default nothing new is in the main menu');
  assert.equal(await p.evaluate(() => localStorage.getItem('tau.plugins')), null); ok('nothing is stored until the user chooses');

  await place('main_menu');
  assert.equal(await entry().count(), 1);
  await entry().click(); await p.waitForTimeout(600);
  assert.deepEqual(await tabs('Music sections'), musicTabs); ok('the Music entry opens a page with the five Tau views');
  const target = p.getByLabel('Target core');
  assert.ok((await target.locator('option').count()) > 1); ok('the Library on that page lets you change the core');
  await p.getByRole('tablist', { name: 'Music sections' }).getByRole('tab', { name: 'Playlists' }).click(); await p.waitForTimeout(500);
  assert.equal(await section().getByRole('tabpanel', { name: 'Playlists' }).count(), 1); ok('the other views open on the same page');

  await openCoreTab(p, 'Files'); await p.waitForTimeout(300);
  const coreTabs = await tabs('Core sections');
  for (const t of musicTabs) assert.ok(!coreTabs.includes(t), `${t} left the core page`);
  ok('in the main menu only, the core page no longer shows them');

  await place('both');
  await openCoreTab(p, 'Music');
  assert.equal(await entry().count(), 1); ok('"both" shows them in the two places');

  await p.getByTestId('nav-rail-toggle').click(); await p.waitForTimeout(200);
  await entry().click(); await p.waitForTimeout(500);
  assert.equal(await section().count(), 1); assert.equal(await entry().getAttribute('title'), 'Music'); ok('the entry works in the collapsed rail');
  await p.getByTestId('nav-rail-toggle').click();

  await p.reload(); await p.waitForTimeout(800);
  assert.equal(await entry().count(), 1); ok('the choice is kept after a restart');
  await openPluginSettings(); await p.getByLabel('Tau support').selectOption('off'); await p.waitForTimeout(200);
  assert.equal(await entry().count(), 0); ok('turning the plugin off removes its entry');

  await fresh('?card_cores=none', { 'tau.plugins': { tau: { placement: { music: 'main_menu' } } } });
  await entry().click(); await p.waitForTimeout(400);
  assert.match(await section().innerText(), /No core on this card uses this|Open a card/); ok('with no matching core the page says what is needed');
  await section().getByRole('button', { name: 'Go to Card' }).click(); await p.waitForTimeout(200);
  assert.equal(await section().count(), 0); ok('and leads to the Card page');

  await fresh('', { 'tau.musicFlags': { tauAlpha: 'off', harpmudd: 'auto' } });
  assert.deepEqual(await p.evaluate(() => JSON.parse(localStorage.getItem('tau.plugins'))), { tau: { activation: 'off' } });
  await openPluginSettings();
  assert.equal(await p.getByLabel('Tau support').inputValue(), 'off'); ok('the earlier music setting carries over');

  assert.deepEqual(errors, []); ok('no page errors');
  console.log(`${passed} checks passed`);
  await b.close();
})().catch((e) => { console.error('FAILED:', e.message); process.exit(1); });

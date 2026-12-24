// First run and plain language: the start guide, the offer to put Music in the main menu, Help, and no developer words or cut-off controls on the main screens.
const assert = require('node:assert/strict');
const { chromium } = require('playwright');
const { openCoreTab } = require('./core-nav.cjs');
const URL_ = process.env.UI || process.env.URL || 'http://localhost:5173';
let passed = 0; const ok = (n) => { passed++; console.log(`ok - ${n}`); };
const JARGON = /quarantine|enrich|headerless|1G1R|offline intent|reconcil|Layer-2|raw slug|SQLite|keychain|\bvault\b|\bslug\b|sidecar|read-only inspection|canonical|software stack/i;
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const errors = [];
  const open = async (query, before) => {
    const p = await b.newPage({ viewport: { width: 1120, height: 760 } }); p.setDefaultTimeout(8000);
    p.on('pageerror', (e) => errors.push(e.message));
    p.on('console', (m) => { if (m.type() === 'error' || m.text().includes('[dev-mock] unmocked')) errors.push(m.text()); });
    if (before) await p.addInitScript(before);
    await p.goto(`${URL_}/${query}`); await p.locator('#cards').waitFor(); await p.waitForTimeout(900); return p;
  };
  const nav = (p, name) => p.locator('#sidebar nav button', { hasText: name }).first().click();
  const plain = async (p, where) => { const m = (await p.locator('.content').innerText()).match(JARGON); assert.equal(m && m[0], null, `${where} says "${m && m[0]}"`); };
  const fits = async (p, where) => {
    const cut = await p.evaluate(() => [...document.querySelectorAll('.content select, .content input:not([type=checkbox]):not([type=radio]), .content button')].filter((e) => {
      const r = e.getBoundingClientRect(); if (!r.width || !r.height) return false;
      return r.right > innerWidth + 1 || (e.tagName === 'SELECT' && e.clientHeight - parseFloat(getComputedStyle(e).paddingTop) * 2 < parseFloat(getComputedStyle(e).fontSize) * 1.15);
    }).map((e) => e.getAttribute('aria-label') || e.textContent.trim().slice(0, 40)));
    assert.deepEqual(cut, [], `${where}: cut off`);
  };

  // A first run: a card without music, and no library yet.
  let p = await open('?emptyLibrary=1&card_cores=spectrum');
  const guide = p.getByTestId('start-guide');
  await guide.waitFor();
  assert.match(await guide.innerText(), /Open your card\s*Done[\s\S]*Install a core\s*Done[\s\S]*Add your games/); ok('the guide ticks off what is done and names what is next');
  await guide.getByRole('button', { name: 'Add games' }).click();
  await p.getByRole('heading', { name: 'Set up your Library' }).waitFor(); ok('its button opens the place to do it');
  const [eyebrow, title] = await Promise.all(['.libv-setup-head .eyebrow', '.libv-setup-head h1'].map((s) => p.locator(s).boundingBox()));
  assert.ok(Math.abs(eyebrow.x - title.x) < 2 && title.y > eyebrow.y); ok('the first-time heading reads top to bottom');
  await plain(p, 'Library setup');
  await nav(p, 'Card'); await guide.getByRole('button', { name: 'Hide this guide' }).click();
  await p.reload(); await p.waitForTimeout(900); assert.equal(await guide.count(), 0); ok('hidden stays hidden');
  await p.close();

  // Someone who already has a card, cores and games never sees it.
  p = await open(''); assert.equal(await p.getByTestId('start-guide').count(), 0); ok('no guide when everything is set up');
  const offer = p.getByRole('group', { name: 'Music in the main menu' });
  assert.equal(await p.locator('[data-testid="nav-section-music"]').count(), 0);
  await plain(p, 'Card'); await fits(p, 'Card');
  await offer.getByRole('button', { name: 'Add it to the menu' }).click();
  await p.getByTestId('nav-section-music').waitFor(); assert.equal(await offer.count(), 0); ok('Music goes to the main menu on request');
  const q = await b.newContext({ viewport: { width: 1120, height: 760 } }).then((c) => c.newPage()); await q.goto(`${URL_}/`); await q.waitForTimeout(1200);
  const again = q.getByRole('group', { name: 'Music in the main menu' });
  await again.getByRole('button', { name: 'Leave it' }).click(); await q.reload(); await q.waitForTimeout(1200);
  assert.equal(await again.count(), 0); assert.equal(await q.locator('[data-testid="nav-section-music"]').count(), 0); ok('a no is remembered and changes nothing'); await q.close();

  await nav(p, 'Library'); await p.waitForTimeout(700); await plain(p, 'Library'); await fits(p, 'Library');
  for (const tab of ['Collections', 'Files & Imports']) { await p.getByRole('tab', { name: new RegExp(tab) }).click(); await p.waitForTimeout(400); await plain(p, tab); }
  assert.equal(await p.getByRole('region', { name: 'Spotlight on this card' }).count(), 0);
  await nav(p, 'Help'); await p.getByRole('button', { name: 'Using Tau Omega' }).click();
  const help = await p.locator('.help-page').innerText();
  for (const topic of ['Add your games', 'Patch a game', 'Make a collection', 'Other handhelds', 'Bit, the assistant', 'If something goes wrong']) assert.ok(help.includes(topic), topic);
  await plain(p, 'Help'); ok('Help answers the common tasks');
  await nav(p, 'Tools & settings'); await p.getByRole('button', { name: 'Settings', exact: true }).click();
  for (const tab of ['General', 'Library', 'Bit']) { await p.getByRole('tab', { name: new RegExp(`^${tab}`) }).click(); await p.waitForTimeout(400); await plain(p, `Settings, ${tab}`); await fits(p, `Settings, ${tab}`); }
  ok('the main screens use plain words, and no control is cut off');
  await openCoreTab(p, 'Music'); await p.waitForTimeout(1200); await fits(p, 'Music');
  const sort = await p.getByLabel('Sort albums on the Pocket').boundingBox(); assert.ok(sort.x + sort.width <= 1120); ok('the music sort menu fits the default window');
  assert.deepEqual(errors, []); ok('no page errors');
  await b.close(); console.log(`\n${passed} checks passed`);
})().catch((e) => { console.error(`\nFAILED: ${e.message}`); process.exit(1); });

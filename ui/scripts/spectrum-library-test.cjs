// The SpectrumDeck games screen (D-038): on the core page and as a main-menu entry, its states, and that it only reads.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/spectrum-library-test.cjs
const assert = require('node:assert/strict');
const { chromium } = require('playwright');

const url = process.env.URL || 'http://localhost:5173';
let passed = 0;
const ok = (n) => { passed++; console.log(`ok - ${n}`); };

(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.text().startsWith('[dev-mock] unmocked') && errors.push(m.text()));

  const fresh = async (stored = {}, state = '') => {
    await p.goto(url + '?card_cores=spectrum');
    await p.evaluate((s) => { localStorage.clear(); for (const [k, v] of Object.entries(s)) localStorage.setItem(k, JSON.stringify(v)); }, stored);
    await p.goto(url + '?card_cores=spectrum');
    await p.evaluate((s) => { window.__spectrum = s; }, state);
    await p.waitForTimeout(800);
  };
  const openCore = async () => {
    await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
    await p.locator('.ov-card').filter({ has: p.getByText('SpectrumDeck', { exact: true }) }).first().click();
    await p.waitForTimeout(700);
  };
  const view = () => p.getByTestId('spectrum-library');
  const text = async () => (await view().innerText()).replace(/\s+/g, ' ');

  await fresh();
  await openCore();
  assert.equal(await p.getByRole('tab', { name: 'Games', exact: true }).count(), 1);
  assert.match(await text(), /2 games/); ok('the SpectrumDeck core page opens on its games');
  assert.match(await text(), /This card.s library has 3 games\. 2 games on it are not in your library\./); ok('it says what the card already holds');
  assert.match(await text(), /1 file could not be read/); ok('files it could not read are counted');
  assert.match(await text(), /Atic Atac.*Copy only/); ok('a game the core cannot start is marked');

  await view().getByRole('button', { name: /Manic Miner/ }).click();
  const files = view().getByRole('list', { name: 'Files of Manic Miner' });
  assert.equal(await files.getByRole('listitem').count(), 2);
  assert.match((await files.getByRole('listitem').first().innerText()).replace(/\s+/g, ' '), /TZX.*Preferred.*Starts from library.*On card/);
  assert.match(await files.getByRole('listitem').nth(1).innerText(), /Missing/); ok('a game opens to its files, the preferred one first, a missing one marked');

  await view().getByRole('searchbox', { name: 'Search Spectrum games' }).fill('atic');
  assert.equal(await view().getByRole('list', { name: 'Spectrum games' }).getByRole('button').count(), 1); ok('search narrows the list');
  assert.equal(await view().getByRole('button', { name: /send|sync|write|delete|remove/i }).count(), 0); ok('nothing on the screen writes to the card');

  await fresh({}, 'unreadable');
  await openCore();
  assert.match(await view().getByRole('alert').innerText(), /cannot read the library on this card/); ok('an unreadable card library is reported and left alone');

  await fresh({}, 'empty');
  await openCore();
  assert.match(await text(), /No Spectrum games yet/); ok('an empty library says how to fill it');

  await fresh({ 'tau.plugins': { spectrumdeck: { placement: { spectrum: 'main_menu' } } } });
  await p.getByTestId('nav-section-spectrum').click();
  await p.waitForTimeout(600);
  assert.match(await text(), /2 games/); ok('placed in the main menu, it has its own page');

  assert.deepEqual(errors, []);
  console.log(`${passed} checks passed`);
  await b.close();
})().catch((e) => { console.error(e); process.exit(1); });

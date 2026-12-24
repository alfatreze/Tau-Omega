// The SpectrumDeck games screen (D-038): on the core page and as a main-menu entry, its states, and sending after a review.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/spectrum-library-test.cjs
const assert = require('node:assert/strict');
const { chromium } = require('playwright');
const { openGame } = require('./lib-nav.cjs');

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
  const view = () => p.getByTestId('plugin-library');
  const text = async () => (await view().innerText()).replace(/\s+/g, ' ');

  await fresh();
  await openCore();
  assert.equal(await p.getByRole('tab', { name: 'Games', exact: true }).count(), 1);
  assert.match(await text(), /2 games/); ok('the SpectrumDeck core page opens on its games');
  assert.match(await text(), /This card.s library has 3 games\. 2 games on it are not in your library\./); ok('it says what the card already holds');
  assert.match(await text(), /1 file could not be read/); ok('files it could not read are counted');
  assert.match(await text(), /Atic Atac.*Copy only/); ok('a game the core cannot start is marked');
  assert.equal(await view().locator('.spec-cover img').count(), 1);
  assert.equal(await view().locator('.spec-cover img').getAttribute('title'), 'The cover on this card'); ok('games show their cover, and say where it is from');

  await view().getByRole('button', { name: /Manic Miner/ }).click();
  const files = view().getByRole('list', { name: 'Files of Manic Miner' });
  assert.equal(await files.getByRole('listitem').count(), 3);
  assert.match((await files.getByRole('listitem').first().innerText()).replace(/\s+/g, ' '), /TZX.*Preferred.*Starts from library.*On card/);
  assert.match(await files.getByRole('listitem').nth(1).innerText(), /Missing/); ok('a game opens to its files, the preferred one first, a missing one marked');

  assert.match((await files.getByRole('listitem').nth(2).innerText()).replace(/\s+/g, ' '), /Converted from PZX.*Converted.*Untested/);
  assert.match(await text(), /1 file could not be converted.*Broken\.csw/); ok('converted files are marked and failures listed');
  await view().getByRole('button', { name: 'Send Converted from PZX of Manic Miner' }).click(); await p.waitForTimeout(500);
  assert.match(await files.getByRole('listitem').first().innerText(), /Converted from PZX/);
  await view().getByRole('button', { name: 'Let Omega choose' }).click(); await p.waitForTimeout(500);
  assert.match(await files.getByRole('listitem').first().innerText(), /1983/);
  assert.equal(await view().getByRole('button', { name: 'Let Omega choose' }).count(), 0); ok('the file to send can be chosen and handed back');

  await view().getByRole('searchbox', { name: 'Search Spectrum games' }).fill('atic');
  assert.equal(await view().getByRole('list', { name: 'Spectrum games' }).getByRole('button').count(), 1); ok('search narrows the list');
  const sentArgs = () => p.evaluate(() => window.__spectrumSent ?? null);
  const dialog = () => p.getByRole('dialog', { name: 'Send games to this card' });
  const sendButton = () => dialog().getByRole('button', { name: 'Send to card' });
  await view().getByRole('button', { name: 'Review send\u2026' }).click(); await p.waitForTimeout(400);
  assert.match((await dialog().innerText()).replace(/\s+/g, ' '), /1 new game, 1 updated.*2 files to copy.*2 new covers.*Games already on the card stay/);
  assert.match(await dialog().innerText(), /copy only/);
  assert.equal(await sentArgs(), null); ok('sending starts with a review that writes nothing');
  await dialog().getByRole('switch', { name: 'Add cover pictures' }).click(); await p.waitForTimeout(400);
  assert.match(await dialog().innerText(), /0 new covers/);
  await p.evaluate(() => { window.__spectrumStale = true; });
  await sendButton().click(); await p.waitForTimeout(500);
  assert.match(await dialog().getByRole('alert').innerText(), /Review it again/);
  assert.equal(await sentArgs(), null); ok('a plan that went stale is refused and reviewed again');
  await sendButton().click(); await p.waitForTimeout(500);
  assert.equal((await sentArgs()).confirmation, 'plan-false-false');
  assert.equal(await p.getByRole('dialog').count(), 0); ok('confirming sends the reviewed plan');

  await fresh({}, 'unreadable');
  await openCore();
  assert.match(await view().getByRole('alert').innerText(), /cannot read the library on this card/); ok('an unreadable card library is reported and left alone');
  await view().getByRole('button', { name: 'Review send\u2026' }).click(); await p.waitForTimeout(400);
  const blockedDialog = p.getByRole('dialog', { name: 'Send games to this card' });
  assert.equal(await blockedDialog.getByRole('button', { name: 'Send to card' }).isDisabled(), true);
  await blockedDialog.getByRole('switch', { name: 'Replace the unreadable library' }).click(); await p.waitForTimeout(400);
  assert.equal(await blockedDialog.getByRole('button', { name: 'Send to card' }).isDisabled(), false); ok('replacing it takes a separate choice');

  await fresh({}, 'empty');
  await openCore();
  assert.match(await text(), /No Spectrum games yet/); ok('an empty library says how to fill it');

  await fresh();
  const more = p.locator('#sidebar nav button.nav-group', { hasText: /Tools & settings/ });
  if ((await more.getAttribute('aria-expanded')) !== 'true') await more.click();
  await p.locator('#more-tools button', { hasText: 'Settings' }).click();
  await p.getByRole('tab', { name: 'Plugins' }).click(); await p.waitForTimeout(300);
  const pzx = p.getByRole('switch', { name: 'Convert PZX to TZX' });
  assert.equal(await pzx.getAttribute('aria-checked'), 'true');
  await pzx.click(); await p.waitForTimeout(200);
  assert.deepEqual(await p.evaluate(() => JSON.parse(localStorage.getItem('tau.plugins')).spectrumdeck.conversions), { auto: true, converters: { 'pzx-tzx': false } });
  await p.getByRole('switch', { name: 'SpectrumDeck: convert when adding files' }).click(); await p.waitForTimeout(200);
  assert.equal(await pzx.isDisabled(), true); ok('conversions are chosen in Settings');

  const zx = p.getByRole('switch', { name: 'Look up games with ZXInfo' });
  assert.equal(await zx.getAttribute('aria-checked'), 'false');
  assert.match(await p.locator('body').innerText(), /fingerprint of each Spectrum file is sent to api\.zxinfo\.dk/);
  await zx.click(); await p.waitForTimeout(200);
  assert.deepEqual(await p.evaluate(() => JSON.parse(localStorage.getItem('tau.plugins')).spectrumdeck.providers), ['zxinfo']); ok('lookups are off until turned on, with what is sent spelled out');

  await fresh();
  await openCore();
  assert.equal(await view().getByRole('button', { name: 'Look up details' }).count(), 0); ok('with no service on, nothing offers to look up');
  const on = { 'tau.plugins': { spectrumdeck: { providers: ['zxinfo'] } } };
  await fresh(on, 'offline');
  await openCore();
  await view().getByRole('button', { name: 'Look up details' }).click(); await p.waitForTimeout(600);
  assert.match(await text(), /Could not reach the service/); ok('a failed lookup says why');
  await fresh(on);
  await openCore();
  await view().getByRole('button', { name: 'Look up details' }).click(); await p.waitForTimeout(600);
  assert.match(await text(), /Asked about 2 files and recognised 1\./);
  assert.match(await text(), /Atic Atac 1983, Ultimate, Arcade/);
  assert.match(await text(), /using the ZXDB database \(ODbL\)/); ok('what was found is shown and credited');

  await fresh();
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await openGame(p, 'zxspectrum', 'Jet Pac');
  await p.locator('.hero-actions').getByRole('button', { name: 'Send to card / core\u2026' }).click();
  const librarySend = p.getByTestId('library-send-modal');
  await librarySend.getByTestId('lsm-through-list').waitFor({ state: 'visible' });
  assert.equal(await p.getByRole('button', { name: 'Send to card now' }).count(), 0);
  await p.getByRole('button', { name: /Review send to SpectrumDeck/ }).click(); await p.waitForTimeout(500);
  assert.match((await dialog().innerText()).replace(/\s+/g, ' '), /1 new game, 1 updated/); ok('sending a Spectrum game from the Library goes through the core\u2019s own list');
  await sendButton().click(); await p.waitForTimeout(600);
  assert.equal(await p.getByRole('dialog').count(), 0);
  assert.match(await p.locator('.libv-notice[role="status"]').first().innerText(), /SpectrumDeck.s games were sent/); ok('the Library says the games were sent');

  await fresh({ 'tau.plugins': { spectrumdeck: { placement: { spectrum: 'main_menu' } } } });
  await p.getByTestId('nav-section-spectrum').click();
  await p.waitForTimeout(600);
  assert.match(await text(), /2 games/); ok('placed in the main menu, it has its own page');

  await view().getByRole('button', { name: /Manic Miner/ }).click();
  await view().getByRole('button', { name: 'Edit controls for Manic Miner' }).click();
  const ctlModal = p.getByRole('dialog', { name: /Controls — Manic Miner/ });
  await ctlModal.waitFor({ state: 'visible' });
  await ctlModal.getByRole('button', { name: 'QAOP+Spc', exact: true }).click();
  await ctlModal.getByRole('button', { name: 'Add 2nd scheme' }).click();
  await ctlModal.getByRole('tab', { name: /Start Macro/ }).click();
  await ctlModal.getByRole('button', { name: 'Add step' }).click();
  await ctlModal.getByRole('tab', { name: /Quick Wheel/ }).click();
  await ctlModal.getByLabel('N label').fill('Start');
  await ctlModal.getByLabel('N kind').selectOption('zx');
  await ctlModal.getByRole('button', { name: 'Save controls' }).click();
  await p.waitForTimeout(400);
  assert.match((await view().locator('button.spec-toggle', { hasText: 'Manic Miner' }).innerText()).replace(/\s+/g, ' '), /QAOP\+Spc/);
  assert.match((await text()), /Controls: QAOP\+Spc \(\+1 scheme, 1-step macro, 1 wheel\)/);
  await view().getByRole('button', { name: 'Review send\u2026' }).click(); await p.waitForTimeout(400);
  const sendDialog = p.getByRole('dialog', { name: 'Send games to this card' });
  assert.match(await sendDialog.innerText(), /1 game with its own controls(?!,)/);
  await sendDialog.getByRole('switch', { name: "Replace controls on the card with Omega's" }).click();
  await sendDialog.getByText(/1 game with its own controls, 1 replaced on the card/).waitFor();
  if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/send-controls.png` });
  ok('replacing the controls on the card is a choice, and the plan says how many change');
  await p.getByRole('dialog', { name: 'Send games to this card' }).getByRole('button', { name: 'Cancel' }).click();
  await view().getByRole('button', { name: 'Edit controls for Manic Miner' }).click();
  await p.getByRole('button', { name: 'Remove my controls' }).click();
  await p.waitForTimeout(400);
  assert.match(await text(), /Controls: none set\./); ok('per-game controls can be edited, previewed on send, and removed');

  await view().getByRole('button', { name: /Atic Atac/ }).first().click();
  await view().getByRole('button', { name: 'Edit controls for Atic Atac' }).click();
  const known = p.getByTestId('spectrum-controls-modal');
  assert.match(await known.innerText(), /Omega knows this game/);
  await known.getByRole('button', { name: 'Kempston', exact: true }).click();
  await known.getByRole('button', { name: "Use Omega's controls for this game" }).click();
  await known.getByRole('button', { name: "Use Omega's controls for this game" }).waitFor({ state: 'detached' });
  if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/known-controls.png` });
  await p.getByRole('dialog', { name: /Controls — Atic Atac/ }).getByRole('button', { name: 'Cancel' }).click();
  ok('a game Omega knows starts from its controls, and can go back to them');

  await fresh();
  await openCore();
  const pullBanner = view().getByTestId('card-only-banner');
  await pullBanner.waitFor({ state: 'visible' });
  assert.match((await pullBanner.innerText()).replace(/\s+/g, ' '), /2 games on this card are not in your library\./);
  await pullBanner.getByRole('button', { name: 'Review & sync to library\u2026' }).click();
  const pullModal = p.getByTestId('card-to-library-modal');
  await pullModal.waitFor({ state: 'visible' });
  const modalText = (await pullModal.innerText()).replace(/\s+/g, ' ');
  assert.match(modalText, /Chase H\.Q\./);
  assert.match(modalText, /Side 1 \(TZX\)/);
  assert.match(modalText, /Side 2 \(TZX\)/);
  assert.match(modalText, /Macadam Bumper/);
  await pullModal.getByRole('checkbox', { name: 'Select Macadam Bumper' }).uncheck();
  await p.waitForTimeout(400);
  assert.match((await pullModal.innerText()).replace(/\s+/g, ' '), /1 game · 2 files to copy/);
  await p.getByRole('button', { name: 'Sync 2 files to Library' }).click();
  await p.waitForTimeout(500);
  assert.equal(await p.getByTestId('card-to-library-modal').count(), 0);
  assert.match(await text(), /1 game on it is not in your library\./);
  assert.match(await text(), /Chase H\.Q\./); ok('card-only games prompt review, selection, and sync into the library');

  await view().getByRole('button', { name: /Manic Miner/ }).click();
  await view().getByRole('button', { name: 'Edit artwork for Manic Miner' }).click();
  const artDialog = p.getByRole('dialog');
  await artDialog.waitFor({ state: 'visible' });
  await p.waitForTimeout(450);
  const artText = (await artDialog.innerText()).replace(/\s+/g, ' ');
  assert.match(artText, /Framing & Quality/);
  assert.match(artText, /Extracted tape front cover/);
  assert.equal(await artDialog.getByRole('button', { name: 'Save framed cover' }).isDisabled(), false);
  await artDialog.getByRole('button', { name: 'Right cover', exact: true }).click();
  await p.waitForTimeout(300);
  assert.match((await artDialog.innerText()).replace(/\s+/g, ' '), /Custom framed cover/);
  await artDialog.getByRole('button', { name: 'Auto', exact: true }).click();
  await p.waitForTimeout(300);
  assert.match((await artDialog.innerText()).replace(/\s+/g, ' '), /Extracted tape front cover/);
  await artDialog.getByRole('tab', { name: 'From URL' }).click();
  await artDialog.getByLabel('Cover image URL').fill('https://example.com/manic-miner.jpg');
  await artDialog.getByRole('button', { name: 'Load URL' }).click();
  await p.waitForTimeout(350);
  assert.match((await artDialog.innerText()).replace(/\s+/g, ' '), /Cover loaded from URL/);
  assert.equal(await artDialog.getByRole('button', { name: 'Use selected artwork' }).isDisabled(), false);
  await artDialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  await p.waitForTimeout(200);
  assert.equal(await p.getByRole('dialog').count(), 0); ok('artwork framing inspector previews J-card crops, manual presets, and URL covers');

  assert.deepEqual(errors, []);
  console.log(`${passed} checks passed`);
  await b.close();
})().catch((e) => { console.error(e); process.exit(1); });

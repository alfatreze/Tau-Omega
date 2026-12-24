// What belongs on a card (D-048): choosing it, reviewing the changes, and sending only what is ticked.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');
const { openGame } = require('./lib-nav.cjs');

const executablePath =
  process.env.CHROMIUM_PATH ||
  ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium'].find((p) => fs.existsSync(p));
let passed = 0;
const ok = (msg) => { passed++; console.log('ok - ' + msg); };

(async () => {
  const baseUrl = process.env.UI || process.env.URL || 'http://localhost:5173';
  const browser = await chromium.launch({ executablePath });
  const p = await (await browser.newContext({ viewport: { width: 1440, height: 1000 } })).newPage();
  const errors = [];
  p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  p.on('console', (m) => { if (m.type() === 'error' || m.text().includes('[dev-mock] unmocked')) errors.push(m.text()); });
  const shot = async (name) => { if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/${name}.png` }); };

  const view = p.getByTestId('card-profile');
  const review = p.getByRole('dialog', { name: /What would change on/ });
  const group = (id) => review.getByTestId(`profile-group-${id}`);
  const bar = p.locator('[data-system-alert="card_profile"]');
  const nav = (name) => p.locator(`#sidebar nav > button[aria-label="${name}"]`).click();
  const waiting = () => p.evaluate(() => window.__TAURI_INTERNALS__.invoke('offline_intent_list', { cardKey: null, includeHistory: true }));
  const openCard = async () => {
    await nav('Card');
    await p.locator('.known-card', { hasText: 'Pocket' }).first().click();
  };
  const openTab = async () => {
    await nav('Card');
    await p.getByRole('tab', { name: 'What belongs here' }).click();
  };

  // a) A card without a profile
  await p.goto(baseUrl, { waitUntil: 'networkidle' });
  await openCard();
  await openTab();
  await view.getByText('Nothing chosen for Pocket').waitFor();
  await view.getByRole('button', { name: 'Choose what belongs here' }).click();
  await view.getByText('The list is empty.').waitFor();
  assert.equal(await view.getByRole('button', { name: 'Review changes…' }).isDisabled(), true);
  ok('a card starts without a profile, and an empty one has nothing to review');

  // b) Add systems here, and a game from the Library
  const picker = view.getByLabel('Add a collection or system');
  await picker.selectOption({ label: 'Game Boy Advance (1)' });
  await view.getByRole('button', { name: 'Add', exact: true }).click();
  const list = view.getByRole('list', { name: 'What belongs on this card' });
  await list.getByText('1 game').waitFor();
  await nav('Library');
  await openGame(p, 'snes', 'Chrono Trigger');
  await p.getByRole('button', { name: 'Add to a card…' }).click();
  const adding = p.getByRole('dialog', { name: 'Add Chrono Trigger to a card' });
  await adding.getByLabel('Card', { exact: true }).waitFor();
  await adding.getByRole('button', { name: 'Add', exact: true }).click();
  await adding.waitFor({ state: 'hidden' });
  await openTab();
  await list.getByText('Chrono Trigger').waitFor();
  assert.equal(await list.getByRole('listitem').count(), 2);
  assert.deepEqual(await waiting(), [], 'choosing sends nothing');
  ok('a system and a single game are added, and nothing is sent');

  // c) Order and versions
  await list.getByRole('button', { name: 'Move Chrono Trigger up' }).click();
  await p.waitForFunction(() => document.querySelector('.cpv-list li strong')?.textContent === 'Chrono Trigger');
  await list.getByLabel('Versions of Chrono Trigger').selectOption('all');
  await p.waitForTimeout(200);
  assert.equal(await list.getByLabel('Versions of Chrono Trigger').inputValue(), 'all');
  await shot('profile');
  ok('entries are put in order, each with its versions');

  // d) The review: what is ticked at first
  await view.getByRole('button', { name: 'Review changes…' }).click();
  await group('add').getByText('Chrono Trigger').first().waitFor();
  await group('newer').getByText('Golden Sun').first().waitFor();
  const ticks = async (id) => group(id).locator('li input').evaluateAll((els) => els.map((e) => e.checked));
  assert.deepEqual([await ticks('add'), await ticks('newer'), await ticks('leaving')], [[true], [true], [false]]);
  assert.match(await review.innerText(), /3 other files left alone/);
  await shot('review');
  assert.deepEqual(await waiting(), [], 'a review sends nothing');
  ok('new and newer games are ticked, a removal is not');

  // e) Only what is ticked is sent
  await group('newer').locator('li input').uncheck();
  await review.getByRole('button', { name: /^Apply 1 change/ }).click();
  await review.waitFor({ state: 'hidden' });
  await view.getByText('Done: 1 sent').waitFor();
  assert.deepEqual((await waiting()).map((i) => [i.op_kind, i.title, i.status]), [['copy_to_card', 'Chrono Trigger', 'applied']]);
  await bar.getByText('1 change to review for Pocket').waitFor();
  ok('only ticked changes are sent, and the notice counts the rest');

  // f) A removal goes only when the user ticks it, and before the copies
  await bar.getByRole('button', { name: 'Review…' }).click();
  await group('leaving').locator('li input').check();
  await review.getByRole('button', { name: /^Apply 2 changes/ }).click();
  await review.waitFor({ state: 'hidden' });
  assert.deepEqual((await waiting()).slice(1).map((i) => i.op_kind), ['remove_from_card', 'copy_to_card']);
  await bar.waitFor({ state: 'hidden' });
  ok('a removal is the user’s choice, and makes room first');

  // g) Never on this card
  await nav('Library');
  await openGame(p, 'snes', 'Chrono Trigger');
  await p.getByRole('button', { name: 'Add to a card…' }).click();
  await adding.getByRole('button', { name: 'Never on this card' }).click();
  await adding.waitFor({ state: 'hidden' });
  await openTab();
  await view.getByRole('list', { name: 'Never on this card' }).getByText('Chrono Trigger').waitFor();
  assert.equal(await list.getByRole('listitem').count(), 1);
  ok('a game can be kept off a card');

  // h) One profile for two cards, edited while the other card is away
  await view.getByLabel('Card', { exact: true }).selectOption({ label: 'Travel' });
  await view.getByRole('button', { name: 'Use “Pocket”' }).click();
  await view.getByText('also used by Pocket').waitFor();
  await view.getByText('Connect Travel to review and send changes.').waitFor();
  assert.equal(await view.getByRole('button', { name: 'Review changes…' }).isDisabled(), true);
  await picker.selectOption('system snes');
  await view.getByRole('button', { name: 'Add', exact: true }).click();
  await p.waitForFunction(() => document.querySelectorAll('.cpv-list li').length === 2);
  await view.getByRole('button', { name: 'Profile options' }).click();
  await p.getByRole('menuitem', { name: 'Delete profile…' }).click();
  await view.getByRole('button', { name: 'Delete', exact: true }).click();
  await view.getByText('Nothing chosen for Travel').waitFor();
  ok('two cards share a profile, it is edited while a card is away, and deleting it takes a second click');

  // i) A card with a profile says so when it is connected; a full card cannot be overfilled
  await p.goto(`${baseUrl}/?cardProfile=1&cardFree=1000000`, { waitUntil: 'networkidle' });
  await openCard();
  await bar.getByText('2 changes to review for Pocket').waitFor();
  assert.deepEqual(await waiting(), []);
  await bar.getByRole('button', { name: 'Review…' }).click();
  await group('needs_you').getByText('No core on this card plays it.').first().waitFor();
  assert.equal(await group('needs_you').locator('input').count(), 0);
  const over = review.getByTestId('profile-over');
  assert.match(await over.innerText(), /The card is .* short\. Untick something/);
  assert.equal(await review.getByRole('button', { name: /^Apply/ }).isDisabled(), true);
  await shot('too-much');
  await review.getByRole('button', { name: 'Close' }).click();
  await p.goto(`${baseUrl}/?cardProfile=1&cardFree=18000000`, { waitUntil: 'networkidle' });
  await openCard();
  await bar.getByRole('button', { name: 'Review…' }).click();
  assert.match(await over.innerText(), /leave out Super Nintendo, from the end of your list/);
  await over.getByRole('button', { name: 'Leave out for now' }).click();
  await over.waitFor({ state: 'hidden' });
  assert.equal(await review.getByRole('button', { name: /^Apply 1 change/ }).isDisabled(), false);
  ok('a full card names what to leave out, and nothing is cut without a click');

  // j) A core with its own game list keeps its games out of the folders
  await p.goto(`${baseUrl}/?card_cores=spectrum&cardProfile=1`, { waitUntil: 'networkidle' });
  await openCard();
  await openTab();
  await picker.selectOption('system zxspectrum');
  await view.getByRole('button', { name: 'Add', exact: true }).click();
  await p.waitForFunction(() => document.querySelectorAll('.cpv-list li').length === 4);
  await view.getByRole('button', { name: 'Review changes…' }).click();
  await review.getByText(/1 game for .* goes through its own list/).waitFor();
  assert.equal(await review.getByText('Jet Pac').count(), 0);
  ok('games of a core with its own list are not copied beside it');

  assert.deepEqual(errors, []);
  ok('no page errors and no unmocked commands');
  await browser.close();
  console.log(`\n${passed} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });

// Favorites and playlists of a TAU core on the card: show, mark, make and change playlists, put a copy back, and the states with no file.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/favorites-test.cjs
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const url = process.env.URL || 'http://localhost:5173';
let passed = 0;
const ok = (n) => { passed++; console.log(`ok - ${n}`); };
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  p.setDefaultTimeout(6000);
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  const go = async (mode) => {
    await p.goto(url); await p.evaluate((m) => { localStorage.clear(); if (m) localStorage.setItem('tau.mock.favorites', m); }, mode); await p.goto(url); await p.waitForTimeout(800);
    await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click(); await p.waitForTimeout(400);
    await p.locator('.ov-card', { hasText: /TAU/i }).first().click(); await p.waitForTimeout(400);
    const row = p.locator('.pv-row', { hasText: /TAU/i }).first().getByRole('button').first();
    if (await row.count()) { await row.click(); await p.waitForTimeout(400); }
    await p.getByRole('tab', { name: 'Favorites', exact: true }).click(); await p.waitForTimeout(400);
  };
  const v = p.locator('section.fv');
  const said = async (re) => { await p.waitForTimeout(250); assert.match(await v.getByRole('status').first().innerText(), re); };
  await go('');
  if (process.env.SHOTS) await p.screenshot({ path: `${process.env.SHOTS}/favorites-songs.png` });
  assert.match(await v.locator('.totals').innerText(), /3 favorites[\s\S]*2 playlists[\s\S]*2 hours 34 minutes/); ok('the page shows how many favorites and playlists there are and the time listened');
  assert.match(await v.locator('.song').first().innerText(), /Song 01[\s\S]*Played 12 times/); ok('a song shows how often it was played');
  await v.getByRole('button', { name: 'Favorite: Song 02' }).click(); await said(/1 song marked/);
  assert.equal(await v.getByRole('button', { name: 'Favorite: Song 02' }).getAttribute('aria-pressed'), 'true');
  await v.getByRole('button', { name: 'Favorites only' }).click(); assert.equal(await v.locator('.song').count(), 4); ok('a song can be marked, and the list can show favorites only');
  await v.getByRole('button', { name: 'Select all shown' }).click(); await v.getByRole('button', { name: 'Remove mark' }).click(); await said(/4 songs no longer/);
  assert.match(await v.innerText(), /No song is marked as a favorite yet/); ok('several songs can be changed at once');
  await v.getByRole('button', { name: 'Clear' }).click(); await v.getByRole('button', { name: 'Favorites only' }).click();
  await v.getByLabel('Search songs').fill('beyon'); await p.waitForTimeout(150);
  await v.getByLabel('Select Song 31').check(); await v.getByLabel('Select Song 32').check();
  await v.getByLabel('Playlist to add to').selectOption({ label: 'Running' }); await v.getByRole('button', { name: 'Add to playlist' }).click(); await said(/2 songs added to Running/); ok('songs found by a search can be added to a playlist');

  await v.getByRole('tab', { name: /Playlists/ }).click(); await p.waitForTimeout(200);
  if (process.env.SHOTS) await p.screenshot({ path: `${process.env.SHOTS}/favorites-playlists.png` });
  const rows = v.locator('.one ol li');
  assert.match(await rows.nth(1).innerText(), /Missing song/); ok('a missing song stays in its playlist and is shown as missing');
  await v.getByRole('button', { name: 'Move song 1 down' }).click(); await said(/Song moved/); assert.match(await rows.nth(1).innerText(), /Song 02/);
  await v.getByRole('button', { name: 'Take song 3 out' }).click(); await said(/taken out/); assert.equal(await rows.count(), 2); ok('songs can be moved and taken out');
  await v.getByRole('button', { name: 'Move playlist down' }).click(); await said(/Playlist moved/); assert.match(await v.locator('.lists ul li').nth(1).innerText(), /Mine/); assert.equal(await v.locator('.one h3').innerText(), 'Mine'); ok('a playlist can be moved and stays selected');
  const dlg = p.getByRole('dialog');
  await v.getByRole('button', { name: 'Rename…' }).click(); await dlg.getByLabel(/^Name/).fill('x'.repeat(32)); await dlg.getByRole('button', { name: 'Rename' }).click(); await said(/at most 31/); ok('a name the Pocket cannot show is refused with the reason');
  await v.getByRole('button', { name: 'Rename…' }).click(); await dlg.getByLabel(/^Name/).fill('Été'); await p.keyboard.press('Enter'); await said(/renamed/); assert.equal(await v.locator('.one h3').innerText(), 'Été');
  await v.getByRole('button', { name: 'Duplicate…' }).click(); assert.equal(await dlg.getByLabel(/^Name/).inputValue(), 'Playlist 3'); await dlg.getByRole('button', { name: 'Duplicate' }).click(); await said(/duplicated/); assert.equal(await v.locator('.one h3').innerText(), 'Playlist 3'); ok('a playlist can be renamed and duplicated');
  await v.getByRole('button', { name: 'Import .m3u…' }).click(); await p.waitForTimeout(200); assert.match(await dlg.innerText(), /3 songs found\. 1 line left out/); await dlg.getByRole('button', { name: 'Import' }).click(); await said(/imported/); assert.equal(await rows.count(), 3); ok('importing says what was left out before anything is written');
  await v.locator('.lists ul li').nth(1).getByRole('button').click(); await v.getByRole('button', { name: 'Save as .m3u…' }).click(); await said(/1 song left out/); ok('saving a playlist says what was left out');
  await v.getByRole('button', { name: 'Delete…' }).click(); const alert = p.getByRole('alertdialog'); assert.match(await alert.innerText(), /The songs stay/); await alert.getByRole('button', { name: 'Delete playlist' }).click(); await said(/deleted/); assert.equal(await v.locator('.lists ul li').count(), 3); ok('deleting asks first');

  await v.getByRole('tab', { name: /Earlier copies/ }).click(); const n = await v.locator('.copies li').count(); assert.ok(n > 5);
  if (process.env.SHOTS) await p.screenshot({ path: `${process.env.SHOTS}/favorites-copies.png` });
  await v.locator('.copies li').last().getByRole('button').click(); await alert.getByRole('button', { name: 'Put back' }).click(); await said(/put back/);
  assert.match(await v.locator('.totals').innerText(), /3 favorites[\s\S]*2 playlists/); assert.equal(await v.locator('.copies li').count(), n + 1); ok('a copy can be put back, and that is copied first too');

  await go('none'); assert.match(await v.innerText(), /Start TAU on the Pocket once/); assert.equal(await v.getByRole('tab').count(), 0); ok('with no file yet the page says to start TAU once');
  await go('damaged'); assert.match(await v.innerText(), /damaged/); assert.equal(await v.locator('.copies li').count(), 1);
  await v.locator('.copies li').getByRole('button').click(); await alert.getByRole('button', { name: 'Put back' }).click(); await said(/put back/); await v.getByRole('tab', { name: 'Songs' }).click(); assert.ok(await v.locator('.song').count() > 5); ok('a damaged file can be replaced by a copy');
  assert.deepEqual(errors, []); ok('no page errors');
  console.log(`${passed} checks passed`); await b.close();
})().catch((e) => { console.error(e); process.exit(1); });

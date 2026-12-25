// Tau Omega's own updates follow a channel chosen in Settings: Automatic (follows this build), Stable, Experimental (rolling main builds), or Dev.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/omega-channel-test.cjs
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const url = process.env.URL || 'http://localhost:5173';
let passed = 0;
const ok = (n) => { passed++; console.log(`ok - ${n}`); };
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.text().startsWith('[dev-mock] unmocked') && errors.push(m.text()));
  await p.goto(url); await p.evaluate(() => localStorage.clear()); await p.goto(url); await p.waitForTimeout(900);
  assert.equal(await p.getByTestId('experimental-badge').count(), 0);
  await p.getByRole('button', { name: /Tools & settings/ }).click(); await p.getByRole('button', { name: 'Settings', exact: true }).click(); await p.waitForTimeout(500);
  const card = p.locator('.ou-card');
  const sel = card.getByLabel('Update channel');
  assert.equal(await sel.inputValue(), 'auto');
  assert.match(await card.innerText(), /A Stable release follows Stable, an Experimental build follows Experimental, and a Dev build gets no offers/);
  ok('the update channel is Automatic by default and explains each channel');
  assert.deepEqual(await sel.locator('option').allInnerTexts(), ['Automatic (follows this build)', 'Stable: published releases', 'Experimental: latest main builds', 'Dev: test builds, installed by hand']);
  ok('the choices are Automatic, Stable, Experimental, and Dev');
  await sel.selectOption('stable'); await p.waitForTimeout(500);
  assert.match(await card.innerText(), /Switch to stable: version 0\.5\.0 \(you have 0\.5\.1-dev\.1\)/);
  assert.equal(await card.getByRole('button', { name: 'Switch to 0.5.0' }).count(), 1);
  ok('choosing Stable on a dev build offers a switch to the newest release instead of saying it is up to date');
  await sel.selectOption('experimental'); await p.waitForTimeout(500);
  assert.match(await card.innerText(), /Switch to experimental: version 0\.7\.0-experimental\.42/);
  assert.match(await card.innerText(), /red app icon/);
  ok('choosing Experimental offers the newest experimental build and explains shared data + red icon');
  await sel.selectOption('dev'); await p.waitForTimeout(500);
  assert.match(await card.innerText(), /updated by hand/);
  assert.equal(await card.getByRole('button', { name: /^(Switch|Update) to/ }).count(), 0);
  ok('Dev offers nothing and says test builds are installed by hand');

  // Update history modal
  await card.getByRole('button', { name: /View history/ }).click();
  const hist = p.getByTestId('ou-history');
  await hist.waitFor();
  assert.match(await hist.innerText(), /0\.7\.0-experimental\.42/);
  assert.match(await hist.innerText(), /New/i);
  assert.match(await hist.innerText(), /Stable releases/);
  assert.match(await hist.innerText(), /v0\.6\.4/);
  await p.getByRole('dialog').getByRole('button', { name: 'Close', exact: true }).click();
  ok('View history opens changelog modal with Experimental sections and Stable releases');

  // Experimental build indicator badge
  await p.evaluate(() => localStorage.setItem('tau.mock.version', '0.7.0-experimental.42'));
  await p.reload(); await p.waitForTimeout(700);
  assert.equal((await p.getByTestId('experimental-badge').innerText()).trim(), 'Experimental');
  await p.getByRole('button', { name: /Tools & settings/ }).click(); await p.getByRole('button', { name: 'Settings', exact: true }).click(); await p.waitForTimeout(400);
  assert.match(await p.locator('.ou-card').innerText(), /Experimental 0\.7\.0-experimental\.42/);
  ok('running an experimental build shows the subtle Experimental badge in sidebar and Settings');

  // The message at start-up. Stable and the other builds share their settings, so "Stable" may be left over from a Stable release.
  const start = async (version, setting) => {
    await p.evaluate((v) => localStorage.setItem('tau.mock.version', v), version);
    await p.goto(`${url}/?omegaChannel=${setting}`); await p.waitForTimeout(900);
    return (await p.locator('.ou-bar').allInnerTexts()).join(' ');
  };
  assert.equal(await start('0.7.0-dev.2', 'stable'), '');
  assert.equal(await start('0.7.0-dev.2', 'auto'), '');
  ok('a Dev build shows no update message, whatever a Stable release was set to');
  const experimental = await start('0.7.0-experimental.42', 'stable');
  assert.match(experimental, /0\.7\.0-experimental\.43 is available on the experimental channel/);
  assert.doesNotMatch(experimental, /0\.5\.0|9\.0\.0/);
  ok('an Experimental build only hears of newer Experimental builds');
  assert.match(await start('0.6.8', 'stable'), /Tau Omega 9\.0\.0 is available/);
  ok('a Stable release still hears of a newer Stable release');

  assert.deepEqual(errors, []); ok('no page errors and no unmocked commands');
  console.log(`${passed} checks passed`); await b.close();
})().catch((e) => { console.error(e); process.exit(1); });

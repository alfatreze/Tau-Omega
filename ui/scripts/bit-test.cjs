// Bit asks before it sends anything to an online service, answers on this computer until told otherwise, and the Spotlight message is for Macs only.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');
const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

let passed = 0;
const ok = (msg) => { passed++; console.log('ok - ' + msg); };

(async () => {
  const url = process.env.UI || process.env.URL || 'http://localhost:5173';
  const executablePath = process.env.CHROMIUM_PATH || (fs.existsSync(chrome) ? chrome : undefined);
  const b = await chromium.launch({ executablePath });
  const p = await (await b.newContext({ viewport: { width: 1280, height: 860 } })).newPage();
  p.setDefaultTimeout(10000);
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.text().startsWith('[dev-mock] unmocked') && errors.push(m.text()));

  await p.goto(url);
  const spotlight = p.getByRole('region', { name: 'Spotlight on this card' });
  await spotlight.waitFor();
  ok('a Mac is asked about Spotlight');

  // Connect an online service in Settings.
  const bit = p.getByRole('button', { name: 'Bit Assistant' });
  const ask = async (text) => {
    await p.getByPlaceholder(/^Ask Bit/).fill(text);
    await p.getByPlaceholder(/^Ask Bit/).press('Enter');
  };
  const consent = p.getByTestId('bit-consent');
  await bit.click();
  await ask('search zelda');
  await p.getByText('search zelda').first().waitFor();
  await p.waitForTimeout(400);
  assert.equal(await consent.count(), 0);
  ok('the built-in assistant answers without asking');

  await p.evaluate(async () => {
    const { bitConfigGet, bitConfigSet } = await import('/src/lib/tau-api.ts');
    await bitConfigSet({ ...(await bitConfigGet()), active_provider: 'anthropic' });
  });
  const turns = () => p.getByText('search metroid').count();
  await ask('search metroid');
  await consent.waitFor();
  const said = await consent.innerText();
  assert.match(said, /api\.anthropic\.com/);
  assert.match(said, /messages in this chat.*games.*names of your\s+cards/s);
  assert.equal(await turns(), 0);
  assert.ok(await consent.evaluate((el) => el === document.activeElement));
  ok('an online service is named, with what it gets, before the first message is sent');

  await consent.getByRole('button', { name: 'Answer on this computer' }).click();
  await p.getByText('search metroid').first().waitFor();
  assert.equal(await consent.count(), 0);
  const agreed = () => p.evaluate(async () => (await (await import('/src/lib/tau-api.ts')).bitConfigGet()).agreed_hosts);
  assert.deepEqual(await agreed(), []);
  ok('answering here sends nothing and agrees to nothing');

  await p.keyboard.press('Escape');
  await bit.click();
  await ask('search mario');
  await consent.getByRole('button', { name: /^Send/ }).click();
  await p.getByText('search mario').first().waitFor();
  assert.deepEqual(await agreed(), ['api.anthropic.com']);
  await p.waitForTimeout(400);
  await ask('search kirby');
  await p.getByText('search kirby').first().waitFor();
  assert.equal(await consent.count(), 0);
  ok('a yes is remembered for that service');

  await p.goto(`${url}/?os=windows`);
  await p.waitForTimeout(1200);
  assert.equal(await spotlight.count(), 0);
  ok('nobody without a Mac is asked about Spotlight');

  assert.deepEqual(errors, []);
  console.log(`\n${passed} checks passed`);
  await b.close();
})().catch((e) => { console.error(e); process.exit(1); });

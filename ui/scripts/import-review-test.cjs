// Taking in a mixed folder: review by groups, one answer for many, choose what happens to originals, plan, undo (D-042).
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/import-review-test.cjs
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');

const findBrowser = () =>
  ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium'].find((p) => fs.existsSync(p));

let passed = 0;
const ok = (msg) => {
  passed++;
  console.log('ok - ' + msg);
};

(async () => {
  const url = process.env.UI || process.env.URL || 'http://localhost:5173';
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || findBrowser() });
  const errors = [];
  const newPage = async (path = '') => {
    const p = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage();
    p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
    p.on('console', (m) => {
      if (m.type() === 'error' || m.text().includes('[dev-mock] unmocked')) errors.push(m.text());
    });
    await p.goto(url + path, { waitUntil: 'networkidle' });
    await p.locator('#sidebar nav > button[aria-label="Library"]').click();
    return p;
  };

  const p = await newPage();
  const tabs = p.getByRole('tablist', { name: 'Library views' });
  await tabs.getByRole('tab', { name: /Files & Imports/ }).click();
  const files = p.locator('[data-testid="lib-files-triage"]');
  const review = p.locator('[data-testid="import-review"]');
  const button = (name) => p.getByRole('button', { name });

  await files.getByRole('button', { name: 'Import…' }).click();
  await button('Choose a folder…').click();
  const summary = review.locator('[data-testid="imp-summary"]');
  await summary.waitFor({ state: 'visible' });
  assert.match(await summary.innerText(), /^11 files looked at\. Certain: 2 · Likely: 2 · Needs you: 2 · Disc sets: 2 · BIOS and boot files: 1 · Already in your library: 1 · Other files: 1$/);
  await button('Continue with 4 files').waitFor();
  if (process.env.SHOT) await p.screenshot({ path: process.env.SHOT });
  ok('every file lands in a group; only the sure ones are ticked');

  await button('Check databases…').last().click();
  const check = p.locator('[data-testid="library-database-check"]');
  await button('Turn on game databases').click();
  await button(/and check|^Check files/).click();
  await check.locator('[data-testid="ldc-matches"]').waitFor({ state: 'visible' });
  await button('Done').click();
  await check.waitFor({ state: 'hidden' });
  await button('Continue with 5 files').waitFor();
  assert.match(await summary.innerText(), /Certain: 3 · Likely: 2 · Needs you: 1 /);
  ok('a database check inside the review moves a match to Certain');

  await review.getByLabel('System for .bin in Mixed/dump').selectOption('snes');
  await button('Continue with 6 files').waitFor();
  const other = review.locator('[data-testid="imp-group-other"]');
  await other.getByRole('button', { name: /Other files/ }).click();
  assert.match(await other.innerText(), /document, picture, save or playlist/);
  ok('one answer places a whole group; files left out say why');

  await other.getByLabel('Take .txt in Mixed').check();
  assert.equal(await p.getByRole('button', { name: /^Continue with/ }).isDisabled(), true);
  await other.getByLabel('Take .txt in Mixed').uncheck();
  const likely = review.locator('[data-testid="imp-group-likely"]');
  await likely.getByLabel('Take everything in Likely').uncheck();
  await button('Continue with 4 files').waitFor();
  await likely.getByLabel('Take everything in Likely').check();
  ok('a file needs a system to come in, and a save follows its game');

  await button('Continue with 6 files').click();
  assert.equal(await button('Show the plan').isDisabled(), true, 'nothing is assumed for the originals');
  await review.getByRole('radio', { name: /Copy into the library/ }).check();
  await review.getByLabel('Library folder', { exact: true }).selectOption('new');
  assert.equal(await button('Show the plan').isDisabled(), true, 'a new library needs a folder');
  await button('Choose an empty folder…').click();
  await review.getByRole('checkbox', { name: 'Remember this as my default' }).check();
  await button('Show the plan').click();
  const plan = review.locator('[data-testid="imp-plan"]');
  await plan.waitFor({ state: 'visible' });
  assert.match(await plan.innerText(), /Copy 6 files[\s\S]*to write into/);
  ok('the plan says exactly what will happen before anything does');

  await button('Import 6 files').click();
  await review.getByText('6 files copied.').waitFor();
  await button('Undo this import').click();
  await review.getByText(/^Undone: 6 files removed/).waitFor();
  await button('Done').click();
  await review.waitFor({ state: 'hidden' });
  ok('an import reports what it did and can be undone');

  const unlisted = p.locator('[data-testid="library-unlisted-count"]');
  assert.match(await unlisted.innerText(), /2 other files not listed\./);
  await unlisted.getByRole('button', { name: 'Show why' }).click();
  const list = p.locator('[data-testid="library-unlisted"]');
  assert.match(await list.innerText(), /manual\.pdf\s+Document, picture, save or playlist/);
  await list.getByRole('button', { name: 'Bring back snes/Left out.sfc' }).click();
  await list.getByText('snes/Left out.sfc').waitFor({ state: 'hidden' });
  await button('Done').click();
  assert.match(await unlisted.innerText(), /1 other file not listed\./);
  ok('files a scan did not list are counted, explained and, if left out by an import, brought back');

  // A dropped file opens the same review; a single file cannot be left in place.
  await p.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File(['x'], 'Dropped.gba'));
    for (const type of ['dragenter', 'dragover', 'drop']) window.dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true }));
  });
  await summary.waitFor({ state: 'visible' });
  await button('Continue with 1 file').click();
  assert.equal(await review.getByRole('radio', { name: /Copy into the library/ }).isChecked(), true, 'the remembered choice is filled in');
  assert.equal(await review.getByRole('radio', { name: /Leave them in place/ }).isDisabled(), true);
  await p.keyboard.press('Escape');
  await review.waitFor({ state: 'hidden' });
  ok('dropping files opens the review, with the saved default filled in');

  const more = p.locator('#sidebar nav button.nav-group', { hasText: /Tools & settings/ });
  if ((await more.getAttribute('aria-expanded')) !== 'true') await more.click();
  await p.locator('#more-tools button', { hasText: 'Settings' }).click();
  await p.getByRole('tab', { name: 'Library', exact: true }).click();
  const setting = p.locator('[data-testid="lps-import"]');
  const handling = setting.getByLabel('Original files when importing');
  assert.equal(await handling.inputValue(), 'copy');
  await handling.selectOption('ask');
  await setting.getByText('Import choice saved.').waitFor();
  ok('the default is shown and changed in Settings');

  const fresh = await newPage('/?emptyLibrary=1');
  await fresh.locator('[data-testid="setup-import-card"]').getByRole('button', { name: 'Import files…' }).click();
  const first = fresh.locator('[data-testid="import-review"]');
  await fresh.getByRole('button', { name: 'Choose a folder…' }).click();
  await fresh.getByRole('button', { name: /^Continue with/ }).click();
  await first.getByRole('radio', { name: /Move into the library/ }).check();
  assert.equal(await first.getByLabel('Library folder', { exact: true }).inputValue(), 'new');
  await fresh.getByRole('button', { name: 'Choose an empty folder…' }).click();
  await fresh.getByRole('button', { name: 'Show the plan' }).click();
  await fresh.getByRole('button', { name: /^Import \d+ files/ }).click();
  await first.getByText(/files moved/).waitFor();
  assert.equal(await fresh.locator('[data-testid="library-first-use-setup"]').count(), 0, 'the setup screen is done with');
  ok('a first library can be made by importing, and the report stays up');

  assert.deepEqual(errors, [], errors.join(' | '));
  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((e) => {
  console.error('FAILED:', e.message);
  process.exit(1);
});

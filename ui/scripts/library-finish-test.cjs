// Past imports with undo, a system for a file the scan left out, games on several discs, and the BIOS checklist.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/library-finish-test.cjs   (SHOT=<folder> takes pictures)
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');

const findBrowser = () =>
  ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium'].find((p) => fs.existsSync(p));
let passed = 0;
const ok = (msg) => { passed++; console.log('ok - ' + msg); };

(async () => {
  const url = process.env.UI || process.env.URL || 'http://localhost:5173';
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || findBrowser() });
  const errors = [];
  const p = await (await browser.newContext({ viewport: { width: 1280, height: 860 } })).newPage();
  p.setDefaultTimeout(8000);
  p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  p.on('console', (m) => { if (m.type() === 'error' || m.text().includes('[dev-mock] unmocked')) errors.push(m.text()); });
  const shot = async (name) => { if (process.env.SHOT) { await p.waitForTimeout(400); await p.screenshot({ path: `${process.env.SHOT}/${name}.png` }); } };
  const nav = (name) => p.locator(`#sidebar nav > button[aria-label="${name}"]`).click();
  const button = (name) => p.getByRole('button', { name });

  await p.goto(`${url}/?discs=1`, { waitUntil: 'networkidle' });
  await nav('Library');
  const tabs = p.getByRole('tablist', { name: 'Library views' });
  await tabs.getByRole('tab', { name: /Files & Imports/ }).click();

  // Past imports
  await button('Show or undo').click();
  const past = p.getByTestId('past-imports');
  assert.match(await past.innerText(), /2025-12-01\s+3 files copied · My games/);
  await past.getByRole('button', { name: /^Undo the import of/ }).click();
  assert.match(await past.innerText(), /Copies are deleted from the library\./);
  await shot('past-ask');
  await past.getByRole('button', { name: 'Keep it' }).click();
  assert.equal(await past.getByText('Undone').count(), 0);
  await past.getByRole('button', { name: /^Undo the import of/ }).click();
  await past.getByRole('button', { name: 'Undo this import' }).click();
  await past.getByRole('list', { name: 'Left as they are' }).waitFor();
  assert.match(await past.innerText(), /2 files removed\./);
  assert.match(await past.innerText(), /the original is gone or changed, so this copy stays/);
  await shot('past-undone');
  ok('a past import is undone after a question, and says what stayed and why');
  await button('Done').click();

  // A system for a file that is not listed
  await button('Show why').click();
  const unlisted = p.getByTestId('library-unlisted');
  await unlisted.getByRole('button', { name: 'Choose a system for gba/manual.pdf' }).click();
  await unlisted.getByLabel('System for gba/manual.pdf').selectOption('gba');
  await shot('unlisted');
  await unlisted.getByRole('button', { name: 'List it as a game' }).click();
  await unlisted.getByText('gba/manual.pdf').waitFor({ state: 'detached' });
  assert.match(await unlisted.innerText(), /snes\/Left out\.sfc/);
  ok('a file the scan left out can be given a system, and leaves the list');
  await button('Done').click();

  // Discs
  const files = p.getByTestId('lib-files-triage');
  assert.match(await files.innerText(), /Unrecognized \(0\)/);
  await files.getByRole('button', { name: /^All files/ }).click();
  assert.equal(await files.getByText('Part of a disc').count(), 2);
  ok('disc tracks do not wait for a system, and are marked as part of a disc');
  await tabs.getByRole('tab').first().click();
  await p.getByRole('button', { name: /PlayStation/ }).first().click();
  const main = p.locator('main');
  await main.getByText('Final Quest').first().waitFor();
  assert.equal(await main.getByText('Track 1').count(), 0);
  await shot('disc-game');
  await main.getByRole('button', { name: /Final Quest/ }).first().click();
  await p.locator('.hero-actions').getByRole('button', { name: 'Send to card / core…' }).click();
  const send = p.getByTestId('library-send-modal');
  await send.waitFor();
  assert.match(await send.innerText(), /The best version of each game \(2 files, every disc\)/);
  assert.match(await send.innerText(), /Every version \(4 files\)/);
  assert.match(await send.innerText(), /2 disc tracks go along with them/);
  await shot('disc-send');
  ok('a game on two discs is one title, and sending it takes both discs and their tracks');
  await p.keyboard.press('Escape');

  // BIOS checklist
  await nav('Card');
  await button('BIOS and system files…').click();
  const list = p.getByTestId('needed-files');
  await list.getByText('1 file still to add.').waitFor();
  assert.match(await list.innerText(), /gba_bios\.bin[\s\S]*For GBA by Spiritualized, GBA by mincer_ray · goes in Assets\/gba\/common[\s\S]*Missing/);
  await shot('bios');
  await list.getByRole('button', { name: /^Add gba_bios\.bin/ }).click();
  await p.getByRole('button', { name: 'Add gba_bios.bin…' }).waitFor();
  ok('the BIOS checklist names what is missing and opens the core that adds it');

  // Files moved outside Omega
  await p.goto(`${url}/?moved=1`, { waitUntil: 'networkidle' });
  await nav('Library');
  await button('Rescan').click();
  const movedNote = p.getByTestId('library-moved');
  await movedNote.getByText('2 moved files recognised. What you added to them is kept.').waitFor();
  await movedNote.getByRole('button', { name: 'Show the list' }).click();
  const movedList = p.getByRole('dialog', { name: 'Moved files' });
  assert.match(await movedList.innerText(), /msx\/tape\.bin\s+was loose\/tape\.bin/);
  await shot('moved');
  await movedList.getByRole('button', { name: 'Done' }).click();
  await movedNote.waitFor({ state: 'detached' });
  ok('a scan says which moved files it recognised');

  // A drive that is not connected
  await p.goto(`${url}/?shrunk=1`, { waitUntil: 'networkidle' });
  await nav('Library');
  await button('Rescan').click();
  const missing = p.getByRole('alertdialog', { name: 'Many games are missing' });
  assert.match(await missing.innerText(), /had 1,240 games, and now shows 0\. Is the drive connected\? Your list was not changed\./);
  await shot('shrunk');
  await missing.getByRole('button', { name: 'Keep my list' }).click();
  await missing.waitFor({ state: 'detached' });
  assert.equal(await p.getByText(/Scan failed/).count(), 0);
  await button('Rescan').click();
  await missing.getByRole('button', { name: 'Use the shorter list' }).click();
  await p.getByText(/^Library updated: \d+ files? listed\.$/).waitFor();
  ok('a folder that suddenly looks empty is asked about before the list changes');

  assert.deepEqual(errors, []);
  await browser.close();
  console.log(`PASS library-finish: ${passed} checks passed`);
})().catch((e) => { console.error(e); process.exit(1); });

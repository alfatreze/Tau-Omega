// Behaviour checks for the Cores section (menu tree, platform and core pages, Files with drag and drop, Saves, Screenshots, Settings) against the dev mock.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/cores-test.cjs   (URL=... to point elsewhere)
// Exits non-zero on the first failed expectation.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const url = process.env.URL || 'http://localhost:5173';
let passed = 0;
const ok = (name) => { passed++; console.log(`ok - ${name}`); };
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.text().startsWith('[dev-mock] unmocked') && errors.push(m.text()));
  await p.goto(url); await p.evaluate(() => localStorage.clear()); await p.goto(url); await p.waitForTimeout(1100);

  const expandCoresChev = () => p.getByRole('button', { name: /^(Expand|Collapse) cores$/ });
  const navCoresBtn = () => p.locator('nav .nav-group', { hasText: 'Cores' });
  const favTree = p.getByRole('tree', { name: 'Favorite cores' });
  const tab = (name) => p.getByRole('tablist', { name: 'Core sections' }).getByRole('tab', { name });
  const panel = () => p.locator('#cores-panel-files, #cores-panel-saves, #cores-panel-screens, #cores-panel-settings, #cores-panel-core, #cores-panel-music, #cores-panel-playlists, #cores-panel-meters, #cores-panel-halcyon, #cores-panel-appearance, #cores-panel-palettes').first();

  // ---- Favorites-only sidebar & Cores overview ------------------------------
  assert.match(await navCoresBtn().innerText(), /cores\s*8/i); ok('the Cores menu entry shows how many cores the card has');
  assert.ok(await p.locator('nav .nav-group .nt-dot').count() === 1); ok('it carries a dot when a core needs a file');
  assert.equal(await expandCoresChev().getAttribute('aria-expanded'), 'false'); ok('Cores accordion starts closed by default');
  await expandCoresChev().click(); await p.waitForTimeout(150);
  assert.match(await p.locator('#cores-tree').innerText(), /No favorites yet/); ok('expanding empty Favorites sidebar invites pinning or dragging a core');

  await navCoresBtn().click(); await p.waitForTimeout(300);
  // Pin Game Boy Advance favorite via card star button -> appears in sidebar Favorites
  await p.locator('.ov-card-wrap', { hasText: 'Game Boy Advance' }).locator('.ov-fav-btn').click({ force: true });
  await p.waitForTimeout(200);
  assert.deepEqual(await favTree.locator('.nt-core .nt-name').allInnerTexts(), ['Game Boy Advance · GBA', 'Game Boy Advance · GBAlt']); ok('starring a platform pins its enabled cores to Favorites');
  await p.locator('.ov-card-wrap', { hasText: 'Game Boy Advance' }).locator('.ov-fav-btn').click({ force: true });
  await p.waitForTimeout(150);

  // ---- platform page
  await p.locator('.ov-card', { hasText: 'Game Boy Advance' }).click(); await p.waitForTimeout(400);
  assert.match(await p.locator('.cores h1').innerText(), /Game Boy Advance/); assert.match(await p.locator('.cores').innerText(), /2 cores on this card/); ok('choosing a platform shows all its cores');
  assert.match(await p.locator('.pv-list').innerText(), /GBA[\s\S]*Needs 1 file[\s\S]*GBAlt/); ok('the platform page marks the core that needs a file');

  // ---- core page: minimal containerless header (banner + logo + conditional update), tabs with Saves counter, Files without duplicate card, and Core tab
  await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).click(); await p.waitForTimeout(900);
  const rawTabs = (await p.getByRole('tab').allInnerTexts()).map((t) => t.replace(/\s+/g, ' ').trim());
  assert.deepEqual(rawTabs.map((t) => t.replace(/\s*\d+$/, '')), ['Files', 'Saves', 'Screenshots', 'Settings', 'Core']); ok('a core opens with Files, Saves, Screenshots, Settings and Core tabs');
  assert.equal(await tab('Files').getAttribute('aria-selected'), 'true'); ok('Files is the tab it opens on');
  assert.equal(await p.locator('#core-details').count(), 0);
  assert.equal(await p.getByRole('button', { name: /Hide details|Show details/ }).count(), 0); ok('the right-hand sidebar and toggle button are removed');
  assert.equal(await p.locator('.cp-head-card .cp-art img').count(), 1);
  assert.equal(await p.locator('.cp-head-card .cp-logo').count(), 1);
  assert.equal(await p.locator('.cp-head-card').getByRole('button', { name: /Update to/ }).count(), 0); ok('core header shows platform image and logo, with no update button when none is available');
  assert.equal(await panel().getByText(/^On this card$/i).count(), 0);
  assert.match(await tab(/^Saves/).innerText(), /Saves\s*3/);
  assert.ok(await panel().getByRole('button', { name: /More options/ }).count() >= 1); ok('On this card duplication is gone, Saves count lives in the tab, and advanced actions sit under the options menu');
  await tab('Core').click(); await p.waitForTimeout(300);
  const coreTabText = await panel().innerText();
  assert.match(coreTabText, /Requirements & hardware[\s\S]*Pocket firmware\s*1\.1 or newer[\s\S]*Dock: Yes[\s\S]*Remove core/i);
  assert.ok(!/Files needed/.test(coreTabText)); ok('the Core tab shows core details, requirements and Remove core without repeating Files needed');
  await tab('Files').click(); await p.waitForTimeout(100);
  await tab('Files').focus(); await p.keyboard.press('ArrowRight');
  assert.equal(await tab('Saves').getAttribute('aria-selected'), 'true'); await p.keyboard.press('End'); assert.equal(await tab('Core').getAttribute('aria-selected'), 'true'); await p.keyboard.press('Home'); ok('arrow keys, Home and End move between tabs');
  await tab('Files').click();

  // ---- Files
  assert.match(await panel().innerText(), /Needs attention[\s\S]*gba_bios\.bin[\s\S]*Assets\/gba\/common/); ok('a missing BIOS is listed with its exact name and folder');
  assert.match(await panel().innerText(), /Shared by every Game Boy Advance core/); assert.ok(!/Only GBA/.test(await panel().innerText())); ok('Files lists the games folder; a core-only folder with only BIOS and palettes is not shown here');
  assert.equal(await panel().locator('.cf-row').count(), 6); ok('the ROMs are listed');
  await panel().getByPlaceholder('Search these files').fill('boktai'); await p.waitForTimeout(150);
  assert.equal(await panel().locator('.cf-row').count(), 1); await panel().getByPlaceholder('Search these files').fill(''); ok('search narrows a folder');
  assert.match(await panel().innerText(), /drop files anywhere on this page/i); ok('the page invites a drop anywhere');

  // ---- drag and drop (browser mock: File objects, paths are /mock/<name>)
  const drop = async (names, zoneSelector) => {
    const dt = await p.evaluateHandle((n) => { const d = new DataTransfer(); for (const x of n) d.items.add(new File(['x'], x)); return d; }, names);
    const box = zoneSelector ? await p.locator(zoneSelector).first().boundingBox() : null;
    const pt = box ? { clientX: box.x + box.width / 2, clientY: box.y + box.height / 2 } : { clientX: 2, clientY: 2 };
    await p.dispatchEvent('body', 'dragover', { dataTransfer: dt, ...pt }); await p.waitForTimeout(80);
    return { dt, pt };
  };
  let d = await drop(['Metroid Fusion 2 (USA).gba']);
  assert.ok(await p.locator('.cf-hint').count() >= 1); ok('dragging files over the page lights up the folders');
  await p.dispatchEvent('body', 'drop', { dataTransfer: d.dt, ...d.pt }); await p.waitForTimeout(500);
  const sheet = p.locator('.as'); // the title changes from "Add to GBA" to "Added" once it has run
  assert.equal(await sheet.count(), 1); assert.match(await sheet.getByRole('heading').innerText(), /Add to GBA/); assert.match(await sheet.innerText(), /1 new file[\s\S]*Assets\/gba\/common/); ok('dropping a file opens a review of what would be added, nothing is written yet');
  assert.equal(await sheet.getByRole('radio', { name: /Shared by every/ }).isChecked(), true); ok('the shared folder is the default destination');
  await sheet.getByRole('radio', { name: /Only GBA/ }).check(); await p.waitForTimeout(300);
  assert.match(await sheet.innerText(), /Assets\/gba\/Spiritualized\.GBA/); await sheet.getByRole('radio', { name: /Shared by every/ }).check(); await p.waitForTimeout(300); ok('the destination can be switched in the review');
  await sheet.getByRole('button', { name: /^Add 1 file$/ }).click(); await p.waitForTimeout(500);
  assert.match(await sheet.innerText(), /1 file added and verified/); ok('adding copies and verifies, then says so');
  await sheet.getByRole('button', { name: 'Done' }).click(); await p.waitForTimeout(400);
  assert.equal(await panel().locator('.cf-row').count(), 7); ok('the new file shows up in the list straight away');
  assert.equal(await sheet.count(), 0);

  d = await drop(['Mother 3.gba', 'notes.xyz', 'bad:name.gba']);
  await p.dispatchEvent('body', 'drop', { dataTransfer: d.dt, ...d.pt }); await p.waitForTimeout(500);
  const text = await sheet.innerText();
  assert.match(text, /already there/); assert.match(text, /No file slot of this core reads \.xyz/); assert.match(text, /Not added: the name has a character the card cannot hold/); ok('an identical file, an unknown extension and a bad name are each explained');
  await sheet.getByRole('button', { name: 'Cancel' }).click(); await p.waitForTimeout(200);

  d = await drop(['gba_bios.bin']);
  await p.dispatchEvent('body', 'drop', { dataTransfer: d.dt, ...d.pt }); await p.waitForTimeout(500);
  await sheet.getByRole('button', { name: /^Add 1 file$/ }).click(); await p.waitForTimeout(500);
  await sheet.getByRole('button', { name: 'Done' }).click(); await p.waitForTimeout(500);
  assert.equal(await panel().getByText('Needs attention').count(), 0); assert.equal(await p.locator('.tab-dot').count(), 0); ok('dropping the BIOS clears the needs-attention list');
  assert.equal(await p.locator('nav .nav-group .nt-dot').count(), 0); ok('and the dot leaves the menu');

  // ---- removing files
  const rows = () => panel().locator('.cf-row');
  const before = await rows().count();
  assert.equal(await panel().locator('input[type=checkbox]').count(), 0); ok('multiselect checkboxes are hidden until Select is clicked');
  await panel().getByRole('button', { name: /More options/ }).first().click(); await p.waitForTimeout(120);
  await p.getByRole('menuitem', { name: 'Select files' }).click(); await p.waitForTimeout(150);
  await p.getByRole('checkbox', { name: 'Select Metroid Fusion 2 (USA).gba' }).check(); await p.waitForTimeout(150);
  await panel().getByRole('button', { name: /Remove 1 selected/ }).click(); await p.waitForTimeout(400);
  const rm = p.locator('.rs');
  assert.match(await rm.innerText(), /1 file[\s\S]*Metroid Fusion 2 \(USA\)\.gba[\s\S]*also read by 1 other core[\s\S]*copied to a backup folder outside the card/); ok('removing opens a review that names the file, who else reads it and the backup');
  await rm.getByRole('button', { name: 'Cancel' }).click(); await p.waitForTimeout(200);
  assert.equal(await rows().count(), before); ok('cancelling removes nothing');
  await panel().getByRole('button', { name: /Remove 1 selected/ }).click(); await p.waitForTimeout(400);
  await rm.getByRole('button', { name: /^Remove 1 file$/ }).click(); await p.waitForTimeout(500);
  assert.match(await rm.innerText(), /1 file removed[\s\S]*Copies are kept in/); ok('removing says where the copies are kept');
  await rm.getByRole('button', { name: 'Done' }).click(); await p.waitForTimeout(400);
  assert.equal(await rows().count(), before - 1); assert.equal(await panel().getByRole('button', { name: /selected/ }).count(), 0); ok('the file leaves the list and the selection clears');

  // ---- Saves
  await tab('Saves').click(); await p.waitForTimeout(200);
  assert.match(await panel().innerText(), /Boktai 2 \(USA\)[\s\S]*Mother 3[\s\S]*Save states[\s\S]*Boktai 2 \(USA\)/); ok('saves and save states are listed with their game names');
  assert.match(await panel().innerText(), /1 Pocket Sync save backup[\s\S]*not listed here/); ok('a Pocket Sync backup zip is counted, not mistaken for a save');

  // Export, rename, and delete saves in CoreSavesTab
  await panel().getByRole('button', { name: 'Actions for Boktai 2 (USA).sav' }).click();
  await p.getByRole('menuitem', { name: 'Export…' }).click();
  await panel().locator('.cs-status').waitFor({ state: 'visible' });
  assert.match(await panel().locator('.cs-status').innerText(), /Exported 1 file/);
  ok('CoreSavesTab Export shows exported status banner');

  await panel().getByRole('button', { name: 'Actions for Boktai 2 (USA).sav' }).click();
  await p.getByRole('menuitem', { name: 'Rename…' }).click();
  const renSaveDlg = p.getByRole('dialog', { name: 'Rename save file' });
  await renSaveDlg.waitFor({ state: 'visible' });
  await renSaveDlg.getByLabel('New file name').fill('Boktai 2 (EU).sav');
  await renSaveDlg.getByRole('button', { name: 'Review rename' }).click();
  await renSaveDlg.locator('.cm-plan').waitFor({ state: 'visible' });
  assert.match(await renSaveDlg.locator('.cm-plan').innerText(), /Saves\/gba\/common\/Boktai 2 \(EU\)\.sav/);
  await renSaveDlg.getByRole('button', { name: 'Confirm rename' }).click();
  await renSaveDlg.waitFor({ state: 'hidden' });
  assert.match(await panel().locator('.cs-status').innerText(), /Renamed to Boktai 2 \(EU\)\.sav/);
  assert.equal(await panel().getByRole('button', { name: 'Actions for Boktai 2 (EU).sav' }).count(), 1);
  ok('CoreSavesTab Rename reviews and updates row to renamed save');

  await panel().getByRole('button', { name: 'Actions for Mother 3.sav' }).click();
  await p.getByRole('menuitem', { name: 'Delete…' }).click();
  const delSaveDlg = p.getByRole('dialog', { name: 'Delete save from card' });
  await delSaveDlg.waitFor({ state: 'visible' });
  assert.match(await delSaveDlg.innerText(), /shared folder that other cores of this platform also read[\s\S]*also read by 1 other core/);
  await delSaveDlg.getByRole('button', { name: 'Delete file' }).click();
  await delSaveDlg.waitFor({ state: 'hidden' });
  assert.match(await panel().locator('.cs-status').innerText(), /Deleted 1 file/);
  assert.equal(await panel().getByRole('button', { name: 'Actions for Mother 3.sav' }).count(), 0);
  ok('CoreSavesTab Delete shows shared warning and removes row from list');

  // ---- Screenshots
  await tab('Screenshots').click(); await p.waitForTimeout(700);
  assert.match(await panel().innerText(), /5 screenshots from this core, plus 2 older ones marked “probably”/); ok('the tab counts exact screenshots and the older ones marked probably');
  assert.equal(await p.getByRole('button', { name: /All screenshots/ }).count(), 0); assert.equal(await panel().locator('.ct-shot').count(), 7); assert.equal(await panel().locator('.ct-why:not(.soft)').count(), 5); assert.equal(await panel().locator('.ct-why.soft').count(), 2); ok('it opens on this core: 5 exact, 2 marked probably, none from other cores');
  await panel().locator('.ct-shot').first().click(); await p.waitForTimeout(500);
  assert.equal(await p.getByRole('dialog', { name: /Screenshot taken/ }).count(), 1); await p.keyboard.press('Escape'); await p.waitForTimeout(200);
  assert.equal(await p.getByRole('dialog', { name: /Screenshot taken/ }).count(), 0); ok('a screenshot opens large and Escape closes it');
  // a core with none of its own shows the empty state, never other cores' screenshots
  await p.locator('.crumbs button', { hasText: 'Game Boy Advance' }).first().click(); await p.waitForTimeout(300);
  await p.locator('.pv-open', { hasText: 'other.GBAlt' }).click(); await p.waitForTimeout(600);
  await tab('Screenshots').click(); await p.waitForTimeout(500);
  assert.equal(await panel().locator('.ct-shot').count(), 0); assert.match(await panel().innerText(), /No screenshots from this core yet[\s\S]*Say cheese/); ok('a core with no screenshots of its own shows the friendly empty state');
  await p.locator('.crumbs button', { hasText: 'Game Boy Advance' }).first().click(); await p.waitForTimeout(300);
  await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).first().click(); await p.waitForTimeout(600); await tab('Screenshots').click(); await p.waitForTimeout(300);

  // Export, rename, and delete screenshots from CoreScreenshotsTab lightbox
  assert.equal(await panel().locator('.ct-shot').count(), 7);
  await panel().locator('.ct-shot').first().click();
  const shotLightbox = p.getByRole('dialog', { name: /Screenshot taken/ });
  await shotLightbox.waitFor({ state: 'visible' });
  await shotLightbox.getByRole('button', { name: 'Export…' }).click();
  await panel().locator('.ct-status').waitFor({ state: 'visible' });
  assert.match(await panel().locator('.ct-status').innerText(), /Exported 1 file/);
  ok('CoreScreenshotsTab lightbox Export shows exported status banner');

  await shotLightbox.getByRole('button', { name: 'Rename…' }).click();
  const renShotDlg = p.getByRole('dialog', { name: 'Rename screenshot' });
  await renShotDlg.waitFor({ state: 'visible' });
  await renShotDlg.getByLabel('New file name').fill('20260128_100000_boss.png');
  await renShotDlg.getByRole('button', { name: 'Review rename' }).click();
  await renShotDlg.locator('.cm-plan').waitFor({ state: 'visible' });
  assert.match(await renShotDlg.locator('.cm-plan').innerText(), /Memories\/Screenshots\/20260128_100000_boss\.png/);
  assert.match(await renShotDlg.locator('.cm-plan').innerText(), /YYYYMMDD_HHMMSS\.png/);
  await renShotDlg.getByRole('button', { name: 'Confirm rename' }).click();
  await renShotDlg.waitFor({ state: 'hidden' });
  assert.match(await panel().locator('.ct-status').innerText(), /Renamed to 20260128_100000_boss\.png/);
  ok('CoreScreenshotsTab lightbox Rename updates screenshot cleanly');

  await shotLightbox.getByRole('button', { name: 'Delete…' }).click();
  const delShotDlg = p.getByRole('dialog', { name: 'Delete screenshot from card' });
  await delShotDlg.waitFor({ state: 'visible' });
  await delShotDlg.getByRole('button', { name: 'Delete file' }).click();
  await delShotDlg.waitFor({ state: 'hidden' });
  await shotLightbox.waitFor({ state: 'hidden' });
  assert.match(await panel().locator('.ct-status').innerText(), /Deleted 1 file/);
  assert.equal(await panel().locator('.ct-shot').count(), 6);
  ok('CoreScreenshotsTab lightbox Delete closes lightbox and decrements shown shots');

  // ---- Settings
  await tab('Settings').click(); await p.waitForTimeout(500);
  const st = await panel().innerText();
  assert.match(st, /Needs attention[\s\S]*Nothing is missing/); assert.match(st, /High Quality Audio\s*Off\s*\(default On\)/); assert.match(st, /Rumble Strength\s*6\s*\(default 5\)/); assert.match(st, /Edge Masking\s*Auto Masking/); ok('saved settings are decoded with the core\'s own names and show the default');
  assert.match(st, /Core menu[\s\S]*Controls/); assert.match(st, /12 per-game presets in Presets\/Spiritualized\.GBA/); ok('saved files and presets are summarised');
  assert.match(st, /What this core reads[\s\S]*Cartridge[\s\S]*\.gba \.rom[\s\S]*required[\s\S]*BIOS[\s\S]*gba_bios\.bin/); ok('the core\'s data slots are listed');
  assert.match(st, /Required and configuration files[\s\S]*BIOS and system[\s\S]*gba_bios\.bin[\s\S]*boot ROM[\s\S]*Palettes[\s\S]*C2C03\.PAL[\s\S]*Vs\. System[\s\S]*Other files[\s\S]*mpu\.bin[\s\S]*a guess/i); ok('Settings groups the required files by type and explains each one, saying where the explanation comes from');
  assert.ok(await panel().locator('.cg-fi svg').count() >= 3); ok('each file and group carries its icon');

  // ---- keyboard navigation in Favorites tree when starred
  await navCoresBtn().click(); await p.waitForTimeout(300);
  await p.locator('.ov-card-wrap', { hasText: 'Game Boy Advance' }).locator('.ov-fav-btn').click({ force: true });
  await p.waitForTimeout(150);
  await favTree.locator('.nt-core').first().focus(); await p.keyboard.press('ArrowDown'); assert.match(await p.evaluate(() => document.activeElement.textContent), /GBAlt/);
  await p.keyboard.press('ArrowUp'); assert.match(await p.evaluate(() => document.activeElement.textContent), /GBA/);
  ok('arrow keys move through Favorite cores in the sidebar');

  // ---- no card, core with no files, overview
  await navCoresBtn().click(); await p.waitForTimeout(300);
  assert.match(await p.locator('.cores').innerText(), /grouped like the openFPGA Library/); assert.equal(await p.locator('.ov-card').count(), 6); assert.deepEqual((await p.locator('.ov-cat h2').allInnerTexts()).map((t) => t.split('\n')[0].replace(/\s+\d+ cores?$/, '').toLowerCase()), ['console', 'handheld', 'computer', 'media players', 'no platform']); ok('the Cores entry itself opens an overview of every platform, in category sections');
  const artSrcs = await p.locator('.ov-card .ov-art img').evaluateAll((imgs) => imgs.map((img) => img.getAttribute('src') || ''));
  assert.equal(artSrcs.length, 6); assert.ok(artSrcs.every((s) => s.startsWith('data:image/'))); ok('every platform overview card renders platform artwork');
  const catGroup = p.getByRole('group', { name: 'Category' });
  await catGroup.getByRole('button', { name: /^Console\b/ }).click(); await p.waitForTimeout(150);
  assert.ok((await p.locator('.ov-card').count()) < 6 && (await p.locator('.ov-card').count()) >= 1);
  assert.deepEqual((await p.locator('.ov-cat h2').allInnerTexts()).map((t) => t.split('\n')[0].replace(/\s+\d+ cores?$/, '').toLowerCase()), ['console']);
  await catGroup.getByRole('button', { name: /^All\b/ }).click(); await p.waitForTimeout(150);
  assert.equal(await p.locator('.ov-card').count(), 6); ok('the Category filter chips narrow the Cores overview and All restores all platforms');
  const makerSelect = p.getByRole('combobox', { name: 'Manufacturer' });
  await makerSelect.selectOption('Nintendo'); await p.waitForTimeout(150);
  assert.ok((await p.locator('.ov-card').count()) >= 1 && (await p.locator('.ov-card').count()) < 6);
  await makerSelect.selectOption(''); await p.waitForTimeout(150);
  assert.equal(await p.locator('.ov-card').count(), 6); ok('the Manufacturer filter narrows the Cores overview and resets cleanly');
  assert.equal(await p.locator('.nt input').count(), 0); ok('the menu has no search box');
  await p.getByRole('searchbox', { name: /Search cores/ }).fill('snes'); await p.waitForTimeout(250);
  assert.match(await p.locator('.cores').innerText(), /SNES[\s\S]*Console[\s\S]*Nintendo[\s\S]*agg23\.SNES/i); assert.equal(await p.locator('.pv-list li').count(), 1); ok('searching on the Cores page lists matching cores with their category, manufacturer and platform');
  await p.locator('.pv-open').click(); await p.waitForTimeout(700);
  assert.match(await p.locator('.cores h1').innerText(), /SNES/);
  assert.equal(await p.locator('.cp-head-card').getByRole('button', { name: /Update to 1\.4\.0/ }).count(), 1); ok('picking a result opens that core and shows Update button when an update is available');
  await tab('Core').click(); await p.waitForTimeout(450);
  assert.match(await panel().innerText(), /Marketplace[\s\S]*openfpga-library[\s\S]*12 stars[\s\S]*Version & updates[\s\S]*1\.4\.0 available/i); ok('Core tab brings in Marketplace metadata, stars, downloads, and version info');
  await navCoresBtn().click(); await p.waitForTimeout(300);
  await p.locator('.ov-card', { hasText: 'Game Boy' }).first().click(); await p.waitForTimeout(500);
  if (await p.locator('.pv-open').count()) {
    await p.locator('.pv-open').first().click(); await p.waitForTimeout(500);
  }
  assert.equal(await p.locator('.cp-head-card').getByRole('button', { name: /Update to/ }).count(), 0); ok('header hides Update button when core is already up to date');
  await navCoresBtn().click(); await p.waitForTimeout(300);
  await p.locator('.ov-card', { hasText: 'No platform' }).first().click(); await p.waitForTimeout(700);
  assert.match(await panel().innerText(), /No files yet/); ok('a single-core platform opens its core directly without an intermediate platform page');

  // ---- Tau's plugin tabs & library facts live inside the Tau core
  await navCoresBtn().click(); await p.waitForTimeout(300);
  await p.locator('.ov-card', { hasText: 'TAU' }).first().click(); await p.waitForTimeout(300);
  await p.locator('.pv-open', { hasText: /omega/i }).click(); await p.waitForTimeout(900);
  const tauTabs = (await p.getByRole('tablist', { name: 'Core sections' }).getByRole('tab').allInnerTexts()).map((t) => t.replace(/\s*\n.*/g, '').trim());
  assert.deepEqual(tauTabs.slice(0, 7), ['Music', 'Favorites', 'Playlists', 'Meter Lab', 'Halcyon EQ', 'Appearance', 'Files']); ok('Tau core shows Music, Favorites, Playlists, Meter Lab, Halcyon EQ, and Appearance tabs before Files');
  assert.equal(await tab('Music').getAttribute('aria-selected'), 'true'); ok('Music is active by default on Tau core');
  await tab('Core').click(); await p.waitForTimeout(300);
  const insText = await panel().innerText();
  assert.match(insText, /music library[\s\S]*Library ready[\s\S]*Tracks\s*7180[\s\S]*requirements/i); assert.equal(await panel().getByRole('button', { name: 'Open library' }).count(), 1); ok('a library core shows its tracks and Open library in the Core tab');
  assert.match(insText, /Refresh|library/i); ok('the library can be refreshed from there too');
  await panel().getByRole('button', { name: 'Refresh library…' }).click();
  const refresh = p.getByRole('dialog', { name: /Refresh library/ }); await refresh.getByRole('button', { name: 'Confirm and refresh' }).waitFor();
  assert.match(await refresh.innerText(), /Favorites and play counts from one TAU core still belong to an earlier library\. They will be moved to this one\.[\s\S]*made by a newer TAU/); ok('the refresh review says whose favorites will move and whose cannot');
  assert.equal(await p.locator('.cn-bar').count(), 0);
  await refresh.getByRole('button', { name: 'Confirm and refresh' }).click(); await refresh.getByText('Library refreshed').waitFor(); await p.keyboard.press('Escape');
  await p.locator('.cn-bar').waitFor(); assert.match(await p.locator('.cn-bar').innerText(), /made by a newer TAU/); ok('after the write a notice says what could not be moved');
  await p.locator('.cn-bar').getByRole('button', { name: 'Dismiss' }).click(); assert.equal(await p.locator('.cn-bar').count(), 0); ok('and it can be dismissed');

  // ---- the Card page: overview and history, no core lists
  await p.getByRole('button', { name: 'Card', exact: true }).click(); await p.waitForTimeout(500);
  assert.deepEqual(await p.getByRole('tab').allInnerTexts(), ['Overview', 'What belongs here', 'History']); ok('the Card page has Overview, What belongs here and History');
  const card = await p.locator('#cards').innerText();
  assert.ok(!/Player cores on this card|Other cores on this card|Set as player/.test(card)); assert.match(card, /8 cores installed[\s\S]*Every core has the files it needs[\s\S]*Music libraries/i); ok('the simple core lists are gone; the overview says what needs attention (nothing, once the BIOS was added) and lists the libraries');
  assert.match(await p.locator('.sum-stats').innerText(), /Cores\s*8[\s\S]*Platforms\s*5[\s\S]*Categories\s*4[\s\S]*Library tracks\s*7180[\s\S]*Screenshots\s*0/); assert.match(await p.locator('.sum-space').innerText(), /used of[\s\S]*free/); ok('the overview shows card totals and the space used and free');
  await p.getByRole('button', { name: 'Browse cores' }).click(); await p.waitForTimeout(400);
  assert.match(await p.locator('.cores').innerText(), /grouped like the openFPGA Library/); ok('Browse cores opens the Cores section');
  await p.getByRole('button', { name: 'Card', exact: true }).click(); await p.waitForTimeout(300);
  await p.getByRole('tab', { name: 'History' }).click(); await p.waitForTimeout(500);
  assert.match(await p.locator('main').innerText(), /Sync history/); ok('History is a tab of the Card page');
  assert.equal(await p.locator('nav button', { hasText: /^Sync history$/ }).count(), 0); ok('and it is no longer a separate menu entry');

  // ---- a scripted accessibility pass: every control is named, no duplicate ids, roles line up
  await navCoresBtn().click(); await p.waitForTimeout(300);
  const audit = await p.evaluate(() => {
    const name = (el) => (el.getAttribute('aria-label') || el.innerText || el.getAttribute('title') || el.labels?.[0]?.innerText || '').trim();
    const bad = [];
    for (const el of document.querySelectorAll('.cores button, .cores input, .cores select, .nt button, .nt input')) if (!name(el)) bad.push(el.outerHTML.slice(0, 80));
    const ids = [...document.querySelectorAll('[id]')].map((e) => e.id);
    const tabs = [...document.querySelectorAll('[role=tab]')];
    const wired = tabs.every((t) => !t.hasAttribute('aria-controls') || document.getElementById(t.getAttribute('aria-controls')) || t.getAttribute('aria-selected') === 'false');
    return { bad, dup: ids.filter((x, i) => ids.indexOf(x) !== i), items: document.querySelectorAll('[role=treeitem]').length, wired };
  });
  assert.deepEqual(audit.bad, []); assert.deepEqual(audit.dup, []); assert.ok(audit.items >= 2 && audit.wired); ok('every control in the Cores section has a name, ids are unique and the tree and tab roles line up');
  await p.setViewportSize({ width: 375, height: 800 }); await p.waitForTimeout(300);
  assert.ok(await p.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1)); ok('at phone width the page does not scroll sideways');
  await p.setViewportSize({ width: 1440, height: 900 });

  assert.deepEqual(errors, [], errors.join(' | ')); ok('no page errors and no unmocked commands');
  await b.close();
  console.log(`\n${passed} checks passed`);
})().catch((e) => { console.error('\nFAILED:', e.message); process.exit(1); });

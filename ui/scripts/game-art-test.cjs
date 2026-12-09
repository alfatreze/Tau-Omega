// Behaviour checks for per-game artwork inside a core's Files tab (List/Grid toggle, lazy Libretro thumbnails, and Plex-style picker).
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/game-art-test.cjs
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const url = process.env.UI || process.env.URL || 'http://localhost:5173';
let passed = 0;
const ok = (name) => { passed++; console.log(`ok - ${name}`); };

(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
  const errors = [];
  p.on('pageerror', (e) => errors.push(e.message));
  p.on('console', (m) => m.text().startsWith('[dev-mock] unmocked') && errors.push(m.text()));

  await p.goto(url);
  await p.evaluate(() => localStorage.clear());
  await p.goto(url);
  await p.waitForTimeout(1000);

  // Navigate to Cores -> Game Boy Advance -> Spiritualized.GBA
  await p.locator('nav .nav-group', { hasText: 'Cores' }).click();
  await p.waitForTimeout(300);
  await p.locator('.ov-card', { hasText: 'Game Boy Advance' }).click();
  await p.waitForTimeout(300);
  await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).click();
  await p.waitForTimeout(900);

  const panel = () => p.getByRole('tabpanel');

  // 1. Default view is List, with icon-only List/Grid toggle and lazy Libretro thumbnails loaded onto ROM rows
  assert.equal(await panel().locator('.cf-row').count(), 6);
  const toggle = panel().getByRole('group', { name: 'View mode' });
  const listBtn = toggle.getByRole('button', { name: 'List' });
  const gridBtn = toggle.getByRole('button', { name: 'Grid' });
  assert.equal(await listBtn.getAttribute('aria-pressed'), 'true');
  assert.equal(await gridBtn.getAttribute('aria-pressed'), 'false');
  assert.equal((await listBtn.innerText()).trim(), '');
  assert.equal((await gridBtn.innerText()).trim(), '');
  assert.equal(await toggle.locator('svg').count(), 2);
  ok('Files tab defaults to List view with icon-only List/Grid toggle');

  await p.waitForSelector('.cf-row .cf-thumb', { timeout: 5000 });
  const thumbSrc = await panel().locator('.cf-row .cf-thumb').first().getAttribute('src');
  assert.ok(thumbSrc && thumbSrc.startsWith('data:image/'), 'Expected data URL thumbnail on ROM row');
  ok('List rows load lazy Libretro thumbnail previews');

  assert.equal(await panel().locator('input[type=checkbox]').count(), 0);
  ok('ROM selection checkboxes are hidden by default');

  // Category filter dropdown narrows games by Libretro genre
  const catSel = panel().getByLabel('Filter by category');
  await catSel.waitFor({ state: 'visible', timeout: 3000 });
  await catSel.selectOption('RPG');
  await p.waitForTimeout(200);
  assert.equal(await panel().locator('.cf-row').count(), 2);
  await catSel.selectOption('');
  await p.waitForTimeout(200);
  assert.equal(await panel().locator('.cf-row').count(), 6);
  ok('Category filter narrows games and resets cleanly');

  // 2. Switch to Grid view and verify cards + persisted preference
  await toggle.getByRole('button', { name: 'Grid' }).click();
  await p.waitForTimeout(250);
  assert.equal(await panel().locator('.cf-card').count(), 6);
  assert.equal(await panel().locator('.cf-card img').count(), 6);
  assert.equal(await p.evaluate(() => localStorage.getItem('tau.coreFiles.viewMode')), 'grid');
  ok('Grid toggle switches to boxart cover cards and persists preference');

  // Opt-in Select action inside options menu enables border/color card selection in Grid view (no checkboxes)
  await panel().getByRole('button', { name: /More options/ }).first().click();
  await p.waitForTimeout(120);
  await p.getByRole('menuitem', { name: 'Select files' }).click();
  await p.waitForTimeout(150);
  assert.equal(await panel().locator('.cf-card input[type="checkbox"]').count(), 0);
  const pickBtn = panel().getByRole('button', { name: 'Select Boktai 2 (USA).gba' });
  await pickBtn.click();
  await p.waitForTimeout(150);
  assert.equal(await pickBtn.getAttribute('aria-pressed'), 'true');
  assert.equal(await panel().locator('.cf-card.selected').count(), 1);
  assert.match(await panel().locator('.cf-selbar').innerText(), /Remove 1 selected/);
  await pickBtn.click();
  await p.waitForTimeout(120);
  assert.equal(await panel().locator('.cf-card.selected').count(), 0);
  await panel().locator('.cf-selbar').getByRole('button', { name: 'Cancel', exact: true }).click();
  await p.waitForTimeout(150);
  assert.equal(await panel().locator('.cf-selbar').count(), 0);
  ok('Options menu Select files uses border/color selection in Grid view and Cancel inside selbar');

  // Switch back to List view and verify preference updates
  await toggle.getByRole('button', { name: 'List' }).click();
  await p.waitForTimeout(200);
  assert.equal(await panel().locator('.cf-row').count(), 6);
  assert.equal(await p.evaluate(() => localStorage.getItem('tau.coreFiles.viewMode')), 'list');
  ok('List toggle restores compact rows and persists preference');

  // Clicking the last game in a list must open that exact game and stay on it (not jump to index 0).
  await panel().locator('.cf-row', { hasText: 'Zelda - Minish Cap' }).locator('.cf-row-main').click();
  await p.waitForTimeout(500);
  const gv = p.locator('.gv');
  await gv.waitFor({ state: 'visible', timeout: 3000 });
  assert.match(await gv.locator('.gv-title').innerText(), /Zelda - Minish Cap/);
  await gv.getByRole('button', { name: /Back to Files/ }).click();
  await p.waitForTimeout(200);

  // Clicking a game opens the full-page RomM-inspired GameView with coverflow, Overview+Metadata,
  // Files (variations), Media, Notes, Save data (filtered), and Patcher preview.
  await panel().locator('.cf-row', { hasText: 'Boktai 2' }).locator('.cf-row-main').click();
  await p.waitForTimeout(500);
  await gv.waitFor({ state: 'visible', timeout: 3000 });
  assert.match(await gv.locator('.gv-title').innerText(), /Boktai 2/);
  assert.equal(await gv.locator('.gv-cf-slide').count(), 6);
  assert.equal(await gv.locator('.gv-cf-caption').count(), 0);
  assert.equal(await gv.locator('.gv-cf-reflect').count(), 6);
  assert.equal(await gv.locator('.gv-cf-slide.is-active').evaluate((el) => getComputedStyle(el).transform), 'none');
  // The header holds only the game status menu: no artwork or variation actions.
  assert.equal(await gv.locator('.gv-header').getByRole('button', { name: /Change artwork|Add variation|Remove/ }).count(), 0);
  assert.equal(await gv.locator('.gv-panel').getByRole('button', { name: /Change artwork/ }).count(), 1);
  assert.equal(await gv.locator('.gv-panel').getByRole('button', { name: /Add variation|Remove/ }).count(), 0);
  assert.match(await gv.locator('.gv-panel').innerText(), /About & Metadata[\s\S]*Kojima Productions[\s\S]*Nintendo/i);
  ok('Clicking a game opens full-page GameView with crisp titleless Coverflow, Overview action placement, and Metadata');

  // Dragging horizontally across the coverflow updates visual focus immediately while deferring details until release
  const trackBox = await gv.locator('.gv-cf-track').boundingBox();
  assert.ok(trackBox, 'Expected coverflow track bounding box');
  await p.mouse.move(trackBox.x + trackBox.width * 0.65, trackBox.y + trackBox.height * 0.45);
  await p.mouse.down();
  await p.mouse.move(trackBox.x + trackBox.width * 0.65 - 170, trackBox.y + trackBox.height * 0.45, { steps: 10 });
  await p.waitForTimeout(80);
  const midDragFocus = await gv.locator('.gv-cf-slide.is-active button').getAttribute('aria-label');
  assert.doesNotMatch(midDragFocus || '', /Boktai 2/);
  assert.match(await gv.locator('.gv-title').innerText(), /Boktai 2/);
  await p.mouse.up();
  await p.waitForTimeout(450);
  assert.doesNotMatch(await gv.locator('.gv-title').innerText(), /Boktai 2/);
  await gv.locator('.gv-cf-card[aria-label*="Boktai 2"]').click();
  await p.waitForTimeout(400);
  assert.match(await gv.locator('.gv-title').innerText(), /Boktai 2/);
  ok('Dragging across Coverflow switches focused card immediately and updates details on release');

  // Media tab shows cached artwork + filtered Pocket screenshots (only Boktai 2's 5 shots, not all 24)
  await gv.getByRole('tab', { name: /Media/ }).click();
  await p.waitForTimeout(400);
  const mediaText = await gv.locator('.gv-panel').innerText();
  assert.match(mediaText, /Boxart[\s\S]*Title screen[\s\S]*Screenshot/i);
  assert.match(mediaText, /Card screenshots \(5\)/i);
  ok('Media tab shows game artwork and filters Pocket card screenshots to this game');

  // Save data tab filters the core saves to only Boktai 2 (1 RAM save + 1 state, excluding Mother 3)
  await gv.getByRole('tab', { name: /Save data/ }).click();
  await p.waitForTimeout(200);
  const savesText = await gv.locator('.gv-panel').innerText();
  assert.match(savesText, /Boktai 2 \(USA\)\.sav[\s\S]*\.sta/i);
  assert.ok(!/Mother 3/i.test(savesText), 'Expected Mother 3 save to be excluded from Boktai 2 Save data');
  ok('Save data tab filters saves & save states to only the selected game');

  // Notes tab creates, edits, persists in localStorage, and deletes cleanly
  await gv.getByRole('tab', { name: /Notes/ }).click();
  await p.waitForTimeout(150);
  await gv.getByRole('button', { name: 'Add a note' }).click();
  await gv.getByLabel(/Note for Boktai 2/).fill('Use solar sensor outdoors in Chapter 2');
  await gv.getByRole('button', { name: 'Save note' }).click();
  await p.waitForTimeout(150);
  assert.match(await gv.locator('.gv-panel').innerText(), /Use solar sensor outdoors in Chapter 2/);
  assert.ok((await p.evaluate(() => localStorage.getItem('tau.gameNotes')) || '').includes('solar sensor'));
  ok('Notes tab adds and persists local host-only notes');

  // Patcher tab provides live non-destructive IPS/BPS/UPS patching on known ROM platform (GBA)
  await gv.getByRole('tab', { name: /Patcher/ }).click();
  await p.waitForTimeout(150);
  assert.match(await gv.locator('.gv-panel').innerText(), /ROM Patcher for Game Boy Advance[\s\S]*Non-destructive/i);
  await gv.getByPlaceholder('Choose or paste patch path…').fill('/patches/SolarBoost.bps');
  await gv.getByRole('button', { name: 'Preview patch' }).click();
  await gv.locator('.gv-patch-summary').waitFor({ state: 'visible' });
  await gv.getByRole('button', { name: 'Create patched ROM' }).click();
  await gv.locator('.gv-patch-history li').first().waitFor({ state: 'visible' });
  ok('Patcher tab previews and creates non-destructive patched ROMs for known platforms');

  // Coverflow switches games and updates saves/details cleanly
  await gv.getByRole('button', { name: 'Next game' }).click();
  await p.waitForTimeout(350);
  assert.match(await gv.locator('.gv-title').innerText(), /Golden Sun/);
  await gv.getByRole('tab', { name: /Save data/ }).click();
  await p.waitForTimeout(150);
  assert.match(await gv.locator('.gv-panel').innerText(), /No save data for this game yet/i);
  ok('Coverflow navigation switches games and updates Save data cleanly');

  // Clean up test note on Boktai 2 before testing variations
  await gv.getByRole('button', { name: 'Previous game' }).click();
  await p.waitForTimeout(300);
  await gv.getByRole('tab', { name: /Notes/ }).click();
  await gv.getByRole('button', { name: 'Delete' }).click();
  await p.waitForTimeout(150);

  // Return to Files list and confirm Saves tab counter and Core tab with Remove core are accessible
  await gv.getByRole('button', { name: /Back to Files/ }).click();
  await p.waitForTimeout(250);
  assert.equal(await panel().getByText(/^On this card$/i).count(), 0);
  assert.match(await p.getByRole('tab', { name: /^Saves/ }).innerText(), /Saves\s*3/);
  await p.getByRole('tab', { name: 'Core' }).click();
  await p.waitForTimeout(200);
  assert.equal(await panel().getByRole('button', { name: /Remove core/ }).count(), 1);
  await p.getByRole('tab', { name: 'Files' }).click();
  await p.waitForTimeout(150);
  ok('Back to Files restores Files tab without duplication, keeps Saves tab counter, and Core tab retains Remove core');

  // Test variation grouping (regions, 1.* / Rev versions, Patched tags)
  await p.evaluate(() => {
    window.__tauMock.addMockRoms([
      'Boktai 2 (Europe) (En,Fr,De) (Rev 1).gba',
      'Boktai 2 (Japan) (v1.1) [T-En] [Patched].gba',
    ]);
  });
  await p.locator('nav .nav-group', { hasText: 'Cores' }).click();
  await p.waitForTimeout(250);
  await p.locator('.ov-card', { hasText: 'Game Boy Advance' }).click();
  await p.waitForTimeout(250);
  await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).click();
  await p.waitForTimeout(500);
  await panel().locator('.cf-row', { hasText: 'Boktai 2' }).first().locator('.cf-row-main').click();
  await p.waitForTimeout(400);
  await gv.getByRole('tab', { name: /Files 3/ }).click();
  await p.waitForTimeout(200);
  const filesVarText = await gv.locator('.gv-panel').innerText();
  assert.equal(await gv.locator('.gv-panel').getByRole('button', { name: /Add variation/ }).count(), 1);
  assert.equal(await gv.locator('.gv-panel').getByRole('button', { name: /Remove/ }).count(), 3);
  assert.match(filesVarText, /3 variations/i);
  assert.match(filesVarText, /Rev 1/i);
  assert.match(filesVarText, /v1\.1/i);
  assert.match(filesVarText, /Patched/i);
  assert.match(filesVarText, /Europe/i);
  await gv.getByRole('button', { name: /Patched \/ Hacks \(1\)/ }).click();
  await p.waitForTimeout(150);
  assert.equal(await gv.locator('.gv-var-list li').count(), 1);
  ok('Files tab groups regions, 1.*/Rev versions, and patched builds as variations with working filters');

  await gv.getByRole('button', { name: /Back to Files/ }).click();
  await p.waitForTimeout(200);
  await p.evaluate(() => window.__tauMock.resetMockRoms());
  await p.locator('nav .nav-group', { hasText: 'Cores' }).click();
  await p.waitForTimeout(250);
  await p.locator('.ov-card', { hasText: 'Game Boy Advance' }).click();
  await p.waitForTimeout(250);
  await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).click();
  await p.waitForTimeout(450);

  // 3. Open GameArtworkPickerSheet on Boktai 2
  await panel().getByRole('button', { name: 'Change artwork for Boktai 2 (USA).gba' }).click();
  const dialog = p.getByRole('dialog', { name: /Boktai 2/ });
  await dialog.waitFor({ state: 'visible', timeout: 3000 });
  await p.waitForSelector('.gart-opt', { timeout: 5000 });
  assert.equal(await dialog.locator('.gart-opt').count(), 3);
  ok('Game artwork picker opens and loads Libretro candidates');

  // Switch artwork kind to Title screen & search custom query
  await dialog.getByRole('group', { name: 'Artwork type' }).getByRole('button', { name: 'Title screen' }).click();
  await p.waitForTimeout(300);
  await dialog.getByLabel('Game title to search').fill('Boktai Solar Boy');
  await dialog.getByRole('button', { name: 'Search' }).click();
  await p.waitForTimeout(300);
  assert.match(await dialog.locator('.gart-opt').first().innerText(), /Boktai Solar Boy/);
  ok('Switching artwork kind and searching Libretro updates candidates');

  // Pick second candidate and apply override
  await dialog.locator('.gart-opt').nth(1).click();
  await dialog.getByRole('button', { name: 'Use selected artwork' }).click();
  await dialog.waitFor({ state: 'detached', timeout: 3000 });
  ok('Applying a Libretro candidate saves override and closes picker');

  // Verify the updated image reflects the override, then reopen and reset to automatic
  const boktaiThumb = await panel().locator('.cf-row', { hasText: 'Boktai 2' }).locator('.cf-thumb').getAttribute('src');
  assert.ok(decodeURIComponent(boktaiThumb || '').includes('TITLE OVERRIDE'), 'Expected updated override badge in mock SVG');

  await panel().getByRole('button', { name: 'Change artwork for Boktai 2 (USA).gba' }).click();
  await dialog.waitFor({ state: 'visible', timeout: 3000 });
  const resetBtn = dialog.getByRole('button', { name: 'Reset to automatic' });
  assert.equal(await resetBtn.isVisible(), true);
  await resetBtn.click();
  await dialog.waitFor({ state: 'detached', timeout: 3000 });
  await p.waitForTimeout(300);
  const restoredThumb = await panel().locator('.cf-row', { hasText: 'Boktai 2' }).locator('.cf-thumb').getAttribute('src');
  assert.ok(decodeURIComponent(restoredThumb || '').includes('GBA · BOXART'), 'Expected automatic artwork after reset');
  ok('Reset to automatic clears override and restores automatic Libretro art');

  assert.deepEqual(errors, [], errors.join(' | '));
  ok('no page errors and no unmocked commands');
  await b.close();
  console.log(`\n${passed} checks passed`);
})().catch((e) => { console.error('\nFAILED:', e.message); process.exit(1); });

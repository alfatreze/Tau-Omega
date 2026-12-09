// Behaviour checks for M3 Modular Hardware/Stack Packs (Marketplace `Systems & Packs`),
// Card Setup Wizard (`DSpico` + blank card), `CardsView` descriptor target summary,
// Library `1G1R` filtering, optional `RomM` server connection, and 3-way Save Sync.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');

const findBrowser = () => {
  for (const p of [
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
  ]) {
    if (fs.existsSync(p)) return p;
  }
  return undefined;
};

let passed = 0;
const ok = (msg) => {
  passed++;
  console.log('ok - ' + msg);
};

(async () => {
  const baseUrl = process.env.UI || process.env.URL || 'http://localhost:5173';
  const executablePath = process.env.CHROMIUM_PATH || findBrowser();
  const browser = await chromium.launch({ executablePath });
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const p = await ctx.newPage();

  const errors = [];
  p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  p.on('console', (m) => {
    const text = m.text();
    if (m.type() === 'error') errors.push(`console.error: ${text}`);
    else if (text.includes('[dev-mock] unmocked')) errors.push(`console.warn: ${text}`);
  });

  // 1. Marketplace: Cores default + Systems & Packs management + modular FirmwarePanel gating
  await p.goto(baseUrl, { waitUntil: 'networkidle' });
  const fwPanel = p.locator('[data-testid="firmware-panel"]');
  await fwPanel.waitFor({ state: 'visible' });
  const initialUpdaterLabels = await fwPanel.getByRole('group', { name: 'Installed system updaters' }).locator('button').allInnerTexts();
  assert.deepEqual(initialUpdaterLabels.map((s) => s.trim()), ['Pocket']);
  ok('FirmwarePanel initially lists only Pocket when optional packs are disabled');

  await p.locator('#sidebar nav > button[aria-label="Marketplace"]').click();
  await p.locator('#market-title').waitFor({ state: 'visible' });

  const deviceSwitch = p.locator('[data-testid="mk-device-switch"]');
  await deviceSwitch.waitFor({ state: 'visible' });
  assert.equal(await deviceSwitch.locator('[data-testid="mk-device-analogue_pocket"]').count(), 1);
  assert.equal(await deviceSwitch.locator('[data-testid="mk-device-gamebub"]').count(), 0);
  ok('Marketplace defaults to Analogue Pocket only in Cores view');

  await p.getByRole('tab', { name: 'Systems & Packs' }).click();
  const pocketCard = p.locator('[data-testid="pack-card-analogue_pocket"]');
  const gamebubCard = p.locator('[data-testid="pack-card-game_bub"]');
  const dspicoCard = p.locator('[data-testid="pack-card-dspico"]');
  const picoCard = p.locator('[data-testid="pack-card-pico_loader"]');

  await pocketCard.waitFor({ state: 'visible' });
  assert.ok((await pocketCard.innerText()).includes('Enabled'), 'Pocket enabled by default');
  assert.ok((await gamebubCard.innerText()).includes('Available'), 'Game Bub disabled by default');
  assert.ok((await dspicoCard.innerText()).includes('Available'), 'DSpico disabled by default');
  assert.ok((await picoCard.innerText()).includes('Available'), 'Pico Loader disabled by default');
  ok('Systems & Packs shows Analogue Pocket Enabled and Game Bub/DSpico/Pico Loader Available');

  // Disabling last hardware system (Pocket) must be blocked with an alert
  await pocketCard.getByRole('button', { name: 'Disable' }).click();
  const alertText = await p.locator('.mk-packs [role="alert"]').innerText();
  assert.ok(alertText.includes('Analogue Pocket'), 'Last-system disable block alert shown');
  assert.ok((await pocketCard.innerText()).includes('Enabled'), 'Pocket stays Enabled');
  ok('Disabling Analogue Pocket when no other hardware is enabled is blocked with alert');

  // Enabling DSpico automatically enables its compatible Pico Loader stack
  await dspicoCard.getByRole('button', { name: 'Enable' }).click();
  await p.waitForFunction(() => {
    const ds = document.querySelector('[data-testid="pack-card-dspico"]')?.textContent ?? '';
    const pl = document.querySelector('[data-testid="pack-card-pico_loader"]')?.textContent ?? '';
    return ds.includes('Enabled') && pl.includes('Enabled');
  });
  ok('Enabling DSpico enables both DSpico and Pico Loader');

  // FirmwarePanel dynamically exposes Pocket + DSpico (without Game Bub yet)
  await p.locator('#sidebar nav > button[aria-label="Card"]').click();
  await fwPanel.waitFor({ state: 'visible' });
  const twoUpdaters = await fwPanel.getByRole('group', { name: 'Installed system updaters' }).locator('button').allInnerTexts();
  assert.equal(twoUpdaters.length, 2);
  assert.ok(twoUpdaters[0].includes('Pocket') && twoUpdaters[1].includes('DSpico'));
  assert.ok(!twoUpdaters.some((t) => t.includes('Game Bub')), 'Game Bub updater hidden while disabled');
  await fwPanel.getByRole('group', { name: 'Installed system updaters' }).getByRole('button', { name: /DSpico/ }).click();
  assert.match(await fwPanel.locator('#fw-title').innerText(), /DSpico firmware/);
  assert.match(await fwPanel.innerText(), /RPI-RP2/);
  await fwPanel.getByRole('group', { name: 'Installed system updaters' }).getByRole('button', { name: /Pocket/ }).click();
  assert.match(await fwPanel.locator('#fw-title').innerText(), /Analogue Pocket firmware/);
  ok('FirmwarePanel switches between Pocket and DSpico when DSpico is enabled');

  // Enable Game Bub too and verify FirmwarePanel exposes all 3 modules
  await p.locator('#sidebar nav > button[aria-label="Marketplace"]').click();
  await p.getByRole('tab', { name: 'Systems & Packs' }).click();
  await gamebubCard.getByRole('button', { name: 'Enable' }).click();
  await p.waitForFunction(() =>
    (document.querySelector('[data-testid="pack-card-game_bub"]')?.textContent ?? '').includes('Enabled'),
  );
  await p.locator('#sidebar nav > button[aria-label="Card"]').click();
  await fwPanel.waitFor({ state: 'visible' });
  const threeUpdaters = await fwPanel.getByRole('group', { name: 'Installed system updaters' }).locator('button').allInnerTexts();
  assert.equal(threeUpdaters.length, 3);
  await fwPanel.getByRole('group', { name: 'Installed system updaters' }).getByRole('button', { name: /Game Bub/ }).click();
  assert.match(await fwPanel.locator('#fw-title').innerText(), /Game Bub firmware/);
  assert.match(await fwPanel.innerText(), /USB update drive not connected/);
  ok('FirmwarePanel exposes and switches to Game Bub once Game Bub pack is enabled');

  // 2. Silent high-confidence auto-bind + DSpico Card View (?card=/Volumes/DSPICO)
  await p.goto(`${baseUrl}?card=${encodeURIComponent('/Volumes/DSPICO')}`, { waitUntil: 'networkidle' });
  const wizDialog = p.getByRole('dialog', { name: 'Identify & confirm card system' });
  const targetSummary = p.locator('[data-testid="card-target-summary"]');
  await targetSummary.waitFor({ state: 'visible' });
  assert.equal(await wizDialog.count(), 0, 'High-confidence DSpico card auto-binds silently without opening wizard');

  const summaryText = await targetSummary.innerText();
  assert.ok(summaryText.includes('DSpico'), 'Summary shows DSpico');
  assert.ok(summaryText.includes('Pico Loader'), 'Summary shows Pico Loader');
  assert.ok(summaryText.includes('14 ROMs · 6 saves'), 'Summary shows ROM and save counts');
  assert.ok(/required loader files/i.test(summaryText), 'Summary shows loader checklist');
  assert.ok(summaryText.includes('_picoboot.nds') && summaryText.includes('_pico/savelist.bin'), 'Checklist lists loader files');
  assert.ok(summaryText.includes('DSpico.uf2') && summaryText.includes('RPI-RP2'), 'Summary shows UF2 firmware hint');
  assert.ok(!summaryText.includes('0 cores installed'), 'Does not render multi-core 0 cores installed');
  ok('High-confidence DSpico card auto-binds silently and renders descriptor target summary immediately');

  // SystemAlertsHost renders scoped DSpico banner immediately and omits Pocket / Game Bub alerts
  const dspicoAlert = p.locator('[data-system-alert="dspico"]');
  await dspicoAlert.waitFor({ state: 'visible' });
  assert.match(await dspicoAlert.innerText(), /DSpico card active \(14 ROMs\)/);
  assert.equal(await p.locator('[data-system-alert="game_bub"]').count(), 0);
  await dspicoAlert.getByRole('button', { name: 'DSpico updater' }).click();
  await fwPanel.locator('#fw-title', { hasText: 'DSpico firmware' }).waitFor({ state: 'visible', timeout: 5000 });
  ok('SystemAlertsHost renders scoped DSpico alert banner and links to DSpico updater');

  // Change system still opens Card Setup Wizard showing high-confidence detection banner, and Escape closes it
  await p.locator('[data-testid="card-bind-bar"]').getByRole('button', { name: 'Change system' }).click();
  await wizDialog.waitFor({ state: 'visible' });
  const banner = wizDialog.locator('[data-testid="wiz-detect-banner"]');
  await banner.waitFor({ state: 'visible' });
  const bannerText = await banner.innerText();
  assert.ok(bannerText.toLowerCase().includes('high confidence'), `Expected high confidence, got: ${bannerText}`);
  assert.ok(bannerText.includes('_picoboot.nds'));
  assert.ok(bannerText.includes('picoLoader9.bin'));
  assert.ok(bannerText.includes('aplist.bin'));
  await p.keyboard.press('Escape');
  await wizDialog.waitFor({ state: 'hidden' });
  ok('Change system opens Card Setup Wizard with high-confidence markers and Escape closes it');

  // 3. Blank Card Wizard flow (?card=/Volumes/BLANK_SD)
  await p.goto(`${baseUrl}?card=${encodeURIComponent('/Volumes/BLANK_SD')}`, { waitUntil: 'networkidle' });
  await wizDialog.waitFor({ state: 'visible' });
  const blankText = await wizDialog.innerText();
  assert.ok(blankText.includes('No known system markers found yet'), 'Blank card notice shown');
  const hwSelect = wizDialog.getByLabel('Hardware device');
  await hwSelect.selectOption('dspico');
  const keepRadio = wizDialog.locator('input[name="wiz-layout"][value="keep_existing"]');
  const prepRadio = wizDialog.locator('input[name="wiz-layout"][value="prepared_blank"]');
  assert.equal(await keepRadio.isChecked(), true, 'Keep existing files selected by default');
  await prepRadio.check();
  assert.equal(await prepRadio.isChecked(), true, 'Prepare card folders selectable');
  await wizDialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  await wizDialog.waitFor({ state: 'hidden' });
  ok('Blank card wizard supports hardware selection and Keep existing vs Prepare card folders');

  // Confirming Game Bub on blank card switches SystemAlertsHost to scoped Game Bub banner
  await p.locator('[data-testid="card-bind-bar"]').getByRole('button', { name: 'Change system' }).click();
  await wizDialog.waitFor({ state: 'visible' });
  await wizDialog.getByLabel('Hardware device').selectOption('game_bub');
  await wizDialog.getByRole('button', { name: 'Confirm system' }).click();
  await wizDialog.waitFor({ state: 'hidden' });
  const gamebubAlert = p.locator('[data-system-alert="game_bub"]');
  await gamebubAlert.waitFor({ state: 'visible' });
  assert.match(await gamebubAlert.innerText(), /1\.0\.3\+/);
  assert.equal(await p.locator('[data-system-alert="dspico"]').count(), 0);
  await gamebubAlert.getByRole('button', { name: 'Open Game Bub updater' }).click();
  await fwPanel.getByRole('group', { name: 'Installed system updaters' }).getByRole('button', { name: /Game Bub/ }).click();
  assert.match(await fwPanel.locator('#fw-title').innerText(), /Game Bub firmware/);
  ok('SystemAlertsHost switches to scoped Game Bub alert banner when Game Bub target is active');

  // 4. Library 1G1R, RomM Connect, and 3-Way Save Sync
  await p.goto(baseUrl, { waitUntil: 'networkidle' });
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await p.locator('#libv-title').waitFor({ state: 'visible' });

  const platBrowser = p.locator('[data-testid="lib-platform-browser"]');
  await platBrowser.waitFor({ state: 'visible' });
  assert.equal(await platBrowser.locator('[data-testid="lib-platform-card"]').count(), 3, 'Expected 3 initial Library platforms');

  await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="nds"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="nds"]').waitFor({ state: 'visible' });
  const platTagsText = await p.locator('.cp-tags').innerText();
  assert.ok(platTagsText.includes('1 game') && platTagsText.includes('2 ROMs'), `Expected 1 game / 2 ROMs on NDS, got: ${platTagsText}`);

  const mkCard = p.locator('.cf-card', { hasText: 'Mario Kart DS' });
  await mkCard.waitFor({ state: 'visible' });
  assert.ok((await mkCard.innerText()).includes('2 variants'));

  // 1G1R Filter toggle on/off non-destructively
  await p.getByRole('button', { name: '1G1R', exact: true }).click();
  const oneG1rSummary = p.locator('[data-testid="one-g1r-summary"]');
  await oneG1rSummary.waitFor({ state: 'visible' });
  assert.ok((await oneG1rSummary.innerText()).includes('3 of 4 ROMs'), `Expected 3 of 4 ROMs, got: ${await oneG1rSummary.innerText()}`);

  await p.getByRole('button', { name: '1G1R On', exact: true }).click();
  await oneG1rSummary.waitFor({ state: 'hidden' });

  await p.locator('button[aria-label="Open details for Mario Kart DS"]').click();
  await p.locator('#libv-detail-title', { hasText: 'Mario Kart DS' }).waitFor({ state: 'visible' });
  await p.getByRole('tablist', { name: 'Library game sections' }).getByRole('tab', { name: /Variants/ }).click();
  const variantsCard = p.locator('[data-testid="libv-variants"]');
  await variantsCard.waitFor({ state: 'visible' });
  assert.ok((await variantsCard.innerText()).includes('Detected variants (2)'));
  assert.ok((await variantsCard.innerText()).includes('Mario Kart DS (USA)'));
  assert.ok((await variantsCard.innerText()).includes('Mario Kart DS (Japan)'));
  ok('1G1R filter non-destructively narrows to 3 of 4 ROMs and Variants card lists both Mario Kart DS variants');

  // Connect RomM validation & sync via Settings -> Library (`Manage sources`)
  await p.locator('[data-testid="lib-back-to-platforms"]').click();
  await platBrowser.waitFor({ state: 'visible' });
  assert.equal(await p.getByRole('button', { name: 'Connect RomM' }).count(), 0, 'Configured LibraryView hides inline Connect RomM');
  await p.getByRole('button', { name: 'Manage sources' }).click();
  const libProviders = p.locator('[data-testid="library-providers-settings"]');
  await libProviders.waitFor({ state: 'visible' });

  const rommForm = libProviders.locator('[aria-label="Connect RomM server"]');
  await rommForm.waitFor({ state: 'visible' });

  await rommForm.getByRole('button', { name: 'Sync RomM library' }).click();
  const emptyErr = await rommForm.locator('[role="status"]').innerText();
  assert.ok(emptyErr.includes('Enter a RomM server URL'), `Expected validation message, got: ${emptyErr}`);

  await rommForm.getByLabel('RomM server label').fill('Test RomM');
  await rommForm.getByLabel('RomM server URL').fill('http://romm.local:8080');
  await rommForm.getByLabel('RomM API token').fill('tok-secret-123');
  await rommForm.getByRole('button', { name: 'Sync RomM library' }).click();
  await rommForm.locator('[role="status"]').filter({ hasText: /Connected to Test RomM/ }).waitFor({ state: 'visible' });

  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await platBrowser.waitFor({ state: 'visible' });
  await platBrowser.locator('[data-testid="lib-platform-card"][data-platform-id="nds"]').click();
  await p.locator('.cp-tags').filter({ hasText: '2 games' }).waitFor({ state: 'visible' });
  assert.ok((await p.locator('.cp-tags').innerText()).includes('3 ROMs'));
  assert.ok((await p.locator('.cf-grid').innerText()).includes('Pokemon HeartGold Version'));
  ok('Settings -> Library validates empty RomM URL, syncs RomM source, and populates Library');

  // 3-Way Save Sync card (Save data tab)
  await p.locator('button[aria-label="Open details for Pokemon HeartGold Version"]').click();
  await p.locator('#libv-detail-title', { hasText: 'Pokemon HeartGold Version' }).waitFor({ state: 'visible' });
  await p.getByRole('tablist', { name: 'Library game sections' }).getByRole('tab', { name: /Save data/ }).click();
  const saveCard = p.locator('[data-testid="save-sync-card"]');
  await saveCard.waitFor({ state: 'visible' });
  await saveCard.getByRole('button', { name: 'Preview save sync' }).click();
  await saveCard.getByText('card_newer').waitFor({ state: 'visible' });
  await saveCard.getByRole('button', { name: 'Copy Card → Vault' }).click();
  await saveCard.getByText('in_sync').waitFor({ state: 'visible' });
  ok('3-way save sync previews card_newer and transitions to in_sync on Copy Card -> Vault');

  assert.deepEqual(errors, [], `No console/page/unmocked errors expected, got: ${errors.join('; ')}`);
  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((err) => {
  console.error(err);
  process.exit(1);
});

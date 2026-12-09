// Behaviour checks for Library 3-pane tabbed detail (`Overview`, `Variants`, `Media`, `Notes`),
// multi-select batch send (`LibrarySendModal`), shared cross-view notes (`gameNotesStore`),
// and on-demand Library -> Card/Core pull sync (`LibraryPullModal` in CoreFilesTab & GameView).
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

  await p.goto(baseUrl, { waitUntil: 'networkidle' });

  // 1. Open Library -> GBA -> Golden Sun, inspect Overview + Variants + Media + add a local note in Notes
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await p.locator('#libv-title').waitFor({ state: 'visible' });
  await p.locator('[data-testid="lib-platform-browser"]').waitFor({ state: 'visible' });
  await p.locator('[data-testid="lib-platform-card"][data-platform-id="gba"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="gba"]').waitFor({ state: 'visible' });
  await p.locator('button[aria-label="Open details for Golden Sun"]').click();
  await p.locator('#libv-detail-title', { hasText: 'Golden Sun' }).waitFor({ state: 'visible' });

  const detailTabs = p.getByRole('tablist', { name: 'Library game sections' });
  await detailTabs.waitFor({ state: 'visible' });
  await p.locator('.libv-card', { hasText: 'About & Metadata' }).waitFor({ state: 'visible' });
  await p.locator('.libv-card', { hasText: 'Layer-2 content identity' }).waitFor({ state: 'visible' });

  await detailTabs.getByRole('tab', { name: /Variants/ }).click();
  await p.locator('[data-testid="libv-variants"]').waitFor({ state: 'visible' });

  await detailTabs.getByRole('tab', { name: /Media/ }).click();
  await p.locator('.libv-card', { hasText: 'Artwork & Screenshots' }).waitFor({ state: 'visible' });
  await p.getByRole('button', { name: 'Change artwork…' }).first().waitFor({ state: 'visible' });

  await detailTabs.getByRole('tab', { name: /Notes/ }).click();
  const libNotesCard = p.locator('[data-testid="libv-notes-card"]');
  await libNotesCard.waitFor({ state: 'visible' });
  await libNotesCard.getByRole('button', { name: 'Add note' }).click();
  const noteText = 'Cross-view note: Venus Lighthouse boss prep';
  await libNotesCard.getByLabel('New game note').fill(noteText);
  await libNotesCard.getByRole('button', { name: 'Save note' }).click();
  await libNotesCard.getByText(noteText).waitFor({ state: 'visible' });
  ok('Library detail tabs (Overview, Variants, Media, Notes) work and save a local note on Golden Sun');

  // 2. Select Mario Kart DS (2 variants) -> Send to card / core… -> toggle variant mode -> Queue for reconnect
  await p.locator('[data-testid="lib-back-to-platforms"]').click();
  await p.locator('[data-testid="lib-platform-card"][data-platform-id="nds"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="nds"]').waitFor({ state: 'visible' });
  await p.getByRole('button', { name: 'Select games' }).click();
  await p.locator('button[aria-label="Select Mario Kart DS"]').click();

  const selBar = p.locator('.cf-selbar');
  await selBar.waitFor({ state: 'visible' });
  assert.ok((await selBar.innerText()).includes('1 selected'));
  await selBar.getByRole('button', { name: /Send 1 to card \/ core/ }).click();

  const sendModal = p.locator('[data-testid="library-send-modal"]');
  await sendModal.waitFor({ state: 'visible' });
  assert.ok((await sendModal.locator('.lsm-summary').innerText()).includes('1 file'), 'Primary mode defaults to 1 file');

  await sendModal.locator('input[name="lsm-vmode"][value="all"]').check();
  assert.ok((await sendModal.locator('.lsm-summary').innerText()).includes('2 files'), 'All variants mode includes 2 files');
  await sendModal.locator('input[name="lsm-vmode"][value="primary"]').check();
  assert.ok((await sendModal.locator('.lsm-summary').innerText()).includes('1 file'));

  await p.getByRole('button', { name: 'Queue for reconnect' }).click();
  await sendModal.waitFor({ state: 'hidden' });
  await p.locator('[data-testid="lib-back-to-platforms"]').click();
  const queueList = p.locator('[data-testid="offline-intent-queue-list"]');
  await queueList.waitFor({ state: 'visible' });
  assert.ok((await queueList.locator('[data-testid="queued-intent-row"]').count()) >= 1, 'Queued intents appear in list');
  ok('Multi-select batch Send modal toggles Primary vs All variants and queues offline intents');

  // Send Chrono Trigger immediately to connected card (leaving Golden Sun untouched for step 3 pull check)
  await p.locator('[data-testid="lib-platform-card"][data-platform-id="snes"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="snes"]').waitFor({ state: 'visible' });
  await p.locator('button[aria-label="Open details for Chrono Trigger"]').click();
  await p.locator('#libv-detail-title', { hasText: 'Chrono Trigger' }).waitFor({ state: 'visible' });
  await p.locator('.hero-actions').getByRole('button', { name: 'Send to card / core…' }).click();
  await sendModal.waitFor({ state: 'visible' });
  assert.ok((await sendModal.innerText()).includes('Connected'), 'Target card shows Connected badge');
  const sendNowBtn = p.getByRole('button', { name: 'Send to card now' });
  assert.equal(await sendNowBtn.isDisabled(), false, 'Send to card now enabled when connected');
  await sendNowBtn.click();
  await sendModal.waitFor({ state: 'hidden' });
  await p.locator('.libv-notice[role="status"]', { hasText: /Sent to/ }).waitFor({ state: 'visible' });
  ok('Send to card now executes immediate transfer on a connected card');

  // 3. Navigate to Cores -> Game Boy Advance -> Spiritualized.GBA
  await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
  await p.locator('.ov-card', { hasText: 'Game Boy Advance' }).click();
  await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).click();

  // Confirm cf-pull-library-btn opens LibraryPullModal cleanly and closes
  const pullFolderBtn = p.locator('[data-testid="cf-pull-library-btn"]').first();
  await pullFolderBtn.waitFor({ state: 'visible' });
  await pullFolderBtn.click();
  const pullModal = p.locator('[data-testid="library-pull-modal"]');
  await pullModal.waitFor({ state: 'visible' });
  await p.keyboard.press('Escape');
  await pullModal.waitFor({ state: 'hidden' });
  ok('CoreFilesTab Pull from Library button opens and closes LibraryPullModal cleanly');

  // Open Golden Sun (GameView), verify shared note from Library appears in Notes tab
  await p.locator('.cf-row', { hasText: 'Golden Sun' }).first().locator('.cf-row-main').click();
  const gv = p.locator('.gv');
  await gv.waitFor({ state: 'visible' });
  await gv.getByRole('tab', { name: /Notes/ }).click();
  await gv.getByText(noteText).waitFor({ state: 'visible' });
  ok('Library note added on Golden Sun automatically appears in GameView Notes tab');

  // Verify gv-sync-library-btn shows (1 new), pull Golden Sun (USA, Europe).gba, and verify 2 variations
  const syncBtn = gv.locator('[data-testid="gv-sync-library-btn"]');
  await syncBtn.waitFor({ state: 'visible' });
  assert.ok((await syncBtn.innerText()).includes('Sync from Library (1 new)'), `Expected (1 new), got: ${await syncBtn.innerText()}`);
  await syncBtn.click();

  await pullModal.waitFor({ state: 'visible' });
  const pullRow = pullModal.locator('[data-testid="lpm-row"]', { hasText: 'Golden Sun (USA, Europe).gba' });
  await pullRow.waitFor({ state: 'visible' });
  assert.ok((await pullRow.innerText()).includes('New in Library'));
  await p.getByRole('button', { name: 'Pull 1 ROM to card' }).click();
  await pullModal.waitFor({ state: 'hidden' });

  await gv.getByText('2 variations').waitFor({ state: 'visible' });
  await p.waitForFunction(() => {
    const btn = document.querySelector('[data-testid="gv-sync-library-btn"]');
    return btn && btn.textContent && btn.textContent.trim() === 'Sync from Library';
  });
  ok('GameView Sync from Library pulls missing variant, updates to 2 variations, and clears (1 new)');

  assert.deepEqual(errors, [], `No console/page/unmocked errors expected, got: ${errors.join('; ')}`);
  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((err) => {
  console.error(err);
  process.exit(1);
});

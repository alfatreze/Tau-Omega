// Behaviour checks for Offline Intent queueing (`LibraryView`) and auto-reconciliation
// on card reconnect (`SystemAlertsHost` + `OfflineReconcileModal`).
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

  // a) Open app, go to Library -> GBA -> Golden Sun, verify offline-intent-queue-card and default dest path
  await p.goto(baseUrl, { waitUntil: 'networkidle' });
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await p.locator('#libv-title').waitFor({ state: 'visible' });
  await p.locator('[data-testid="lib-platform-browser"]').waitFor({ state: 'visible' });
  await p.locator('[data-testid="lib-platform-card"][data-platform-id="gba"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="gba"]').waitFor({ state: 'visible' });
  await p.locator('button[aria-label="Open details for Golden Sun"]').click();
  await p.locator('#libv-detail-title', { hasText: 'Golden Sun' }).waitFor({ state: 'visible' });

  const queueCard = p.locator('[data-testid="offline-intent-queue-card"]');
  await queueCard.waitFor({ state: 'visible' });
  const destInput = queueCard.getByLabel('Destination path on card');
  const defaultDest = await destInput.inputValue();
  assert.match(defaultDest, /^Assets\/[^/]+\/common\/.+/, `Expected Pocket default dest, got: ${defaultDest}`);
  ok('LibraryPlatformDetail renders offline-intent-queue-card with Pocket default destination');

  // b) Queue an item via UI -> return to Library overview -> confirm queued-intent-row renders -> Dismiss -> disappears
  await queueCard.getByRole('button', { name: 'Queue to card' }).click();
  await queueCard.locator('[role="status"]', { hasText: /Queued/ }).waitFor({ state: 'visible' });
  await p.locator('[data-testid="lib-back-to-platforms"]').click();
  const queueList = p.locator('[data-testid="offline-intent-queue-list"]');
  await queueList.waitFor({ state: 'visible' });
  assert.equal(await queueList.locator('[data-testid="queued-intent-row"]').count(), 1);
  ok('Queue to card adds item to queued offline intents list');

  await queueList.locator('[data-testid="queued-intent-row"]').first().getByRole('button', { name: 'Dismiss' }).click();
  await queueList.waitFor({ state: 'hidden' });
  ok('Dismiss removes queued intent from the list');

  // c) Queue one normal UI item plus [conflict], [satisfied], and [missing] markers
  await p.locator('[data-testid="lib-platform-card"][data-platform-id="gba"]').click();
  await p.locator('[data-testid="lib-platform-detail"][data-platform-id="gba"]').waitFor({ state: 'visible' });
  await p.locator('button[aria-label="Open details for Golden Sun"]').click();
  await queueCard.waitFor({ state: 'visible' });
  await queueCard.getByRole('button', { name: 'Queue to card' }).click();
  await queueCard.locator('[role="status"]', { hasText: /Queued/ }).waitFor({ state: 'visible' });

  await p.evaluate(async () => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    await invoke('offline_intent_queue', {
      cardKey: '/Volumes/Pocket',
      cardLabel: 'Pocket',
      targetId: 'analogue_pocket',
      opKind: 'copy_to_card',
      title: 'Advance Wars [conflict]',
      sourcePath: '/Users/me/Vault/gba/Advance Wars (USA).gba',
      destRelPath: 'Assets/gba/common/Advance Wars (USA).gba',
    });
    await invoke('offline_intent_queue', {
      cardKey: '/Volumes/Pocket',
      cardLabel: 'Pocket',
      targetId: 'analogue_pocket',
      opKind: 'copy_to_card',
      title: 'Golden Sun [satisfied]',
      sourcePath: '/Users/me/Vault/gba/Golden Sun (USA).gba',
      destRelPath: 'Assets/gba/common/Golden Sun (USA).gba',
    });
    await invoke('offline_intent_queue', {
      cardKey: '/Volumes/Pocket',
      cardLabel: 'Pocket',
      targetId: 'analogue_pocket',
      opKind: 'copy_to_card',
      title: 'Mother 3 [missing]',
      sourcePath: '/Users/me/Vault/gba/Mother 3.gba',
      destRelPath: 'Assets/gba/common/Mother 3.gba',
    });
  });
  ok('queued Ready, [conflict], [satisfied], and [missing] intents for Pocket card');

  // d) Navigate to Cards view and trigger card refresh/reconnect -> SystemAlertsHost banner appears
  await p.locator('#sidebar nav > button[aria-label="Card"]').click();
  await p.locator('#cards').waitFor({ state: 'visible' });
  await p.locator('.known-card', { hasText: 'Pocket' }).first().click();

  const alertBar = p.locator('[data-system-alert="offline_intent"]');
  await alertBar.waitFor({ state: 'visible' });
  const alertText = await alertBar.innerText();
  assert.match(alertText, /4 queued offline changes for Pocket/);
  assert.match(alertText, /1 ready, 1 conflict\(s\), 1 already on card/);
  ok('reconnecting bound Pocket card displays scoped offline_intent alert in SystemAlertsHost');

  // e) Review & Reconcile modal: verify verdicts, drift toggle, and Apply
  await alertBar.getByRole('button', { name: 'Review & Reconcile…' }).click();
  const modal = p.getByRole('dialog', { name: 'Reconcile queued changes for Pocket' });
  await modal.waitFor({ state: 'visible' });

  const listText = await modal.locator('.or-list').innerText();
  for (const label of ['Ready', 'Drift conflict', 'Already on card', 'Missing source']) {
    assert.ok(listText.includes(label), `Expected verdict badge "${label}" in modal list: ${listText}`);
  }
  ok('OfflineReconcileModal displays Ready, Drift conflict, Already on card, and Missing source badges');

  const applyBtn = modal.locator('footer button.primary');
  assert.equal((await applyBtn.innerText()).trim(), 'Apply 2 changes to card');
  await modal.getByLabel(/Overwrite drift conflicts/).check();
  assert.equal((await applyBtn.innerText()).trim(), 'Apply 3 changes to card');
  ok('toggling Overwrite drift conflicts updates primary Apply button count from 2 to 3');

  await applyBtn.click();
  await modal.waitFor({ state: 'hidden' });

  const note = p.locator('.sys-reconcile-note');
  await note.waitFor({ state: 'visible' });
  assert.match(await note.innerText(), /Reconciliation complete: 2 applied, 1 already on card\./);
  ok('applying reconciliation closes modal and shows Reconciliation complete summary');

  // The blocked [missing] item remains queued until dismissed
  assert.match(await alertBar.innerText(), /1 queued offline change for Pocket: 0 ready/);
  await alertBar.getByRole('button', { name: 'Review & Reconcile…' }).click();
  await modal.waitFor({ state: 'visible' });
  await modal.getByRole('button', { name: 'Dismiss' }).click();
  await modal.waitFor({ state: 'hidden' });
  await alertBar.waitFor({ state: 'hidden' });
  ok('dismissing remaining blocked item closes modal and clears offline_intent alert');

  assert.deepEqual(errors, [], `No console/page/unmocked errors expected, got: ${errors.join('; ')}`);
  ok('no page errors and no unmocked commands');

  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((err) => {
  console.error(err);
  process.exit(1);
});

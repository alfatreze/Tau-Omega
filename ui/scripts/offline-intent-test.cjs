// Behaviour checks for Offline Intent queueing (`LibraryView`) and auto-reconciliation
// on card reconnect (`SystemAlertsHost` + `OfflineReconcileModal`).
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('playwright');
const { toPlatforms, openGame } = require('./lib-nav.cjs');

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

  // a) Open app, go to Library, verify offline-intent-queue-card and default dest path
  await p.goto(baseUrl, { waitUntil: 'networkidle' });
  await p.locator('#sidebar nav > button[aria-label="Library"]').click();
  await p.locator('#libv-title').waitFor({ state: 'visible' });
  await openGame(p, 'gba', 'Golden Sun');

  const queueCard = p.locator('[data-testid="offline-intent-queue-card"]');
  await queueCard.waitFor({ state: 'visible' });
  const destInput = queueCard.getByLabel('Destination path on card');
  const defaultDest = await destInput.inputValue();
  assert.match(defaultDest, /^Assets\/[^/]+\/common\/.+/, `Expected Pocket default dest, got: ${defaultDest}`);
  ok('LibraryView renders offline-intent-queue-card with Pocket default destination');

  // b) Queue an item via UI -> confirm queued-intent-row renders -> Dismiss -> disappears
  await queueCard.getByRole('button', { name: 'Queue to card' }).click();
  await p.locator('.libv-notice', { hasText: /Queued/i }).first().waitFor({ state: 'visible' });
  await toPlatforms(p);
  const queueList = p.locator('[data-testid="offline-intent-queue-list"]');
  await queueList.waitFor({ state: 'visible' });
  assert.equal(await queueList.locator('[data-testid="queued-intent-row"]').count(), 1);
  ok('Queue to card adds item to queued offline intents list');

  await queueList.locator('[data-testid="queued-intent-row"]').first().getByRole('button', { name: 'Dismiss' }).click();
  await queueList.waitFor({ state: 'hidden' });
  ok('Dismiss removes queued intent from the list');

  // c) Queue one normal UI item plus [conflict], [satisfied], and [missing] markers
  await openGame(p, 'gba', 'Golden Sun');
  await queueCard.getByRole('button', { name: 'Queue to card' }).click();
  await p.locator('.libv-notice', { hasText: /Queued/i }).first().waitFor({ state: 'visible' });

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
  assert.match(alertText, /4 files are waiting for Pocket/);
  assert.match(alertText, /1 ready, 1 changed on the card, 1 already on card/);
  ok('reconnecting bound Pocket card displays scoped offline_intent alert in SystemAlertsHost');

  // e) Review & Reconcile modal: verify verdicts, drift toggle, and Apply
  await alertBar.getByRole('button', { name: 'Review and send…' }).click();
  const modal = p.getByRole('dialog', { name: 'Send what is waiting to Pocket' });
  await modal.waitFor({ state: 'visible' });

  const listText = await modal.locator('.or-list').innerText();
  for (const label of ['Ready', 'Changed on the card', 'Already on card', 'File not found here']) {
    assert.ok(listText.includes(label), `Expected verdict badge "${label}" in modal list: ${listText}`);
  }
  ok('OfflineReconcileModal displays Ready, Drift conflict, Already on card, and Missing source badges');

  const applyBtn = modal.locator('footer button.primary');
  assert.equal((await applyBtn.innerText()).trim(), 'Apply 2 changes to card');
  await modal.getByLabel(/Replace files that changed on the card/).check();
  assert.equal((await applyBtn.innerText()).trim(), 'Apply 3 changes to card');
  ok('toggling Overwrite drift conflicts updates primary Apply button count from 2 to 3');

  await applyBtn.click();
  await modal.waitFor({ state: 'hidden' });

  const note = p.locator('.sys-reconcile-note');
  await note.waitFor({ state: 'visible' });
  assert.match(await note.innerText(), /Done: 2 sent, 1 already on the card, 1 not sent and still waiting\./);
  ok('applying reconciliation closes modal and shows Reconciliation complete summary');

  // The blocked [missing] item remains queued until dismissed
  assert.match(await alertBar.innerText(), /1 file is waiting for Pocket: 0 ready/);
  await alertBar.getByRole('button', { name: 'Review and send…' }).click();
  await modal.waitFor({ state: 'visible' });
  await modal.getByRole('button', { name: 'Dismiss' }).click();
  await modal.waitFor({ state: 'hidden' });
  await alertBar.waitFor({ state: 'hidden' });
  ok('dismissing remaining blocked item closes modal and clears offline_intent alert');

  // f) Changes from an older version do not say which card they are for: nothing is offered before the answer
  const older = (title) => p.evaluate((t) => window.__TAURI_INTERNALS__.invoke('offline_intent_queue', {
    cardKey: '/Volumes/Pocket', cardLabel: 'Pocket', targetId: 'analogue_pocket', opKind: 'copy_to_card',
    title: t, sourcePath: '/Users/me/Vault/gba/Older.gba', destRelPath: 'Assets/gba/common/Older.gba',
  }), title);
  const reconnect = () => p.locator('.known-card', { hasText: 'Pocket' }).first().click();
  const question = p.getByTestId('same-card-question');
  await older('Older [older]');
  await reconnect();
  await question.waitFor({ state: 'visible' });
  assert.match(await question.innerText(), /1 change is waiting for a card called Pocket: Older/);
  if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/same-card.png` });
  assert.equal(await alertBar.count(), 0);
  await question.getByRole('button', { name: 'No, another card' }).click();
  await question.waitFor({ state: 'detached' });
  assert.equal(await alertBar.count(), 0);
  await older('Second [older]');
  await reconnect();
  await question.getByRole('button', { name: 'Yes, it is this card' }).click();
  await alertBar.waitFor({ state: 'visible' });
  assert.match(await alertBar.innerText(), /1 file is waiting for Pocket: 1 ready/);
  ok('a change that may be for another card is asked about, and sent only after a yes');

  // g) A large send shows where it is and can be stopped; the rest goes on waiting
  await p.goto(`${baseUrl}/?sendDelayMs=250`, { waitUntil: 'networkidle' });
  await p.evaluate(() => window.__TAURI_INTERNALS__.invoke('offline_intent_queue_many', {
    cardKey: '/Volumes/Pocket', cardLabel: 'Pocket', targetId: 'analogue_pocket', jobId: 'x',
    requests: Array.from({ length: 12 }, (_, n) => ({
      op_kind: 'copy_to_card', title: `Game ${n + 1}`, source_path: `/Users/me/Vault/gb/${n}.gb`,
      dest_rel_path: `Assets/gb/common/${n}.gb`, patch_spec: null,
    })),
  }));
  await p.locator('#sidebar nav > button[aria-label="Card"]').click();
  await reconnect();
  await alertBar.getByRole('button', { name: 'Review and send…' }).click();
  await applyBtn.click();
  const progress = p.getByTestId('send-progress');
  await progress.getByText(/Sending [2-9] of 12/).waitFor();
  if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/sending.png` });
  await progress.getByRole('button', { name: 'Stop' }).click();
  await progress.getByText('Stopping after this file…').waitFor();
  await modal.waitFor({ state: 'hidden' });
  assert.match(await note.innerText(), /Stopped: \d files? sent\. The rest is still waiting/);
  assert.match(await alertBar.innerText(), /\d+ files are waiting for Pocket/);
  ok('a send shows its progress, and Stop leaves the rest waiting');

  assert.deepEqual(errors, [], `No console/page/unmocked errors expected, got: ${errors.join('; ')}`);
  ok('no page errors and no unmocked commands');

  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((err) => {
  console.error(err);
  process.exit(1);
});

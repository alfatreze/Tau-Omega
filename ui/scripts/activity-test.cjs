// Behaviour checks for the unified Activity view and Durability Evidence Ladder (`D-027`).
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
    if (m.type() === 'error') errors.push(`console.error: ${m.text()}`);
  });

  await p.goto(baseUrl, { waitUntil: 'networkidle' });

  assert.equal(
    await p.locator('#sidebar nav > button', { hasText: /^Activity$/ }).count(),
    0,
    'Activity should live inside Tools & settings, not loose in main nav',
  );
  const moreBtn = p.locator('#sidebar nav button.nav-group', { hasText: /Tools & settings/ });
  if ((await moreBtn.getAttribute('aria-expanded')) !== 'true') {
    await moreBtn.click();
  }
  const activityBtn = p.locator('#more-tools button', { hasText: /^Activity$/ });
  assert.equal(await activityBtn.count(), 1, 'Activity present inside Tools & settings');
  await activityBtn.click();
  await p.locator('#act-title').waitFor({ state: 'visible' });
  ok('Activity page opens from Tools & settings');

  // Verify filter pills and both seeded items appear
  const filters = await p.locator('.act-filters button').allInnerTexts();
  assert.ok(filters.some((f) => f.includes('All (')), 'All filter present');
  assert.ok(filters.some((f) => f.includes('In progress (')), 'In progress filter present');
  assert.ok(filters.some((f) => f.includes('Needs recovery (1)')), 'Needs recovery count matches');
  ok('Activity filters render counts');

  // Verify the 6-step Durability Evidence Ladder renders in detail pane
  const ladderSteps = await p.locator('.ladder .step strong').allInnerTexts();
  assert.deepEqual(ladderSteps, [
    'Planned',
    'Staged',
    'Committed',
    'Flushed',
    'Verified',
    'Safe to eject',
  ]);
  const firstHeading = await p.locator('#act-detail-title').innerText();
  assert.ok(firstHeading.includes('Music library sync'), 'Newest verified sync selected by default');
  ok('6-step Durability Evidence Ladder renders for completed item');

  // Switch to Needs recovery filter and verify recovery guidance
  await p.locator('.act-filters button', { hasText: 'Needs recovery' }).click();
  const recoveryDetail = await p.locator('#act-detail-title').innerText();
  assert.ok(recoveryDetail.includes('Core update interrupted'), 'Filtered to interrupted operation');
  const recoveryText = await p.locator('.recovery-card').innerText();
  assert.ok(recoveryText.includes('Needs recovery'), 'Recovery guidance callout shown');
  ok('Needs recovery filter shows recovery guidance');

  assert.deepEqual(errors, [], `No console/page errors expected, got: ${errors.join('; ')}`);
  console.log(`\n${passed} checks passed`);
  await browser.close();
})().catch((err) => {
  console.error(err);
  process.exit(1);
});

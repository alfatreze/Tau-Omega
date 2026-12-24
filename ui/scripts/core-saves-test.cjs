// Dated copies of a core's saves (D-043): backing up, the review before anything goes back on the card, and what is never decided for the user.
const assert = require('node:assert/strict');
const { chromium } = require('playwright');
const URL_ = process.env.UI || process.env.URL || 'http://localhost:5173';
let passed = 0; const ok = (n) => { passed++; console.log(`ok - ${n}`); };
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage({ viewport: { width: 1120, height: 760 } }); p.setDefaultTimeout(8000); const errors = [];
  p.on('pageerror', (e) => errors.push(e.message)); p.on('console', (m) => { if (m.type() === 'error' || m.text().includes('[dev-mock] unmocked')) errors.push(m.text()); });
  await p.goto(`${URL_}/`); await p.locator('#cards').waitFor(); await p.waitForTimeout(900);
  const no = p.getByRole('button', { name: 'No thanks' }); if (await no.count()) await no.first().click();
  await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
  await p.locator('.ov-card', { hasText: 'Game Boy Advance' }).click(); await p.locator('.pv-open', { hasText: 'Spiritualized.GBA' }).click();
  await p.getByRole('tab', { name: /^Saves/ }).click();

  const section = p.getByRole('region', { name: 'Copies on this computer' }); await section.waitFor();
  const list = () => section.getByRole('list', { name: 'Copies on this computer' }).getByRole('listitem');
  await list().first().waitFor(); assert.equal(await list().count(), 1); ok('the Saves tab lists the copies kept on this computer');

  await section.getByRole('button', { name: 'Back up saves' }).click(); await section.getByText('2 saves copied to this computer.').waitFor(); assert.equal(await list().count(), 2); ok('backing up adds a dated copy');
  await section.getByRole('button', { name: 'Back up saves' }).click(); await section.getByText(/^Nothing changed since the copy of/).waitFor(); assert.equal(await list().count(), 2); ok('backing up again with nothing changed says so and adds none');

  const dlg = p.getByRole('dialog', { name: 'Put saves back on the card' });
  const review = async () => { await list().last().getByRole('button', { name: /^Put back saves from/ }).click(); await dlg.getByRole('list', { name: 'Saves in this copy' }).waitFor(); };
  await review();
  const row = (name) => dlg.getByRole('listitem').filter({ hasText: name });
  assert.match(await row('Boktai').innerText(), /Newer on the card/); assert.match(await row('Boktai').innerText(), /Copy: .+ · Card: /);
  assert.match(await row('Golden Sun').innerText(), /Not on the card/); assert.match(await row('Mother 3').innerText(), /Same on the card/); ok('the review compares each save with the card');
  assert.equal(await row('Boktai').getByRole('checkbox').isChecked(), false); assert.equal(await row('Golden Sun').getByRole('checkbox').isChecked(), true); assert.equal(await row('Mother 3').getByRole('checkbox').isDisabled(), true); ok('a save that is newer on the card is never ticked for the user');
  const go = dlg.locator('footer button').last(); assert.equal((await go.innerText()).trim(), 'Put back 1 save'); assert.match(await go.getAttribute('class'), /primary/);
  await row('Boktai').getByRole('checkbox').check(); assert.equal((await go.innerText()).trim(), 'Put back 2, replacing 1'); assert.doesNotMatch(await go.getAttribute('class'), /primary/); await p.waitForTimeout(400);
  assert.notEqual(await go.evaluate((e) => getComputedStyle(e).backgroundColor), await p.locator('.ui-btn.v-primary, button.primary').count() ? await p.locator('.ui-btn.v-primary, button.primary').first().evaluate((e) => getComputedStyle(e).backgroundColor) : 'rgb(28, 112, 60)');
  assert.match(await dlg.innerText(), /copied to this computer first, so you can go back/); ok('replacing a save is spelled out and its button is not highlighted');
  if (process.env.SHOT) await p.screenshot({ path: `${process.env.SHOT}/saves-review.png` });

  await p.keyboard.press('Escape'); await dlg.waitFor({ state: 'hidden' }); assert.equal(await list().count(), 2); ok('closing the review changes nothing');
  await review(); await row('Boktai').getByRole('checkbox').check(); await go.click(); await dlg.waitFor({ state: 'hidden' });
  await section.getByText(/2 saves put back\. The saves they replaced are in the list below\./).waitFor();
  assert.equal(await list().count(), 3); assert.match(await list().first().innerText(), /Replaced by a restore/); ok('what was replaced becomes a copy of its own');
  await p.getByRole('tabpanel').getByText('Golden Sun', { exact: true }).first().waitFor(); ok('the list of saves shows the one that came back');
  if (process.env.SHOT) { await section.scrollIntoViewIfNeeded(); await p.screenshot({ path: `${process.env.SHOT}/saves-tab.png` }); }

  assert.deepEqual(errors, []); ok('no page errors and no unmocked commands');
  console.log(`\n${passed} checks passed`); await b.close();
})().catch((e) => { console.error(`\nFAILED: ${e.message}`); process.exit(1); });

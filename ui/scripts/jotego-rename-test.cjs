// Behaviour checks for the opt-in Jotego clean-name rename on the SD card (drift banner, review modal, apply, restore, Settings toggle) against the dev mock.
// Usage: cd ui && NODE_PATH="$(npm root -g)" node scripts/jotego-rename-test.cjs
// Starts its own Vite dev server on a free port (and Playwright's bundled Chromium) unless URL=... points at a running one.
const assert = require('node:assert/strict');
const net = require('node:net');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { chromium } = require('playwright');

let passed = 0;
const ok = (name) => { passed++; console.log(`ok - ${name}`); };
const freePort = () => new Promise((resolve, reject) => { const s = net.createServer(); s.listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => resolve(port)); }); s.on('error', reject); });
const waitFor = async (url, ms = 60000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) { try { const r = await fetch(url); if (r.ok) return; } catch { /* not up yet */ } await new Promise((r) => setTimeout(r, 300)); }
  throw new Error(`dev server did not start at ${url}`);
};

(async () => {
  let server = null;
  let url = process.env.URL;
  if (!url) {
    const port = await freePort();
    server = spawn('npx', ['vite', '--port', String(port), '--strictPort', '--host', '127.0.0.1'], { cwd: path.resolve(__dirname, '..'), stdio: 'ignore' });
    url = `http://127.0.0.1:${port}`;
    await waitFor(url);
  }
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  let failed = false;
  try {
    const p = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    const errors = [];
    p.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
    p.on('console', (m) => {
      if (m.type() === 'error') errors.push(`console.error: ${m.text()}`);
      else if (m.text().includes('[dev-mock] unmocked')) errors.push(`console.warn: ${m.text()}`);
    });
    const dialog = () => p.getByRole('dialog', { name: 'Clean Jotego names' });
    const banner = () => p.getByTestId('jt-banner');
    const openSettings = async () => {
      const settings = p.getByRole('button', { name: 'Settings', exact: true });
      if (!(await settings.isVisible())) await p.getByRole('button', { name: /Tools & settings/ }).click();
      await settings.click();
    };

    await p.goto(url); await p.evaluate(() => localStorage.clear()); await p.goto(url); await p.waitForTimeout(1100);

    // 1. Drift banner on the Cores screen.
    await p.locator('nav .nav-group', { hasText: 'Cores' }).click();
    await banner().waitFor();
    const bannerText = (await banner().innerText()).replace(/\s+/g, ' ');
    assert.match(bannerText, /3 Jotego cores are using raw slugs/);
    assert.match(bannerText, /jtbiocom\s+Bionic Commando/);
    assert.equal(await banner().getByRole('button', { name: 'Dismiss' }).count(), 1);
    ok('the Cores screen surfaces the Jotego raw-slug banner (jtbiocom to Bionic Commando)');

    // 2. Review modal.
    await banner().getByRole('button', { name: 'Review & rename' }).click();
    await dialog().waitFor();
    await p.getByTestId('jt-to-update').waitFor();
    const rows = p.getByTestId('jt-to-update').locator('.jt-row');
    assert.equal(await rows.count(), 3);
    const biocom = rows.filter({ hasText: 'jtbiocom' });
    assert.match((await biocom.innerText()).replace(/\s+/g, ' '), /jtbiocom jtbiocom\s+Bionic Commando Capcom · 1987/);
    const kept = await p.getByTestId('jt-customized').innerText();
    assert.match(kept, /jtgng/); assert.match(kept, /Ghosts n Goblins \(my label\)/); assert.match(kept, /renamed this yourself/);
    assert.match(await p.getByTestId('jt-already-clean').innerText(), /1 platform already has a clean name/);
    const modalText = await dialog().innerText();
    assert.match(modalText, /Cores\/ is never touched/); assert.match(modalText, /backed up/);
    assert.match(await p.getByTestId('jt-cache').innerText(), /System\/platforms_cache\.bin/);
    assert.equal(await p.getByTestId('jt-warning').count(), 0);
    ok('the modal lists the platforms to rename, the preserved custom name, and the cache note');

    // 3. Apply.
    const renameBtn = dialog().getByRole('button', { name: 'Rename 3 platforms' });
    assert.equal(await renameBtn.isEnabled(), true);
    await renameBtn.click();
    const success = p.getByTestId('jt-success');
    await success.waitFor();
    const successText = (await success.innerText()).replace(/\s+/g, ' ');
    assert.match(successText, /Renamed 3 platforms/); assert.match(successText, /1 platform cache cleared/); assert.match(successText, /jotego-names-backup/);
    assert.equal(await dialog().getByRole('button', { name: /^Rename/ }).isDisabled(), true);
    await dialog().getByRole('button', { name: 'Done' }).click();
    await dialog().waitFor({ state: 'detached' });
    await banner().waitFor({ state: 'detached' });
    ok('applying renames 3 platforms, shows the summary, disables the button and clears the banner');

    // 4. Settings toggle.
    await openSettings();
    const toggle = p.getByRole('switch', { name: 'Manage clean Jotego names on card' });
    await toggle.waitFor();
    assert.equal(await toggle.getAttribute('aria-checked'), 'false');
    assert.match(await p.locator('.gs-card').innerText(), /Replace stock jt\* platform slugs in Platforms\/jt\*\.json with clean game names after installs and updates\. Never touches Cores\/ or custom names\./);
    await toggle.click();
    await p.waitForFunction(() => document.querySelector('[aria-label="Manage clean Jotego names on card"]')?.getAttribute('aria-checked') === 'true');
    await p.locator('nav .nav-group', { hasText: 'Cores' }).click();
    await openSettings();
    const again = p.getByRole('switch', { name: 'Manage clean Jotego names on card' });
    await again.waitFor();
    assert.equal(await again.getAttribute('aria-checked'), 'true');
    ok('Settings offers the opt-in toggle (off by default) and it persists when switched on');

    // 5. Restore from Settings.
    await p.getByRole('button', { name: 'Review card names...' }).click();
    await dialog().waitFor();
    await p.getByTestId('jt-already-clean').waitFor();
    assert.match(await p.getByTestId('jt-already-clean').innerText(), /4 platforms already have a clean name/);
    assert.equal(await dialog().getByRole('button', { name: 'Rename 0 platforms' }).isDisabled(), true);
    await dialog().getByRole('button', { name: 'Restore originals' }).click();
    await p.getByTestId('jt-confirm-restore').waitFor();
    await p.getByTestId('jt-confirm-restore').getByRole('button', { name: 'Yes, restore' }).click();
    const restored = p.getByTestId('jt-restored');
    await restored.waitFor();
    assert.match(await restored.innerText(), /Restored 3 platforms/);
    assert.equal(await dialog().getByRole('button', { name: 'Rename 3 platforms' }).isEnabled(), true);
    await dialog().getByRole('button', { name: 'Done' }).click();
    await dialog().waitFor({ state: 'detached' });
    ok('Restore originals asks to confirm, puts the stock names back and re-enables renaming');

    // 6. Dismiss is remembered for the session, and the banner returns after restore on the Cores screen.
    await p.locator('nav .nav-group', { hasText: 'Cores' }).click();
    await banner().waitFor();
    await banner().getByRole('button', { name: 'Dismiss' }).click();
    await banner().waitFor({ state: 'detached' });
    ok('after a restore the banner returns, and Dismiss hides it for the session');

    assert.deepEqual(errors, []);
    ok('no console errors or uncaught page errors');
  } catch (e) {
    failed = true;
    console.error(e);
  } finally {
    await browser.close();
    if (server) server.kill();
  }
  console.log(`${passed} checks passed`);
  process.exit(failed ? 1 : 0);
})();

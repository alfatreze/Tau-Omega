// Behaviour checks for the Library workbench against the dev mock.
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/workbench-test.cjs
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
  const fresh = async (query = '') => { await p.goto(url + query); await p.evaluate(() => localStorage.clear()); await p.goto(url + query); await p.waitForTimeout(800); };
  const pk = () => p.getByRole('region', { name: 'On Pocket' });
  // The staged list lives in the Details panel now (there is no Pending changes area at the bottom).
  const dp = () => p.getByRole('dialog', { name: 'What will change' });
  const openPending = async () => { await p.getByRole('button', { name: 'Details', exact: true }).click(); await p.waitForTimeout(150); return dp(); };
  const closePending = async () => { await p.keyboard.press('Escape'); await p.waitForTimeout(100); };
  const pending = async () => { const t = await dp().count() ? await text(dp()) : await text(await openPending()); await closePending(); return t; };
  const pc = () => p.getByRole('region', { name: 'This computer' });
  const text = (loc) => loc.innerText();
  const openLibrary = async () => {
    await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click();
    await p.waitForTimeout(200);
    await p.locator('.ov-card', { hasText: /TAU/i }).first().click();
    await p.waitForTimeout(200);
    await p.locator('.pv-open', { hasText: /omega/i }).first().click();
    await p.waitForTimeout(600);
  };
  const chooseFolder = async () => { await p.getByRole('button', { name: 'Choose folder…' }).click(); await p.waitForTimeout(400); };

  // Start sync now only asks when there is a decision (removals, or the slow direct-USB warning); otherwise it just runs.
  const startSync = async () => {
    await p.getByRole('button', { name: 'Start sync' }).click();
    const confirm = p.getByRole('button', { name: /^(Confirm and start|Sync anyway)$/ });
    try { await confirm.waitFor({ timeout: 1500 }); await confirm.click(); } catch { /* no dialog: it started */ }
  };
  const done = async () => { const d = p.getByRole('button', { name: 'Dismiss' }); if (await d.count()) await d.click(); };
  const stage = async (...titles) => { for (const t of titles) await pc().getByLabel(`Select ${t}`).check(); await p.getByRole('button', { name: /^Add \d+ to Analogue Pocket/ }).click(); };
  // --- navigation ---------------------------------------------------------
  await fresh();
  assert.equal(await p.getByRole('button', { name: 'Sync library' }).count(), 0); ok('old Sync library screen is gone from the menu');
  assert.equal(await p.getByRole('button', { name: 'Backup', exact: true }).count(), 0); ok('tools are collapsed by default');
  assert.equal(await p.locator('#sidebar nav > button', { hasText: /^(Music|Playlists|Meter Lab|Appearance|Halcyon EQ)$/ }).count(), 0); ok('core music tools moved out of main sidebar');
  await p.getByRole('button', { name: /Tools & settings/ }).click();
  assert.equal(await p.getByRole('button', { name: 'Backup', exact: true }).count(), 1); ok('tools & settings expands');
  await p.reload(); await p.waitForTimeout(600);
  assert.equal(await p.getByRole('button', { name: 'Backup', exact: true }).count(), 0); ok('accordions start closed by default on reload');

  // --- first run ----------------------------------------------------------
  await fresh(); await openLibrary();
  assert.match(await text(pk()), /Kind of Blue/); ok('shows what is on the selected card');
  assert.match(await text(p.getByRole('group', { name: 'Storage on the Pocket' })), /free of 8\.0 GB/); ok('capacity bar shows real totals');
  assert.match(await text(pc()), /Choose your music folder/); ok('asks for a music folder first');
  await chooseFolder();
  assert.match(await text(pc()), /Mingus Ah Um/); ok('lists the local library');
  assert.match(await text(pc()), /On Pocket/); assert.match(await text(pc()), /Changed/); ok('badges albums as On Pocket / Changed / New');

  // --- staging ------------------------------------------------------------
  await pc().getByLabel('Select Mingus Ah Um').check(); await pc().getByLabel('Select Head Hunters').check();
  await p.getByRole('button', { name: /^Add 2 to Analogue Pocket/ }).click();
  const cap = () => p.getByRole('group', { name: 'Storage on the Pocket' });
  assert.match(await text(cap()), /Adding about 782 MB/); ok('the bar names what is being added');
  assert.match(await text(cap()), /free, \d+\.\d GB after sync/); ok('the bar shows free space now and after sync');
  assert.match(await text(cap()), /omega \d/); assert.match(await text(cap()), /Other cores’ media 250 MB/); assert.doesNotMatch(await text(cap()), /player2/); assert.match(await text(cap()), /Other data/); ok('the bar splits the card into the selected core, other cores’ media and other data (not one segment per core)');
  assert.match(await cap().getByRole('img').getAttribute('aria-label'), /will be added.*free after sync/); ok('the bar has a full text alternative');
  // details panel
  const detailsBtn = cap().getByRole('button', { name: 'Details', exact: true });
  await detailsBtn.click(); await p.waitForTimeout(200);
  const panel = p.getByRole('dialog', { name: 'What will change' });
  assert.match(await text(panel), /782 MB will be added/); assert.match(await text(panel), /Mingus Ah Um/); assert.match(await text(panel), /estimates/); ok('the details panel lists what will change and says it is an estimate');
  assert.equal(await panel.getByRole('button', { name: 'Start sync' }).isEnabled(), true); ok('the panel offers Start sync when it is allowed');
  await p.keyboard.press('Escape'); await p.waitForTimeout(150);
  assert.equal(await p.getByRole('dialog', { name: 'What will change' }).count(), 0); ok('Escape closes the details panel');
  assert.equal(await p.evaluate(() => document.activeElement?.textContent?.trim()), 'Details'); ok('focus returns to the Details button');
  await detailsBtn.click(); await p.getByRole('button', { name: 'Close', exact: true }).first().click();
  assert.equal(await p.getByRole('dialog', { name: 'What will change' }).count(), 0); ok('the Close button closes the details panel');
  await detailsBtn.click(); await p.mouse.click(10, 300); await p.waitForTimeout(150);
  assert.equal(await p.getByRole('dialog', { name: 'What will change' }).count(), 0); ok('clicking outside closes the details panel');
  assert.match(await pending(), /2 albums to add \(13 tracks, 782 MB\)/); ok('the staged list counts albums, tracks and size');
  await openPending(); await dp().getByRole('button', { name: 'Remove Head Hunters from pending changes' }).click();
  assert.match(await text(dp()), /1 album to add/); ok('a staged item can be removed from the list');
  assert.equal(await p.evaluate(() => !!document.activeElement?.closest('.dp')), true); ok('focus stays inside the panel after removing a row');
  await closePending(); await p.getByRole('button', { name: 'Clear all' }).click();
  assert.match(await pending(), /Nothing is staged yet/); ok('Clear all empties the list');
  await p.reload(); await p.waitForTimeout(700); await openLibrary();
  await pc().getByLabel('Select Moanin').check(); await p.getByRole('button', { name: /^Add 1 to Analogue Pocket/ }).click();
  await p.reload(); await p.waitForTimeout(700); await openLibrary();
  assert.match(await pending(), /Moanin/); ok('pending changes survive a reload (per card and core)');
  await p.getByRole('button', { name: 'Clear all' }).click();

  // --- over capacity ------------------------------------------------------
  for (const t of ['Bitches Brew', 'The Black Saint', 'Moanin', 'Saxophone Colossus', 'A Love Supreme', 'Mingus Ah Um', 'Head Hunters']) await pc().getByLabel(`Select ${t}`).check();
  await p.getByRole('button', { name: /^Add 7 to Analogue Pocket/ }).click();
  assert.equal(await p.getByRole('button', { name: 'Start sync' }).isDisabled(), true); ok('Start sync is disabled when it will not fit');
  await p.getByRole('button', { name: 'Details', exact: true }).click(); await p.waitForTimeout(150);
  const tight = p.getByRole('dialog', { name: 'What will change' });
  assert.equal(await tight.getByRole('button', { name: 'Start sync' }).isDisabled(), true); assert.match(await text(tight), /won't fit/); ok('the details panel refuses Start sync and says why when it will not fit');
  await p.keyboard.press('Escape'); await p.waitForTimeout(100);
  assert.match(await text(p.getByRole('group', { name: 'Storage on the Pocket' })), /Won't fit on this card/); ok('and says why');
  await p.getByRole('button', { name: 'Clear all' }).click();

  // --- slow direct connection: one dialog, not two -------------------------
  await pc().getByLabel('Select Mingus Ah Um').check(); await p.getByRole('button', { name: /^Add 1 to Analogue Pocket/ }).click();
  assert.match(await text(p.getByRole('button', { name: /Connected directly/ })), /slow/); ok('detects the direct Pocket connection');
  await p.getByRole('button', { name: 'Start sync' }).click();
  const merged = p.getByRole('alertdialog');
  assert.equal(await merged.count(), 1); assert.match(await text(merged), /Ready to sync/); assert.match(await text(merged), /connected to the Pocket directly/); ok('the slow-connection warning is inside the review sheet (one dialog, not two)');
  assert.match(await text(merged), /under 10 MB/); ok('warning mentions the 10 MB guidance');
  assert.match(await text(merged), /about \d+ (min|h)|under a minute/); assert.match(await text(merged), /rough estimate/); ok('the sheet gives a time estimate and says when it is only rough');
  assert.equal(await p.evaluate(() => document.activeElement?.textContent?.trim()), 'Back'); ok('the safe choice (Back) has focus when the warning shows');
  for (let i = 0; i < 6; i++) await p.keyboard.press('Tab');
  assert.equal(await p.evaluate(() => !!document.activeElement?.closest('[role=alertdialog]')), true); ok('Tab cannot leave the dialog');
  await p.getByLabel(/Don't ask again/).check(); await p.getByRole('button', { name: 'Sync anyway' }).click();
  // --- run, progress, result ---------------------------------------------
  await p.waitForTimeout(700);
  assert.match(await text(p.getByRole('region', { name: 'Sync progress' })), /Copying/); ok('progress shows the current step');
  assert.match(await text(p.getByRole('region', { name: 'Sync progress' })), /MB of 402 MB/); ok('progress shows bytes copied');
  assert.equal(await pc().getByRole('progressbar', { name: /Copying Mingus Ah Um, \d+ percent/ }).count(), 1); ok('the album being copied shows a circular progress that fills');
  assert.equal(await pk().getByRole('progressbar', { name: /Copying Mingus Ah Um/ }).count(), 1); ok('and so does its row on the Pocket side');
  assert.equal(await p.evaluate(() => document.activeElement?.textContent?.trim().startsWith('Cancel')), false); ok('focus is not on Cancel while syncing (Enter cannot cancel by accident)');
  assert.equal(await p.getByRole('dialog').count() + await p.getByRole('alertdialog').count(), 0); ok('progress is docked in the tray, not a blocking dialog');
  await p.waitForSelector('text=Sync complete', { timeout: 20000 });
  assert.match(await text(p.getByRole('status', { name: 'Sync complete' })), /9 tracks copied/); ok('result summarises what happened');
  await done();
  assert.match(await text(pk()), /Mingus Ah Um/); assert.doesNotMatch(await text(pk()), /Will be added/); ok('card list refreshes after the sync');
  assert.match(await pending(), /Nothing is staged yet/); ok('pending list is cleared after the sync');
  await stage('Moanin');
  assert.match(await text(p.getByRole('group', { name: 'Storage on the Pocket' })), /Direct connection: slow · about/); ok('after "don\'t ask again", only a small note with an estimate shows by the button');
  await p.getByRole('button', { name: 'Start sync' }).click(); await p.waitForTimeout(300);
  assert.equal(await p.getByRole('alertdialog').count(), 0); assert.equal(await p.getByRole('dialog', { name: /Ready to sync/ }).count(), 0); ok('with the warning dismissed for good, Start sync just starts: no dialog');
  assert.ok(await p.getByRole('region', { name: 'Sync progress' }).count() >= 1 || await p.getByRole('status', { name: 'Sync complete' }).count() >= 1); ok('the sync is running straight away');
  await p.waitForSelector('text=Sync complete', { timeout: 20000 }); await done();

  // --- removal ------------------------------------------------------------
  await pk().getByLabel('Select Time Out').check(); await p.getByRole('button', { name: 'Remove', exact: true }).click();
  assert.match(await text(p.getByRole('alertdialog')), /Settings → Library/); ok('first removal explains where to change the preference');
  await p.getByRole('button', { name: 'Mark for removal' }).click();
  assert.match(await text(pk()), /Will be removed/); ok('removal is only marked, not applied');
  assert.match(await text(p.getByRole('group', { name: 'Storage on the Pocket' })), /Removing about \d+ MB/); ok('a staged removal shows in the bar legend');
  assert.match(await p.getByRole('group', { name: 'Storage on the Pocket' }).getByRole('img').getAttribute('aria-label'), /will be removed/); ok('and in the bar text alternative');
  assert.ok(await p.locator('.wb-bar .k-rm').count() >= 1); ok('the removal is drawn as a hatched piece of the bar');
  await openPending(); await dp().getByRole('button', { name: 'Undo removing Time Out' }).click(); await closePending();
  assert.doesNotMatch(await text(pk()), /Will be removed/); ok('a marked removal can be undone');
  await pk().getByLabel('Select Time Out').check(); await p.getByRole('button', { name: 'Remove', exact: true }).click();
  assert.equal(await p.getByRole('alertdialog').count(), 0); ok('the explanation is shown only once');
  await p.getByRole('button', { name: 'Start sync' }).click();
  assert.match(await text(p.getByRole('dialog', { name: /Ready to sync/ })), /copied to your backup folder first/); ok('review states that removals are backed up first');
  await p.getByRole('button', { name: 'Confirm and start' }).click();
  await p.waitForSelector('text=Sync complete', { timeout: 20000 }); await done();
  assert.doesNotMatch(await text(pk()), /Time Out/); ok('removed album is gone after the sync');

  // --- editing ------------------------------------------------------------
  await pk().getByLabel('Select Blue Train').check();
  assert.equal(await p.getByRole('button', { name: 'Edit info' }).count() + await p.getByRole('button', { name: 'Change cover' }).count(), 0); ok('one Edit button replaces Rename / Edit info / Change cover');
  await p.getByRole('button', { name: 'Edit…' }).click();
  await p.getByLabel('Album title').fill('Blue Train (Remaster)');
  await p.getByRole('button', { name: 'Save (applies when you sync)' }).click();
  assert.match(await pending(), /Blue Train → Blue Train \(Remaster\)/); ok('an edit is staged with what it changes (old → new)');
  assert.match(await text(pk()), /Blue Train \(Remaster\)/); assert.match(await text(pk()), /was Blue Train/); ok('the new name shows in the list straight away, before the sync');
  await startSync();
  await p.waitForSelector('text=Sync complete', { timeout: 20000 }); await done();
  assert.match(await text(pk()), /Blue Train \(Remaster\)/); ok('the edited title shows on the card after the sync');

  // --- refresh and auto-detect ---------------------------------------------
  await p.evaluate(() => window.__tauMock.addCardAlbum('Added Behind Your Back'));
  assert.doesNotMatch(await text(pk()), /Added Behind Your Back/);
  await p.getByRole('button', { name: 'Refresh this card' }).click(); await p.waitForTimeout(900);
  assert.match(await text(pk()), /Added Behind Your Back/); ok('the refresh button re-reads the card');
  await p.getByRole('button', { name: 'Card', exact: true }).click();
  await p.evaluate(() => window.__tauMock.setMounted(false)); await p.waitForTimeout(3600);
  assert.match(await text(p.locator('main')), /no longer connected/); ok('unplugging is detected automatically');
  await p.evaluate(() => { window.__tauMock.setMounted(true); window.__tauMock.addCardAlbum('Appeared On Reconnect'); });
  await p.waitForTimeout(3600); await openLibrary();
  assert.match(await text(pk()), /Appeared On Reconnect/); ok('reconnecting is detected and the card is re-read');

  // --- connection kinds -----------------------------------------------------
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder();
  await pc().getByLabel('Select Mingus Ah Um').check(); await p.getByRole('button', { name: /^Add 1 to Analogue Pocket/ }).click();
  assert.match(await text(p.getByRole('button', { name: /Card reader/ })), /fast/);
  await p.getByRole('button', { name: 'Start sync' }).click(); await p.waitForTimeout(300);
  assert.equal(await p.getByRole('alertdialog').count(), 0); ok('no slow alert over a card reader');
  await p.waitForSelector('text=Sync complete', { timeout: 20000 }); await done();
  await fresh('?connection=unknown'); await openLibrary(); await chooseFolder();
  assert.match(await text(p.getByRole('button', { name: /Connection unknown/ })), /unknown/); ok('an unrecognised connection is reported as unknown, not guessed');

  // --- settings --------------------------------------------------------------
  await p.getByRole('button', { name: /Tools & settings/ }).click(); await p.getByRole('button', { name: 'Settings', exact: true }).click();
  await p.getByRole('tab', { name: 'Music & Sync' }).click(); await p.waitForTimeout(200);
  await p.getByLabel(/Just remove/).check(); await p.waitForTimeout(300);
  assert.match(await text(p.locator('.app-toasts')), /Saved\./); ok('removal preference saves from Settings → Music & Sync');

  // --- P0 review fixes ---------------------------------------------------------

  // 1. unplugging while the Library screen is open
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder();
  await stage('Mingus Ah Um');
  await p.evaluate(() => window.__tauMock.setMounted(false)); await p.waitForTimeout(3600);
  assert.match(await text(p.getByRole('alert').first()), /card is disconnected/i); ok('Library shows a banner when the card is unplugged');
  assert.equal(await p.getByRole('button', { name: 'Start sync' }).isDisabled(), true); ok('Start sync is disabled while disconnected');
  assert.match(await pending(), /Mingus Ah Um/); ok('pending changes are kept while disconnected');
  await p.evaluate(() => window.__tauMock.setMounted(true)); await p.waitForTimeout(3600);
  assert.equal(await p.getByRole('button', { name: 'Start sync' }).isDisabled(), false); ok('Start sync works again after reconnecting');

  // 2. the Pocket library's hard limits
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder();
  assert.match(await text(p.getByRole('group', { name: 'Storage on the Pocket' })), /21 of 16,384 tracks/); ok('shows how full the Pocket library is');
  await p.evaluate(() => window.__tauMock.setMaxTracks(25)); await p.getByRole('button', { name: 'Refresh this card' }).click(); await p.waitForTimeout(900);
  await stage('Mingus Ah Um');
  assert.match(await text(p.getByRole('group', { name: 'Storage on the Pocket' })), /30 of 25 tracks/); assert.match(await text(p.getByRole('group', { name: 'Storage on the Pocket' })), /Over the Pocket's library limit/); ok('flags an over-limit selection');
  assert.equal(await p.getByRole('button', { name: 'Start sync' }).isDisabled(), true); ok('and blocks Start sync');
  await p.getByRole('button', { name: 'Clear all' }).click(); await stage('A Love Supreme');
  assert.equal(await p.getByRole('button', { name: 'Start sync' }).isDisabled(), false); ok('a selection that exactly fits is allowed');
  await p.getByRole('button', { name: 'Clear all' }).click();
  await p.evaluate(() => window.__tauMock.setMaxTracks(16384)); await p.getByRole('button', { name: 'Refresh this card' }).click(); await p.waitForTimeout(900);

  // 3 + 4. review lists what is changing; keep-connected messages
  await stage('Mingus Ah Um', 'Head Hunters');
  const staged = await pending();
  assert.match(staged, /Adding \(2\)/); assert.match(staged, /Mingus Ah Um/); assert.match(staged, /Head Hunters/); ok('the Details panel lists the albums that will change');
  await startSync(); await p.waitForTimeout(600);
  assert.match(await text(p.getByRole('region', { name: 'Sync progress' })), /Keep the Pocket connected/); ok('progress tells you to keep the Pocket connected');
  await p.waitForSelector('text=Sync complete', { timeout: 20000 });
  const complete = p.getByRole('status', { name: 'Sync complete' });
  assert.doesNotMatch(await text(complete), /disconnect the Pocket now/); ok('completion no longer promises it is safe to unplug');
  assert.equal(await complete.getByRole('button', { name: 'Eject safely' }).count(), 1); ok('the completion toast offers a safe eject');
  assert.match(await complete.getAttribute('title'), /read back from the card itself/); ok('the toast says (on hover) that files were read back from the card');
  assert.ok((await text(complete)).length < 120); ok('and the toast itself stays short: one line of result and the next actions');
  await complete.getByRole('button', { name: 'Eject safely' }).click(); await p.waitForTimeout(300);
  assert.match(await text(complete), /Safe to remove/); ok('eject reports safe to remove only after the OS confirms');
  assert.equal(await complete.getByRole('button', { name: 'Eject safely' }).count(), 0); ok('the eject button goes away once ejected');
  await done();
  assert.match(await text(p.locator('.wb-banner').first()), /Safely ejected\. You can unplug it now/); ok('the library banner says safely ejected, not "disconnected"');
  assert.equal(await p.locator('.wb-banner[role="alert"]').count(), 0); ok('a deliberate eject raises no disconnect alert');
  await p.locator('.wb-banner').first().getByRole('button', { name: 'Check again' }).click(); await p.waitForTimeout(600);
  assert.equal(await p.locator('.wb-banner').count(), 0); ok('plugging the card back in clears the banner');

  // 5. plain-language errors
  await stage('Moanin');
  await p.evaluate(() => window.__tauMock.failNext(42, 'No such file or directory (os error 2)'));
  await startSync();
  await p.waitForSelector('text=Sync didn', { timeout: 10000 });
  const failed = await text(p.getByRole('alertdialog', { name: /Sync didn/ }));
  assert.match(failed, /couldn.t be reached/); assert.doesNotMatch(failed, /os error/); ok('a disconnected-card failure is explained in plain words');
  await p.getByRole('button', { name: 'Close' }).click();
  assert.match(await pending(), /Moanin/); ok('pending changes survive a failed sync');
  await p.evaluate(() => window.__tauMock.failNext(44, 'cancelled'));
  await startSync();
  await p.waitForSelector('text=Sync cancelled', { timeout: 10000 }); ok('a cancelled sync is reported as cancelled, not as a failure');
  await p.getByRole('button', { name: 'Close' }).click();
  await p.evaluate(() => window.__tauMock.setMaxTracks(10));
  await p.getByRole('button', { name: 'Start sync' }).click();
  assert.match(await text(p.getByRole('dialog', { name: /can.t be synced/ })), /library holds at most 10/); ok('a plan the engine refuses says why, before anything is copied');
  await p.getByRole('button', { name: 'Back' }).click();
  await p.evaluate(() => window.__tauMock.setMaxTracks(16384));
  await p.getByRole('button', { name: 'Clear all' }).click();

  // 6. Delete key and the sidebar pending badge
  await pk().getByLabel('Select Time Out').check(); await p.keyboard.press('Delete');
  assert.equal(await p.getByRole('alertdialog').count(), 1); ok('the Delete key starts removing the selected album');
  await p.getByRole('button', { name: 'Mark for removal' }).click();
  assert.match(await text(pk()), /Will be removed/);
  await p.getByRole('button', { name: 'Card', exact: true }).click();
  assert.match(await text(p.locator('.active-context')), /1 pending/); ok('the sidebar card shows how many changes are pending');
  await p.locator('.active-context-btn').click();
  assert.match(await text(p.locator('.switcher-panel')), /1 pending/); ok('and so does the card switcher');
  await p.keyboard.press('Escape');

  // --- fit check (on selection and after queuing) ---------------------------------
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder();
  await pc().getByLabel('Select Bitches Brew').check();
  assert.match(await text(pc()), /Fits, 2\.3 GB free afterwards/); ok('selecting an album says whether it fits, before adding it');
  for (const t of ['The Black Saint', 'Mingus Ah Um', 'Head Hunters', 'Moanin', 'Saxophone Colossus', 'A Love Supreme']) await pc().getByLabel(`Select ${t}`).check();
  assert.match(await text(pc()), /Won't fit: \d+ MB too big/); ok('and says by how much when it will not');
  for (const t of ['Bitches Brew', 'The Black Saint', 'Mingus Ah Um', 'Head Hunters', 'Saxophone Colossus', 'A Love Supreme']) await pc().getByLabel(`Select ${t}`).uncheck();
  await p.getByRole('button', { name: /^Add 1 to Analogue Pocket/ }).click();
  assert.match(await pending(), /Fits, 3\.4 GB free afterwards/); ok('after queuing, the list says it fits and what is left');
  assert.equal(await p.evaluate(() => { const a = document.activeElement; return !!a?.closest('.wb-cap') && ['Start sync', 'Details'].includes(a.textContent.trim()); }), true); ok('after adding, focus moves to Start sync in the bar');
  await p.getByRole('link', { name: 'Skip to Start sync' }).focus(); await p.keyboard.press('Enter');
  assert.equal(await p.evaluate(() => !!document.activeElement?.closest('.wb-cap')), true); ok('a skip link jumps straight to Start sync');
  const startDesc = await p.evaluate(() => { const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Start sync'); const d = b && document.getElementById(b.getAttribute('aria-describedby') || ''); return { inBar: !!b?.closest('.wb-cap'), desc: d?.textContent ?? '' }; });
  assert.equal(startDesc.inBar, true); ok('Start sync sits in the card space bar at the top');
  assert.match(startDesc.desc, /Opens the review of: .*to (add|remove)/); assert.match(startDesc.desc, /Nothing is written until you confirm/); ok('Start sync announces what it will review and that nothing is written yet');
  assert.equal(await p.getByRole('region', { name: 'Pending changes' }).count(), 0); ok('there is no Pending changes area at the bottom any more');
  await p.getByRole('button', { name: 'Clear all' }).click();
  const opacity = await p.evaluate(() => Number(getComputedStyle([...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Start sync')).opacity));
  assert.ok(opacity < 0.7); ok('a disabled Start sync looks disabled');

  // --- sync history ------------------------------------------------------------------
  await fresh('?connection=card_reader&history=seed'); await openLibrary(); await chooseFolder();
  await stage('Moanin'); await startSync();
  await p.waitForSelector('text=Sync complete', { timeout: 20000 });
  await p.getByRole('button', { name: 'View details' }).click(); await p.waitForTimeout(500);
  assert.match(await text(p.locator('main')), /Sync history/); assert.match(await text(p.locator('article')), /Added 1 album/); assert.match(await text(p.locator('article')), /Moanin/); ok('"View details" after a sync opens that sync in the history, described in words');
  assert.match(await text(p.locator('main')), /4 syncs stored/); ok('the history lists earlier syncs too');
  await p.getByRole('button', { name: /^Problems \(1\)/ }).click();
  await p.locator('.hist-row').first().click();
  const detail = await text(p.locator('article'));
  assert.match(detail, /couldn.t be reached/); assert.match(detail, /Your existing music on the Pocket is safe/); ok('a failed sync explains what happened and reassures about the card');
  assert.doesNotMatch(detail, /os error/); ok('and keeps the raw error behind "Technical details"');
  await p.getByText('Technical details').click(); assert.match(await text(p.locator('article')), /os error 2/); ok('the technical details are available on demand');
  // a failure proposes the history more visibly
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder(); await stage('Moanin');
  await p.evaluate(() => window.__tauMock.failNext(42, 'No such file or directory (os error 2)', 'copy'));
  await startSync();
  await p.waitForSelector('text=Sync didn', { timeout: 10000 });
  assert.match(await text(p.getByRole('alertdialog')), /Your existing music on the Pocket is safe/); ok('the failure dialog reassures based on how far the run got');
  assert.equal(await p.evaluate(() => document.activeElement?.textContent?.trim()), 'See what happened'); ok('and puts "See what happened" first');
  await p.getByRole('button', { name: 'Close' }).click();
  assert.match(await text(p.locator('.wb-banner-fail')), /Your last sync didn.t finish/); ok('the Library screen keeps offering the details after a failure');
  await p.getByRole('button', { name: 'Dismiss' }).click(); assert.equal(await p.locator('.wb-banner-fail').count(), 0); ok('the failure banner can be dismissed');
  await p.evaluate(() => window.__tauMock.failNext(42, 'No such file or directory (os error 2)', 'remove'));
  await startSync();
  await p.waitForSelector('text=Sync didn', { timeout: 10000 });
  assert.match(await text(p.getByRole('alertdialog')), /Some removals may not have finished/); ok('a failure late in the run says what was and was not applied');
  await p.getByRole('button', { name: 'See what happened' }).click(); await p.waitForTimeout(400);
  assert.match(await text(p.locator('article')), /What happened/); ok('"See what happened" opens the failed sync in the history');

  // --- history settings (retention) ---------------------------------------------------
  await fresh('?history=seed');
  await p.getByRole('button', { name: /Tools & settings/ }).click(); await p.getByRole('button', { name: 'Settings', exact: true }).click();
  await p.getByRole('tab', { name: 'Music & Sync' }).click(); await p.waitForTimeout(250);
  assert.match(await text(p.locator('main')), /3 syncs stored/); ok('Settings shows how many syncs are stored');
  assert.equal(await p.getByLabel('Number of syncs to keep').inputValue(), '100'); assert.equal(await p.getByLabel('How long to keep history').inputValue(), '365'); ok('retention has reasonable defaults (100 syncs, 1 year)');
  await p.evaluate(() => window.__tauMock.addOldEntries(2, 60)); await p.getByRole('button', { name: 'Browse sync history' }).click(); await p.waitForTimeout(300);
  assert.match(await text(p.locator('main')), /5 syncs stored/);
  await p.getByRole('button', { name: 'History settings' }).click();
  await p.getByLabel('How long to keep history').selectOption('30'); await p.waitForTimeout(400);
  assert.match(await text(p.locator('.app-toasts')), /Removed 2 older entries/); assert.match(await text(p.locator('main')), /3 syncs stored/); ok('shortening the retention time deletes older entries straight away');
  await p.getByLabel('Number of syncs to keep').selectOption('25'); await p.waitForTimeout(300);
  assert.equal(await p.getByLabel('Number of syncs to keep').inputValue(), '25'); ok('the number of syncs to keep can be changed');
  await p.getByRole('button', { name: 'Clear history…' }).click(); assert.match(await text(p.locator('.ls-confirm')), /Delete all 3/); ok('clearing the history asks first');
  await p.getByRole('button', { name: 'Delete', exact: true }).click(); await p.waitForTimeout(300);
  assert.match(await text(p.locator('.app-toasts')), /Deleted 3 entries/); assert.match(await text(p.locator('main')), /0 syncs stored/); ok('and then clears it');
  await p.getByRole('button', { name: 'Browse sync history' }).click(); await p.waitForTimeout(300);
  assert.match(await text(p.locator('main')), /No syncs yet/); ok('an empty history says so and points back to Library');

  // --- narrow windows: a menu instead of a vanishing sidebar ---------------------------
  await fresh(); await p.setViewportSize({ width: 720, height: 450 }); await p.waitForTimeout(400);
  assert.equal(await p.locator('#sidebar').isVisible(), false); assert.equal(await p.getByRole('button', { name: 'Menu' }).isVisible(), true); ok('at 200% zoom the sidebar is replaced by a Menu button');
  await p.getByRole('button', { name: 'Menu' }).click(); await p.waitForTimeout(300);
  assert.equal(await p.locator('#sidebar').isVisible(), true); assert.equal(await p.evaluate(() => !!document.activeElement?.closest('#sidebar')), true); ok('the menu opens with focus inside it');
  for (let i = 0; i < 20; i++) await p.keyboard.press('Tab');
  assert.equal(await p.evaluate(() => !!document.activeElement?.closest('#sidebar')), true); ok('Tab stays inside the open menu');
  await p.keyboard.press('Escape'); await p.waitForTimeout(200);
  assert.equal(await p.locator('#sidebar').isVisible(), false); assert.equal(await p.evaluate(() => document.activeElement?.getAttribute('aria-label')), 'Menu'); ok('Escape closes it and returns focus to the Menu button');
  await p.getByRole('button', { name: 'Menu' }).click(); await p.locator('#sidebar nav .nav-group', { hasText: 'Cores' }).click(); await p.waitForTimeout(400);
  assert.equal(await p.locator('#sidebar').isVisible(), false); assert.match(await text(p.locator('main')), /Cores|grouped like the openFPGA Library/); ok('choosing a page closes the menu and shows it');
  await p.setViewportSize({ width: 1440, height: 900 });

  // --- Help view in sidebar -----------------------------------------------------
  const helpNav = p.locator('nav button', { hasText: /^Help$/ });
  if ((await helpNav.getAttribute('aria-expanded')) !== 'true') await helpNav.click();
  await p.locator('nav button', { hasText: 'Using Tau Omega' }).click();
  assert.equal(await p.getByRole('heading', { name: 'Using Tau Omega' }).count(), 1); ok('Help opens Using Tau Omega view in sidebar');
  await openLibrary();

  // --- selection: whole-row click, ranges, select all, filters, sort ------------------------
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder();
  const rowOf = (title) => pc().locator('.wb-row', { hasText: title }).first();
  await rowOf('Moanin').locator('strong').click();
  assert.equal(await pc().getByLabel('Select Moanin').isChecked(), true); assert.match(await text(pc()), /1 selected/); ok('clicking anywhere on a row selects it');
  await rowOf('A Love Supreme').locator('strong').click({ modifiers: ['Shift'] });
  assert.match(await text(pc()), /5 selected/); assert.equal(await pc().locator('.wb-row.sel.dim').count(), 0); ok('Shift-click selects a range (5 albums), skipping the ones already on the Pocket');
  await p.keyboard.press('Escape'); assert.equal(await pc().locator('.wb-row.sel').count(), 0); ok('Escape clears the selection');
  await pc().getByLabel('Select A Love Supreme').focus(); await p.keyboard.press('Control+a');
  assert.match(await text(pc()), /8 selected/); ok('Ctrl/Cmd+A selects everything that can be added (7 new albums and the changed one)');
  await p.keyboard.press('Escape');
  await pc().getByLabel(/Select all \d+ shown/).check();
  assert.match(await text(pc()), /8 selected/); ok('"Select all shown" selects the same set');
  await pc().getByLabel(/Select all \d+ shown/).uncheck(); assert.equal(await pc().locator('.wb-row.sel').count(), 0);
  assert.match(await text(pc()), /All \(11\)/); assert.match(await text(pc()), /New \(7\)/); assert.match(await text(pc()), /Changed \(1\)/); assert.match(await text(pc()), /On Pocket \(3\)/); ok('filter chips show how many albums are in each state');
  await pc().getByRole('button', { name: /^Changed \(1\)/ }).click();
  assert.equal(await pc().locator('.wb-row').count(), 1); assert.match(await text(pc()), /Pocket has 4 tracks/); ok('the Changed filter shows one album and says how it differs from the Pocket');
  await pc().getByRole('button', { name: /^New \(7\)/ }).click(); await pc().getByLabel(/Select all \d+ shown/).check();
  await p.getByRole('button', { name: /^Add 7 to Analogue Pocket/ }).click(); assert.match(await pending(), /7 albums to add/); ok('filter New, select all, add: seven albums queued in three clicks');
  await p.getByRole('button', { name: 'Clear all' }).click();
  await pc().getByRole('button', { name: /^All \(11\)/ }).click();
  await pc().getByLabel('Sort albums').selectOption('largest');
  assert.match(await pc().locator('.wb-row').first().innerText(), /Bitches Brew/); ok('sort: largest first');
  await pc().getByLabel('Sort albums').selectOption('title');
  assert.match(await pc().locator('.wb-row').first().innerText(), /A Love Supreme/); ok('sort: title A to Z');

  // --- long lists stay fast (windowing) -------------------------------------------------------
  await fresh('?connection=card_reader&big=2000'); await openLibrary(); await chooseFolder(); await p.waitForTimeout(600);
  assert.match(await text(pc()), /Select all 20\d\d shown|Select all 2011 shown|Select all 200\d shown/);
  const domRows = await pc().locator('.wb-row').count();
  assert.ok(domRows < 60, `rendered ${domRows} rows`); ok(`2,011 albums, only ${domRows} rows in the page`);
  await pc().locator('.vl').evaluate((el) => { el.scrollTop = el.scrollHeight; }); await p.waitForTimeout(500);
  assert.match(await text(pc()), /Album 19\d\d|Album 20\d\d/); ok('scrolling to the end shows the last albums');
  await pc().getByLabel(/Select all \d+ shown/).check(); assert.match(await text(pc()), /2008 selected/); ok('select all works across the whole long list');

  // --- cover thumbnails ------------------------------------------------------------------------------
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder(); await p.waitForTimeout(700);
  assert.ok(await pc().locator('.wb-art img').count() >= 5); ok('albums on this computer show their cover pictures');
  assert.ok(await pk().locator('.wb-art img').count() >= 2); ok('and so do albums on the Pocket');
  assert.equal(await pk().locator('.wb-row', { hasText: 'Time Out' }).locator('.wb-art img').count(), 0); assert.match(await pk().locator('.wb-row', { hasText: 'Time Out' }).locator('.wb-art').innerText(), /♪/); ok('an album with no picture keeps the placeholder');
  await pk().getByLabel('Select Blue Train').check(); await p.getByRole('button', { name: 'Edit…' }).click();
  assert.equal(await p.locator('.wb-drawer .wb-cov img').count(), 1); assert.match(await text(p.locator('.wb-drawer')), /Now/); ok('the edit drawer shows the current cover');
  await p.getByRole('button', { name: /Choose image/ }).click(); await p.waitForTimeout(300);
  assert.match(await text(p.locator('.wb-drawer')), /New/); assert.equal(await p.locator('.wb-drawer .wb-cov img, .wb-drawer .wb-newcov').count() >= 2, true); ok('choosing a picture shows Now next to New');
  await p.getByRole('button', { name: 'Cancel' }).click();

  // --- progress is docked, not blocking -----------------------------------------------------------------
  await stage('Moanin');
  await startSync(); await p.waitForTimeout(500);
  const dock = p.getByRole('region', { name: 'Sync progress' });
  assert.match(await text(dock), /Syncing to Pocket/); assert.match(await text(dock), /keep looking around/); ok('progress sits in the tray with Cancel and a note that you can keep browsing');
  assert.equal(await p.getByRole('button', { name: /^Add \d* ?to Analogue Pocket/ }).isDisabled(), true); assert.equal(await p.getByRole('button', { name: 'Clear all' }).isDisabled(), true); ok('changing the queue is disabled while a sync runs');
  await pk().getByRole('tab', { name: 'Tracks' }).click(); assert.match(await text(pk()), /Track 1/); ok('but you can still browse the Pocket while it runs');
  await p.waitForSelector('text=Sync complete', { timeout: 20000 }); await done();
  assert.equal(await p.getByRole('region', { name: 'Sync progress' }).count(), 0); ok('the dock goes away when the sync finishes');

  // --- Start sync only asks when there is something to decide; covers are always on ---------------
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder();
  await p.evaluate(() => window.__tauMock.setPlanWarnings([{ code: 'cover_not_embedded', message: 'Kind of Blue: the cover was not put inside the songs (cover embedding currently accepts JPEG only)' }]));
  await stage('Mingus Ah Um');
  await p.getByRole('button', { name: 'Start sync' }).click(); await p.waitForTimeout(400);
  assert.equal(await p.getByRole('dialog', { name: /Ready to sync/ }).count() + await p.getByRole('alertdialog').count(), 0); ok('adds on a card reader start straight away: no "Ready to sync" dialog');
  assert.deepEqual(await p.evaluate(() => window.__tauMock.lastOptions()), { mirror: false, embed_covers: false, art_sidecar_pal256: true }); ok('the songs are left alone and the cover file the Pocket reads is always written');
  await p.waitForSelector('text=Sync complete', { timeout: 20000 });
  assert.match(await text(p.getByRole('status', { name: 'Sync complete' })), /./); assert.match(await text(p.getByRole('status', { name: 'Sync complete' })), /the cover was not put inside the songs/); ok('a cover that could not be embedded is reported when the sync finishes, not asked about first');
  await done();
  assert.equal(await p.getByText("Put each album's cover picture").count(), 0); ok('there are no cover options to tick any more');
  await p.evaluate(() => window.__tauMock.setPlanWarnings([]));
  await pk().getByLabel('Select Time Out').check(); await p.getByRole('button', { name: 'Remove', exact: true }).click();
  const mark = p.getByRole('button', { name: 'Mark for removal' }); if (await mark.count()) await mark.click();
  await stage('Head Hunters');
  const order = await p.evaluate(() => [...document.querySelectorAll('.wb-bar .seg')].map((e) => [...e.classList].filter((c) => c.startsWith('k-')).join('')));
  assert.deepEqual(order.slice(-2), ['k-rm', 'k-add']); ok('removals are stacked at the end of the used bar, just before the adding segment');
  assert.ok(order.indexOf('k-other') !== -1 && order.indexOf('k-other') < order.indexOf('k-rm')); ok('and after the core and other-data segments, not carved into a core');
  await p.getByRole('button', { name: 'Start sync' }).click(); await p.waitForTimeout(300);
  assert.equal(await p.getByRole('dialog', { name: /Ready to sync/ }).count(), 1); ok('a removal still asks before it starts');
  await p.getByRole('button', { name: 'Back' }).click(); await p.getByRole('button', { name: 'Clear all' }).click();

  // --- each album shows its own circular progress while it is copied --------------------
  await fresh('?connection=card_reader'); await openLibrary(); await chooseFolder();
  await stage('Saxophone Colossus', 'Head Hunters');
  await p.getByRole('button', { name: 'Start sync' }).click();
  const seen = new Set();
  for (let i = 0; i < 40; i++) {
    for (const l of await pc().locator('[aria-label^="Waiting to copy"], [aria-label^="Copying"], [aria-label^="Copied"]').evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')))) seen.add(l.replace(/, \d+ percent/, ''));
    if (await p.getByRole('status', { name: 'Sync complete' }).count()) break;
    await p.waitForTimeout(100);
  }
  const labels = [...seen].join(' | ');
  assert.match(labels, /Waiting to copy/); assert.match(labels, /Copying (Saxophone Colossus|Head Hunters)/); assert.match(labels, /Copied (Saxophone Colossus|Head Hunters)/); ok('albums go from waiting, to copying, to copied, one after another');
  await p.waitForSelector('text=Sync complete', { timeout: 20000 }); await done();
  assert.equal(await pc().getByRole('progressbar').count(), 0); ok('the rings are gone when the sync is over');

  // --- the card's memory can be forgotten from the connection menu ---------------------------
  await p.getByRole('button', { name: /Card reader/ }).click();
  assert.equal(await p.getByRole('menuitem', { name: /Forget what the app remembers about this card/ }).count(), 1); ok('the connection menu offers to forget what the app remembers about the card');
  await p.getByRole('menuitem', { name: /Forget what the app remembers about this card/ }).click(); await p.waitForTimeout(600);
  assert.equal(await p.getByRole('menuitem').count(), 0); assert.match(await text(pk()), /albums?/); ok('forgetting closes the menu and reloads the card');

  // --- pressing Start sync shows a status at once, even while the plan is still being worked out ----
  await fresh(); await openLibrary(); await chooseFolder();
  await p.evaluate(() => window.__tauMock.setPlanDelay(1200));
  await stage((await pc().locator('input[aria-label^="Select "]').first().getAttribute('aria-label')).replace('Select ', ''));
  await p.getByRole('button', { name: 'Start sync' }).click(); await p.waitForTimeout(250);
  const prep = p.getByRole('region', { name: 'Sync progress' });
  assert.equal(await prep.count(), 1); assert.match(await text(prep), /Preparing sync/); assert.equal(await prep.getByRole('button', { name: 'Cancel sync' }).count(), 0); ok('Start sync shows "Preparing sync" with the bar straight away, with nothing to cancel yet');
  await p.waitForTimeout(2500); await p.evaluate(() => window.__tauMock.setPlanDelay(0)); await done();

  // --- Appearance: a new theme can be edited, and a faint one is refused with a reason ---------------
  await fresh();
  await openLibrary();
  await p.getByRole('tablist', { name: 'Core sections' }).getByRole('tab', { name: 'Appearance' }).click(); await p.waitForTimeout(400);
  const ap = p.getByRole('region', { name: 'Appearance' });
  assert.equal(await ap.count(), 1); assert.match(await text(ap), /MY THEME/); ok('Appearance opens with a starter theme');
  await p.waitForTimeout(300);
  assert.match(await text(ap), /readable in TAU 0\.9 and in earlier versions/); assert.equal(await ap.getByRole('button', { name: /Save tau-assets/ }).isEnabled(), true); ok('the starter theme passes and can be saved');
  // Install to the card: reviewed first, nothing happens until Install is pressed.
  const inst = ap.getByRole('button', { name: /^Install on / });
  assert.equal(await inst.isEnabled(), true); await inst.click(); await p.waitForTimeout(400);
  const rev = p.getByRole('dialog', { name: /Install on/ });
  assert.equal(await rev.count(), 1); assert.match(await text(rev), /MY THEME/); assert.match(await text(rev), /tau-assets\.bin/); assert.match(await text(rev), /nothing, there is no theme file on the card yet/); ok('Install on the card opens a review of what it will write and replace');
  await rev.getByRole('button', { name: 'Cancel' }).click(); await p.waitForTimeout(200);
  assert.equal(await p.getByRole('dialog', { name: /Install on/ }).count(), 0); assert.doesNotMatch(await text(ap), /Installed on/); ok('cancelling the review installs nothing');
  await inst.click(); await p.waitForTimeout(300); await p.getByRole('dialog', { name: /Install on/ }).getByRole('button', { name: 'Install', exact: true }).click(); await p.waitForTimeout(500);
  assert.match(await text(ap), /Installed on .* read back and checked/); assert.match(await text(ap), /Eject the card safely/); ok('confirming installs, says it was read back, and tells you what to do next');
  await inst.click(); await p.waitForTimeout(300);
  const again = p.getByRole('dialog', { name: /Install on/ });
  assert.match(await text(again), /saved to your backup folder first/); assert.match(await text(again), /METR/); ok('a second install says it replaces the file, backs it up and warns about what is not carried over');
  await again.getByRole('button', { name: 'Cancel' }).click(); await p.waitForTimeout(200);
  await ap.getByLabel('Main text colour').fill('#292829'); await p.waitForTimeout(500);
  assert.match(await text(ap), /text primary on surface is too faint/); assert.equal(await ap.getByRole('button', { name: /Save tau-assets/ }).isDisabled(), true); ok('faint text is refused with a plain reason and saving is blocked');
  await ap.getByRole('textbox', { name: /Name/ }).fill('tau'); await p.waitForTimeout(400);
  assert.match(await text(ap), /already a built-in theme/); ok('a built-in name is refused');
  await ap.getByRole('tab', { name: 'Light' }).click(); assert.equal(await ap.getByRole('tab', { name: 'Light' }).getAttribute('aria-selected'), 'true'); ok('the Light version can be switched to');

  // --- Send diagnostics: reads the Check the card holds, and offers a copy and a zip ---------------
  await fresh();
  await p.getByRole('button', { name: /Tools & settings/ }).click();
  await p.getByRole('button', { name: 'Send diagnostics' }).click(); await p.waitForTimeout(600);
  const dg = p.getByRole('region', { name: 'Send diagnostics' });
  assert.equal(await dg.count(), 1); assert.match(await text(dg), /Nothing is uploaded/); ok('Send diagnostics opens and says nothing is uploaded');
  assert.match(await text(dg), /alfatreze\.TAU_DEV_67/); assert.match(await text(dg), /some checks failed/); assert.match(await text(dg), /Playback counters/); ok('it shows the saved Check result of the core on the card');
  assert.match(await text(dg), /20261002_191502\.png/); assert.match(await text(dg), /Screenshots with a Check report/); ok('it lists the screenshots that hold a Check report');
  assert.equal(await dg.getByRole('button', { name: 'Create zip…' }).isEnabled(), true); assert.equal(await dg.getByRole('button', { name: 'Copy summary' }).isEnabled(), true); ok('copy and zip are offered once there is something to send');

  assert.deepEqual(errors, []); ok('no page errors and no unmocked commands');
  await b.close();
  console.log(`\n${passed} checks passed`);
})().catch((e) => { console.error('\nFAILED:', e.message); process.exit(1); });

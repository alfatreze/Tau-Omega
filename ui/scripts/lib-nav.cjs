// Shared steps for the platforms-first Library: platform browser -> platform page -> game page.

/** Returns to the platform browser from a platform or game page (no-op when already there). */
async function toPlatforms(p) {
  const back = p.locator('[data-testid="lib-back-to-platforms"]');
  if (await back.count()) await back.click();
  await p.locator('[data-testid="lib-platform-browser"]').waitFor({ state: 'visible' });
}

/** Opens one platform page from anywhere inside the Library. */
async function openPlatform(p, platformId) {
  await toPlatforms(p);
  await p
    .locator(`[data-testid="lib-platform-card"][data-platform-id="${platformId}"], [data-testid="lib-platform-row"][data-platform-id="${platformId}"]`)
    .first()
    .click();
  await p.locator(`[data-testid="lib-platform-detail"][data-platform-id="${platformId}"]`).waitFor({ state: 'visible' });
}

/** Opens one game page from anywhere inside the Library. */
async function openGame(p, platformId, title) {
  await openPlatform(p, platformId);
  await p
    .locator('[data-testid="lib-platform-detail"]')
    .getByRole('button', { name: `Open details for ${title}` })
    .or(p.locator('.cf-row-main', { hasText: title }))
    .first()
    .click();
  await p.locator('#libv-detail-title', { hasText: title }).waitFor({ state: 'visible' });
}

module.exports = { toPlatforms, openPlatform, openGame };

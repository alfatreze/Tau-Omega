// Core features (Music, Playlists, Meter Lab, ...) live as tabs inside a core's page.

/** Opens a tab of the mock card's main Tau core: Cores -> TAU -> tau.omega -> tab. */
async function openCoreTab(p, tab) {
  const group = p.locator('#sidebar nav .nav-group', { hasText: 'Cores' });
  await group.click();
  await p.locator('.ov-card').filter({ has: p.getByText('TAU', { exact: true }) }).first().click();
  await p.locator('.pv-open', { hasText: 'tau.omega' }).first().click();
  await p.getByRole('tab', { name: tab, exact: true }).first().click();
}

module.exports = { openCoreTab };

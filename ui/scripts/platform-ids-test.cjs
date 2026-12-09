// The interface resolves platform spellings to the engine's ids (D-035).
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/platform-ids-test.cjs
const assert = require('node:assert/strict');
const { chromium } = require('playwright');
const url = process.env.URL || 'http://localhost:5173';

(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage();
  await p.goto(url, { waitUntil: 'networkidle' });
  const r = await p.evaluate(async () => {
    const { normalizePlatformIdForCoreMatch: n, resolvePlatformMeta, ALL_CATALOG_PLATFORMS } = await import('/src/lib/platformCatalog.ts');
    const aliases = (await import('/src/lib/generated/platformAliases.json')).default;
    const pairs = ['ps1', 'PSX', 'vb', 'virtualboy', 'a2600', 'neogeo', 'segacd', 'wsc', 'megadrive', 'fds', 'pcecd', 'dspico', 'unheard'].map((id) => [id, n(id)]);
    // a catalogue entry is never filed under another spelling of itself
    const stale = ALL_CATALOG_PLATFORMS.filter((e) => aliases[e.id]).map((e) => e.id);
    return { pairs, stale, name: resolvePlatformMeta('ps1').name };
  });
  assert.deepEqual(r.pairs, [['ps1', 'psx'], ['PSX', 'psx'], ['vb', 'virtualboy'], ['virtualboy', 'virtualboy'], ['a2600', '2600'], ['neogeo', 'ng'], ['segacd', 'megacd'], ['wsc', 'wonderswan'], ['megadrive', 'genesis'], ['fds', 'nes'], ['pcecd', 'pce'], ['dspico', 'nds'], ['unheard', 'unheard']]);
  assert.deepEqual(r.stale, []);
  assert.equal(r.name, 'PlayStation');
  console.log('ok - platform spellings resolve to one id\n1 checks passed');
  await b.close();
})().catch((e) => { console.error('FAILED:', e.message); process.exit(1); });

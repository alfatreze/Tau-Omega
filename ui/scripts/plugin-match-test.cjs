// The UI's core matching agrees with testdata/plugins/match-cases.json (the Rust matcher is tested against the same file).
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/plugin-match-test.cjs
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright');

const url = process.env.URL || 'http://localhost:5173';
const cases = JSON.parse(fs.readFileSync(path.join(__dirname, '../../testdata/plugins/match-cases.json'), 'utf8'));

(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage();
  await p.goto(url, { waitUntil: 'networkidle' });
  const got = await p.evaluate(async (list) => {
    const { extensionsForCore } = await import('/src/lib/coreExtensions.ts');
    const byTab = { palettes: 'gb-palettes' };
    return list.map((c) => {
      const core = c.kind === 'core'
        ? { id: c.id, author: c.author, platform: c.platform, media_platform: c.media_platform, library_capable: c.library_capable, playlist: c.playlist ? { file: 'playlist.m3u' } : null }
        : null;
      const platformIds = c.kind === 'core' ? [c.platform] : c.platforms;
      const tabs = extensionsForCore({ device: 'analogue_pocket', coreId: c.id, platformIds, core });
      const ids = new Set();
      for (const t of tabs) {
        if (byTab[t.id]) ids.add(byTab[t.id]);
        else ids.add(tabs.some((x) => x.id === 'playlists') ? 'tau' : 'harpmudd');
      }
      return [...ids].sort();
    });
  }, cases);
  cases.forEach((c, i) => assert.deepEqual(got[i], [...c.expect].sort(), `case ${i}: ${JSON.stringify(c)} -> ${JSON.stringify(got[i])}`));
  console.log(`ok - ${cases.length} matching cases\n1 checks passed`);
  await b.close();
})().catch((e) => { console.error('FAILED:', e.message); process.exit(1); });

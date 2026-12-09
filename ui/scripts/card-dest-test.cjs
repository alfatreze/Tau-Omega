// The interface's destination rule agrees with testdata/plugins/destination-cases.json (the engine is tested against it too).
// Usage: (npm run dev &) && NODE_PATH=$(npm root -g) node scripts/card-dest-test.cjs
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright');
const url = process.env.URL || 'http://localhost:5173';
const cases = JSON.parse(fs.readFileSync(path.join(__dirname, '../../testdata/plugins/destination-cases.json'), 'utf8'));

(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH || undefined });
  const p = await b.newPage();
  await p.goto(url, { waitUntil: 'networkidle' });
  const got = await p.evaluate(async (list) => {
    const { libraryDest } = await import('/src/lib/cardDest.ts');
    return list.map((c) => libraryDest({ hardwareId: c.hardware, corePlatform: c.core_platform, itemPlatform: c.item_platform, fileName: c.file, folder: c.folder }));
  }, cases);
  cases.forEach((c, i) => assert.equal(got[i], c.expect ?? '', `case ${i}: ${JSON.stringify(c)}`));
  console.log(`ok - ${cases.length} destination cases\n1 checks passed`);
  await b.close();
})().catch((e) => { console.error('FAILED:', e.message); process.exit(1); });

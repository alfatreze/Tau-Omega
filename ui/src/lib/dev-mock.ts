/** Browser-only stand-in for the Tauri backend, so the UI can be run and
 * screenshotted with `npm run dev` without the desktop shell or a real card.
 * Installed by main.ts only in dev builds when Tauri is absent; never shipped.
 *
 * The library workbench commands are stateful: adding, removing and editing
 * albums through `execute_changes` changes what the next `list_library`
 * returns, and progress events are emitted like the real engine's. */
import { mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { platformFallbackArt } from './platformArt';
import corePlugins from './generated/corePlugins.json';
import { makePresetControls } from './spectrumControls';
import type { CompareRow, CoreFacts, FactState, FactValue } from './types';

const CARD = '/Volumes/Pocket';
const MEDIA = `${CARD}/Assets/tau/common`;
const LIBRARY = '/Users/me/Music';
const MB = 1e6;
const GB = 1e9;

const mc = (id: string, name: string, owner: string, repo: string, category: string, manufacturer: string, year: number, version: string, date: string, license = false, extra: Record<string, unknown> = {}) => ({
  id, author: id.split('.')[0], name, repository: { owner, name: repo }, requires_license: license, license_filename: license ? 'beta.bin' : '',
  sponsor: { links: license ? [] : [`https://github.com/sponsors/${owner}`] }, replaces: [] as string[], declares_ai: [] as string[],
  platform_id: name.toLowerCase().replace(/\W/g, ''), version, release_date: date, category, manufacturer, year,
  download_url: version ? `https://github.com/${owner}/${repo}/releases/download/${version}/${id}.${version}.zip` : '',
  firmware_required: '1.1', dock_supported: true, link_port: false, sleep_supported: false,
  assets: [{ platform: name.toLowerCase().replace(/\W/g, ''), filename: '', extensions: ['sfc', 'smc'], core_specific: false }],
  history: version ? [{ version, release_date: date, download_url: '' }, { version: '0.9.0', release_date: '2025-05-01', download_url: '' }] : [],
  source: 'openfpga-library', channel: '',
  ...extra,
});
const tauOpt = (core_id: string, channel: string, diagnostics: boolean, versions: [string, string][]) => ({ core_id, channel, diagnostics, history: versions.map(([version, release_date]) => ({ version, release_date, download_url: '' })) });
const tauCard = () => mc('alfatreze.TAU', 'Tau', 'alfatreze', 'Tau-Alpha', 'Media Players', 'alfatreze', 2026, '0.6.1', '2026-10-21', false, { source: 'openfpga-library', channel: '', platform_id: 'tau', sponsor: { links: [] }, assets: [], firmware_required: '', dock_supported: null, link_port: null, sleep_supported: null, history: [], listings: [{ source: 'openfpga-library', version: '0.6.1', release_date: '2026-10-21', download_url: '' }, { source: 'tau-alpha', version: '0.5.1', release_date: '2026-10-16', download_url: '' }], options: [
  tauOpt('alfatreze.TAU', 'Stable', false, [['0.5.1', '2026-10-16'], ['0.5.0', '2026-09-27']]), tauOpt('alfatreze.TAU Diagnostics', 'Stable', true, [['0.5.1', '2026-10-16']]),
  tauOpt('alfatreze.TAU Preview', 'Preview', false, [['0.6.0-preview.1', '2026-10-09']]), tauOpt('alfatreze.TAU Preview Diagnostics', 'Preview', true, [['0.6.0-preview.1', '2026-10-09']]),
  tauOpt('alfatreze.TAU DEV', 'Dev', false, []),
] });
const marketCores = [
  tauCard(),
  mc('agg23.SNES', 'SNES', 'agg23', 'openfpga-SNES', 'Console', 'Nintendo', 1990, '1.4.0', '2026-09-02', false, { firmware_required: '2.0' }),
  mc('agg23.Arduboy', 'Arduboy', 'agg23', 'openfpga-arduboy', 'Handheld', 'Arduboy', 2016, '0.9.0', '2022-09-03', false, { history: [{ version: '0.9.0', release_date: '2022-09-03', download_url: '' }] }),
  mc('Alius.ChisKit', 'ChisKit', 'gpzi994', 'ChisKit', 'Utility', 'Alius', 2026, '0.01b', '2026-10-11', false, { declares_ai: ['Claude'] }),
  mc('jotego.jtcps1', 'Capcom CPS1', 'jotego', 'jtcores', 'Arcade', 'Capcom', 1988, 'c68f02e', '2026-10-11', true, { raw_name: 'jtcps1', games: ['Final Fight', "Ghouls'n Ghosts", 'Street Fighter II', 'Strider'] }),
  mc('jotego.jtbiocom', 'Bionic Commando', 'jotego', 'jtcores', 'Arcade', 'Capcom', 1987, 'c68f02e', '2026-09-20', false, { raw_name: 'jtbiocom', platform_id: 'jtbiocom', games: ['Bionic Commando', 'Section Z', 'Legendary Wings'] }),
  mc('jotego.jtkicker', 'Kicker', 'jotego', 'jtcores', 'Arcade', 'Konami', 1985, 'c68f02e', '2026-08-30', false, { raw_name: 'jtkicker', platform_id: 'jtkicker', games: ["Shao-Lin's Road", 'Kicker'] }),
  mc('Spiritualized.GBA', 'Game Boy Advance', 'Spiritualized', 'GBA', 'Handheld', 'Nintendo', 2001, '1.2.0', '2026-10-05', false, { platform_id: 'gba', firmware_required: '2.2' }),
  mc('mincer_ray.GBA', 'GBA (mincer_ray)', 'mincer_ray', 'openfpga-GBA', 'Handheld', 'Nintendo', 2001, '0.9.4', '2026-07-12', false, { platform_id: 'gba', firmware_required: '2.1' }),
  mc('BitBird.GBA', 'GBA (BitBird)', 'BitBird', 'pocket-gba', 'Handheld', 'Nintendo', 2001, '2.0.1', '2026-04-18', false, { platform_id: 'gba', firmware_required: '2.2' }),
  mc('K3V.GBA', 'GBA (K3V)', 'K3V', 'gba-pocket', 'Handheld', 'Nintendo', 2001, '0.4.0', '2025-11-02', false, { platform_id: 'gba', firmware_required: '2.1' }),
  mc('coc.bublbobl', 'Bubble Bobble', 'coc', 'bublbobl', 'Arcade', 'Taito', 1986, '1.0.0', '2026-09-26', true),
  mc('spiritualized.GB', 'Game Boy', 'spiritualized', 'gb', 'Handheld', 'Nintendo', 1989, '1.2.1', '2026-08-14', false, { dock_supported: false }),
  mc('Mazamars312.PCE', 'PC Engine', 'Mazamars312', 'pce', 'Console', 'NEC', 1987, '2.0.3', '2025-12-01'),
  mc('zz.NoRelease', 'Unreleased', 'zz', 'none', 'Computer', 'Nobody', 2026, '', ''),
  ...['Amiga', 'C64', 'ZX Spectrum', 'NES', 'Genesis', 'Neo Geo', 'Atari 2600', 'Intellivision', 'Vectrex', 'MSX', 'CPC', 'Apple II'].map((n, i) =>
    mc(`pack.${n.replace(/\W/g, '')}`, n, 'pack', n.toLowerCase().replace(/\W/g, ''), i % 3 ? 'Computer' : 'Console', 'Various', 1977 + i * 2, `1.${i}.0`, `2025-0${1 + (i % 9)}-1${i % 9}`)),
];
// ---- Core comparison mock: realistic per-core facts for the GBA cores, derived defaults for the rest ------------------------------
const fv = (state: FactState, detail: string, source: string): FactValue => ({ state, detail, source });
const GBA_FACTS: Record<string, Partial<CoreFacts>> = {
  'Spiritualized.GBA': { last_release: '2026-10-05', releases_last_12m: 7, bios: fv('partial', 'Optional: gba_bios.bin gives best compatibility', 'data.json'), rtc: fv('yes', 'Real-time clock for Pokémon and Boktai', 'data.json'), display_modes: fv('yes', '8 display modes (integer scale, LCD ghosting)', 'video.json'), menu_features: ['Fast Forward', 'Turbo A/B', 'Sleep'], readme_quotes: [{ topic: 'BIOS', text: 'A GBA BIOS is optional. Without it the core uses a high-level replacement.', source: 'README @ v1.2.0' }, { topic: 'Save states', text: 'Save states and sleep are fully supported.', source: 'README @ v1.2.0' }] },
  'mincer_ray.GBA': { last_release: '2026-07-12', releases_last_12m: 4, bios: fv('no', 'No BIOS file needed', 'data.json'), rtc: fv('not_stated', 'Not mentioned by the author', 'data.json'), display_modes: fv('partial', '3 display modes', 'video.json'), menu_features: ['Fast Forward'], readme_quotes: [{ topic: 'Compatibility', text: 'Most commercial games boot; a few need the cartridge-save patch.', source: 'README @ v0.9.4' }] },
  'BitBird.GBA': { last_release: '2026-04-18', releases_last_12m: 3, bios: fv('yes', 'Required: gba_bios.bin (16 KB)', 'data.json'), rtc: fv('no', 'No real-time clock', 'data.json'), display_modes: fv('yes', '8 display modes (integer scale, LCD ghosting)', 'video.json'), menu_features: ['Fast Forward', 'Turbo A/B'], readme_quotes: [{ topic: 'BIOS', text: 'You must supply your own gba_bios.bin in Assets/gba/common.', source: 'README @ v2.0.1' }] },
  'K3V.GBA': { last_release: '2025-11-02', releases_last_12m: 1, bios: fv('no', 'No BIOS file needed', 'data.json'), rtc: fv('not_stated', 'Not mentioned by the author', 'data.json'), display_modes: fv('no', 'Single fixed display mode', 'video.json'), menu_features: [], readme_quotes: [] },
};
const mockCoreFacts = (id: string): CoreFacts => {
  const c = marketCores.find((m) => m.id === id) as unknown as { id: string; name: string; author: string; version: string; release_date: string; download_url: string; requires_license: boolean; license_filename: string; firmware_required: string; dock_supported: boolean | null; link_port: boolean | null } | undefined;
  const o = GBA_FACTS[id] ?? {};
  return {
    core_id: id, display_name: c?.name ?? id, author: c?.author ?? id.split('.')[0], version: c?.version ?? '', download_url: c?.download_url ?? '', facts_hash: `mock-${id}`,
    last_release: c?.release_date ?? '', releases_last_12m: 2, min_firmware: c?.firmware_required ?? '', requires_license: !!c?.requires_license, license_filename: c?.license_filename ?? '',
    save_states: fv('yes', 'Save states supported', 'core.json'), dock: fv(c?.dock_supported === false ? 'no' : 'yes', c?.dock_supported === false ? 'No dock output' : 'Docked video output', 'interact.json'),
    link_port: fv(c?.link_port ? 'yes' : 'no', c?.link_port ? 'Link cable supported' : 'No link cable support', 'data.json'), bios: fv('no', 'No BIOS file needed', 'data.json'), rtc: fv('not_stated', 'Not mentioned by the author', 'data.json'),
    display_modes: fv('yes', '4 display modes', 'video.json'), open_source: fv('yes', 'Source on GitHub', 'core.json'), menu_features: ['Fast Forward'], readme_quotes: [],
    extracted_from_zip: id !== 'K3V.GBA', release_tag: id === 'K3V.GBA' ? '' : `v${c?.version ?? ''}`, ...o,
  };
};
const mockCompare = (ids: string[]) => {
  const cores = ids.map(mockCoreFacts);
  const row = (rid: string, label: string, pick: (f: CoreFacts) => FactValue): CompareRow => {
    const values = cores.map(pick); const key = (v: FactValue) => `${v.state}|${v.detail}`;
    return { id: rid, label, values, differs: new Set(values.map(key)).size > 1 };
  };
  const rows: CompareRow[] = [
    row('last_release', 'Last release', (f) => (f.last_release ? fv('yes', `${f.last_release} (${f.version})`, f.extracted_from_zip ? 'core.json' : 'catalog') : fv('not_stated', 'Unknown', 'catalog'))),
    row('activity', 'Activity (12m)', (f) => fv(f.releases_last_12m ? 'yes' : 'no', `${f.releases_last_12m} ${f.releases_last_12m === 1 ? 'release' : 'releases'} in last 12m`, 'catalog')),
    row('min_firmware', 'Min firmware', (f) => (f.min_firmware ? fv('yes', `Pocket OS ${f.min_firmware}`, f.extracted_from_zip ? 'core.json' : 'catalog') : fv('not_stated', 'Not stated', 'catalog'))),
    row('license', 'License', (f) => (f.requires_license ? fv('partial', `Requires ${f.license_filename || 'license key'}`, 'catalog') : fv('yes', 'Free (no key)', 'catalog'))),
    row('save_states', 'Save states', (f) => f.save_states), row('bios', 'BIOS', (f) => f.bios), row('rtc', 'Real-time clock (RTC)', (f) => f.rtc), row('display_modes', 'Display modes', (f) => f.display_modes),
    row('menu_features', 'Core menu options', (f) => (f.menu_features.length ? fv('yes', f.menu_features.join(', '), 'interact.json') : fv('no', 'None', 'interact.json'))),
    row('dock', 'Analogue Dock', (f) => f.dock), row('link_port', 'Link port', (f) => f.link_port),
    row('sleep', 'Sleep', () => fv('yes', 'Sleep and wake supported', 'core.json')), row('open_source', 'Open source', (f) => f.open_source),
  ];
  return { cores, rows };
};
// Placeholder pictures for the dev mock: a square "icon" and a wide "banner" drawn from the id, none for one core.
const svgUrl = (w: number, h: number, id: string) => {
  let hue = 0; for (const c of id) hue = (hue * 31 + c.charCodeAt(0)) % 360;
  return `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><rect width="100%" height="100%" fill="#000"/><circle cx="${w / 2}" cy="${h / 2}" r="${Math.min(w, h) / 3}" fill="hsl(${hue},0%,85%)"/></svg>`)}`;
};
// ---- Cores section mock: a small card with GBA (BIOS missing), GB, Amiga and a core with no platform ----------------------------
const plat = (id: string, name: string, category: string, manufacturer: string, year: number) => ({ id, name, category, manufacturer, year, has_image: true });
const PLAT: Record<string, ReturnType<typeof plat>> = {
  gba: plat('gba', 'Game Boy Advance', 'Handheld', 'Nintendo', 2001), gb: plat('gb', 'Game Boy', 'Handheld', 'Nintendo', 1989), snes: plat('snes', 'SNES', 'Console', 'Nintendo', 1990),
  tau: plat('tau', 'TAU', 'Media Players', 'alfatreze', 2026),
  mp3player: { id: 'mp3player', name: 'MP3 Player', category: 'Media Players', manufacturer: 'HarpMudd', year: 2024, has_image: false },
  spectrumdeck: plat('spectrumdeck', 'SpectrumDeck', 'Computer', 'alfatreze', 2026),
  amiga: plat('amiga', 'Amiga', 'Computer', 'Commodore', 1985), _none: { id: '_none', name: 'No platform', category: '', manufacturer: '', year: 0, has_image: false },
};
const crow = (id: string, platform: string, version: string, missing = 0) => ({ id, shortname: id.split('.')[1], author: id.split('.')[0], version, platform, platforms: [platform], missing });
  const mockRoleUnused = 0; void mockRoleUnused;
const mockValidate = (t: string): string | null => { if (!t.trim()) return 'The template is empty.'; const toks = [...t.matchAll(/\{(\w+)\}/g)].map((m) => m[1]); if (toks.some((x) => !['series', 'n', 'major', 'minor', 'patch', 'pre', 'any'].includes(x))) return 'A token is not known.'; if (/\}\{/.test(t)) return 'Two tokens touch. Put some text between them so Omega knows where one ends.'; if (!toks.some((x) => ['n', 'major', 'minor', 'patch', 'pre'].includes(x))) return 'Nothing here orders the builds. Add {n}, a SemVer token or {pre}.'; return null; };
const mockDisabled: { id: string; shortname: string; version: string; disabled_at: number; reasons: string[] }[] = [];
const mockRemovedCores = new Set<string>();
// The Spectrum library: set window.__spectrum = 'empty' | 'unreadable' for those states.
let mockLooked = false;
let mockSpectrumChoice: { gameId: string; sha256: string } | null = null;
const mockSpectrumControls: Record<string, string> = {};
const mockSpectrumPulledIds = new Set<string>();
const mockSpectrumCardOnlyCatalog: import('./generated').CardOnlyGame[] = [
  {
    game_id: 'g-card-chase',
    title: 'Chase H.Q.',
    model: '128k',
    details: 'Ocean Software / Taito (1989). High-speed 128K arcade pursuit racer.',
    has_controls: true,
    controls_json: '{"defaultScheme":0,"schemes":[{"name":"Kempston","bindings":[[2,0,3,0],[2,0,2,0],[2,0,1,0],[2,0,0,0],[2,0,4,0],[2,0,5,0],[1,0,20,0],[1,0,36,0],[4,0,0,0],[1,0,35,0]]}],"layerBinds":[[1,0,15,0],[1,0,16,0],[1,0,20,0],[1,0,30,0]],"macro":[],"radial":[]}',
    cover_data_url: null,
    total_bytes: 162719,
    releases: [
      { sha256: 'card-chase-s1', card_rel_path: 'common/games/chase-h-q-side1.tzx', file_name: 'chase-h-q-side1.tzx', format: 'tzx', label: 'Side 1 (TZX)', bytes: 121153, is_default: true, present_on_card: true },
      { sha256: 'card-chase-s2', card_rel_path: 'common/games/chase-h-q-side2.tzx', file_name: 'chase-h-q-side2.tzx', format: 'tzx', label: 'Side 2 (TZX)', bytes: 41566, is_default: false, present_on_card: true },
    ],
  },
  {
    game_id: 'g-card-macadam',
    title: 'Macadam Bumper',
    model: '48k',
    details: 'ERE Informatique (1985). Classic 48K pinball table with customizable bumpers.',
    has_controls: true,
    controls_json: '{"defaultScheme":0,"schemes":[{"name":"Pinball","bindings":[[1,0,3,0],[1,0,38,0],[1,0,0,0],[1,0,35,0],[1,0,35,0],[1,0,0,0],[1,0,3,0],[1,0,38,0],[4,0,0,0],[1,0,35,0]]}],"layerBinds":[[1,0,3,0],[1,0,38,0],[1,0,30,0],[1,0,25,0]],"macro":[],"radial":[]}',
    cover_data_url: null,
    total_bytes: 113096,
    releases: [
      { sha256: 'card-macadam-1', card_rel_path: 'common/games/Macadam Bumper.tzx', file_name: 'Macadam Bumper.tzx', format: 'tzx', label: 'Players', bytes: 113096, is_default: true, present_on_card: true },
    ],
  },
];
const mockSpectrumLibrary = (card: string, providers: string[] = []): import('./generated').LibraryView => {
  const mode = (window as unknown as { __spectrum?: string }).__spectrum;
  const file = (sha: string, game: string, rel: string, format: string, label: string, extra: Partial<import('./generated').ReleaseView> = {}): import('./generated').ReleaseView => ({
    release: { sha256: sha, game_id: game, source_id: 'vault', rel_path: rel, format, label, bytes: 49152 },
    launchable: true, present: true, on_card: false, preferred: false, converted_from: null, untested: false, ...extra,
  });
  const baseGames: import('./generated').GameView[] = [
    { game_id: 'g1', title: 'Atic Atac', model: '48k', details: providers.length && mockLooked ? '1983, Ultimate, Arcade' : '', on_card: false, chosen: false, controls_json: mockSpectrumControls.g1 ?? null, card_controls_json: null, releases: [file('a', 'g1', 'ZX Spectrum/Atic Atac.trd', 'trd', 'TRD', { launchable: false, preferred: true })] },
    { game_id: 'g2', title: 'Manic Miner', model: '48k', details: '', on_card: !!card, chosen: false, controls_json: mockSpectrumControls.g2 ?? null, card_controls_json: null, releases: [file('b', 'g2', 'ZX Spectrum/Manic Miner (1983).tzx', 'tzx', '1983', { preferred: true, on_card: !!card }), file('c', 'g2', 'ZX Spectrum/Manic Miner (1983)[a].z80', 'z80', '1983, a', { present: false }), file('d', 'g2', 'abc/Manic Miner.tzx', 'tzx', 'Converted from PZX', { converted_from: 'e', untested: true })] },
  ];
  const pulledGames: import('./generated').GameView[] = mockSpectrumCardOnlyCatalog
    .filter((cg) => mockSpectrumPulledIds.has(cg.game_id))
    .map((cg) => ({
      game_id: cg.game_id,
      title: cg.title,
      model: cg.model,
      details: cg.details,
      on_card: true,
      chosen: false,
      controls_json: cg.controls_json,
      card_controls_json: cg.controls_json,
      releases: cg.releases.map((r, idx) => file(r.sha256, cg.game_id, `ZX Spectrum/${r.file_name}`, r.format, r.label, { preferred: idx === 0, on_card: true })),
    }));
  const games = [...baseGames, ...pulledGames];
  const chosen = mockSpectrumChoice;
  if (chosen) {
    const game = games.find((g) => g.game_id === chosen.gameId);
    if (game) {
      game.chosen = true;
      game.releases.forEach((r) => (r.preferred = r.release.sha256 === chosen.sha256));
      game.releases.sort((a, b) => Number(b.preferred) - Number(a.preferred));
    }
  }
  const remainingOnlyOnCard = mockSpectrumCardOnlyCatalog.filter((cg) => !mockSpectrumPulledIds.has(cg.game_id)).length;
  const state: import('./generated').CardLibrary = !card ? { state: 'no_card' } : mode === 'unreadable' ? { state: 'unreadable', problem: 'catalog checksum mismatch' } : mode === 'empty' ? { state: 'empty' } : { state: 'present', games: 3, files: 4, only_on_card: remainingOnlyOnCard };
  return { games: mode === 'empty' ? [] : games, unidentified: mode === 'empty' ? 0 : 1, card: state, conversion_problems: mode === 'empty' ? [] : ['ZX Spectrum/Broken.csw: not a CSW file'] };
};
const mockSpectrumPlan = (options: import('./generated').PublishOptions): import('./generated').PublishPlan => {
  const mode = (window as unknown as { __spectrum?: string }).__spectrum;
  const unreadable = mode === 'unreadable';
  const blocked = unreadable && !options.replace_unreadable;
  return {
    plan_id: `plan-${options.covers}-${options.replace_unreadable}${options.replace_covers ? '-replace' : ''}${options.replace_controls ? '-controls' : ''}`,
    games_added: 1, games_updated: 1, covers_added: options.covers ? 2 : 0,
    controls_count: Object.keys(mockSpectrumControls).length || (options.replace_controls ? 1 : 0),
    controls_replaced: options.replace_controls ? 1 : 0,
    files: [
      { rel_path: 'Assets/spectrumdeck/common/Games/Manic Miner [0badcafe].tzx', title: 'Manic Miner', bytes: 49152, copy_only: false },
      { rel_path: 'Assets/spectrumdeck/common/Games/Atic Atac [1badcafe].trd', title: 'Atic Atac', bytes: 655360, copy_only: true },
    ],
    bytes_to_write: 720000, writes_library: true,
    unreadable: unreadable ? 'catalog checksum mismatch' : null,
    blockers: blocked ? ['Omega cannot read the library on this card. Choose to replace it (it is backed up first) or leave it.'] : [],
    notes: ['1 file is copied but will not appear in the core\u2019s library, which cannot start that kind of file yet.'],
  };
};
const coresTreeMock = () => {
  if ((globalThis as { __device?: string }).__device === 'game_bub') {
    return [
      {
        platform: { id: 'gamebub', name: 'Game Bub', category: 'Handheld', manufacturer: 'Game Bub', year: 0, has_image: false },
        cores: [
          { id: 'elipsitz.SNES', shortname: 'SNES', author: 'elipsitz', version: '0.5.0', platform: 'gamebub', platforms: ['snes'], missing: 0, disabled: false },
        ],
      },
    ];
  }
  const mode = typeof window !== 'undefined' ? new URLSearchParams(window.location.search).get('card_cores') : null;
  let tree = coresTreeAll();
  if (mode === 'harpmudd') {
    tree = [...tree.filter((n) => n.platform.id !== 'tau'), { platform: PLAT.mp3player, cores: [crow('harpmudd.Mp3Player', 'mp3player', '1.7.0')] }];
  } else if (mode === 'spectrum') {
    tree = [...tree, { platform: PLAT.spectrumdeck, cores: [crow('alfatreze.SpectrumDeck', 'spectrumdeck', '0.5.0')] }];
  } else if (mode === 'none') {
    tree = tree.filter((n) => n.platform.id !== 'tau');
  }
  return tree.map((n) => ({ ...n, cores: n.cores.filter((c) => !mockRemovedCores.has(c.id)).map((c) => ({ ...c, disabled: mockDisabled.some((d) => d.id === c.id) })) }));
};
let mockNewCores: ReturnType<typeof crow>[] = [];
const coresTreeAll = () => [
  { platform: PLAT.snes, cores: [crow('agg23.SNES', 'snes', '0.4.4'), ...mockNewCores] },
  { platform: PLAT.gb, cores: [crow('Spiritualized.GB', 'gb', '1.3.0')] },
  { platform: PLAT.gba, cores: [crow('Spiritualized.GBA', 'gba', '1.2.0', mockBios ? 0 : 1), crow('other.GBAlt', 'gba', '0.3')] },
  { platform: PLAT.amiga, cores: [crow('Mazamars312.Amiga', 'amiga', '0.2.3')] },
  { platform: PLAT.tau, cores: [crow('tau.omega', 'tau', '0.3.0'), { ...crow('tau.player2', 'tau_preview', '0.2.1'), platforms: ['tau_preview', 'tau'] }] },
  { platform: PLAT._none, cores: [crow('solo.Thing', '', '1.0')] },
];
const slotOf = (name: string, o: Record<string, unknown> = {}) => ({ id: '0x100', name, required: false, filename: '', extensions: [] as string[], nonvolatile: false, core_specific: false, platform: 'gba', size_exact: null, size_maximum: null, ...o });
const detailFor = (id: string) => {
  const row = coresTreeMock().flatMap((n) => n.cores).find((c) => c.id === id)!;
  const p = row.platform ? [PLAT[row.platform]] : [];
  const slots = row.platform === 'gba' && id === 'Spiritualized.GBA'
    ? [slotOf('Cartridge', { required: true, extensions: ['gba', 'rom'] }), slotOf('Save RAM', { nonvolatile: true, extensions: ['sav'] }), slotOf('BIOS', { required: true, filename: 'gba_bios.bin', extensions: ['bin'], size_exact: 16384 })]
    : [slotOf('ROM', { required: true, extensions: row.platform === 'amiga' ? ['adf', 'hdf'] : ['gb', 'gbc'], platform: row.platform })];
  return { id, shortname: row.shortname, author: row.author, description: `${row.shortname} for the Analogue Pocket.`, url: `https://example.org/${row.shortname}`, version: row.version, date_release: '2026-01-02', firmware_required: '1.1', dock_supported: true, link_port: false, sleep_supported: false, platforms: p, slots, loads: [...new Set(slots.filter((s) => !s.filename && !s.nonvolatile).flatMap((s) => s.extensions.map((e: string) => e.toLowerCase())))].sort(), has_icon: true, has_interact: true };
};
const fe = (rel: string, bytes: number, kind: string, slot: string | null, extra: Record<string, unknown> = {}) => ({ rel_path: rel, name: rel.split('/').pop()!, bytes, modified: 1767225600, kind, slot, game: null, taken: null, group: kind === 'Rom' ? 'Game data' : '', purpose: '', purpose_source: '', support: false, ...extra });
const mockRoms: string[] = ['Advance Wars (USA).gba', 'Boktai 2 (USA).gba', 'Golden Sun (USA).gba', 'Metroid Fusion (USA).gba', 'Mother 3.gba', 'Zelda - Minish Cap (USA).gba'];
let mockGbPalettes: string[] = ['Analogue Palettes/Analogue Green.pal'];
let mockBios = false; const mockAdded: string[] = []; const mockGone: string[] = [];
const mockSavesCommon = [
  { ...fe('Boktai 2 (USA).sav', 65536, 'Save', 'Save RAM'), game: 'Boktai 2 (USA)' as string | null },
  { ...fe('Mother 3.sav', 131072, 'Save', 'Save RAM'), game: 'Mother 3' as string | null },
];
// Copies of the GBA core's saves: one from before the card's Boktai save moved on, holding a save the card no longer has.
const mockCopyFile = (name: string, modified: number) => ({ rel_path: `Saves/gba/common/${name}`, bytes: 65536, sha256: name, modified });
const mockSaveCopies: import('./types').SaveCopy[] = [{ id: '1790000000-Spiritualized.GBA', core_id: 'Spiritualized.GBA', card_label: 'Pocket', created_at: 1790000000, reason: 'asked', files: [mockCopyFile('Boktai 2 (USA).sav', 1789990000), mockCopyFile('Golden Sun.sav', 1789980000), mockCopyFile('Mother 3.sav', 1789970000)], total_bytes: 196608, folder: '/data/save-copies/1790000000-Spiritualized.GBA' }];
let mockCopyUpToDate = false;
const mockSaveStates = [
  { ...fe('20260101_120000_USR_00000000_Boktai 2 (USA).sta', 900000, 'State', null), game: 'Boktai 2 (USA)' as string | null, taken: '2026-01-01 12:00:00' as string | null },
];
const filesFor = (id: string) => {
  const d = detailFor(id); const gba = id === 'Spiritualized.GBA';
  const roms = gba ? [...mockRoms, ...mockAdded].filter((n) => !mockGone.includes(n)).map((n) => fe(n, 8 * MB, 'Rom', 'Cartridge')).concat(mockBios ? [fe('gba_bios.bin', 16384, 'Bios', 'BIOS', { group: 'BIOS and system', support: true, purpose_source: 'known', purpose: 'The Game Boy Advance boot ROM (16 KB). The core needs it to start any game. Slot "BIOS": required, exactly 16 KB.' })] : []).sort((a, b) => a.name.localeCompare(b.name)) : [];
  const folder = (role: string, label: string, rel: string, entries: unknown[], exists = true) => ({ folder: { role, platform: d.platforms[0]?.id ?? '', label, rel_path: rel }, exists, entries, total_files: entries.length, total_bytes: (entries as { bytes: number }[]).reduce((a, e) => a + e.bytes, 0), truncated: false });
  const pid = d.platforms[0]?.id ?? '_none';
  return {
    folders: [
      folder('AssetsShared', `Shared by every ${d.platforms[0]?.name ?? ''} core`, `Assets/${pid}/common`, roms),
      folder('AssetsCore', `Only ${d.shortname}`, `Assets/${pid}/${id}`, gba ? [fe('C2C03.PAL', 192, 'Bios', 'VS Pal', { group: 'Palettes', support: true, purpose_source: 'core', purpose: 'Colour palette for Nintendo Vs. System arcade games (the RP2C03 picture chip). Only used when playing Vs. System games. Slot "VS Pal": optional, exactly 192 bytes, only this core reads it.' }), fe('mpu.bin', 31616, 'Other', null, { group: 'Other files', support: true, purpose_source: 'guess', purpose: "Not named in the core's file list. It is in the core's own folder, so the core or its helper firmware probably reads it directly." })] : [], !!gba),
      folder('SavesShared', `Saves shared by every ${d.platforms[0]?.name ?? ''} core`, `Saves/${pid}/common`, gba ? [...mockSavesCommon] : []),
      folder('SaveStates', 'Save states', `Memories/Save States/${id}`, gba ? [...mockSaveStates] : []),
    ],
    missing: gba && !mockBios ? [{ slot: 'BIOS', filename: 'gba_bios.bin', folder_rel: 'Assets/gba/common', size_exact: 16384 }] : [],
    save_backups: [{ name: 'pocket-sync-save-backup__1791411688.zip', bytes: 2.4 * MB, modified: 1767225600 }],
  };
};
const thumb = (name: string) => { let h = 0; for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360; return `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="240" height="160"><rect width="100%" height="100%" fill="hsl(${h},35%,22%)"/><rect x="20" y="20" width="200" height="120" fill="hsl(${h},30%,35%)"/></svg>`)}`; };
const SHOTS = Array.from({ length: 24 }, (_, i) => ({ file: `202601${String(28 - Math.floor(i / 3)).padStart(2, '0')}_1${i % 6}0${i % 10}00.png`, taken: `2026-01-${String(28 - Math.floor(i / 3)).padStart(2, '0')} 1${i % 6}:0${i % 10}:00`, bytes: 900000, meta: i < 5 ? { core: 'Spiritualized.GBA', version: '1.2.0', loaded_file: 'Boktai 2 (USA).gba', platform_id: 'gba', platform_name: 'Game Boy Advance' } : i < 20 ? { core: 'other.GBAlt', version: '0.3', loaded_file: 'Mine.gba', platform_id: 'gba', platform_name: 'Game Boy Advance' } : null, recorded: i < 5, likely: i >= 20 && i < 22 ? 'no core is recorded in this older file; taken within a minute of one of this core\'s save states' : null }));
const addPlanFor = (a: Record<string, unknown>) => {
  const sources = (a.sources as string[]) ?? [];
  const items = sources.map((s) => { const name = s.split('/').pop()!; const dup = mockRoms.includes(name) || mockAdded.includes(name); return { source: s, dest_rel: `Assets/gba/${a.destination === 'CoreOnly' ? a.coreId : 'common'}/${name}`, bytes: 8 * MB, sha256: 'x', state: name.includes(':') ? { Refused: 'the name has a character the card cannot hold' } : dup ? (a.replace ? 'Different' : 'Identical') : 'New' }; });
  const n = (f: (s: unknown) => boolean) => items.filter((i) => f(i.state)).length;
  const fresh = n((s) => s === 'New'); const exts = [...new Set(sources.map((s) => s.split('.').pop()!).filter((e) => !['gba', 'rom', 'bin', 'sav'].includes(e)))];
  return { id: `mockadd-${a.destination}-${a.replace}-${sources.length}`, core_id: a.coreId, platform: a.platform, destination: a.destination, folder_rel: `Assets/gba/${a.destination === 'CoreOnly' ? a.coreId : 'common'}`, replace: a.replace, items, new_files: fresh, identical: n((s) => s === 'Identical'), different: n((s) => s === 'Different'), refused: n((s) => typeof s === 'object'), bytes_to_write: (fresh + n((s) => s === 'Different' && !!a.replace)) * 8 * MB, warnings: exts.length ? [`No file slot of this core reads ${exts.map((e) => '.' + e).join(', ')}; the core may ignore ${exts.length === 1 ? 'it' : 'them'}.`] : [], blocked: fresh + (a.replace ? n((s) => s === 'Different') : 0) === 0 ? 'Nothing to add: everything is already on the card.' : null };
};

const mockSkip: { rel: string; auto: [number, number]; edit: { never: boolean; lead: number | null; tail: number | null } | null }[] = [
  { rel: 'Live At The Hall/01 Intro.mp3', auto: [441000 - 8820, 0], edit: null },
  { rel: 'Live At The Hall/02 Hidden Track.mp3', auto: [0, 2646000 - 22050], edit: null },
  { rel: 'Live At The Hall/03 Plain.mp3', auto: [0, 0], edit: null },
];
const cores = [
  { id: 'tau.omega', author: 'tau', shortname: 'omega', version: '0.3.0', platform: 'tau', platforms: ['tau'], media_platform: 'tau', platform_category: 'Media Players', library_capable: true, audio_formats: [], index_status: 'ok', tracks: 7180 },
  { id: 'tau.player2', author: 'tau', shortname: 'player2', version: '0.2.1', platform: 'tau2', platforms: ['tau2'], media_platform: 'tau2', platform_category: 'Media Players', library_capable: true, audio_formats: [], index_status: 'missing', tracks: null },
  { id: 'harpmudd.Mp3Player', author: 'harpmudd', shortname: 'Mp3Player', version: '1.7.0', platform: 'mp3player', platforms: ['mp3player'], media_platform: 'mp3player', platform_category: 'Others', library_capable: false, audio_formats: ['mp3', 'flac'], playlist: { file: 'playlist.m3u', fixed_name: true, max_tracks: 256, max_bytes: 12288, name_limit: 12, list_file: 'playlists.m3u', formats: ['mp3', 'flac'] }, index_status: 'n/a', tracks: null },
  { id: 'agg23.SNES', author: 'agg23', shortname: 'SNES', version: '1.4.0', platform: 'snes', platforms: ['snes'], media_platform: 'snes', platform_category: 'Console', library_capable: false, audio_formats: [], index_status: 'n/a', tracks: null },
];

type Album = { id: string; dest_id: string; title: string; artist: string; year: string | null; tracks: number; bytes: number; has_cover: boolean };
const album = (artist: string, title: string, tracks: number, mb: number, year: number): Album => ({
  id: `${artist}/${title}`, dest_id: `${artist}/${title}`, title, artist, year: String(year), tracks, bytes: mb * MB, has_cover: true,
});
const sourceAlbums: Album[] = [
  album('Miles Davis', 'Kind of Blue', 5, 310, 1959), album('John Coltrane', 'A Love Supreme', 4, 268, 1965),
  album('John Coltrane', 'Blue Train', 5, 290, 1958), album('Charles Mingus', 'Mingus Ah Um', 9, 402, 1959),
  album('Dave Brubeck Quartet', 'Time Out', 7, 344, 1959), album('Herbie Hancock', 'Head Hunters', 4, 380, 1973),
  album('Art Blakey', 'Moanin', 6, 322, 1958), album('Sonny Rollins', 'Saxophone Colossus', 5, 296, 1956),
  album('Charles Mingus', 'The Black Saint', 4, 712, 1963), album('Miles Davis', 'Bitches Brew', 7, 1380, 1970),
  album('Herbie Hancock', 'Maiden Voyage', 5, 330, 1965),
];
// The card starts with four albums; Blue Train is short a track ("changed").
let cardAlbums: Album[] = ['Kind of Blue', 'Blue Train', 'Time Out', 'Maiden Voyage'].map((t) => {
  const a = { ...sourceAlbums.find((s) => s.title === t)! };
  if (t === 'Blue Train') { a.tracks = 4; a.bytes -= 60 * MB; }
  return a;
});
let mounted = true;
let connection: 'direct_usb' | 'card_reader' | 'unknown' = 'direct_usb';
/** `?os=windows` shows what someone without a Mac sees. */
const markerApplies = !(typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('os') === 'windows');
let prefs = { history_keep_last: 100, history_keep_days: 365, remove_mode: 'backup', backup_dir: null as string | null, remove_explained: false, slow_alert_suppressed: false, check_updates: true, update_notice_shown: true, card_marker: 'ask', manage_jotego_names: false, force_cue_index: false, core_disable: (() => { try { return localStorage.getItem('tau.mock.coreDisable') ?? 'never'; } catch { return 'never'; } })(), core_keep: {} as Record<string, string[]>, speeds: {} as Record<string, number>, connections: {} as Record<string, string>, omega_channel: 'auto', marketplace_default_source: 'openfpga-library', enabled_image_packs: ['spiritualized1997/openFPGA-Platform-Art-Set', 'dyreschlock/pocket-platform-images#home'], trim: { enabled: true, threshold_db10: -600, lead_margin_ms: 200, tail_margin_ms: 500, min_ms: 2000 }, convert: { enabled: true, mode: 'auto', max_rate: 48000, flac_bits: 24, reduce_playable: false, mp3: { vbr: 0 }, lame_path: null as string | null, lame_dir: null as string | null, analysis_cache: null as string | null, replaygain: 'add_missing' } };
if (typeof window !== 'undefined') {
  const channel = new URLSearchParams(window.location.search).get('omegaChannel');
  if (channel) prefs = { ...prefs, omega_channel: channel as typeof prefs.omega_channel };
}
const mockImagePacks = [
  { id: 'spiritualized1997/openFPGA-Platform-Art-Set', owner: 'spiritualized1997', repository: 'openFPGA-Platform-Art-Set', variant: null, name: 'spiritualized1997 · openFPGA Platform Art Set', cached: true, cached_platforms: 64 },
  { id: 'dyreschlock/pocket-platform-images#home', owner: 'dyreschlock', repository: 'pocket-platform-images', variant: 'home', name: 'dyreschlock · pocket platform images (home)', cached: true, cached_platforms: 78 },
  { id: 'dyreschlock/pocket-platform-images#home_jp_alts', owner: 'dyreschlock', repository: 'pocket-platform-images', variant: 'home_jp_alts', name: 'dyreschlock · pocket platform images (home jp alts)', cached: false, cached_platforms: 0 },
  { id: 'dyreschlock/pocket-platform-images#arcade', owner: 'dyreschlock', repository: 'pocket-platform-images', variant: 'arcade', name: 'dyreschlock · pocket platform images (arcade)', cached: false, cached_platforms: 0 },
  { id: 'Shissa43/Analogue-Pocket-Platform-Art#Home_USA', owner: 'Shissa43', repository: 'Analogue-Pocket-Platform-Art', variant: 'Home_USA', name: 'Shissa43 · Analogue Pocket Platform Art (Home USA)', cached: true, cached_platforms: 33 },
  { id: 'Shissa43/Analogue-Pocket-Platform-Art#Home_JP', owner: 'Shissa43', repository: 'Analogue-Pocket-Platform-Art', variant: 'Home_JP', name: 'Shissa43 · Analogue Pocket Platform Art (Home JP)', cached: true, cached_platforms: 33 },
  { id: 'Shissa43/Analogue-Pocket-Platform-Art#Simple_USA', owner: 'Shissa43', repository: 'Analogue-Pocket-Platform-Art', variant: 'Simple_USA', name: 'Shissa43 · Analogue Pocket Platform Art (Simple USA)', cached: false, cached_platforms: 0 },
];
const mockArtworkOverrides: Record<string, string> = {};
const mockGameArtOverrides: Record<string, import('./types').GameArtResult> = {};
const stripExt = (n: string) => n.replace(/\.[^.\/\\]{1,8}$/, '');
const mockGameKey = (plat: string, rom: string) => `${(plat || '').trim().toLowerCase()}:${stripExt(rom).trim().toLowerCase()}`;
function mockGameCoverSvg(title: string, badge: string, accent = '#c1f0ad'): string {
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  const short = title.length > 26 ? `${title.slice(0, 24)}…` : title;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240" viewBox="0 0 240 240"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#1a292b"/><stop offset="100%" stop-color="#0f1718"/></linearGradient></defs><rect width="240" height="240" rx="14" fill="url(#g)"/><rect x="14" y="14" width="212" height="212" rx="10" fill="none" stroke="${accent}" stroke-opacity="0.35" stroke-width="2"/><text x="24" y="46" fill="${accent}" font-family="ui-sans-serif,system-ui,sans-serif" font-size="13" font-weight="700" letter-spacing="1.2">${esc(badge.toUpperCase())}</text><text x="24" y="132" fill="#eff5f4" font-family="ui-sans-serif,system-ui,sans-serif" font-size="18" font-weight="700">${esc(short)}</text><text x="24" y="206" fill="#8f9e9d" font-family="ui-sans-serif,system-ui,sans-serif" font-size="11">Libretro Thumbnails (mock)</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
const mockCardBanners: Record<string, string> = {};
const mockCardOriginals: Record<string, string> = {};
const DEFAULT_MOCK_BANNER = `data:image/svg+xml;utf8,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="521" height="165"><rect width="100%" height="100%" fill="#000"/><rect x="190" y="50" width="140" height="70" rx="10" fill="#ddd"/></svg>')}`;
const CAPACITY = 8 * GB;
const OTHER_USED = 3.1 * GB;

// Sync history, newest first (what `list_history` returns). Each mock sync adds an entry, like the real journal.
type Entry = Record<string, unknown> & { path: string; recorded_at_unix: number };
let history: Entry[] = [];
const nowSecs = () => Math.floor(Date.now() / 1000);
function addEntry(fields: Record<string, unknown>, at = nowSecs()) {
  const entry: Entry = { path: `/mock/reports/${at}-${history.length}-library-changes.json`, kind: 'library_changes', state: 'completed', recorded_at_unix: at, plan_id: `plan-${at}-${history.length}`, destination: MEDIA, files: 0, copied: 0, deleted: 0, error: null, error_code: null, started_at_unix: at - 5, duration_secs: 5, edited: 0, bytes_written: 0, bytes_per_sec: null, phase: 'done', context: null, ...fields };
  history = [entry, ...history].sort((a, b) => b.recorded_at_unix - a.recorded_at_unix);
  return entry;
}
function seedHistory() {
  const day = 86400, t = nowSecs();
  addEntry({ state: 'completed', copied: 9, bytes_written: 402e6, bytes_per_sec: 2.1e6, duration_secs: 190, files: 9, context: { card: 'Pocket', core: 'omega', connection: 'direct_usb', items: [{ kind: 'add', title: 'Mingus Ah Um', artist: 'Charles Mingus', tracks: 9, bytes: 402e6 }] } }, t - 2 * day);
  addEntry({ state: 'failed', error: 'No such file or directory (os error 2)', error_code: 42, phase: 'copy', copied: 2, bytes_written: 80e6, context: { card: 'Pocket', core: 'omega', connection: 'direct_usb', items: [{ kind: 'add', title: 'Head Hunters', artist: 'Herbie Hancock', tracks: 4, bytes: 380e6 }] } }, t - 5 * day);
  addEntry({ state: 'completed', copied: 0, deleted: 7, edited: 5, files: 12, phase: 'done', context: { card: 'Pocket', core: 'omega', connection: 'card_reader', items: [{ kind: 'remove', title: 'Time Out', artist: 'Dave Brubeck Quartet', tracks: 7, bytes: 344e6 }, { kind: 'edit', title: 'Blue Train', label: 'Blue Train → Blue Train (Remaster) · cover', note: 'title, cover' }] } }, t - 9 * day);
}
function prune() {
  const t = nowSecs();
  let list = history;
  if (prefs.history_keep_last > 0) list = list.slice(0, prefs.history_keep_last);
  if (prefs.history_keep_days > 0) list = list.filter((e) => t - e.recorded_at_unix <= prefs.history_keep_days * 86400);
  const removed = history.length - list.length; history = list; return removed;
}
let maxTracks = 16384;
let failNext: null | { code: number; message: string; phase: string } = null;
const listing = (albums: Album[]) => ({
  limits: { max_tracks: maxTracks, max_albums: 2048, max_artists: 1024 },
  albums,
  tracks: albums.flatMap((a) => Array.from({ length: a.tracks }, (_, i) => ({
    rel: `${a.dest_id}/${String(i + 1).padStart(2, '0')} Track ${i + 1}.mp3`, album_id: a.id, title: `Track ${i + 1}`, artist: a.artist, album: a.title,
    secs: 180 + i * 17, bytes: Math.round(a.bytes / a.tracks), format: i % 3 ? 'MP3' : 'FLAC',
  }))),
  playlists: [{ name: 'Favourites', file: 'Favourites.m3u', tracks: 12 }],
  warnings: [],
});

let planWarnings: { code: string; message: string }[] = [];
let planDelayMs = 0;
let mockAssetsOnCard = false;
let lastOptions: unknown = null;
let lastRequest: any = null;
const plan = (request: any) => {
  lastOptions = request.options; lastRequest = request;
  const trackCount = (list: Album[]) => list.reduce((n, a) => n + a.tracks, 0);
  const addList = (request.add_albums as string[]).map((id) => sourceAlbums.find((a) => a.id === id)!).filter(Boolean);
  const rmList = (request.remove_albums as string[]).map((id) => cardAlbums.find((a) => a.id === id)!).filter(Boolean);
  const after = trackCount(cardAlbums) + trackCount(addList.filter((a) => !cardAlbums.some((c) => c.id === a.id))) - trackCount(rmList);
  if (after > maxTracks) throw { code: 14, message: `This would put ${after} tracks on the Pocket, but its library holds at most ${maxTracks}. Remove some albums or add fewer.` };
  const cap = request.playlist?.max_tracks; if (cap && after > cap) throw { code: 14, message: `This would put ${after} tracks on the Pocket, but ${request.playlist.core_name} plays at most ${cap} from its playlist. Remove ${after - cap} ${after - cap === 1 ? 'track' : 'tracks'} or add fewer.` };
  const adds = (request.add_albums as string[]).map((id) => sourceAlbums.find((a) => a.id === id)!).filter(Boolean);
  const removes = (request.remove_albums as string[]).map((id) => cardAlbums.find((a) => a.id === id)!).filter(Boolean);
  const files = (list: Album[]) => list.reduce((n, a) => n + a.tracks, 0);
  return {
    id: `mock-${adds.length}-${removes.length}-${request.edits.length}`,
    new_files: files(adds), updated_files: 0, unchanged_files: 0,
    bytes_to_write: adds.reduce((n, a) => n + a.bytes, 0),
    removed_files: files(removes), bytes_to_remove: removes.reduce((n, a) => n + a.bytes, 0),
    edited_files: request.edits.length * 5, playlists_updated: removes.length ? 1 : 0, warnings: planWarnings, converted_files: 0, replaygain_files: 0, skipped: [],
  };
};

/** Emits copy progress over a few seconds, then applies the change set. */
async function runChanges(request: any, jobId: string) {
  const p = plan(request);
  const context = (request as any).__context ?? null;
  if (failNext) {
    const e = failNext; failNext = null; await new Promise((r) => setTimeout(r, 300));
    addEntry({ state: e.code === 44 ? 'failed' : 'failed', error: e.message, error_code: e.code, phase: e.phase, files: p.new_files + p.removed_files, context });
    throw { code: e.code, message: e.message };
  }
  const total = p.bytes_to_write;
  const steps = 24;
  const adding = (request.add_albums as string[]).map((id) => sourceAlbums.find((a) => a.id === id)!).filter(Boolean);
  const folderAt = (offset: number) => {
    let start = 0;
    for (const a of adding) { if (offset < start + a.bytes) return a.dest_id; start += a.bytes; }
    return adding[adding.length - 1]?.dest_id ?? 'misc';
  };
  for (let i = 0; i <= steps && total > 0; i++) {
    const offset = Math.min(total - 1, Math.round((total * i) / steps));
    await emit('tau://progress', { job_id: jobId, stage: 'copying', done: Math.round((total * i) / steps), total, path: `/Volumes/Mock/Assets/tau/common/${folderAt(offset)}/${String(i).padStart(2, '0')}.mp3` });
    await new Promise((r) => setTimeout(r, 120));
  }
  await emit('tau://progress', { job_id: jobId, stage: 'building_index', done: 1, total: 1, path: null });
  await new Promise((r) => setTimeout(r, 300));
  const removing = new Set<string>(request.remove_albums);
  cardAlbums = cardAlbums.filter((a) => !removing.has(a.id));
  for (const id of request.add_albums as string[]) {
    const src = sourceAlbums.find((a) => a.id === id);
    if (src) cardAlbums = [...cardAlbums.filter((a) => a.id !== id), { ...src }];
  }
  for (const e of request.edits as any[]) {
    cardAlbums = cardAlbums.map((a) => (a.id === e.album_id ? { ...a, title: e.fields.album ?? a.title, artist: e.fields.artist ?? a.artist, year: e.fields.year ?? a.year, has_cover: e.cover ? true : a.has_cover } : a));
  }
  const done = { plan_id: p.id, copied: p.new_files, unchanged: 0, bytes_written: total, edited: p.edited_files, reapplied: 0, deleted: p.removed_files, playlists_updated: p.playlists_updated, backup_dir: null, index_path: `${MEDIA}/tau-library.tdb`, phase: 'done' };
  const entry = addEntry({ state: 'completed', copied: done.copied, deleted: done.deleted, edited: done.edited, files: done.copied + done.deleted, bytes_written: total, bytes_per_sec: 2.4e6, duration_secs: 6, context });
  prune();
  return { ...done, journal: entry.path };
}


// ---- Meter presets (tau-presets/<meter id>/): a stateful stand-in with the real registry fixture's factory sets on the "card" ----
type MockPreset = { id: number; name: string; hidden: boolean; values: Record<string, number> };
const mpCard: Record<number, MockPreset[]> = {}; const mpRetired: Record<number, number[]> = {}; const mpStash: Record<number, MockPreset[]> = {};
const mpFactory = (m: any): MockPreset[] => (m.presets ?? []).map((p: any, i: number) => ({ id: i, name: String(p.name).toUpperCase().slice(0, 15), hidden: false,
  values: Object.fromEntries(Object.entries(p.values ?? {}).filter(([k]) => m.params.some((q: any) => q.key === k)).map(([k, v]) => [k, Number(v)])) }));
const mpFiles = (presets: MockPreset[]): Map<string, string> => new Map<string, string>([['index.tpi', JSON.stringify(presets.map((p) => [p.id, p.name, p.hidden]))],
  ...presets.map((p): [string, string] => [`p${p.id}.tpr`, JSON.stringify([p.name, Object.entries(p.values).sort()])])]);
const mpMeters = (json: string) => (JSON.parse(json).meters as any[]).filter((m) => m.params?.length);
const mpPlan = (a: any) => {
  const writes: any[] = []; const removals: [number, string][] = []; const backup: [number, string][] = []; let unchanged = 0;
  for (const set of a.sets as { meter_id: number; presets: MockPreset[] }[]) {
    const want = mpFiles(set.presets.filter((p) => !p.hidden)); const have = mpFiles(mpCard[set.meter_id] ?? []);
    for (const [name, body] of want) {
      const state = !have.has(name) ? 'New' : have.get(name) === body ? 'Unchanged' : 'Changed';
      if (state === 'Unchanged') unchanged++; if (state === 'Changed') backup.push([set.meter_id, name]);
      writes.push({ meter_id: set.meter_id, name, state, bytes: body.length });
    }
    for (const name of have.keys()) if (!want.has(name)) { removals.push([set.meter_id, name]); backup.push([set.meter_id, name]); }
  }
  return { id: `mock-presets-${JSON.stringify([writes, removals])}`, media_root: a.mediaRoot, meters: (a.sets as any[]).map((x) => x.meter_id), writes, removals, backup, unchanged, interrupted: false, warnings: [] };
};
const queryEmptyLibrary = (): boolean =>
  typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('emptyLibrary') === '1';

const SEED_LIBRARY_SOURCES: import('./generated').LibrarySourceConfig[] = [
  {
    id: 'local-default',
    kind: 'local_vault',
    name: 'My games',
    location: '~/ROMs',
    enabled: true,
    capabilities: {
      offline_available: true,
      supports_collections: true,
      supports_saves_sync: true,
      requires_auth: false,
    },
  },
];

const SEED_VAULT_ITEMS: import('./generated').VaultItemRecord[] = [
  {
    source_id: 'local-default',
    rel_path: 'gba/Golden Sun (USA, Europe).gba',
    platform_id: 'gba',
    title: 'Golden Sun (USA, Europe)',
    canonical_title: 'Golden Sun (USA, Europe)',
    region: 'USA, Europe',
    bytes: 8_388_608,
    hash_method: 'raw',
    raw_crc32: 'cafe1234',
    raw_sha256: '9f8e7d6c'.repeat(8),
    normalized_crc32: 'cafe1234',
    normalized_sha256: '9f8e7d6c'.repeat(8),
    dat_verified: true,
    internal_id: 'AGSE',
    internal_title: 'GOLDEN_SUN_A',
    parent_rel_path: null,
    mod_label: null,
    is_recognized: true,
    system_file: false,
    updated_at_unix: nowSecs() - 600,
  },
  {
    source_id: 'local-default',
    rel_path: 'snes/Chrono Trigger (USA).sfc',
    platform_id: 'snes',
    title: 'Chrono Trigger (USA)',
    canonical_title: 'Chrono Trigger (USA)',
    region: 'USA',
    bytes: 4_194_816,
    hash_method: 'headerless_smc',
    raw_crc32: '11223344',
    raw_sha256: '5a5a5a5a'.repeat(8),
    normalized_crc32: '2d201c90',
    normalized_sha256: '7b7b7b7b'.repeat(8),
    dat_verified: true,
    internal_id: 'ACTJ',
    internal_title: 'CHRONO TRIGGER',
    parent_rel_path: null,
    mod_label: null,
    is_recognized: true,
    system_file: false,
    updated_at_unix: nowSecs() - 1200,
  },
  {
    source_id: 'local-default',
    rel_path: 'nds/Mario Kart DS (USA).nds',
    platform_id: 'nds',
    title: 'Mario Kart DS (USA)',
    canonical_title: 'Mario Kart DS (USA)',
    region: 'USA',
    bytes: 33_554_432,
    hash_method: null,
    raw_crc32: null,
    raw_sha256: null,
    normalized_crc32: null,
    normalized_sha256: null,
    dat_verified: false,
    internal_id: 'AMCE',
    internal_title: 'MARIOKARTDS',
    parent_rel_path: null,
    mod_label: null,
    is_recognized: true,
    system_file: false,
    updated_at_unix: nowSecs() - 2400,
  },
  {
    source_id: 'local-default',
    rel_path: 'nds/Mario Kart DS (Japan).nds',
    platform_id: 'nds',
    title: 'Mario Kart DS (Japan)',
    canonical_title: 'Mario Kart DS (Japan)',
    region: 'Japan',
    bytes: 33_554_432,
    hash_method: null,
    raw_crc32: null,
    raw_sha256: null,
    normalized_crc32: null,
    normalized_sha256: null,
    dat_verified: false,
    internal_id: 'AMCJ',
    internal_title: 'MARIOKARTDS',
    parent_rel_path: null,
    mod_label: null,
    is_recognized: true,
    system_file: false,
    updated_at_unix: nowSecs() - 2500,
  },
  {
    source_id: 'local-default',
    rel_path: 'bios/gba_bios.bin',
    platform_id: null,
    title: 'gba_bios',
    canonical_title: null,
    region: null,
    bytes: 16_384,
    hash_method: null,
    raw_crc32: null,
    raw_sha256: null,
    normalized_crc32: null,
    normalized_sha256: null,
    dat_verified: false,
    internal_id: null,
    internal_title: null,
    parent_rel_path: null,
    mod_label: null,
    is_recognized: false,
    system_file: true,
    updated_at_unix: nowSecs() - 2600,
  },
];

let mockLibrarySources: import('./generated').LibrarySourceConfig[] = queryEmptyLibrary()
  ? []
  : SEED_LIBRARY_SOURCES.map((s) => ({ ...s, capabilities: { ...s.capabilities } }));

let mockVaultItems: import('./generated').VaultItemRecord[] = queryEmptyLibrary()
  ? []
  : SEED_VAULT_ITEMS.map((it) => ({ ...it }));

// `?discs=1`: a game on two discs in two regions, one disc with a separate track.
const queryDiscs = (): boolean => typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('discs') === '1';
const MOCK_DISCS: import('./tau-api').DiscSet[] = [
  { source_id: 'local-default', rel_path: 'psx/Final Quest (USA) (Disc 1).cue', parts: [{ rel_path: 'psx/Final Quest (USA) (Disc 1) (Track 1).bin', bytes: 600_000_000 }, { rel_path: 'psx/Final Quest (USA) (Disc 1) (Track 2).bin', bytes: 20_000_000 }] },
];
if (queryDiscs()) {
  for (const [name, bytes] of [['Final Quest (USA) (Disc 1).cue', 200], ['Final Quest (USA) (Disc 1) (Track 1).bin', 600_000_000], ['Final Quest (USA) (Disc 1) (Track 2).bin', 20_000_000], ['Final Quest (USA) (Disc 2).chd', 400_000_000], ['Final Quest (Japan) (Disc 1).chd', 400_000_000], ['Final Quest (Japan) (Disc 2).chd', 400_000_000]] as [string, number][]) {
    const title = name.replace(/\.[^.]+$/, '');
    mockVaultItems.push({ ...SEED_VAULT_ITEMS[2], source_id: 'local-default', rel_path: `psx/${name}`, platform_id: name.endsWith('.bin') ? null : 'psx', is_recognized: !name.endsWith('.bin'), title, canonical_title: null, region: null, bytes, internal_id: null, internal_title: null });
  }
}

// With a SpectrumDeck card (`?card_cores=spectrum`) the library also holds one Spectrum tape.
if (!queryEmptyLibrary() && typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('card_cores') === 'spectrum') {
  mockVaultItems.push({
    ...SEED_VAULT_ITEMS[0], source_id: 'local-default', rel_path: 'zxspectrum/Jet Pac.tzx', platform_id: 'zxspectrum',
    title: 'Jet Pac', canonical_title: 'Jet Pac', region: null, bytes: 8_192, internal_id: null, internal_title: null,
  });
}

const mockVaultScans = new Map<
  string,
  { paused: boolean; cancelled: boolean; lastSnap: import('./types').VaultScanProgress }
>();

let mockDerivations: import('./generated').DerivationRecipe[] = [];
let mockModMetadata: import('./tau-api').ModMetadataRecord[] = [];
let mockSyncRecipes: import('./generated').SyncPatchRecipe[] = [];
let mockEnricherConfig: import('./generated').EnricherConfig = {
  run_after_scan: true,
  run_after_import: true,
  extract_headers: true,
  compute_hashes: false,
  lookup_hasheous: false,
  use_game_databases: false,
  auto_link_high_confidence_mods: true,
  prefetch_artwork: false,
};
let mockTrash: {
  rec: import('./generated').TrashQuarantineRecord;
  item: import('./generated').VaultItemRecord;
}[] = [];
let mockCollections: import('./generated').LibraryCollectionRecord[] = [
  {
    id: 'builtin-now-playing',
    name: 'Now Playing',
    description: 'Games actively marked as Now Playing.',
    icon: 'game-controller',
    kind: 'smart',
    is_builtin: true,
    match_mode: 'all',
    rules: [{ field: 'status', op: 'equals', value: 'now_playing' }],
    item_keys: [],
    created_at_unix: 0,
    updated_at_unix: 0,
  },
  {
    id: 'builtin-backlog',
    name: 'Backlog',
    description: 'Queued games ready for your next playthrough.',
    icon: 'clock',
    kind: 'smart',
    is_builtin: true,
    match_mode: 'all',
    rules: [{ field: 'status', op: 'equals', value: 'backlogged' }],
    item_keys: [],
    created_at_unix: 0,
    updated_at_unix: 0,
  },
  {
    id: 'builtin-completed',
    name: 'Completed 100%',
    description: 'Games finished to 100% completion.',
    icon: 'trophy',
    kind: 'smart',
    is_builtin: true,
    match_mode: 'all',
    rules: [{ field: 'status', op: 'equals', value: 'completed_100' }],
    item_keys: [],
    created_at_unix: 0,
    updated_at_unix: 0,
  },
  {
    id: 'builtin-mods-and-patches',
    name: 'Games with Mods & Patches',
    description: 'Titles with linked mod ROMs or virtual patch-on-sync recipes.',
    icon: 'stack',
    kind: 'smart',
    is_builtin: true,
    match_mode: 'any',
    rules: [
      { field: 'has_mods', op: 'is_true', value: '' },
      { field: 'has_patch_on_sync', op: 'is_true', value: '' },
    ],
    item_keys: [],
    created_at_unix: 0,
    updated_at_unix: 0,
  },
  {
    id: 'builtin-verified',
    name: 'DAT Hash Verified',
    description: 'Clean ROM dumps verified against No-Intro / Redump / Hasheous.',
    icon: 'check',
    kind: 'smart',
    is_builtin: true,
    match_mode: 'all',
    rules: [{ field: 'dat_verified', op: 'is_true', value: '' }],
    item_keys: [],
    created_at_unix: 0,
    updated_at_unix: 0,
  },
  {
    id: 'builtin-needs-verification',
    name: 'Needs Verification',
    description: 'Games without a verified DAT / Hasheous checksum yet.',
    icon: 'warning',
    kind: 'smart',
    is_builtin: true,
    match_mode: 'all',
    rules: [{ field: 'dat_verified', op: 'is_false', value: '' }],
    item_keys: [],
    created_at_unix: 0,
    updated_at_unix: 0,
  },
  {
    id: 'builtin-missing-internal-id',
    name: 'Missing Internal ID',
    description: "Games whose cartridge or disc internal serial hasn't been extracted.",
    icon: 'sparkle',
    kind: 'smart',
    is_builtin: true,
    match_mode: 'all',
    rules: [{ field: 'has_internal_id', op: 'is_false', value: '' }],
    item_keys: [],
    created_at_unix: 0,
    updated_at_unix: 0,
  },
];

const queryCardParam = (): string | null =>
  typeof window !== 'undefined' ? new URLSearchParams(window.location.search).get('card') : null;

let mockPacks: import('./generated').PackCatalogEntry[] = [
  {
    id: 'analogue_pocket',
    kind: 'hardware',
    version: '0.9.0',
    name: 'Analogue Pocket',
    short_name: 'Pocket',
    summary: 'OpenFPGA handheld with microSD core bundles, managed saves, screenshots & Tau Music Library.',
    manufacturer_or_repo: 'Analogue',
    topology: 'multi_core_host',
    transports: ['sd_library'],
    compatible_stacks: [],
    revisions: [],
    safety_notices: [],
    builtin: true,
    default_enabled: true,
    enabled: true,
    sha256: 'mock-pocket-sha',
  },
  {
    id: 'game_bub',
    kind: 'hardware',
    version: '0.9.0',
    name: 'Game Bub',
    short_name: 'Game Bub',
    summary: 'Open-source FPGA handheld supporting /cores/, /system/ BIOS assets, and RP2350/UF2 firmware drops.',
    manufacturer_or_repo: 'Game Bub (Beta)',
    topology: 'multi_core_host',
    transports: ['sd_library', 'uf2_bootloader'],
    compatible_stacks: [],
    revisions: [],
    safety_notices: [],
    builtin: true,
    default_enabled: false,
    enabled: false,
    sha256: 'mock-gamebub-sha',
  },
  {
    id: 'dspico',
    kind: 'hardware',
    version: '0.9.0',
    name: 'DSpico',
    short_name: 'DSpico',
    summary: 'Open-source RP2040 Nintendo DS/DSi flashcart pairing USB RPI-RP2 UF2 firmware with FAT32 SD loader stacks.',
    manufacturer_or_repo: 'LNH Team',
    topology: 'system_or_cart',
    transports: ['sd_library', 'uf2_bootloader'],
    compatible_stacks: ['pico_loader'],
    revisions: [
      {
        id: 'rp2040_std',
        label: 'Standard RP2040 Cart',
        visual_cue: 'RP2040 USB-C / BOOTSEL pads',
        incompatible_stacks: [],
        firmware_filename_override: 'DSpico.uf2',
      },
    ],
    safety_notices: [
      {
        id: 'dspico_uf2_eject',
        severity: 'info',
        when: 'pre_firmware',
        title: 'Eject microSD before UF2 flashing',
        body: 'DSpico enters RP2040 RPI-RP2 bootloader mode when booted without a microSD card (or with BOOTSEL held).',
      },
    ],
    builtin: true,
    default_enabled: false,
    enabled: false,
    sha256: 'mock-dspico-sha',
  },
  {
    id: 'pico_loader',
    kind: 'stack',
    version: '0.9.0',
    name: 'Pico Loader',
    short_name: 'Pico Loader',
    summary: 'Native DSpico ARM7/ARM9 loader, Pico Launcher menu, AP patch list & cheat DB support.',
    manufacturer_or_repo: 'LNH-team/pico-loader',
    topology: null,
    transports: ['sd_library'],
    compatible_stacks: [],
    revisions: [],
    safety_notices: [],
    builtin: true,
    default_enabled: false,
    enabled: false,
    sha256: 'mock-picoloader-sha',
  },
];

const mockCardBindings = new Map<string, import('./generated').CardBindingRecord>();
let mockMetadataLocks: { item_key: string; field_name: string; provider_id: string; locked: boolean; value_json: string; updated_at: number }[] = [];
let mockIntentSeq = 1;
const mockOfflineIntents: import('./generated').OfflineIntentRecord[] = [];

const mockStopped = new Set<string>();

// Card profiles. The mock card holds a few files from earlier; `?cardFree=` is its free space in bytes.
const MOCK_CARDS = [
  { card_id: 'mock-card', label: 'Pocket', path: CARD, hardware_id: 'analogue_pocket' },
  { card_id: 'travel-card', label: 'Travel', path: '/Volumes/Travel', hardware_id: 'analogue_pocket' },
];
// `?cardProfile=1`: the Pocket card has one already.
const seededProfile = typeof window !== 'undefined' && new URLSearchParams(window.location.search).has('cardProfile');
let mockProfiles: import('./generated').CardProfile[] = seededProfile
  ? [{ id: 'seeded', name: 'Pocket', never: [], created_at: 1, updated_at: 1, entries: [['gba', 'Game Boy Advance'], ['snes', 'Super Nintendo'], ['nds', 'Nintendo DS']].map(([key, title]) => ({ kind: 'system' as const, key, title, versions: 'best' as const })) }]
  : [];
const mockProfileOf: Record<string, string> = seededProfile ? { 'mock-card': 'seeded' } : {};
const mockOnCard = new Map<string, 'same' | 'older' | 'edited'>([
  ['Assets/gba/common/Old Favourite.gba', 'same'],
  ['Assets/gba/common/Golden Sun (USA, Europe).gba', 'older'],
]);
function mockProfileReview(wanted: import('./generated').ProfileWant[]): import('./generated').ProfileReview {
  const changes: import('./generated').ProfileChange[] = [];
  const places = new Set<string>();
  const change = { why: null, platform_id: null, dest_rel_path: null, entry: null, files: 1, bytes_to_write: 0, bytes_freed: 0, ticked: false, requests: [] };
  const systems = new Set(coresTreeMock().flatMap((n) => n.cores.flatMap((c) => c.platforms)));
  let in_place = 0;
  for (const w of wanted) {
    const item = mockVaultItems.find((it) => it.source_id === w.source_id && it.rel_path === w.rel_path);
    if (!item) continue;
    const base = { ...change, title: w.title, entry: w.entry, platform_id: item.platform_id };
    if (!systems.has(item.platform_id ?? '')) {
      changes.push({ ...base, group: 'needs_you', why: 'no_core' });
      continue;
    }
    const dest = `Assets/${item.platform_id}/common/${w.rel_path.split('/').pop()}`;
    places.add(dest);
    const now = mockOnCard.get(dest);
    if (now === 'same') {
      in_place++;
      continue;
    }
    changes.push({
      ...base, group: now === 'older' ? 'newer' : now ? 'changed' : 'add', dest_rel_path: dest, bytes_to_write: item.bytes, bytes_freed: now ? item.bytes : 0, ticked: now !== 'edited',
      requests: [{ op_kind: 'copy_to_card', title: w.title, source_path: `/Users/me/Vault/${w.rel_path}`, dest_rel_path: dest, patch_spec: null, card_sha256: now ? 'c'.repeat(64) : '' }],
    });
  }
  for (const [dest, now] of mockOnCard) {
    if (places.has(dest) || now !== 'same') continue;
    const title = dest.split('/').pop()!.replace(/\.[^.]+$/, '');
    changes.push({ ...change, group: 'leaving', title, dest_rel_path: dest, bytes_freed: 4_194_304, requests: [{ op_kind: 'remove_from_card', title, source_path: null, dest_rel_path: dest, patch_spec: null, card_sha256: 'c'.repeat(64) }] });
  }
  return { changes, in_place, left_alone: 3, free_bytes: Number(new URLSearchParams(window.location.search).get('cardFree') ?? 8_000_000_000) };
}
function buildMockReconcilePlan(card: string): import('./generated').ReconcilePlan {
  const key = card.replace(/\/+$/, '');
  const binding = mockCardBindings.get(key) ?? null;
  const cardLabel = binding?.card_label ?? (key.split('/').pop() || key);
  const hardwareId = binding?.hardware_id ?? (/dspico/i.test(key) ? 'dspico' : 'analogue_pocket');
  // Changes without a card are from an older version: it is asked which card they are for.
  const here = mockOfflineIntents.filter((i) => i.card_key === key && i.status === 'queued');
  const queued = here.filter((i) => i.card_id === 'mock-card');
  const unsure = here.filter((i) => i.card_id === null);
  const items: import('./generated').ReconcileItem[] = queued.map((intent) => {
    const title = intent.title;
    let verdict: import('./generated').ReconcileVerdict = 'ready';
    let reason =
      intent.op_kind === 'remove_from_card'
        ? `Ready to remove ${intent.dest_rel_path} from the card.`
        : intent.op_kind === 'patch_and_copy_to_card'
          ? 'Ready to patch non-destructively in memory and write to card.'
          : `Ready to write ${intent.dest_rel_path} to the card.`;
    let hostPresent = intent.op_kind !== 'remove_from_card';
    let cardPresent = intent.op_kind === 'remove_from_card';
    let bytes_delta = intent.op_kind === 'remove_from_card' ? -131072 : 131072;
    if (/\[conflict\]/i.test(title)) {
      verdict = 'drift_conflict';
      reason = 'Card file modified since intent was queued (SHA-256 mismatch).';
      cardPresent = true;
    } else if (/\[satisfied\]/i.test(title)) {
      verdict = 'already_satisfied';
      reason =
        intent.op_kind === 'remove_from_card'
          ? 'Destination file is already absent from the card.'
          : 'Card already has the exact expected file.';
      cardPresent = intent.op_kind !== 'remove_from_card';
      bytes_delta = 0;
    } else if (/\[missing\]/i.test(title)) {
      verdict = 'blocked_missing_source';
      reason = 'Host source file is no longer present at the queued path.';
      hostPresent = false;
      bytes_delta = 0;
    }
    return {
      intent,
      verdict,
      reason,
      bytes_delta,
      card_sha256_now: cardPresent ? 'c'.repeat(64) : null,
      host_sha256_now: hostPresent ? intent.expected_source_sha256 ?? 'a'.repeat(64) : null,
    };
  });
  const ready_count = items.filter((i) => i.verdict === 'ready').length;
  const satisfied_count = items.filter((i) => i.verdict === 'already_satisfied').length;
  const conflict_count = items.filter((i) => i.verdict === 'drift_conflict').length;
  const blocked_count = items.filter((i) => i.verdict === 'blocked_missing_source').length;
  const bytes_to_write = items
    .filter((i) => (i.verdict === 'ready' || i.verdict === 'drift_conflict') && i.bytes_delta > 0)
    .reduce((acc, i) => acc + i.bytes_delta, 0);
  const warnings: string[] = [];
  if (conflict_count > 0) {
    warnings.push(`${conflict_count} queued item(s) differ from the connected card and require opt-in overwrite.`);
  }
  if (blocked_count > 0) {
    warnings.push(`${blocked_count} queued item(s) are blocked because host source files are missing.`);
  }
  return {
    unsure,
    plan_id: `mock-reconcile-${key}-${items.map((i) => `${i.intent.id}:${i.verdict}`).join('|')}`,
    card_key: key,
    card_label: cardLabel,
    hardware_id: hardwareId,
    items,
    ready_count,
    satisfied_count,
    conflict_count,
    blocked_count,
    bytes_to_write,
    warnings,
  };
}

function inspectMockTarget(card: string, binding: import('./generated').CardBindingRecord | null): import('./generated').TargetCardInspect {
  const hwId = binding?.hardware_id ?? (/dspico/i.test(card) ? 'dspico' : 'analogue_pocket');
  if (hwId === 'dspico') {
    return {
      hardware_id: 'dspico',
      hardware_name: 'DSpico',
      revision_id: binding?.revision_id ?? 'rp2040_std',
      stack_id: binding?.stack_id ?? 'pico_loader',
      stack_name: 'Pico Loader',
      topology: 'system_or_cart',
      transports: ['sd_library', 'uf2_bootloader'],
      loader_files: [
        { rel_path: '_picoboot.nds', present: true, required: true, note: '' },
        { rel_path: '_pico/picoLoader7.bin', present: true, required: true, note: '' },
        { rel_path: '_pico/picoLoader9.bin', present: true, required: true, note: '' },
        { rel_path: '_pico/aplist.bin', present: true, required: true, note: '' },
        { rel_path: '_pico/savelist.bin', present: false, required: true, note: '' },
      ],
      rom_count: 14,
      save_count: 6,
      cheat_db_present: true,
      optional_blobs: [
        { rel_path: '_pico/biosnds7.rom', present: false, required: false, note: 'Optional ARM7 BIOS for DSiWare' },
      ],
      safety_notices: mockPacks.find((p) => p.id === 'dspico')?.safety_notices ?? [],
      firmware_hint: 'Eject microSD (or hold BOOTSEL) and plug USB to mount RPI-RP2, then drop DSpico.uf2.',
    };
  }
  const isGb = hwId === 'game_bub';
  return {
    hardware_id: hwId,
    hardware_name: isGb ? 'Game Bub' : 'Analogue Pocket',
    revision_id: binding?.revision_id ?? null,
    stack_id: null,
    stack_name: null,
    topology: 'multi_core_host',
    transports: isGb ? ['sd_library', 'uf2_bootloader'] : ['sd_library'],
    loader_files: [],
    rom_count: 0,
    save_count: 0,
    cheat_db_present: false,
    optional_blobs: [],
    safety_notices: [],
    firmware_hint: '',
  };
}

/** Import review (D-042): a mixed folder when a folder is chosen, loose files otherwise. */
let mockFoundFiles: import('./generated').Found[] = [];
let mockImported: { source: string; rel: string }[] = [];
let mockPast: import('./tau-api').PastImport[] = queryEmptyLibrary() ? [] : [{ job: 'mock-import-old', created_at: 1_764_547_200, copied: 3, moved: 0, linked: 0, libraries: ['My games'], remaining: 3 }];
let mockUnlisted = queryEmptyLibrary() ? [] : [{ rel_path: 'snes/Left out.sfc', why: 'kept_out' }, { rel_path: 'gba/manual.pdf', why: 'document' }];

function mockFound(paths: string[]): import('./generated').Found[] {
  type F = import('./generated').Found;
  const make = (id: number, path: string, rel: string, root: string | null, group: F['group'], why: F['why'], system: string | null, more: Partial<F> = {}): F =>
    ({ id, path, rel, root, bytes: 524_288, modified: 1, system, group, why, detail: null, with: null, ...more });
  if (paths.every((p) => p.startsWith('/mock/'))) {
    mockFoundFiles = paths.map((p, id) => {
      const name = p.slice('/mock/'.length);
      const known = /\.(gba|gb|gbc|nds|nes|sfc)$/i.exec(name)?.[1].toLowerCase() ?? null;
      return make(id, p, name, null, known ? 'likely' : 'needs_you', known ? 'ending' : 'no_system', known === 'sfc' ? 'snes' : known);
    });
    return mockFoundFiles;
  }
  const root = paths[0];
  const at = (id: number, rel: string, group: F['group'], why: F['why'], system: string | null, more: Partial<F> = {}) =>
    make(id, `${root}/${rel}`, `Mixed/${rel}`, root, group, why, system, more);
  mockFoundFiles = [
    at(0, 'gba/Alpha.gba', 'certain', 'contents', 'gba'),
    at(1, 'gba/Beta.gba', 'certain', 'contents', 'gba'),
    at(2, 'loose/Gamma.nds', 'likely', 'ending', 'nds'),
    at(3, 'loose/Gamma.sav', 'likely', 'companion', 'nds', { with: 2 }),
    at(4, 'dump/one.bin', 'needs_you', 'no_system', null),
    at(5, 'dump/two.bin', 'needs_you', 'no_system', null),
    at(6, 'old/Delta.gba', 'already_have', 'duplicate', 'gba', { detail: 'Local ROMs: gba/Delta.gba' }),
    at(7, 'bios/gba_bios.bin', 'system_file', 'system_file', 'gba'),
    at(8, 'cd/Disc.cue', 'disc', 'disc_set', 'psx'),
    at(9, 'cd/Disc.bin', 'disc', 'disc_set', 'psx', { with: 8 }),
    at(10, 'readme.txt', 'other', 'document', null),
  ];
  return mockFoundFiles;
}

function mockImportPlan(a: any): import('./generated').ImportPlan {
  const decisions = a.decisions as import('./generated').Decision[];
  const destination = a.destination as import('./generated').Destination | null;
  const folder = destination?.kind === 'new_folder' ? destination.value : destination ? (mockLibrarySources.find((x) => x.id === destination.value)?.location ?? null) : null;
  const steps: import('./generated').Step[] = [];
  const refused: import('./generated').Refusal[] = [];
  const taken = new Map(decisions.map((d) => [d.id, d]));
  for (const f of mockFoundFiles) if (f.with !== null && taken.has(f.with)) taken.set(f.id, { ...taken.get(f.with)!, id: f.id });
  for (const d of taken.values()) {
    const f = mockFoundFiles.find((x) => x.id === d.id)!;
    const system = d.system ?? f.system ?? (f.group === 'system_file' ? 'bios' : null);
    const refuse = (reason: string) => refused.push({ id: f.id, path: f.path, reason });
    if (d.handling === 'link' && !f.root) { refuse('Single files cannot be left in place.'); continue; }
    if (!system) { refuse('Choose a system first.'); continue; }
    const name = f.rel.split('/').pop()!;
    steps.push({ id: f.id, from: f.path, handling: d.handling, system, to: d.handling === 'link' ? f.rel : `${system}/${name}`, root: d.handling === 'link' ? f.root : null, bytes: f.bytes, renamed: false, already: false, remember: !!d.system });
  }
  const linking = steps.some((s) => s.handling === 'link');
  const kept_out = linking ? mockFoundFiles.filter((f) => f.root && !steps.some((s) => s.id === f.id && s.handling === 'link')).map((f) => ({ root: f.root!, rel_path: f.rel.replace(/^Mixed\//, '') })) : [];
  return { token: JSON.stringify([decisions, destination]), destination, folder, steps, refused, kept_out, bytes_to_write: steps.filter((s) => s.handling !== 'link').reduce((n, s) => n + s.bytes, 0) };
}

// Jotego clean-name rename on the card (stateful: execute cleans the platforms, restore brings the stock slugs back).
type MockJt = { slug: string; name: string; maker: string; year: number | null; target: string; targetMaker: string; targetYear: number | null; status: 'stock' | 'already_clean' | 'customized'; reason: string };
const JT_SEED: MockJt[] = [
  { slug: 'jtbiocom', name: 'jtbiocom', maker: 'jotego', year: null, target: 'Bionic Commando', targetMaker: 'Capcom', targetYear: 1987, status: 'stock', reason: 'Stock slug from the core release' },
  { slug: 'jtkicker', name: 'jtkicker', maker: 'jotego', year: null, target: 'Kicker', targetMaker: 'Konami', targetYear: 1985, status: 'stock', reason: 'Stock slug from the core release' },
  { slug: 'jtcps1', name: 'jtcps1', maker: 'jotego', year: null, target: 'Capcom CPS1', targetMaker: 'Capcom', targetYear: 1988, status: 'stock', reason: 'Stock slug from the core release' },
  { slug: 'jtgng', name: 'Ghosts n Goblins (my label)', maker: 'Capcom', year: 1985, target: "Ghosts'n Goblins", targetMaker: 'Capcom', targetYear: 1985, status: 'customized', reason: 'You renamed this yourself, so it is kept as is' },
  { slug: 'jtpang', name: 'Pang', maker: 'Mitchell', year: 1989, target: 'Pang', targetMaker: 'Mitchell', targetYear: 1989, status: 'already_clean', reason: 'Already has a clean name' },
];
let jtState: MockJt[] = JT_SEED.map((e) => ({ ...e }));
let jtBackedUp = false;
const jtEntry = (e: MockJt) => ({ slug: e.slug, rel_path: `Platforms/${e.slug}.json`, status: e.status, current_name: e.name, current_manufacturer: e.maker, current_year: e.year, target_name: e.target, target_manufacturer: e.targetMaker, target_year: e.targetYear, reason: e.reason });
const jtDrift = () => ({
  stock_count: jtState.filter((e) => e.status === 'stock').length,
  clean_count: jtState.filter((e) => e.status === 'already_clean').length,
  customized_count: jtState.filter((e) => e.status === 'customized').length,
  total_jotego: jtState.length,
  external_manager_detected: null as string | null,
  sample_slugs: jtState.filter((e) => e.status === 'stock').map((e) => e.slug).slice(0, 3),
});

/** What the engine says of favorites it must not touch. */
// What a TAU core keeps on the card. localStorage 'tau.mock.favorites' = 'none' (no file yet) or 'damaged' shows those states.
const favSongs = Array.from({ length: 60 }, (_, i) => ({ title: `Song ${String(i + 1).padStart(2, '0')}`, artist: i < 30 ? 'Charles Mingus' : 'Beyoncé', album: i < 30 ? 'Mingus Ah Um' : 'Lemonade' }));
const favFile = { seen: 0, favorites: [0, 3, 31] as number[], playlists: [{ name: 'Mine', tracks: [1, null, 40] as (number | null)[] }, { name: 'Running', tracks: [5, 6] as (number | null)[] }], next: 3 };
const favCopies: { name: string; time: number; favorites: number; playlists: number; was: string }[] = [];
const favFail = (message: string) => { throw { code: 33, message }; };
const favMode = () => { try { return localStorage.getItem('tau.mock.favorites') ?? ''; } catch { return ''; } };
const favProblem = () => favMode() === 'damaged' ? 'The file on the card is damaged. You can put back one of the copies on this computer.' : favMode() === 'none' ? 'Start TAU on the Pocket once and quit it, so that it makes the file for your favorites. Then put the card back in this computer.' : null;
const favState = (withLibrary: boolean) => JSON.parse(JSON.stringify({ core: 'tau.omega', seen: String(favFile.seen), library: withLibrary ? favSongs : [], favorites: favFile.favorites, plays: [[0, 12], [3, 1]], listened_seconds: 9240, playlists: favFile.playlists, playlists_problem: null, next_number: favFile.next, room: 1500, copies: [...favCopies].reverse() }));
const favCopy = () => favCopies.push({ name: `copy-${favCopies.length}`, time: 1766600000 + favCopies.length * 60, favorites: favFile.favorites.length, playlists: favFile.playlists.length, was: JSON.stringify(favFile) });
const favEdit = (e: any) => {
  const lists = favFile.playlists; const move = (items: unknown[], at: number, to: number) => items.splice(to, 0, items.splice(at, 1)[0]);
  if (e.name !== undefined && e.name.length > 31) favFail(`The name has ${e.name.length} characters; the Pocket shows at most 31.`);
  favCopy(); favFile.seen += 1;
  if (e.op === 'favorite') favFile.favorites = [...new Set(e.on ? [...favFile.favorites, ...e.tracks] : favFile.favorites.filter((t) => !e.tracks.includes(t)))].sort((a: any, b: any) => a - b) as number[];
  else if (e.op === 'create') { lists.push({ name: e.name, tracks: e.tracks }); favFile.next += 1; }
  else if (e.op === 'duplicate') { lists.push({ name: e.name, tracks: [...lists[e.list].tracks] }); favFile.next += 1; }
  else if (e.op === 'rename') lists[e.list].name = e.name;
  else if (e.op === 'delete') lists.splice(e.list, 1);
  else if (e.op === 'move_list') move(lists, e.list, e.to);
  else if (e.op === 'add') lists[e.list].tracks.push(...e.tracks);
  else if (e.op === 'remove') lists[e.list].tracks = lists[e.list].tracks.filter((_, i) => !e.at.includes(i));
  else if (e.op === 'move') move(lists[e.list].tracks, e.at, e.to);
};
const FAVORITES_NOTE = 'The favorites and play counts of alfatreze.TAU Preview were made by a newer TAU, so they were not moved to this library. Update Tau Omega.';
const handlers: Record<string, (args: any) => unknown> = {
  get_reports_dir: () => '~/Library/Application Support/Tau Omega/reports',
  get_recent_cards: () => {
    const qc = queryCardParam();
    return qc ? [qc, CARD] : [CARD];
  },
  list_mounted_cards: () => {
    const qc = queryCardParam();
    if (!mounted) return [];
    return qc ? [qc, CARD] : [CARD];
  },
  get_manual_players: () => [],
  inspect_card: () => {
    // `?card_cores=spectrum` is a card without Tau or any other music core.
    if (new URLSearchParams(window.location.search).get('card_cores') === 'spectrum') return [];
    const mode = typeof window !== 'undefined' ? new URLSearchParams(window.location.search).get('card_cores') : null;
    if (mode === 'tau') return cores.filter((c) => !c.id.toLowerCase().startsWith('harpmudd.'));
    if (mode === 'harpmudd') return cores.filter((c) => !c.id.toLowerCase().startsWith('tau.'));
    if (mode === 'none') return cores.filter((c) => !c.id.toLowerCase().startsWith('tau.') && !c.id.toLowerCase().startsWith('harpmudd.'));
    return cores;
  },
  list_screenshots: () => [],
  read_core_icon: () => `data:image/svg+xml;utf8,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36"><circle cx="18" cy="18" r="12" fill="white"/></svg>')}`,
  read_platform_image: (a) => mockCardBanners[String(a.platform || '')] ?? DEFAULT_MOCK_BANNER,
  list_journals: () => [],
  list_library: async (a) => {
    const isSource = String(a.path).startsWith(LIBRARY);
    const delay = isSource ? Number((() => { try { return localStorage.getItem('tau.mock.listDelay'); } catch { return 0; } })() ?? 0) : 0;
    if (delay) await new Promise((r) => setTimeout(r, delay));
    const result = listing(isSource ? sourceAlbums : cardAlbums);
    if (isSource && a.includeConvertible !== undefined) { try { localStorage.setItem('tau.mock.saved', JSON.stringify({ listing: result, saved_at: Math.floor(Date.now() / 1000) })); } catch { /* none */ } }
    return result;
  },
  list_library_saved: () => { try { const s = localStorage.getItem('tau.mock.saved'); return s ? JSON.parse(s) : null; } catch { return null; } },
  favorites_cores: () => [{ core: 'tau.omega', problem: favProblem(), copies: favMode() === 'damaged' && !favCopies.length ? [favCopies[favCopy() - 1]] : favCopies }],
  favorites_open: () => { const p = favProblem(); if (p) favFail(p); return favState(true); },
  favorites_change: (a) => { if (a.seen !== String(favFile.seen)) throw { code: 41, message: 'The favorites or the library on the card changed since this page was opened. Nothing was written; open it again.' }; favEdit(a.edit); return favState(false); },
  favorites_restore: (a) => { const copy = favCopies.find((c) => c.name === a.copy); if (!copy) favFail('That copy is not on this computer any more.'); favCopy(); Object.assign(favFile, JSON.parse(copy!.was), { seen: favFile.seen + 1 }); try { localStorage.removeItem('tau.mock.favorites'); } catch { /* none */ } return favState(false); },
  favorites_read_m3u: () => ({ name: 'Party', tracks: [2, 4, 8], left_out: 1 }),
  favorites_write_m3u: (a) => favFile.playlists[a.list as number].tracks.filter((t) => t === null).length,
  scan_media: () => ({ playlists: [{ name: 'Favourites', file: 'Favourites.m3u8', tracks: ['Music/a.mp3'] }], warnings: [] }),
  find_problems: () => [{ kind: 'missing_tag', files: ['Music/x.mp3'], message: 'No artist tag' }],
  check_storage_capacity: (a) => {
    const used = OTHER_USED + cardAlbums.reduce((n, x) => n + x.bytes, 0);
    return { space: { total_bytes: CAPACITY, available_bytes: CAPACITY - used }, bytes_needed: a.bytesNeeded, margin_bytes: 16 * MB, fits: CAPACITY - used >= a.bytesNeeded };
  },
  card_breakdown: () => {
    const albums = cardAlbums.reduce((n, x) => n + x.bytes, 0);
    const player2 = 0.25 * GB;
    const used = OTHER_USED + albums;
    return {
      total_bytes: CAPACITY, available_bytes: CAPACITY - used, unit: 32768,
      segments: [
        { platform: 'tau', core_ids: ['tau.omega'], shortnames: ['omega'], bytes_on_disk: albums, files: 400 },
        { platform: 'tau2', core_ids: ['tau.player2'], shortnames: ['player2'], bytes_on_disk: player2, files: 60 },
      ],
      tau_bytes: albums + player2, other_bytes: used - albums - player2,
    };
  },
  plan_changes: async (a) => { if (planDelayMs) await new Promise((r) => setTimeout(r, planDelayMs)); return plan(a.request); },
  execute_changes: (a) => runChanges({ ...a.request, __context: a.context }, a.jobId),
  // A colourful placeholder "cover" per album (stable per id) so lists and the edit drawer have artwork to show.
  album_thumbnails: (a) => (a.ids as string[]).map((id) => {
    if (id.includes('Time Out')) return { id, png_base64: null }; // one album with no picture, to test the placeholder
    let h = 0; for (const c of id) h = (h * 31 + c.charCodeAt(0)) % 360;
    const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='96' height='96'><rect width='96' height='96' fill='hsl(${h},45%,38%)'/><circle cx='48' cy='48' r='26' fill='hsl(${(h + 40) % 360},50%,62%)'/></svg>`;
    return { id, png_base64: btoa(svg), mime: 'image/svg+xml' };
  }),
  image_thumbnail: () => "data:image/svg+xml;base64," + btoa("<svg xmlns='http://www.w3.org/2000/svg' width='160' height='160'><rect width='160' height='160' fill='#b5651d'/><circle cx='80' cy='80' r='46' fill='#f2c078'/></svg>"),
  list_history: () => history,
  prune_history: () => prune(),
  clear_history: () => { const n = history.length; history = []; return n; },
  detect_connection: () => ({ kind: connection, detail: connection === 'direct_usb' ? 'Analogue Pocket (USB)' : 'Generic card reader (USB)' }),
  ledger_forget: () => true,
  // The real checks live in the engine (tau_core::assets, tested against the firmware's own tool); the mock only needs the same shape.
  appearance_check: (a) => appearanceCheckMock(a.theme),
  appearance_open: () => [],
  appearance_export: () => 144,
  appearance_plan_install: (a) => ({
    id: 'mock-plan', destination: `${a.mediaRoot}/tau-assets.bin`, bytes: 144, sha256: 'x', themes: ((a.themes ?? []) as { name: string }[]).map((t) => t.name), presets: [],
    existing: mockAssetsOnCard ? { bytes: 144, sha256: 'y', themes: ['OLDER'], other_sections: ['METR'], readable: true } : null,
    readers: [{ core_id: 'alfatreze.TAU', version: '0.6.0', declares_slot: true }], interrupted_install: false,
    warnings: mockAssetsOnCard ? ['The file already there also holds METR, which is not carried over: it will be gone after this install (the backup keeps it).'] : [],
  }),
  appearance_install: (a) => { mockAssetsOnCard = true; return { destination: `${a.mediaRoot}/tau-assets.bin`, bytes_written: 144, replaced: false, backup: a.backup ?? null }; },
  // the mock runs as a dev build by default (0.5.1-dev.1) unless tau.mock.version overrides it
  omega_build_info: () => {
    const version = (() => { try { return localStorage.getItem('tau.mock.version') || '0.5.1-dev.1'; } catch { return '0.5.1-dev.1'; } })();
    const channel = !version.includes('-') ? 'stable' : (version.includes('-experimental') || version.includes('-preview')) ? 'experimental' : 'dev';
    return { version, channel, is_experimental: channel === 'experimental' };
  },
  omega_changelog: () => ({
    schema_version: 1,
    releases_url: 'https://github.com/alfatreze/Tau-Omega/releases',
    experimental: {
      version: '0.7.0-experimental.42',
      date: '2026-12-09',
      since_stable: 'v0.6.5',
      compare_url: 'https://github.com/alfatreze/Tau-Omega/compare/v0.6.5...experimental-channel',
      sections: {
        added: [
          'Experimental update channel with rolling main builds and red icon',
          'Smart Collections, Library parity & Core-Library sync, and Bit assistant',
        ],
        changed: ['Pre-migration SQLite snapshots keep user data safe across channel switches'],
        fixed: ['Preserve user settings when switching between Experimental and Stable'],
        other: [],
      },
    },
    stable: [
      { version: 'v0.6.5', date: '2026-12-09', summary: 'Experimental update channel switcher and update history viewer.', url: 'https://github.com/alfatreze/Tau-Omega/releases/tag/v0.6.5' },
      { version: 'v0.6.4', date: '2026-12-01', summary: 'Core plugin architecture, 3D Coverflow, and @ui refresh.', url: 'https://github.com/alfatreze/Tau-Omega/releases/tag/v0.6.4' },
      { version: 'v0.6.3', date: '2026-11-28', summary: 'Per-game Libretro artwork, Light/Dark themes, and tabbed Settings.', url: 'https://github.com/alfatreze/Tau-Omega/releases/tag/v0.6.3' },
    ],
  }),
  // `?omegaChannel=` is the channel setting at start-up; `notice` follows the build when that is Stable, like the app.
  omega_update_check: (a) => {
    const current = localStorage.getItem('tau.mock.version') || '0.5.1-dev.1';
    const build = !current.includes('-') ? 'stable' : current.includes('-experimental') ? 'experimental' : 'dev';
    let channel: string = prefs.omega_channel === 'preview' ? 'experimental' : prefs.omega_channel;
    if (channel === 'auto' || (a.notice && channel === 'stable')) channel = build;
    if (channel === 'stable') return { current, version: build === 'stable' ? '9.0.0' : '0.5.0', notes: 'Release', date: null, channel, switch: build !== channel };
    if (channel === 'experimental') return { current, version: build === channel ? '0.7.0-experimental.43' : '0.7.0-experimental.42', notes: '### Added\n- Experimental channel build', date: null, channel, switch: build !== channel };
    if (a.notice) return null;
    throw { code: 7, message: 'Development builds are updated by hand. Choose Experimental or Stable above to follow releases.' };
  },
  omega_update_install: () => undefined,
  meter_presets_read: (a) => mpMeters(a.registryJson).map((m) => {
    if (!(m.id in mpCard) && m.id >= 12 && m.id <= 18) mpCard[m.id] = mpFactory(m);
    return { meter_id: m.id, key: m.key, name: m.name ?? m.key, factory: { meter_id: m.id, presets: mpFactory(m) },
      on_card: m.id in mpCard ? { meter_id: m.id, presets: JSON.parse(JSON.stringify(mpCard[m.id])) } : null, hidden: JSON.parse(JSON.stringify(mpStash[m.id] ?? [])), problem: null, retired: mpRetired[m.id] ?? [] };
  }),
  meter_presets_plan: (a) => mpPlan(a),
  meter_presets_install: (a) => {
    const plan = mpPlan(a); if (plan.id !== a.confirmation) throw { code: 39, message: 'the presets on the card or the new presets changed since the plan was reviewed' };
    for (const set of a.sets as { meter_id: number; presets: MockPreset[] }[]) {
      const hidden = set.presets.filter((p) => p.hidden);
      for (const [m, name] of plan.removals) if (m === set.meter_id) { const id = Number(name.slice(1, -4)); if (!Number.isNaN(id) && !hidden.some((p) => p.id === id)) (mpRetired[m] ??= []).push(id); }
      mpCard[set.meter_id] = JSON.parse(JSON.stringify(set.presets.filter((p) => !p.hidden)));
      mpStash[set.meter_id] = JSON.parse(JSON.stringify(hidden));
    }
    return { written: plan.writes.filter((w: any) => w.state !== 'Unchanged').length, removed: plan.removals.length, backup: plan.backup.length ? `${a.backup}/${plan.id.slice(0, 8)}/tau-presets` : null };
  },
  halcyon_open: () => [],
  halcyon_import_apo: (a) => ({ preset: { kind: 'raw', name: a.name as string, preamp: 3000000, stages: [[4194304, 0, 0, 0, 0]] }, preamp_db: -2.9, peak_gain_db: 2.9, filters: 1 }),
  halcyon_curve: () => Array.from({ length: 200 }, (_, i) => [20 * 1000 ** (i / 199), 0]),
  halcyon_validate: () => 24,
  halcyon_export: () => 144,
  halcyon_plan_install: (a) => ({
    id: 'mock-plan', destination: `${a.mediaRoot}/tau-assets.bin`, bytes: 144, sha256: 'x', themes: [], presets: (a.presets as { name: string }[]).map((t) => t.name),
    existing: null, readers: [{ core_id: 'alfatreze.TAU', version: '0.6.0', declares_slot: true }], interrupted_install: false, warnings: [],
  }),
  halcyon_install: (a) => ({ destination: `${a.mediaRoot}/tau-assets.bin`, bytes_written: 144, replaced: false, backup: a.backup ?? null }),
  eject_card: () => ({ ok: true, message: 'Safe to remove. The card is unmounted; you can unplug the reader or leave USB mode on the Pocket.' }),
  readback_status: () => ({ checks_the_device: true, failed_evictions: 0 }),
  inspect_package: () => ({ source: '/x.zip', core_ids: ['alfatreze.TAU'], entries: [{ path: 'Cores/alfatreze.TAU/core.json', bytes: 891, sha256: 'x' }] }),
  plan_core_update: (a) => { const base = ((a.zip as string).split('/').pop() ?? 'core').replace(/\.zip$/i, ''); const upd = /update/i.test(base); return ({ id: 'mockplan-' + base, update: { cores: [{ verdict: upd ? 'update' : 'new_install', reasons: [], installed: null, package: { core_id: 'alfatreze.' + base, shortname: base, version: '0.6.0', date_release: '2026-10-07', platform: 'tau' }, pair: { verified: { core_version: '4D50331A' } }, installed_release: upd ? 'v0.6.0-alpha.3' : null, package_release: 'v0.6.0-alpha.4' }], files_replaced: [], user_files_kept: [], persist_changed: upd ? [16] : null },
    files: upd ? { id: 'f', source: '', destination: '', items: [{ path: 'Assets/tau/common/tau.rom', state: 'different', bytes: 107197 }, { path: 'Cores/alfatreze.TAU/bitstream.rbf_r', state: 'identical', bytes: 1910624 }], new_files: 0, updated_files: 1, unchanged_files: 1, bytes_to_write: 107197 } : { id: 'f', source: '', destination: '', items: [{ path: `Cores/alfatreze.${base}/core.json`, state: 'only_left', bytes: 965 }, { path: `Cores/alfatreze.${base}/bitstream.rbf_r`, state: 'only_left', bytes: 1900000 }], new_files: 2, updated_files: 0, unchanged_files: 0, bytes_to_write: 1900965 },
    backup: upd ? [{ path: 'Assets/tau/common/tau.rom', bytes: 100000 }] : [], backup_bytes: upd ? 100000 : 0, obsolete_to_remove: [], caches_to_clear: ['System/cores_cache.bin'], stubs_to_sweep: [], user_files_kept: upd ? ['Assets/tau/common/tau-library.tdb'] : [], superseded_candidates: [], capacity: { space: { available_bytes: 5e9 }, bytes_needed: upd ? 107197 : 1900965, margin_bytes: 1048576, fits: true }, nothing_to_do: false, refused: null, cautions: [], allow_downgrade: false }); },
  execute_core_update: (a) => { const base = ((a.zip as string).split('/').pop() ?? 'core').replace(/\.zip$/i, ''); mockNewCores = [...mockNewCores, crow('new.' + base, 'snes', '1.0.0')]; return ({ backup_dir: '/backups/mock-' + base, files_written: 2, bytes_written: 1900965, files_backed_up: 0, obsolete_removed: 0, caches_cleared: 1, stubs_swept: 0, nothing_to_do: false, checks: [{ core_id: 'alfatreze.' + base, items: [{ name: 'core.json', status: 'pass', detail: 'valid.' }], verdict: 'pass', summary: `alfatreze.${base}: all 1 checks passed.` }] }); },
  rollback_core_update: () => ({ restored: 2, created_removed: 0 }),
  library_health: () => ({ present: true, valid: true, tracks: 120, root: '/Assets/tau/common/', root_matches: true, missing_files: 0, albums_without_cover_file: 3 }),
  lame_status: () => ({ path: '/opt/homebrew/bin/lame', version: 'LAME 64bits version 4.0', options: [{ method: 'brew', label: 'Install with Homebrew', command: 'brew install lame', runnable: true }] }),
  check_lame: () => 'LAME 64bits version 4.0',
  install_lame: () => ({ path: '/opt/homebrew/bin/lame', version: 'LAME 64bits version 4.0', options: [] }),
  plan_cover_files: () => ({ id: 'cp', albums: 40, have_cover_file: 37, items: [], no_picture: [] }),
  execute_cover_files: () => 3,
  plan_library_refresh: () => ({ id: 'rp', media_root: '/x', root_prefix: '/Assets/tau/common/', before: { present: true, valid: true, tracks: 120, root: '/Assets/tau_dev_42/common/', root_matches: false, missing_files: 120 }, media_files: 124, would_index: 122,
    findings: [{ rel: 'Beyoncé/Lemonade/01 Formation.mp3', reason: 'non_ascii_name', message: 'The Pocket cannot open names with accents or other non-ASCII characters; this is renamed to its plain form.', fix: 'Beyonce/Lemonade/01 Formation.mp3', skipped: false }, { rel: 'Misc/voice memo.m4a', reason: 'unsupported_format', message: 'The Pocket plays MP3 and FLAC only, not .m4a; this file is not in the library.', fix: null, skipped: true }],
    renames: [{ from: 'Beyoncé', to: 'Beyonce' }], playlist_fixes: [{ file: 'All.m3u', lines: 2 }], stubs_to_remove: 3, refused: null, nothing_to_do: false, favorites_to_move: 1, lyrics_to_write: true, favorites_notes: [FAVORITES_NOTE] }),
  execute_library_refresh: () => { void emit('tau://card-notices', [FAVORITES_NOTE]); return { backup_dir: '/backups/refresh-rp', renamed: 1, playlists_rewritten: 1, stubs_removed: 3, before: { present: true, valid: true, tracks: 120, root: '', root_matches: false, missing_files: 120 }, after: { present: true, valid: true, tracks: 122, root: '/Assets/tau/common/', root_matches: true, missing_files: 0 }, index_path: '/x/tau-library.tdb', nothing_to_do: false }; },
  rollback_library_refresh: () => null,
  card_marker_status: () => ({ setting: prefs.card_marker, is_card: true, present: prefs.card_marker === 'on', applies: markerApplies }),
  set_card_marker: (a) => { prefs.card_marker = a.setting; return { setting: a.setting, is_card: true, present: a.setting === 'on', applies: markerApplies }; },
  remove_card_marker: () => ({ setting: prefs.card_marker, is_card: true, present: false, applies: markerApplies }),
  marketplace_catalog: () => {
    // Failure modes for checking the error states by hand: set window.__mkt = 'fail' | 'offline' in the console.
    const mode = (globalThis as { __mkt?: string }).__mkt;
    if (mode === 'fail') throw { code: 'E_IO', message: 'Could not reach the server. Are you offline?' };
    // `slow` keeps the skeleton on screen for a moment (set window.__mkt = 'slow').
    if (mode === 'slow') return new Promise((resolve) => setTimeout(() => resolve({ notes: [], catalog: { cores: marketCores }, source: 'Network', fetched: Math.floor(Date.now() / 1000) }), 1500));
    return { notes: [], catalog: { cores: marketCores }, source: mode === 'offline' ? { Offline: 'Could not reach the server. Are you offline?' } : 'Network', fetched: Math.floor(Date.now() / 1000) - (mode === 'offline' ? 3 * 86400 : 120) };
  },
  // `__pop` = 'none' (service away), 'ratings' (no player counts); otherwise both lists, with cores nobody rated or played left out.
  marketplace_popularity: () => {
    const mode = (globalThis as { __pop?: string }).__pop;
    if (mode === 'none') return { cores: {}, has_ratings: false, has_players: false, fetched: 0 };
    const pop = (ratings: number, rating_tenths: number, rank: number, players: number, share_percent: number) => ({ ratings, rating_tenths, rank, players: mode === 'ratings' ? 0 : players, share_percent });
    return {
      cores: { 'agg23.snes': pop(20, 48, 4333, 385, 76), 'spiritualized.gba': pop(11, 46, 3963, 268, 49), 'mincer_ray.gba': pop(9, 43, 3667, 190, 34), 'pack.nes': pop(1, 50, 2887, 1, 0), 'jotego.jtkicker': pop(4, 10, 1814, 0, 0), 'alfatreze.tau': pop(0, 0, 0, 1036, 100) },
      has_ratings: true, has_players: mode !== 'ratings', fetched: Math.floor(Date.now() / 1000),
    };
  },
  marketplace_art: (a) => (a.coreId === 'zz.NoRelease' ? null : a.kind === 'Banner' ? svgUrl(521, 165, a.coreId as string) : svgUrl(36, 36, a.coreId as string)),
  marketplace_repo_details: (a) => {
    const g = globalThis as { __mkt?: string; __repo?: string };
    if (g.__repo === 'offline') throw { code: 'E_IO', message: 'Could not reach the server. Are you offline?' };
    if (g.__repo === 'partial') return { info: { description: 'Mock description for ' + a.coreId, homepage: '', license: 'MIT', stars: 4, topics: ['openfpga'], pushed: '2026-11-14' }, downloads: null, fetched: 1 };
    const coreId = String(a.coreId || '');
    const isSnes = coreId === 'agg23.SNES';
    const history = isSnes
      ? [
          {
            tag: 'v1.4.0',
            name: '1.4.0 — SA-1 & MSU-1 audio polish',
            published: '2026-09-02',
            notes: '• Improved MSU-1 CD audio mixing accuracy.\n• Fixed SA-1 IRQ edge timing regression in Super Mario RPG.\n• Added display mode presets for CRT aperture simulation.',
            downloads: 8420,
            prerelease: false,
            url: 'https://github.com/agg23/openfpga-SNES/releases/tag/v1.4.0',
          },
          {
            tag: '0.9.0',
            name: '0.9.0 — Early public release',
            published: '2025-05-01',
            notes: '• Initial LoROM / HiROM mapper support.\n• Known issue: SuperFX audio crackling in Star Fox.',
            downloads: 3925,
            prerelease: false,
            url: 'https://github.com/agg23/openfpga-SNES/releases/tag/0.9.0',
          },
        ]
      : [
          {
            tag: 'v1.0.0',
            name: '1.0.0',
            published: '2026-09-26',
            notes: 'Fixed the menu.\nAdded a new option.',
            downloads: 678,
            prerelease: false,
            url: 'https://github.com/mock/core/releases/tag/v1.0.0',
          },
          {
            tag: '0.9.0',
            name: '0.9.0',
            published: '2025-05-01',
            notes: 'Initial release.',
            downloads: 410,
            prerelease: false,
            url: 'https://github.com/mock/core/releases/tag/0.9.0',
          },
        ];
    return { info: { description: 'A mock description of ' + a.coreId + '. It shows what the core is, in the author\'s words.', homepage: 'https://example.com/core', license: 'MIT', stars: 12, topics: ['analogue-pocket', 'openfpga'], pushed: '2026-11-14' },
      downloads: { total: 12345, newest: history[0].downloads, newest_tag: history[0].tag, releases: history.length, complete: true, notes: history[0].notes, history }, fetched: 1 };
  },
  card_detect_device: () => {
    const mode = (globalThis as { __device?: string }).__device;
    if (mode === 'game_bub') return { device: 'game_bub', reason: 'Found 2 Game Bub core(s) under /cores/.', pocket_cores: 0, gamebub_cores: 2 };
    return { device: 'analogue_pocket', reason: 'Found Analogue Pocket cores under /Cores/.', pocket_cores: 3, gamebub_cores: 0 };
  },
  gamebub_download_core: (a) => ({ path: `/tmp/${a.coreId}.zip`, sha256: 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', bytes: 123456, bundled_core_ids: [a.coreId as string] }),
  gamebub_plan_install: (a) => ({
    id: 'gb-plan-1', zip_sha256: 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
    cores: [{ id: (a.onlyCore as string) || 'elipsitz.N64', name: 'Nintendo 64 (MIRLO64)', version: '0.3.0', min_firmware: '1.1.0-beta.5', action: 'install', previous_version: null, file_count: 3, total_bytes: 123456 }],
    files_to_write: ['cores/elipsitz.N64/core.json', 'cores/elipsitz.N64/n64-gamebub_rev4.bit'], backup_files: [], warnings: []
  }),
  gamebub_execute_install: (a) => ({ cores_installed: [(a.onlyCore as string) || 'elipsitz.N64'], files_written: 2, backup_dir: null }),
  gamebub_plan_remove: (a) => ({ id: 'gb-rm-1', core_id: a.coreId as string, name: a.coreId as string, files_to_remove: [`cores/${a.coreId}/core.json`] }),
  gamebub_execute_remove: (a) => ({ core_id: a.coreId as string, files_removed: 1, backup_dir: '/backups/gb-rm' }),
  // The meters on the card: window.__meters = 'none' (no meter files) | 'old' (v0.7.1: ignores the user file) | 'refused' (a file the Pocket will not use); default is v0.7.5 with a user file.
  meters_on_card: () => {
    const mode = (globalThis as { __meters?: string }).__meters;
    let seq = 1;
    const row = (name: string, o: Record<string, unknown> = {}) => {
      const hex = (seq++).toString(16).padStart(8, '0');
      return { id: hex.repeat(4), id_hash_hex: hex, name, version: '1.0.0', fallback: false, visible: true, unavailable: null, tuning_lost: false, binary_only: true, ...o };
    };
    const seven = [row('WINAMP BARS', { fallback: true }), row('WINAMP SCOPE'), row('CHLADNI'), row('LAYERED WAVE'), row('VU MASTER', { visible: false }), row('WATERFALL'), row('SOUND MAP', { unavailable: 'It needs a newer Tau than the one on the card.' })];
    if (mode === 'none') return { user_file: null, cores: [{ core: 'alfatreze.TAU', version: '0.7.5', reads_user_file: true, uses: 'built_in_only', bundle: null }] };
    if (mode === 'old') return { user_file: { rel_path: 'Assets/tau/common/tau-meters.bin', bytes: 63604, format: 2, rows: seven, problem: null }, cores: [{ core: 'alfatreze.TAU', version: '0.7.1', reads_user_file: false, uses: 'own_bundle', bundle: { rel_path: 'Assets/tau/alfatreze.TAU/tau-packs.bin', bytes: 58468, format: 1, rows: seven.map((r) => ({ ...r, id: '', version: '', visible: true, unavailable: null })), problem: null } }] };
    if (mode === 'refused') return { user_file: { rel_path: 'Assets/tau/common/tau-meters.bin', bytes: 63604, format: 2, rows: seven.map((r) => ({ ...r, fallback: false })), problem: 'The meter file has no built-in Winamp Bars entry, so the Pocket ignores the whole file.' }, cores: [{ core: 'alfatreze.TAU', version: '0.7.5', reads_user_file: true, uses: 'own_bundle', bundle: { rel_path: 'Assets/tau/alfatreze.TAU/tau-packs.bin', bytes: 63604, format: 2, rows: seven.slice(0, 4), problem: null } }] };
    return { user_file: { rel_path: 'Assets/tau/common/tau-meters.bin', bytes: 67124, format: 2, rows: [...seven, row('LISSAJOUS', { version: '1.1.0', binary_only: false, tuning_lost: true })], problem: null }, cores: [{ core: 'alfatreze.TAU', version: '0.7.5', reads_user_file: true, uses: 'user_file', bundle: { rel_path: 'Assets/tau/alfatreze.TAU/tau-packs.bin', bytes: 63604, format: 2, rows: seven, problem: null } }] };
  },
  meter_package_inspect: () => ({
    id: 'a62829eea3754c7e97e5c084a46ed09d', id_hash: 0xa62829ee, id_hash_hex: 'a62829ee', name: 'LISSAJOUS', version: '1.1.0',
    author: 'Tau Alpha Meters', licence: 'MIT', homepage: '', abi: '1.1', tau_min: '0.7', params_rev: 2, binary_only: false, preset_count: 10,
    package_sha256: '1111111111111111111111111111111111111111111111111111111111111111', pack_sha256: '554d80abc6e058da84d549dab14f1064f91563cde26bbbdf017ac2ff0e8bce08',
    pack_bytes: 6312, readme: 'Lissajous meter', license_text: 'MIT License', trust_label: 'Independent: not reviewed', warning_notice: 'A meter runs with full access to the player.'
  }),
  meter_bin_plan_edit: () => ({ id: 'plan-edit-1', rel_path: 'Assets/tau/common/tau-meters.bin', action_kind: 'edit', resulting_bytes: 67124, max_bytes: 4456448, rows: [], package: null, same_id_different_source: false, previous_author: null, preset_dir_rel: null, preset_files_to_write: [], preset_skipped_existing: false, backup_files: ['Assets/tau/common/tau-meters.bin'], warnings: [] }),
  meter_bin_execute_edit: () => ({ rel_path: 'Assets/tau/common/tau-meters.bin', bytes_written: 67124, presets_written: 0, backup_dir: '/backups/meters-edit', prev_rel_path: 'Assets/tau/common/tau-meters.bin.prev' }),
  meter_bin_plan_install: () => ({
    id: 'plan-inst-1', rel_path: 'Assets/tau/common/tau-meters.bin', action_kind: 'install', resulting_bytes: 69980, max_bytes: 4456448, rows: [],
    package: { id: 'a62829eea3754c7e97e5c084a46ed09d', id_hash: 0xa62829ee, id_hash_hex: 'a62829ee', name: 'LISSAJOUS', version: '1.1.0', author: 'Tau Alpha Meters', licence: 'MIT', homepage: '', abi: '1.1', tau_min: '0.7', params_rev: 2, binary_only: false, preset_count: 10, package_sha256: '1111111111111111111111111111111111111111111111111111111111111111', pack_sha256: '554d80abc6e058da84d549dab14f1064f91563cde26bbbdf017ac2ff0e8bce08', pack_bytes: 6312, readme: null, license_text: 'MIT', trust_label: 'Independent: not reviewed', warning_notice: 'A meter runs with full access to the player.' },
    same_id_different_source: false, previous_author: null, preset_dir_rel: 'Assets/tau/common/tau-presets/a62829ee', preset_files_to_write: ['index.tpi', 'p0.tpr'], preset_skipped_existing: false, backup_files: ['Assets/tau/common/tau-meters.bin'], warnings: []
  }),
  meter_bin_execute_install: () => ({ rel_path: 'Assets/tau/common/tau-meters.bin', bytes_written: 69980, presets_written: 2, backup_dir: '/backups/meters-inst', prev_rel_path: 'Assets/tau/common/tau-meters.bin.prev' }),
  meter_bin_plan_reset: () => ({ id: 'plan-reset-1', rel_path: 'Assets/tau/common/tau-meters.bin', action_kind: 'reset', resulting_bytes: 0, max_bytes: 4456448, rows: [], package: null, same_id_different_source: false, previous_author: null, preset_dir_rel: null, preset_files_to_write: [], preset_skipped_existing: false, backup_files: ['Assets/tau/common/tau-meters.bin'], warnings: [] }),
  meter_bin_execute_reset: () => ({ rel_path: 'Assets/tau/common/tau-meters.bin', bytes_written: 0, presets_written: 0, backup_dir: '/backups/meters-reset', prev_rel_path: null }),
  // The per-meter settings file: set window.__mset = 'wrong' before the page loads for a card whose file has the wrong size; 'fail' makes the delete fail.
  meter_settings_scan: () => ((globalThis as { __mset?: string }).__mset === 'wrong' || (globalThis as { __mset?: string }).__mset === 'fail'
    ? [{ rel_path: 'Saves/tau/alfatreze.TAU/tau-meter-settings.bin', platform: 'tau', core: 'alfatreze.TAU', bytes: 8191, state: 'wrong_size' }, { rel_path: 'Saves/tau_dev/alfatreze.TAU DEV 230/tau-meter-settings.bin', platform: 'tau_dev', core: 'alfatreze.TAU DEV 230', bytes: 8192, state: { saved: 4 } }]
    : []),
  meter_settings_plan_delete: (a) => ({ id: 'plan-1', rel_path: a.relPath as string, core: 'alfatreze.TAU', bytes: 8191, blocked: null }),
  meter_settings_delete: (a) => {
    const g = globalThis as { __mset?: string; __msetDeleted?: string[] };
    if (g.__mset === 'fail') throw { code: 'E_IO', message: 'The backup of the file did not verify; it was not removed.' };
    g.__msetDeleted = [...(g.__msetDeleted ?? []), a.relPath as string]; g.__mset = undefined;
    return { bytes: 8191, backup_dir: '/backups/installs/0123456789abcdef' };
  },
  // Feedback: set window.__feedback = 'off' (not connected, as in the real build today) | 'fail' | 'slow'.
  feedback_info: () => ({ enabled: (globalThis as { __feedback?: string }).__feedback !== 'off', version: '0.6.0', os: 'macos', arch: 'aarch64' }),
  feedback_send: (a) => {
    const mode = (globalThis as { __feedback?: string }).__feedback;
    (globalThis as { __sent?: unknown[] }).__sent = [...((globalThis as { __sent?: unknown[] }).__sent ?? []), a.message];
    if (mode === 'fail') throw { code: 'E_IO', message: 'The feedback service could not be reached. Try again in a moment.' };
    const done = { number: 123, url: 'https://github.com/alfatreze/Tau-Omega/issues/123' };
    return mode === 'slow' ? new Promise((resolve) => setTimeout(() => resolve(done), 1200)) : done;
  },
  feedback_open_issue: (a) => { (globalThis as { __opened?: string[] }).__opened = [...((globalThis as { __opened?: string[] }).__opened ?? []), `issue ${a.number}`]; return null; },
  marketplace_gallery: (a) => {
    const g = globalThis as { __gallery?: string };
    if (g.__gallery === 'none' || a.coreId === 'zz.NoRelease') return [];
    return [['The grid', 400, 360], ['The viewer', 800, 720], ['On the Pocket', 400, 360]].map(([alt, w, h]) => ({ alt: alt as string, src: svgUrl(w as number, h as number, `${a.coreId} ${alt}`) }));
  },
  marketplace_open_repo: (a) => { (globalThis as { __opened?: string[] }).__opened = [...((globalThis as { __opened?: string[] }).__opened ?? []), a.coreId as string]; return null; },
  marketplace_core_updates: () => ({ rows: [
    { id: 'agg23.SNES', installed_version: '1.2.0', latest_version: '1.4.0', release_date: '2026-09-02', status: 'UpdateAvailable' },
    { id: 'spiritualized.GB', installed_version: '1.0.0', latest_version: '1.2.1', release_date: '2026-08-14', status: 'UpdateAvailable' },
    { id: 'Mazamars312.PCE', installed_version: '1.9.0', latest_version: '2.0.3', release_date: '2025-12-01', status: 'UpdateAvailable' },
    { id: 'someone.Unlisted', installed_version: '1.0.0', latest_version: '1.1.0', release_date: '2026-10-01', status: 'UpdateAvailable', manual_url: 'https://github.com/someone/unlisted-core/releases/tag/v1.1.0' },
    { id: 'agg23.Arduboy', installed_version: '0.9.0', latest_version: '0.9.0', release_date: '2022-09-03', status: 'UpToDate' },
    { id: 'old.NES', installed_version: '0.3', latest_version: '1.1.0', release_date: '2025-04-01', status: { ReplacedBy: 'pack.NES' } },
    { id: 'me.Homebrew', installed_version: '0.1', latest_version: '', release_date: '', status: 'NotInCatalog' },
    { id: 'alfatreze.TAU', installed_version: '0.6.0', latest_version: '', release_date: '', status: 'Excluded' },
  ], source: 'Cache', fetched: Math.floor(Date.now() / 1000) - 3600 }),
  marketplace_compare_cores: (a) => {
    if ((globalThis as { __compare?: string }).__compare === 'fail') throw { code: 'E_IO', message: 'Could not download the release packages.' };
    return mockCompare(a.coreIds as string[]);
  },
  marketplace_compare_summarize: (a) => {
    const { cores } = mockCompare(a.coreIds as string[]);
    const newest = [...cores].sort((x, y) => y.last_release.localeCompare(x.last_release))[0];
    const needBios = cores.filter((c) => c.bios.state === 'yes').map((c) => c.display_name);
    return { provider: 'offline', cached: false, text: [`• Most recent: ${newest.display_name} (updated ${newest.last_release}, ${newest.releases_last_12m} releases in the last year).`, `• BIOS: ${needBios.length ? `${needBios.join(', ')} require${needBios.length === 1 ? 's' : ''} a BIOS file; the others run without one.` : 'None of these cores require a BIOS file.'}`, '• Real-time clock, display modes and Fast Forward / Turbo options differ; dock, link port and save states are the same everywhere.'].join('\n') };
  },
  marketplace_download: (a) => ({ download: { path: `/cache/${a.coreId}.zip`, bytes: 3.2 * MB, sha256: 'b'.repeat(64), checksum: a.coreId === 'agg23.Arduboy' || a.coreId === 'pack.Amiga' ? 'NotPublished' : 'Verified' }, vetted: { core_id: a.coreId as string, version: (a.version as string | null) ?? '1.4.0', date_release: '2026-09-02', platform_ids: ['snes'], firmware_required: '2.0', dock_supported: true, files: 14, uncompressed_bytes: 6 * MB, asset_files: 2 } }),
  cores_tree: () => coresTreeMock(),
  core_suggestions: () => {
    const kept = prefs.core_keep.Pocket ?? []; const flagged: unknown[] = [];
    if (prefs.core_disable === 'never') return { mode: 'never', cores: [] };
    const live = (id: string) => !mockDisabled.some((d) => d.id === id) && !kept.includes(id);
    if (!mockBios && live('Spiritualized.GBA')) flagged.push({ id: 'Spiritualized.GBA', shortname: 'GBA', verdict: 'Unusable', needs_no_files: false, reasons: [{ code: 'missing-file', message: 'It needs gba_bios.bin (BIOS), which is not on the card.', fix: 'Put gba_bios.bin in Assets/gba/common.' }] });
    if (live('solo.Thing')) flagged.push({ id: 'solo.Thing', shortname: 'Thing', verdict: 'Broken', needs_no_files: false, reasons: [{ code: 'lint:L01', message: 'The core has no bitstream (bitstream.rbf_r).', fix: 'Reinstall the core.' }] });
    return { mode: prefs.core_disable, cores: flagged };
  },
  plan_remove_core: (a) => {
    const id = String(a.coreId || '');
    const live = coresTreeMock().flatMap((n) => n.cores);
    const match = live.find((c) => c.id === id);
    const plat = match?.platform || 'tau';
    const shared = live.filter((c) => c.id !== id && (c.platform === plat || c.platforms.includes(plat))).length > 0;
    const keep = a.keepMedia !== false;
    return {
      id: `rmc-${id}`,
      card_root: '/Volumes/Pocket',
      core_id: id,
      platform: plat,
      platform_shared: shared,
      paths: shared || keep ? [`Cores/${id}`] : [`Cores/${id}`, `Assets/${plat}`, `Platforms/${plat}.json`],
      files_to_remove: shared || keep ? 6 : 18,
      bytes_to_remove: (shared || keep ? 4 : 42) * MB,
      media_kept: keep,
    };
  },
  execute_remove_core: (a) => {
    const id = String(a.coreId || '');
    mockRemovedCores.add(id);
    return { removed_files: a.keepMedia === false ? 18 : 6, bytes_removed: (a.keepMedia === false ? 42 : 4) * MB };
  },
  disabled_cores: () => [...mockDisabled],
  plan_core_state: (a) => ({ token: `st-${a.enable}-${(a.ids as string[]).join('+')}`, enable: a.enable, ids: a.ids, from: (a.ids as string[]).map((i) => `${a.enable ? 'Disabled Cores' : 'Cores'}/${i}`), to: (a.ids as string[]).map((i) => `${a.enable ? 'Cores' : 'Disabled Cores'}/${i}`), blocked: (a.ids as string[]).length ? null : 'No core is selected.', notes: [] }),
  execute_core_state: (a) => {
    for (const id of a.ids as string[]) {
      const at = mockDisabled.findIndex((d) => d.id === id);
      if (a.enable) { if (at >= 0) mockDisabled.splice(at, 1); }
      else if (at < 0) { const row = coresTreeAll().flatMap((n) => n.cores).find((c) => c.id === id); const why = ((a.reasons as [string, string[]][]).find((r) => r[0] === id) ?? [id, []])[1]; mockDisabled.push({ id, shortname: row?.shortname ?? id, version: row?.version ?? '', disabled_at: 1792091402, reasons: why }); }
    }
    return { moved: (a.ids as string[]).length, caches_cleared: 5 };
  },
  core_keep: (a) => { const l = (prefs.core_keep.Pocket ??= []); for (const id of a.ids as string[]) { const i = l.indexOf(id); if (i >= 0) l.splice(i, 1); if (a.keep) l.push(id); } return null; },
  core_detail: (a) => detailFor(a.coreId as string),
  core_files: (a) => filesFor(a.coreId as string),
  core_settings: (a) => (a.coreId === 'Spiritualized.GBA'
    ? { values: [{ id: 1, name: 'High Quality Audio', kind: 'check', value: 0, display: 'Off', default_display: 'On', known: true }, { id: 2, name: 'Rumble Strength', kind: 'slider', value: 6, display: '6', default_display: '5', known: true }, { id: 3, name: 'Edge Masking', kind: 'list', value: 3, display: 'Auto Masking', default_display: 'Auto Masking', known: true }], files: [{ group: 'Interact', rel_path: 'Settings/Spiritualized.GBA/Interact/_core/interact_persist.json', bytes: 210, modified: 1767225600 }, { group: 'Input', rel_path: 'Settings/Spiritualized.GBA/Input/_core/input_persist.json', bytes: 540, modified: 1767225600 }], presets: 12, presets_folder: 'Presets/Spiritualized.GBA', unreadable: null }
    : { values: [], files: [], presets: 0, presets_folder: `Presets/${a.coreId}`, unreadable: null }),
  core_screenshots: (a) => a.coreId !== 'Spiritualized.GBA' ? ({ shots: [], total: 489, recorded: 0, likely: 0, with_meta: 489, states: 0, window_secs: 600 }) : ({ shots: SHOTS, total: SHOTS.length + 465, recorded: 5, likely: 2, with_meta: 20, states: 6, window_secs: 600 }),
  screenshot_thumbnail: (a) => thumb(a.file as string),
  manual_classify: (a) => { const t = String(a.input ?? '').trim();
    if (t.startsWith('http://')) return { kind: '', ok: false, reason: 'Use the https:// address.' };
    if (t.startsWith('https://')) {
      if (/^https:\/\/github\.com\/[\w-]+\/[\w.-]+(\/releases(\/(latest|tag\/.+|download\/.+\.zip))?)?\/?$/.test(t)) return { kind: t.includes('/releases/download/') ? 'github-file' : t.includes('/releases/tag/') ? 'github-release' : 'github-repo', ok: true, reason: '' };
      return { kind: '', ok: false, reason: t.startsWith('https://github.com') ? 'That is a page inside the repository. Paste the repository address or a release address.' : 'Only github.com addresses are accepted. Download the zip yourself and add it as a file.' };
    }
    if (/bad/.test(t)) return { kind: '', ok: false, reason: 'That is not a file or folder on this computer, and not a web address.' };
    return /\.zip$/i.test(t) ? { kind: 'zip', ok: true, reason: '' } : { kind: 'folder', ok: true, reason: '' }; },
  manual_inspect: (a) => { const g = a.args as { input: string; tag?: string; asset?: string; readme: boolean; card?: string }; const t = g.input;
    if (/tau/i.test(t)) throw { code: 55, message: 'This is a Tau core. Tau cores are installed and updated from Packages and the Tau update bar, not from here.' };
    if (/refused/.test(t)) throw { code: 55, message: 'The zip carries user data (Settings, Saves or Memories). A core package must not.' };
    const github = t.startsWith('https://');
    if (/multi/.test(t) && !g.asset) return { status: 'choose', owner: 'someone', repo: 'multi-core', tag: g.tag ?? 'v2.0', releases: [{ tag: 'v2.0', name: 'Version 2.0', published: '2026-09-30', prerelease: false, zips: ['Some.Core_2.0.zip', 'Some.Core_2.0_dock.zip'] }, { tag: 'v1.9', name: 'Version 1.9', published: '2026-08-01', prerelease: true, zips: ['Some.Core_1.9.zip'] }] };
    return { status: 'ready', zip_path: `/cache/${t.replace(/[^a-z0-9]+/gi, '-').replace(/^-|-$/g, '').slice(-40) || 'unlisted'}.zip`, lint: /badlint/.test(t) ? { core_id: 'someone.Unlisted', errors: 1, warnings: 1, notes: 0, findings: [{ id: 'L09', severity: 'Error', message: 'The bitstream file bitstream.rbf_r is missing or empty.', rule: 'core.json cores[].filename names the bitstream', fix: 'Add the converted bitstream next to core.json.' }, { id: 'L05', severity: 'Warning', message: 'The description is 71 characters; the documented limit is 63.', rule: 'Analogue core.json: description at most 63 characters', fix: 'Shorten the description.' }] } : { core_id: 'someone.Unlisted', errors: 0, warnings: /warnlint/.test(t) ? 1 : 0, notes: 0, findings: /warnlint/.test(t) ? [{ id: 'L05', severity: 'Warning', message: 'The description is 71 characters; the documented limit is 63.', rule: 'Analogue core.json: description at most 63 characters', fix: 'Shorten the description.' }] : [] }, in_library: /library/.test(t), installed_version: /installed/.test(t) ? '0.9.0' : null, different_source: /other/.test(t),
      provenance: github ? { kind: 'github', owner: 'someone', repo: 'unlisted-core', tag: g.tag ?? 'v1.0', asset: g.asset ?? 'Some.Core_1.0.zip', bytes: 3.2 * MB, sha256: 'c'.repeat(64), checksum: /nosum/.test(t) ? 'NotPublished' : 'Verified', packed: null } : { kind: /\.zip$/i.test(t) ? 'zip' : 'folder', owner: '', repo: '', tag: '', asset: '', bytes: 0, sha256: '', checksum: 'Local', packed: /\.zip$/i.test(t) ? null : 'BareCore' },
      readme: github && g.readme ? { text: '# Unlisted core\nA homebrew system for the Pocket. Put your BIOS in the common folder.', images: [thumb('shot-1'), thumb('shot-2')] } : null,
      preview: { core_id: 'someone.Unlisted', shortname: 'Unlisted', author: 'someone', description: 'A homebrew system for the Pocket.', url: 'https://github.com/someone/unlisted-core', version: '1.0.0', date_release: '2026-09-30', firmware_required: '2.1', dock_supported: true, link_port: false, sleep_supported: true,
        platforms: [{ id: 'unlisted', name: 'Unlisted Computer', category: 'Computer', manufacturer: 'Somebody Ltd.', in_package: true }],
        needs: [{ slot: 'BIOS', filename: 'unlisted.rom', extensions: ['rom'], required: true, size_exact: 16384, size_maximum: null, core_specific: false, folder_rel: 'Assets/unlisted/common', in_package: false, you_supply: true, purpose: 'Slot "BIOS": required, exactly 16 KB.' }, { slot: 'Cartridge', filename: '', extensions: ['bin', 'rom'], required: true, size_exact: null, size_maximum: 4194304, core_specific: false, folder_rel: 'Assets/unlisted/common', in_package: false, you_supply: false, purpose: 'Read by the slot "Cartridge" (required, up to 4.0 MB).' }, { slot: 'Palette', filename: 'pal.bin', extensions: ['bin'], required: false, size_exact: 192, size_maximum: null, core_specific: true, folder_rel: 'Assets/unlisted/someone.Unlisted', in_package: true, you_supply: false, purpose: 'Colour palette. Slot "Palette": optional, exactly 192 bytes, only this core reads it.' }],
        settings: ['Scanlines', 'Region', 'Overscan'], info_text: 'Unlisted: a homebrew system.\nPorted by someone.', has_bitstream: true, sha256: 'd'.repeat(64), zip_bytes: 3.2 * MB, files: 12, uncompressed_bytes: 5 * MB, asset_files: 1, warnings: /nopic/.test(t) ? ['No valid icon.bin (36x36): the core will have no picture in the Pocket\'s menu.'] : [], icon: github || true ? thumb('icon') : null, banner: thumb('banner') } }; },
  manual_register: () => null,
  plan_core_add: (a) => addPlanFor(a),
  plan_core_remove: (a) => { const files = (a.files as string[]) ?? []; return { id: 'rm' + files.join('|'), core_id: a.coreId, items: files.map((f) => ({ rel_path: f, bytes: 8 * MB, shared_with: f.includes('/common/') ? ['other.GBAlt'] : [], needed_by: f.endsWith('gba_bios.bin') ? 'BIOS' : null })), total_bytes: files.length * 8 * MB, warnings: files.some((f) => f.endsWith('gba_bios.bin')) ? ['gba_bios.bin is a file this core needs to start.'] : [], blocked: files.length ? null : 'Nothing is selected.' }; },
  save_copies_list: (a) => mockSaveCopies.filter((c) => c.core_id === a.coreId),
  save_copies_back_up: (a) => {
    const last = mockSaveCopies.find((c) => c.core_id === a.coreId);
    if (mockCopyUpToDate && last) return { copy: last, already_backed_up: true };
    const files = mockSavesCommon.map((s) => mockCopyFile(s.name, nowSecs() - 600));
    const copy = { id: `${nowSecs()}-${a.coreId}`, core_id: String(a.coreId), card_label: 'Pocket', created_at: nowSecs(), reason: 'asked' as const, files, total_bytes: files.length * 65536, folder: '/data/save-copies/new' };
    mockSaveCopies.unshift(copy); mockCopyUpToDate = true;
    return { copy, already_backed_up: false };
  },
  save_copies_plan_restore: (a) => {
    const copy = mockSaveCopies.find((c) => c.id === a.copyId)!;
    const items = copy.files.map((f) => {
      const name = f.rel_path.split('/').pop()!; const on = mockSavesCommon.some((s) => s.name === name);
      const action = !on ? 'add' : name.startsWith('Boktai') ? 'replace' : 'same';
      return { rel_path: f.rel_path, bytes: f.bytes, action, card_is_newer: action === 'replace', card_modified: on ? f.modified + 86400 : 0, saved_modified: f.modified, shared_with: ['other.GBAlt'], why_not: null };
    });
    return { id: `restore-${copy.id}`, core_id: a.coreId, copy_id: copy.id, items, blocked: items.some((i) => i.action !== 'same') ? null : 'The card already has these saves.' };
  },
  save_copies_restore: (a) => {
    const names = (a.files as string[]).map((f) => f.split('/').pop()!); const replaced = names.filter((n) => mockSavesCommon.some((s) => s.name === n));
    for (const n of names) if (!replaced.includes(n)) mockSavesCommon.push({ ...fe(n, 65536, 'Save', 'Save RAM'), game: n.replace('.sav', '') });
    const before = replaced.length ? { id: `${nowSecs()}-before`, core_id: String(a.coreId), card_label: 'Pocket', created_at: nowSecs(), reason: 'before_restore' as const, files: replaced.map((n) => mockCopyFile(n, nowSecs())), total_bytes: replaced.length * 65536, folder: '/data/save-copies/before' } : null;
    if (before) mockSaveCopies.unshift(before);
    mockCopyUpToDate = false;
    return { added: names.length - replaced.length, replaced: replaced.length, bytes_written: names.length * 65536, before, stopped: null };
  },
  export_core_media: (a) => {
    const files = (a.files as string[]) ?? [];
    const dir = String(a.destDir || '/tmp/export');
    return { exported: files.length, bytes_exported: files.length * 65536, dest_paths: files.map((f) => `${dir}/${f.split('/').pop()}`) };
  },
  plan_delete_core_media: (a) => {
    const files = (a.files as string[]) ?? [];
    const shared = files.some((f) => f.includes('/common/'));
    return {
      id: `mdel-${files.join('|')}`,
      core_id: a.coreId,
      scope: a.scope,
      items: files.map((f) => ({ rel_path: f, bytes: 65536, shared_with: f.includes('/common/') ? ['other.GBAlt'] : [] })),
      total_bytes: files.length * 65536,
      warnings: shared ? ['1 save file(s) are in a shared folder that other cores of this platform also read.'] : [],
      blocked: files.length ? null : 'Nothing is selected.',
    };
  },
  execute_delete_core_media: (a) => {
    const files = (a.files as string[]) ?? [];
    for (const rel of files) {
      const name = rel.split('/').pop() ?? '';
      if (a.scope === 'screenshot') {
        const idx = SHOTS.findIndex((s) => s.file === name);
        if (idx >= 0) SHOTS.splice(idx, 1);
      } else {
        let idx = mockSavesCommon.findIndex((s) => s.rel_path === name || rel.endsWith(`/${s.rel_path}`));
        if (idx >= 0) mockSavesCommon.splice(idx, 1);
        idx = mockSaveStates.findIndex((s) => s.rel_path === name || rel.endsWith(`/${s.rel_path}`));
        if (idx >= 0) mockSaveStates.splice(idx, 1);
      }
    }
    return { removed: files.length, bytes_removed: files.length * 65536, backup_dir: '/data/backups/media-del-mock' };
  },
  plan_rename_core_media: (a) => {
    const oldRel = String(a.relPath ?? '');
    const newName = String(a.newName ?? '').trim();
    const parent = oldRel.includes('/') ? oldRel.slice(0, oldRel.lastIndexOf('/')) : '';
    const newRel = parent ? `${parent}/${newName}` : newName;
    return {
      id: `mren-${oldRel}->${newName}`,
      core_id: a.coreId,
      scope: a.scope,
      old_rel_path: oldRel,
      new_rel_path: newRel,
      bytes: 65536,
      warnings: a.scope === 'screenshot'
        ? ['Pocket screenshot timestamps come from the YYYYMMDD_HHMMSS.png prefix; changing the prefix may alter chronological sorting.']
        : ['Analogue Pocket matches saves to games by filename. Renaming a save means the core will treat it as a new slot unless it matches the ROM name.'],
      blocked: null,
    };
  },
  execute_rename_core_media: (a) => {
    const oldRel = String(a.relPath ?? '');
    const oldName = oldRel.split('/').pop() ?? '';
    const newName = String(a.newName ?? '').trim();
    const parent = oldRel.includes('/') ? oldRel.slice(0, oldRel.lastIndexOf('/')) : '';
    const newRel = parent ? `${parent}/${newName}` : newName;
    if (a.scope === 'screenshot') {
      const s = SHOTS.find((x) => x.file === oldName);
      if (s) s.file = newName;
    } else {
      const s1 = mockSavesCommon.find((x) => x.rel_path === oldName || x.name === oldName);
      if (s1) { s1.rel_path = newName; s1.name = newName; s1.game = newName.replace(/\.[^.]+$/, ''); }
      const s2 = mockSaveStates.find((x) => x.rel_path === oldName || x.name === oldName);
      if (s2) { s2.rel_path = newName; s2.name = newName; s2.game = newName.replace(/\.[^.]+$/, ''); }
    }
    return { old_rel_path: oldRel, new_rel_path: newRel, backup_dir: '/data/backups/media-ren-mock' };
  },
  gb_palettes_list: () => [...mockGbPalettes],
  gamebub_inspect_card: () => {
    if ((globalThis as { __device?: string }).__device === 'game_bub') {
      return {
        cores: [
          {
            folder: 'elipsitz.SNES',
            core: {
              id: 'elipsitz.SNES',
              name: 'SNES',
              author: 'elipsitz',
              description: 'FPGA Super Nintendo core for Game Bub.',
              version: '0.5.0',
              release_date: '2026-10-18',
              url: 'https://github.com/elipsitz/gamebub-snes',
              license: 'MIT',
              min_firmware: '1.0.3',
              bitstreams: [{ target: 'Game Bub rev4', filename: 'snes-rev4.bit' }],
              hardware: { cartridge_enable: 'auto', cartridge_selectable: true },
            },
            missing_bitstreams: [],
            files: [
              { id: 0, label: 'Game ROM', filename: null, user_selected: true, dependent_on_0: false, extensions: ['sfc', 'smc'], optional: false, read_only: true },
            ],
            missing_required_files: [],
            settings: [
              { id: 1, label: 'Video Aspect', kind: 'list' },
              { id: 2, label: 'Audio Boost', kind: 'toggle' },
            ],
          },
        ],
        bios: [],
      };
    }
    return { cores: [], bios: [] };
  },
  gb_palettes_plan_install: (a) => {
    const items = (a.items as { rel_path: string; hex: string }[]) ?? [];
    const new_files: string[] = []; const updated_files: string[] = []; const backup_files: string[] = [];
    for (const it of items) {
      if (mockGbPalettes.includes(it.rel_path)) { updated_files.push(it.rel_path); backup_files.push(`Assets/gb/common/Palettes/${it.rel_path}`); }
      else new_files.push(it.rel_path);
    }
    return { id: `mock-pal-${items.length}`, new_files, updated_files, unchanged: 0, backup_files };
  },
  gb_palettes_execute_install: (a) => {
    const items = (a.items as { rel_path: string }[]) ?? [];
    for (const it of items) if (!mockGbPalettes.includes(it.rel_path)) mockGbPalettes = [...mockGbPalettes, it.rel_path].sort();
    return { written: items.length, backup_dir: null };
  },
  gb_palettes_plan_remove: (a) => ({ id: `mock-pal-rm-${a.relPath}`, rel_path: String(a.relPath) }),
  gb_palettes_execute_remove: (a) => {
    const rel = String(a.relPath);
    mockGbPalettes = mockGbPalettes.filter((p) => p !== rel);
    return { rel_path: rel, backup_dir: '/Backups/omega/gb-palettes-rm' };
  },
  systems_list: () => [
    { id: 'analogue_pocket', name: 'Analogue Pocket', short_name: 'Pocket', beta: false, firmware_method: 'sd_card_root', supports_music_library: true },
    { id: 'game_bub', name: 'Game Bub', short_name: 'Game Bub', beta: true, firmware_method: 'usb_uf2', supports_music_library: false },
  ],
  firmware_status: (a) => a.device === 'game_bub'
    ? { device: 'game_bub', method: 'usb_uf2', card_files: [], required_min_firmware: '1.0.3', uf2_drives: [], warnings: [] }
    : { device: 'analogue_pocket', method: 'sd_card_root', card_files: [{ file_name: 'pocket_firmware_2_6.bin', version: '2.6', bytes: 54 * MB }], required_min_firmware: null, uf2_drives: [], warnings: [] },
  firmware_latest: (a) => a.device === 'game_bub'
    ? { device: 'game_bub', version: '1.0.3', published_at: '2026-10-26T00:27:53Z', file_name: 'gamebub-rev4_v1.0.3.uf2', download_url: 'https://github.com/elipsitz/gamebub/releases/download/v1.0.3/gamebub-rev4_v1.0.3.uf2', bytes: 8298496, size_label: '7.9 MB', md5: null, page_url: 'https://github.com/elipsitz/gamebub/releases/tag/v1.0.3', release_notes: 'Added third-party core loader improvements and bug fixes.', fetched_at: nowSecs(), from_cache: false }
    : { device: 'analogue_pocket', version: '2.7', published_at: '2026-09-04T09:17:08-07:00', file_name: 'pocket_firmware_2_7.bin', download_url: 'https://assets.analogue.co/firmware/ac5848b97fa8272b2257a45d9c41dbe6/pocket_firmware_2_7.bin', bytes: null, size_label: '54.5MB', md5: 'ac5848b97fa8272b2257a45d9c41dbe6', page_url: 'https://www.analogue.co/support/pocket/firmware/2.7', release_notes: '## General\n- Improved: USB connection speed\n## openFPGA\n- Improved: Pre-cached core lists load twice as fast', fetched_at: nowSecs(), from_cache: false },
  firmware_download: (a) => ({ path: `/mock/cache/firmware/${a.release.file_name}`, file_name: a.release.file_name, bytes: a.release.bytes ?? 54 * MB, md5: a.release.md5 ?? '0'.repeat(32), verified: true }),
  firmware_plan_install: (a) => ({ id: `mock-fw-${a.device}`, device: a.device, target_path: `${a.targetRoot}/${a.fileName}`, file_name: a.fileName, bytes: 54 * MB, md5: a.expectedMd5 ?? '0'.repeat(32), md5_verified: !!a.expectedMd5, replaces: a.device === 'analogue_pocket' ? ['pocket_firmware_2_6.bin'] : [], warnings: a.device === 'game_bub' ? ['Copying the .uf2 file to the GAME BUB drive will immediately flash the handheld and reboot it.'] : [] }),
  firmware_execute_install: (a) => ({ device: a.device, destination: `${a.targetRoot}/${a.fileName}`, bytes_written: 54 * MB, removed_old: a.device === 'analogue_pocket' ? ['pocket_firmware_2_6.bin'] : [], backup_dir: a.device === 'analogue_pocket' ? '/Backups/omega/pocket-firmware' : null }),
  firmware_save_copy: (a) => String(a.destPath),
  platforms_catalog: () => [
    { id: 'gb', name: 'Game Boy', category: 'Handheld', manufacturer: 'Nintendo', year: 1989, extensions: ['gb'], libretro_systems: ['Nintendo - Game Boy'], homebrew_hub: true, mister_games_dir: 'GAMEBOY' },
    { id: 'gba', name: 'Game Boy Advance', category: 'Handheld', manufacturer: 'Nintendo', year: 2001, extensions: ['gba'], libretro_systems: ['Nintendo - Game Boy Advance'], homebrew_hub: true, mister_games_dir: 'GBA' },
    { id: 'snes', name: 'SNES', category: 'Console', manufacturer: 'Nintendo', year: 1990, extensions: ['sfc', 'smc'], libretro_systems: ['Nintendo - Super Nintendo Entertainment System'], homebrew_hub: false, mister_games_dir: 'SNES' },
  ],
  system_list_cores: () => [],
  system_core_profile: (a) => ({
    device: a.device,
    id: String(a.coreId),
    name: String(a.coreId),
    author: a.device === 'game_bub' ? 'elipsitz' : '',
    description: '',
    version: a.device === 'game_bub' ? '0.5.0' : '',
    release_date: '',
    url: '',
    license: a.device === 'game_bub' ? 'MIT' : '',
    platform_ids: a.device === 'game_bub' ? ['snes'] : [],
    capabilities: { can_toggle_visibility: a.device === 'analogue_pocket', has_managed_saves: a.device === 'analogue_pocket', has_screenshots: a.device === 'analogue_pocket', has_settings_files: a.device === 'analogue_pocket', has_declared_settings: a.device === 'game_bub', can_remove: true, rom_transfer_mode: a.device === 'game_bub' ? 'user_chosen_dir' : 'fixed_platform_dir', artwork_mode: a.device === 'game_bub' ? 'app_override_only' : 'pocket_platform_bin' },
    facts: a.device === 'game_bub' ? [{ label: 'Cartridge slot', value: 'Mode: auto · selectable' }] : [],
    targets: a.device === 'game_bub' ? [{ label: 'Game Bub rev4', filename: 'snes-rev4.bit', present: true }] : [],
    rom_destination: null,
    artwork_target: { mode: 'app_override_only', banner_rel: null, icon_rel: null, override_key: `${a.device}:core:${a.coreId}` },
    missing_items: [],
  }),
  execute_core_remove: (a) => { const files = (a.files as string[]) ?? []; for (const f of files) { const nm = f.split('/').pop()!; if (nm === 'gba_bios.bin') mockBios = false; else mockGone.push(nm); } return { removed: files.length, bytes_removed: files.length * 8 * MB, backup_dir: '/Backups/omega/abc123' }; },
  execute_core_add: (a) => { const plan = addPlanFor(a); for (const i of plan.items) if (i.state === 'New') { const nm = i.source.split('/').pop()!; if (nm === 'gba_bios.bin') mockBios = true; else mockAdded.push(nm); } return { written: plan.new_files, replaced: 0, skipped_identical: plan.identical, skipped_different: plan.different, refused: plan.refused, bytes_written: plan.bytes_to_write, backup_dir: null }; },
  update_check: () => null,
  update_download: () => [],
  skip_tracks: () => mockSkip.map((t) => ({ rel: t.rel, dir: t.rel.split('/').slice(0, -1).join('/'), file: t.rel.split('/').pop(), secs: 200, rate: 44100, skip: t.edit?.never ? { lead_skip: 0, tail_skip: 0 } : { lead_skip: t.edit?.lead ?? t.auto[0], tail_skip: t.edit?.tail ?? t.auto[1] }, edit: t.edit })),
  skip_detail: (a) => { const t = mockSkip.find((x) => x.rel === a.rel)!; const frames = 200 * 44100; return { rate: 44100, frames, envelope: Array.from({ length: 400 }, (_, i) => (i < 40 || i > 360 ? 0 : 120 + ((i * 37) % 100))), auto: { lead_skip: t.auto[0], tail_skip: t.auto[1] }, skip: t.edit?.never ? { lead_skip: 0, tail_skip: 0 } : { lead_skip: t.edit?.lead ?? t.auto[0], tail_skip: t.edit?.tail ?? t.auto[1] }, edit: t.edit }; },
  skip_set_edit: (a) => { const t = mockSkip.find((x) => x.rel === a.rel)!; t.edit = a.edit ?? null; },
  artwork_list_packs: () => ({ packs: mockImagePacks, enabled_ids: prefs.enabled_image_packs }),
  artwork_set_enabled_packs: (a) => { prefs.enabled_image_packs = [...(a.enabledIds as string[])]; return prefs.enabled_image_packs; },
  artwork_download_pack: (a) => { const p = mockImagePacks.find((x) => x.id === a.packId) ?? mockImagePacks[0]; p.cached = true; p.cached_platforms = p.cached_platforms || 42; return p; },
  artwork_pack_samples: (a) => {
    const base = [
      { id: 'gb', name: 'Game Boy', category: 'Handheld', manufacturer: 'Nintendo', onCard: true, replaces: true },
      { id: 'gbc', name: 'Game Boy Color', category: 'Handheld', manufacturer: 'Nintendo', onCard: false, replaces: false },
      { id: 'gba', name: 'Game Boy Advance', category: 'Handheld', manufacturer: 'Nintendo', onCard: true, replaces: false },
      { id: 'lynx', name: 'Atari Lynx', category: 'Handheld', manufacturer: 'Atari', onCard: false, replaces: false },
      { id: 'gg', name: 'Game Gear', category: 'Handheld', manufacturer: 'Sega', onCard: false, replaces: false },
      { id: 'nes', name: 'NES', category: 'Console', manufacturer: 'Nintendo', onCard: false, replaces: false },
      { id: 'snes', name: 'SNES', category: 'Console', manufacturer: 'Nintendo', onCard: true, replaces: true },
      { id: 'genesis', name: 'Genesis', category: 'Console', manufacturer: 'Sega', onCard: false, replaces: false },
      { id: 'psx', name: 'PlayStation', category: 'Console', manufacturer: 'Sony', onCard: false, replaces: false },
      { id: 'pce', name: 'PC Engine', category: 'Console', manufacturer: 'NEC', onCard: false, replaces: false },
      { id: 'ng', name: 'Neo Geo', category: 'Arcade', manufacturer: 'SNK', onCard: false, replaces: false },
      { id: 'arcade', name: 'Arcade', category: 'Arcade', manufacturer: 'Various', onCard: false, replaces: false },
      { id: 'amiga', name: 'Commodore Amiga', category: 'Computer', manufacturer: 'Commodore', onCard: false, replaces: false },
    ];
    return base.slice(0, Math.min(Number(a.limit || base.length), base.length)).map((p) => ({
      platform_id: p.id,
      name: p.name,
      category: p.category,
      manufacturer: p.manufacturer,
      installed_platform_id: a.card && p.onCard ? p.id : null,
      replaces_existing: Boolean(a.card && p.onCard && p.replaces),
      data_url: platformFallbackArt({ id: `${a.packId}:${p.id}`, name: `${p.name} (${String(a.packId).split('/')[0]})`, category: p.category, manufacturer: p.manufacturer }),
    }));
  },
  artwork_alternatives: (a) => {
    const list = a.packIds ? mockImagePacks.filter((p) => (a.packIds as string[]).includes(p.id)) : (a.includeAll !== false ? mockImagePacks : mockImagePacks.filter((p) => prefs.enabled_image_packs.includes(p.id)));
    return list.map((p) => ({ pack_id: p.id, pack_name: p.name, owner: p.owner, variant: p.variant, matched_platform: String(a.platformId || 'gb'), data_url: platformFallbackArt({ id: `${p.id}:${String(a.platformId || 'gb')}`, name: `${String(a.platformId || 'Core').toUpperCase()}`, category: 'Handheld', manufacturer: p.owner }) }));
  },
  artwork_preview_local: (a) => platformFallbackArt({ id: 'custom', name: String(a.sourcePath || 'Custom').split('/').pop() || 'Custom', category: a.pocketMonochrome ? 'Pocket Monochrome' : 'Custom Image', manufacturer: String(a.fit || 'contain') }),
  artwork_plan_apply: (a) => ({ id: 'mock-art-plan-1', target_rel: a.slot === 'icon' ? `Cores/${a.targetId}/icon.bin` : `Platforms/_images/${a.targetId}.bin`, target_exists: true, existing_bytes: 171930, new_bytes: 171930, slot: a.slot, preview_data_url: platformFallbackArt({ id: String(a.targetId), name: String(a.targetId).toUpperCase(), category: 'Pocket Banner', manufacturer: String(a.packId || 'Local File') }) }),
  artwork_execute_apply: (a) => {
    const id = String(a.targetId);
    const key = `${a.slot || 'banner'}:${id}`;
    if (!(key in mockCardOriginals)) {
      mockCardOriginals[key] = mockCardBanners[id] ?? DEFAULT_MOCK_BANNER;
    }
    const rel = a.slot === 'icon' ? `Cores/${id}/icon.bin` : `Platforms/_images/${id}.bin`;
    mockCardBanners[id] = platformFallbackArt({ id, name: id.toUpperCase(), category: 'Applied', manufacturer: String(a.packId || 'Custom') });
    return { target_rel: rel, bytes_written: 171930, backup_path: '/Backups/omega/artwork/Platforms/_images/backup.bin' };
  },
  artwork_read_original: (a) => mockCardOriginals[`${a.slot || 'banner'}:${a.targetId}`] ?? null,
  artwork_restore_original: (a) => {
    const id = String(a.targetId);
    const key = `${a.slot || 'banner'}:${id}`;
    const orig = mockCardOriginals[key] ?? DEFAULT_MOCK_BANNER;
    mockCardBanners[id] = orig;
    return orig;
  },
  artwork_plan_pack_apply: (a) => {
    const all = [
      { platform_id: 'gb', platform_name: 'Game Boy', category: 'Handheld', pack_entry: 'gb', target_rel: 'Platforms/_images/gb.bin', replaces_existing: true, preview_data_url: platformFallbackArt({ id: 'gb', name: 'GB', category: 'Handheld', manufacturer: String(a.packId) }) },
      { platform_id: 'gba', platform_name: 'Game Boy Advance', category: 'Handheld', pack_entry: 'gba', target_rel: 'Platforms/_images/gba.bin', replaces_existing: false, preview_data_url: platformFallbackArt({ id: 'gba', name: 'GBA', category: 'Handheld', manufacturer: String(a.packId) }) },
      { platform_id: 'snes', platform_name: 'SNES', category: 'Console', pack_entry: 'snes', target_rel: 'Platforms/_images/snes.bin', replaces_existing: true, preview_data_url: platformFallbackArt({ id: 'snes', name: 'SNES', category: 'Console', manufacturer: String(a.packId) }) },
    ];
    const items = Array.isArray(a.onlyPlatforms) && a.onlyPlatforms.length ? all.filter((i) => (a.onlyPlatforms as string[]).includes(i.platform_id)) : all;
    return { id: 'mock-pack-plan-1', pack_id: String(a.packId), items, will_replace: items.filter((i) => i.replaces_existing).length, will_add: items.filter((i) => !i.replaces_existing).length, skipped_not_installed: 30 };
  },
  artwork_execute_pack_apply: (a) => ({ pack_id: String(a.packId), written: Array.isArray(a.onlyPlatforms) ? a.onlyPlatforms.length : 3, backed_up: 1, backup_dir: '/Backups/omega/artwork/pack-1' }),
  artwork_read_override: (a) => mockArtworkOverrides[String(a.overrideKey)] ?? null,
  artwork_set_override: (a) => { const url = platformFallbackArt({ id: String(a.platformId || a.overrideKey), name: String(a.platformId || 'Custom').toUpperCase(), category: 'Override', manufacturer: String(a.packId || 'Local') }); mockArtworkOverrides[String(a.overrideKey)] = url; return url; },
  artwork_clear_override: (a) => { const had = String(a.overrideKey) in mockArtworkOverrides; delete mockArtworkOverrides[String(a.overrideKey)]; return had; },
  game_art_resolve_batch: (a) => {
    const plat = String(a.platformId || '').trim().toLowerCase();
    const kind = (a.kind || 'boxart') as import('./types').GameArtKind;
    const roms = (Array.isArray(a.romNames) ? a.romNames : []) as string[];
    const sys = plat === 'gba' ? 'Nintendo - Game Boy Advance' : plat === 'snes' ? 'Nintendo - Super Nintendo Entertainment System' : plat === 'gb' ? 'Nintendo - Game Boy' : 'Nintendo - Game Boy Advance';
    return roms.flatMap((rom) => {
      const key = mockGameKey(plat, rom);
      if (mockGameArtOverrides[key]) return [{ ...mockGameArtOverrides[key], rom_name: rom }];
      const title = stripExt(rom);
      if (!title || /bios|\.xyz|bad:/i.test(rom)) return [];
      return [{
        rom_name: rom,
        platform_id: plat,
        game_key: key,
        data_url: mockGameCoverSvg(title, `${plat || 'ROM'} · ${kind}`),
        kind,
        source: 'libretro_auto' as const,
        matched_name: `${title} (USA)`,
        libretro_system: sys,
        has_override: false,
      }];
    });
  },
  game_art_search: (a) => {
    const plat = String(a.platformId || 'gba').trim().toLowerCase();
    const q = String(a.query || '').trim() || 'Super Game';
    const kind = (a.kind || 'boxart') as import('./types').GameArtKind;
    const sys = plat === 'snes' ? 'Nintendo - Super Nintendo Entertainment System' : plat === 'gb' ? 'Nintendo - Game Boy' : 'Nintendo - Game Boy Advance';
    const accents = ['#c1f0ad', '#8ecae6', '#ffb703'];
    const regions = ['USA', 'Europe', 'Japan'];
    return regions.map((reg, idx) => {
      const name = `${q} (${reg})`;
      return {
        system: sys,
        kind,
        name,
        data_url: mockGameCoverSvg(name, `${kind} · ${reg}`, accents[idx % accents.length]),
      };
    });
  },
  game_art_preview_local: (a) => mockGameCoverSvg(String(a.sourcePath || 'Custom').split('/').pop() || 'Custom', 'local image', '#f4a261'),
  game_art_enhance_config_get: () => {
    try {
      const raw = localStorage.getItem('tau.mock.coverEnhance');
      if (raw) return JSON.parse(raw);
    } catch { /* mock */ }
    return { auto_frame: true, auto_optimize: true, min_short_side: 240 };
  },
  game_art_enhance_config_set: (a) => {
    const cfg = a.config as import('./types').CoverEnhanceConfig;
    try { localStorage.setItem('tau.mock.coverEnhance', JSON.stringify(cfg)); } catch { /* mock */ }
    return cfg;
  },
  game_art_preview_enhanced: (a) => {
    const sourceUrl = a.sourceUrl ? String(a.sourceUrl).trim() : '';
    if (sourceUrl && !/^https?:\/\/\S+$/i.test(sourceUrl)) {
      throw new Error('Enter an http:// or https:// image URL.');
    }
    const labelSource = sourceUrl ? sourceUrl.split('/').pop() || sourceUrl : (a.libretroName || a.sourcePath || a.romName || 'Cover');
    const title = stripExt(String(labelSource));
    const orig = mockGameCoverSvg(title, sourceUrl ? 'url image' : 'original', '#6c757d');
    const frame = Boolean(a.autoFrame);
    const opt = Boolean(a.autoOptimize);
    const manual = Array.isArray(a.cropRect) && a.cropRect.length === 4 ? (a.cropRect as [number, number, number, number]) : null;
    const hasManual = manual !== null && (manual[2] < 0.995 || manual[3] < 0.995 || manual[0] > 0.005 || manual[1] > 0.005);
    const actions: string[] = [];
    if (hasManual) actions.push('Custom framed cover');
    else if (frame) actions.push('Extracted tape front cover');
    if (opt) actions.push('Optimized scan quality');
    const modified = actions.length > 0;
    const crop_rect: [number, number, number, number] = manual ?? (frame ? [0.36, 0, 0.64, 1] : [0, 0, 1, 1]);
    return {
      original_data_url: orig,
      enhanced_data_url: modified ? mockGameCoverSvg(title, actions.join(' · '), '#c1f0ad') : orig,
      modified,
      report: {
        source_width: 404,
        source_height: 395,
        output_width: Math.max(48, Math.round(404 * crop_rect[2])),
        output_height: Math.max(48, Math.round(395 * crop_rect[3])),
        trimmed_borders: false,
        extracted_jcard_front: !hasManual && frame,
        optimized_quality: opt,
        quality_score: opt ? 88 : 62,
        actions,
        crop_rect,
      },
    };
  },
  game_art_set_override: (a) => {
    const plat = String(a.platformId || '').trim().toLowerCase();
    const rom = String(a.romName || '').trim();
    const key = mockGameKey(plat, rom);
    const isLocal = !!a.sourcePath || !!a.sourceUrl;
    const kind = (a.libretroKind || 'boxart') as import('./types').GameArtKind;
    const urlLabel = a.sourceUrl ? String(a.sourceUrl).trim() : '';
    const label = urlLabel
      ? (urlLabel.split('/').pop() || stripExt(rom))
      : a.sourcePath
        ? (String(a.sourcePath).split('/').pop() || stripExt(rom))
        : String(a.libretroName || stripExt(rom));
    const saveSidecar = a.saveNextToRom !== undefined && a.saveNextToRom !== null ? Boolean(a.saveNextToRom) : !!urlLabel;
    const res: import('./types').GameArtResult = {
      rom_name: rom,
      platform_id: plat,
      game_key: key,
      data_url: mockGameCoverSvg(label, urlLabel ? 'url image' : isLocal ? 'custom file' : `${kind} override`, isLocal ? '#f4a261' : '#8ecae6'),
      kind,
      source: isLocal ? 'override_local' : 'override_libretro',
      matched_name: label,
      libretro_system: a.libretroSystem ? String(a.libretroSystem) : null,
      has_override: true,
      saved_sidecar_path: saveSidecar ? `/MockLibrary/${plat}/${stripExt(rom)}.png` : null,
    };
    mockGameArtOverrides[key] = res;
    return res;
  },
  game_art_clear_override: (a) => {
    const key = mockGameKey(String(a.platformId || ''), String(a.romName || ''));
    const had = key in mockGameArtOverrides;
    delete mockGameArtOverrides[key];
    return had;
  },
  game_meta_resolve_batch: (a) => {
    const plat = String(a.platformId || '').trim().toLowerCase();
    const roms = (Array.isArray(a.romNames) ? a.romNames : []) as string[];
    const genreFor = (rom: string): string | null => {
      const l = rom.toLowerCase();
      if (l.includes('advance wars')) return 'Strategy';
      if (l.includes('golden sun') || l.includes('mother') || l.includes('chrono trigger') || l.includes('pokemon')) return 'RPG';
      if (l.includes('mario kart')) return 'Racing';
      if (l.includes('zelda')) return 'Adventure';
      if (l.includes('metroid') || l.includes('boktai')) return 'Action';
      if (/bios|\.xyz|bad:/i.test(rom)) return null;
      return 'Action';
    };
    return roms.map((rom) => ({
      rom_name: rom,
      platform_id: plat,
      genre: genreFor(rom),
      developer: null,
      publisher: null,
      release_year: null,
      region: /\(USA\)/i.test(rom) ? 'USA' : /\(Europe\)/i.test(rom) ? 'Europe' : /\(Japan\)/i.test(rom) ? 'Japan' : null,
      matched_name: `${stripExt(rom)} (USA)`,
    }));
  },
  game_details_read: (a) => {
    const plat = String(a.platformId || 'gba').trim().toLowerCase();
    const rom = String(a.romName || '').trim();
    const key = mockGameKey(plat, rom);
    const title = stripExt(rom);
    const l = rom.toLowerCase();
    const genre = l.includes('advance wars') ? 'Strategy' : (l.includes('golden sun') || l.includes('mother') || l.includes('chrono trigger') || l.includes('pokemon')) ? 'RPG' : l.includes('mario kart') ? 'Racing' : l.includes('zelda') ? 'Adventure' : 'Action';
    const developer = l.includes('advance wars') ? 'Intelligent Systems' : l.includes('golden sun') ? 'Camelot' : l.includes('boktai') ? 'Kojima Productions' : l.includes('chrono trigger') ? 'Square' : l.includes('pokemon') ? 'Game Freak' : l.includes('mario kart') ? 'Nintendo EAD' : 'Nintendo R&D1';
    const publisher = l.includes('chrono trigger') ? 'Square' : 'Nintendo';
    const year = l.includes('chrono trigger') ? '1995' : l.includes('boktai') ? '2004' : l.includes('mother 3') ? '2006' : l.includes('mario kart') ? '2005' : l.includes('pokemon') ? '2010' : '2002';
    const ovr = mockGameArtOverrides[key];
    const images: import('./types').GameArtCandidate[] = [];
    if (ovr) {
      images.push({ system: ovr.libretro_system || 'Custom image', kind: ovr.kind, name: ovr.matched_name || title, data_url: ovr.data_url });
    }
    images.push(
      { system: 'Nintendo - Game Boy Advance', kind: 'boxart', name: `${title} (Boxart)`, data_url: mockGameCoverSvg(title, `${plat} · boxart`, '#c1f0ad') },
      { system: 'Nintendo - Game Boy Advance', kind: 'title', name: `${title} (Title)`, data_url: mockGameCoverSvg(title, `${plat} · title`, '#8ecae6') },
      { system: 'Nintendo - Game Boy Advance', kind: 'snap', name: `${title} (Snap)`, data_url: mockGameCoverSvg(title, `${plat} · snap`, '#ffb703') },
    );
    return {
      rom_name: rom,
      platform_id: plat,
      display_title: title,
      meta: {
        rom_name: rom,
        platform_id: plat,
        genre,
        developer,
        publisher,
        release_year: year,
        region: /\(USA\)/i.test(rom) ? 'USA' : 'Japan',
        matched_name: `${title} (USA)`,
      },
      images,
      has_override: !!ovr,
    };
  },
  gamebub_core_files: (a) => ({
    core_id: String(a.coreId),
    pinned_folder: null,
    rom_extensions: ['sfc', 'smc'],
    save_extensions: ['srm', 'ss'],
    roms: [{ rel_path: 'ROMs/Super Metroid.sfc', folder_rel: 'ROMs', name: 'Super Metroid.sfc', stem: 'Super Metroid', ext: 'sfc', bytes: 3 * MB, modified: nowSecs() - 3600 }],
    saves: [{ rel_path: 'ROMs/Super Metroid.srm', folder_rel: 'ROMs', name: 'Super Metroid.srm', game_stem: 'Super Metroid', slot_label: 'Save', kind: 'save', bytes: 32768, modified: nowSecs() - 1800, matched_rom: 'ROMs/Super Metroid.sfc' }],
    unmatched_saves: [],
    total_rom_bytes: 3 * MB,
    total_save_bytes: 32768,
  }),
  gamebub_set_rom_folder: (a) => a.folder ?? null,
  gamebub_plan_add_files: (a) => ({ id: 'mock-gb-add-1', core_id: String(a.coreId), dest_folder: String(a.destFolder || 'ROMs'), items: (a.sources as string[]).map((s) => ({ source: s, dest_rel: `${a.destFolder || 'ROMs'}/${s.split('/').pop()}`, bytes: 2 * MB, replaces_existing: false })), new_files: (a.sources as string[]).length, replaced_files: 0, skipped: [], bytes_to_write: (a.sources as string[]).length * 2 * MB }),
  gamebub_execute_add_files: (a) => ({ written: (a.sources as string[]).length, replaced: 0, bytes_written: (a.sources as string[]).length * 2 * MB, backup_dir: null }),
  gamebub_plan_delete_files: (a) => ({ id: 'mock-gb-del-1', core_id: String(a.coreId), rel_paths: a.relPaths as string[], total_bytes: (a.relPaths as string[]).length * MB }),
  gamebub_execute_delete_files: (a) => ({ removed: (a.relPaths as string[]).length, bytes_removed: (a.relPaths as string[]).length * MB, backup_dir: '/Backups/omega/gamebub-remove' }),
  jotego_rename_drift: () => jtDrift(),
  jotego_rename_plan: () => ({
    token: `jt-plan-${jtState.filter((e) => e.status === 'stock').length}`,
    to_update: jtState.filter((e) => e.status === 'stock').map(jtEntry),
    already_clean: jtState.filter((e) => e.status === 'already_clean').length,
    skipped_customized: jtState.filter((e) => e.status === 'customized').map(jtEntry),
    skipped_unmapped: [],
    caches_to_clear: ['System/platforms_cache.bin'],
    external_manager_detected: null,
    warnings: [],
  }),
  jotego_rename_execute: (a) => {
    if (!a.confirmation || !String(a.confirmation).startsWith('jt-plan-')) throw { code: 'E_CONFIRM', message: 'Plan token mismatch' };
    const todo = jtState.filter((e) => e.status === 'stock');
    jtState = jtState.map((e) => (e.status === 'stock' ? { ...e, name: e.target, maker: e.targetMaker, year: e.targetYear, status: 'already_clean' as const, reason: 'Already has a clean name' } : e));
    jtBackedUp = jtBackedUp || todo.length > 0;
    return { updated: todo.length, skipped: jtState.filter((e) => e.status === 'customized').length, caches_cleared: 1, backup_dir: 'Tau Omega/jotego-names-backup-20261209' };
  },
  jotego_rename_restore: () => {
    if (!jtBackedUp) throw { code: 'E_NO_BACKUP', message: 'No original names to restore on this card.' };
    const restored = jtState.filter((e) => e.status === 'already_clean' && JT_SEED.find((s) => s.slug === e.slug)?.status === 'stock').length;
    jtState = JT_SEED.map((e) => ({ ...e }));
    jtBackedUp = false;
    return { updated: restored, skipped: 0, caches_cleared: 1, backup_dir: 'Tau Omega/jotego-names-backup-20261209' };
  },
  get_prefs: () => ({ ...prefs, default_backup_dir: '~/Library/Application Support/Tau Omega/removed-backups', reports_dir: '~/Library/Application Support/Tau Omega/reports' }),
  set_prefs: (a) => { prefs = { ...a.prefs }; return { ...prefs, default_backup_dir: '~/Library/Application Support/Tau Omega/removed-backups', reports_dir: '~/Library/Application Support/Tau Omega/reports' }; },
  plan_sync: () => ({ id: 'mock-plan-1', new_files: 42, updates: 5, unchanged: 7133, bytes_to_write: 412_000_000, art_sidecars: 3, art_sidecar_previews: [], warnings: [] }),
  compare_media: () => ({ left: '/mock/a', right: '/mock/b', only_left: 2, only_right: 1, different: 1, identical: 10, differences: [{ relative: 'Music/x.mp3', state: 'only_left', left_bytes: 4e6, right_bytes: null }] }),
  cancel_job: (a) => { mockStopped.add(String(a.jobId)); return null; },
  set_manual_player: () => null,
  record_recent_card: () => null,
  set_reports_dir: () => null,
  host_kv_get: (a) => {
    const key = `tau.mock.hostkv.${a.namespace}.${a.key}`;
    try { return localStorage.getItem(key); } catch { return null; }
  },
  host_kv_set: (a) => {
    const key = `tau.mock.hostkv.${a.namespace}.${a.key}`;
    try { localStorage.setItem(key, String(a.valueJson)); } catch { /* mock */ }
    return null;
  },
  host_kv_list: (a) => {
    const prefix = `tau.mock.hostkv.${a.namespace}.`;
    const out: Record<string, string> = {};
    try {
      for (let i = 0; i < localStorage.length; i++) {
        const k = localStorage.key(i);
        if (k && k.startsWith(prefix)) {
          const val = localStorage.getItem(k);
          if (val !== null) out[k.slice(prefix.length)] = val;
        }
      }
    } catch { /* mock */ }
    return out;
  },
  host_kv_import_batch: (a) => {
    let added = 0;
    const entries = (a.entries ?? {}) as Record<string, string>;
    for (const [k, v] of Object.entries(entries)) {
      const mk = `tau.mock.hostkv.${a.namespace}.${k}`;
      try {
        if (localStorage.getItem(mk) === null) {
          localStorage.setItem(mk, v);
          added += 1;
        }
      } catch { /* mock */ }
    }
    return added;
  },
  host_secret_has: () => false,
  host_secret_set: () => null,
  host_secret_delete: () => null,
  activity_list: () => ([
    {
      id: 'act-verified-sync',
      kind: 'library_sync',
      title: 'Music library sync · Pock',
      detail: '42 new tracks · 3 cover sidecars · index rebuilt',
      target_device: 'analogue_pocket',
      card_label: 'Pock',
      stage: 'safe_to_eject',
      status: 'completed',
      created_at_unix: nowSecs() - 1800,
      updated_at_unix: nowSecs() - 1720,
      completed_at_unix: nowSecs() - 1720,
      error_code: null,
      error_message: null,
      evidence: {
        plan_token: 'plan-tok-90a1',
        backup_path: '~/Library/Application Support/Tau Omega/backups/2026-12-01',
        journal_path: '~/Library/Application Support/Tau Omega/reports/sync-90a1.json',
        bytes_written: 412000000,
        verified_files: 42,
        flushed_at_unix: nowSecs() - 1730,
        verified_at_unix: nowSecs() - 1725,
        ejected_at_unix: nowSecs() - 1720,
        host_verified_only: false,
      },
    },
    {
      id: 'act-needs-recovery',
      kind: 'core_update',
      title: 'Core update interrupted · CARDWRITE',
      detail: 'Card was unplugged before readback check finished',
      target_device: 'analogue_pocket',
      card_label: 'CARDWRITE',
      stage: 'needs_recovery',
      status: 'needs_recovery',
      created_at_unix: nowSecs() - 5400,
      updated_at_unix: nowSecs() - 5380,
      completed_at_unix: null,
      error_code: 19,
      error_message: 'Card disconnected during commit. Pre-write backup snapshot is intact.',
      evidence: {
        plan_token: 'plan-tok-44c2',
        backup_path: '~/Library/Application Support/Tau Omega/backups/core-44c2',
        journal_path: '~/Library/Application Support/Tau Omega/reports/core-44c2.json',
        bytes_written: 107197,
        verified_files: 0,
        flushed_at_unix: null,
        verified_at_unix: null,
        ejected_at_unix: null,
        host_verified_only: true,
      },
    },
  ]),
  activity_record: () => null,
  activity_advance_stage: () => null,
  core_plugins_list: () => corePlugins,
  plugin_library_refresh: (a) => mockSpectrumLibrary(a.card ? String(a.card) : '', (a.providers as string[]) ?? []),
  plugin_game_covers: (a) => (a.gameIds as string[]).includes('g2')
    ? [{ game_id: 'g2', data_url: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC', source: a.card ? 'card' : 'screen' }]
    : [],
  plugin_metadata_lookup: () => {
    const offline = (window as unknown as { __spectrum?: string }).__spectrum === 'offline';
    if (!offline) mockLooked = true;
    return offline ? { asked: 0, found: 0, remaining: 2, problem: 'Could not reach the service. Are you offline?' } : { asked: 2, found: 1, remaining: 0, problem: null };
  },
  plugin_set_preferred: (a) => { mockSpectrumChoice = a.sha256 ? { gameId: String(a.gameId), sha256: String(a.sha256) } : null; },
  plugin_known_controls: (a) => (a.title === 'Atic Atac' ? JSON.stringify(makePresetControls('qaop_space')) : null),
  plugin_set_controls: (a) => {
    const id = String(a.gameId);
    if (a.controlsJson) mockSpectrumControls[id] = String(a.controlsJson);
    else delete mockSpectrumControls[id];
  },
  plugin_publish_plan: (a) => mockSpectrumPlan(a.options as import('./generated').PublishOptions),
  plugin_publish_execute: (a) => {
    const w = window as unknown as { __spectrumStale?: boolean; __spectrumSent?: unknown };
    if (w.__spectrumStale) { w.__spectrumStale = false; throw { code: 35, message: 'The card or your files changed after this was reviewed. Review it again.' }; }
    w.__spectrumSent = a;
    return { files_copied: 2, bytes_written: 99000, backup_dir: '/backups/spectrumdeck/abc' };
  },
  plugin_card_only_games: () => mockSpectrumCardOnlyCatalog.filter((cg) => !mockSpectrumPulledIds.has(cg.game_id)),
  plugin_pull_from_card_plan: (a) => {
    const sourceId = String(a.sourceId ?? mockLibrarySources[0]?.id ?? 'vault');
    const src = mockLibrarySources.find((s) => s.id === sourceId) ?? { id: sourceId, name: 'Mock Library' };
    const shas = new Set(Array.isArray(a.releaseSha256s) ? a.releaseSha256s.map(String) : []);
    const files: import('./generated').PullFromCardFile[] = [];
    const gameSet = new Set<string>();
    let bytes = 0;
    for (const g of mockSpectrumCardOnlyCatalog) {
      if (mockSpectrumPulledIds.has(g.game_id)) continue;
      for (const r of g.releases) {
        if (!shas.has(r.sha256)) continue;
        gameSet.add(g.game_id);
        bytes += r.bytes;
        files.push({
          sha256: r.sha256,
          game_id: g.game_id,
          game_title: g.title,
          label: r.label,
          card_rel_path: r.card_rel_path,
          dest_rel_path: `ZX Spectrum/${r.file_name}`,
          bytes: r.bytes,
          status: 'copy',
        });
      }
    }
    return {
      plan_id: `pull-plan-${files.map((f) => f.sha256).join(',')}`,
      source_id: src.id,
      source_name: src.name,
      dest_folder: 'ZX Spectrum',
      files,
      games_count: gameSet.size,
      files_to_copy: files.length,
      already_in_library: 0,
      missing_on_card: 0,
      bytes_to_copy: bytes,
      blockers: files.length ? [] : ['Select at least one game or file to copy.'],
      notes: [],
    } satisfies import('./generated').PullFromCardPlan;
  },
  plugin_pull_from_card_execute: (a) => {
    const shas = new Set(Array.isArray(a.releaseSha256s) ? a.releaseSha256s.map(String) : []);
    let games = 0;
    let files = 0;
    let bytes = 0;
    let controls = 0;
    for (const g of mockSpectrumCardOnlyCatalog) {
      const matched = g.releases.filter((r) => shas.has(r.sha256));
      if (matched.length > 0) {
        mockSpectrumPulledIds.add(g.game_id);
        games++;
        files += matched.length;
        bytes += matched.reduce((n, r) => n + r.bytes, 0);
        if (g.has_controls) controls++;
      }
    }
    return { games_imported: games, files_copied: files, already_present: 0, bytes_written: bytes, controls_imported: controls } satisfies import('./generated').PullFromCardReport;
  },
  library_sources_list: () => mockLibrarySources,
  library_sources_upsert: (a) => {
    const src = a.source as import('./generated').LibrarySourceConfig;
    const idx = mockLibrarySources.findIndex((s) => s.id === src.id);
    if (idx >= 0) mockLibrarySources[idx] = src;
    else mockLibrarySources = [...mockLibrarySources, src];
    return null;
  },
  library_sources_delete: (a) => {
    const id = String(a.id);
    mockLibrarySources = mockLibrarySources.filter((s) => s.id !== id);
    mockVaultItems = mockVaultItems.filter((it) => it.source_id !== id);
    return null;
  },
  vault_scan_pause: async (a) => {
    const st = mockVaultScans.get(String(a.scanId || ''));
    if (!st) return false;
    st.paused = true;
    st.lastSnap = { ...st.lastSnap, paused: true };
    await emit('tau://vault-scan-progress', st.lastSnap);
    return true;
  },
  vault_scan_resume: async (a) => {
    const st = mockVaultScans.get(String(a.scanId || ''));
    if (!st) return false;
    st.paused = false;
    st.lastSnap = { ...st.lastSnap, paused: false };
    await emit('tau://vault-scan-progress', st.lastSnap);
    return true;
  },
  vault_scan_cancel: async (a) => {
    const st = mockVaultScans.get(String(a.scanId || ''));
    if (!st) return false;
    st.cancelled = true;
    st.paused = false;
    st.lastSnap = { ...st.lastSnap, paused: false, phase: 'cancelled', eta_seconds: null };
    await emit('tau://vault-scan-progress', st.lastSnap);
    return true;
  },
  vault_scan_source: async (a) => {
    const id = String(a.sourceId);
    // ?shrunk=1: the folder looks almost empty, as when its drive is not connected.
    if (!a.acceptFewer && typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('shrunk')) {
      const name = mockLibrarySources.find((s) => s.id === id)?.name ?? id;
      throw { code: 57, message: `${name} had 1,240 games, and now shows 0. Is the drive connected? Your list was not changed.` };
    }
    const compute = !!a.computeHashes;
    const scanId = String(a.scanId || `mock-vscan-${nowSecs()}`);
    const src = mockLibrarySources.find((s) => s.id === id);
    const delayMs = typeof window !== 'undefined' && new URLSearchParams(window.location.search).get('scanDelayMs')
      ? Math.max(20, Number(new URLSearchParams(window.location.search).get('scanDelayMs')))
      : 90;

    const initialSnap: import('./types').VaultScanProgress = {
      scan_id: scanId,
      source_id: id,
      source_name: src?.name ?? id,
      location: src?.location ?? '~/ROMs',
      phase: 'discovering',
      paused: false,
      compute_hashes: compute,
      dirs_scanned: 1,
      files_seen: 0,
      roms_found: 0,
      top_dirs_done: 0,
      top_dirs_total: 4,
      items_done: 0,
      items_total: 0,
      bytes_done: 0,
      bytes_total: 0,
      elapsed_ms: 0,
      eta_seconds: null,
      current_path: src?.location ?? '~/ROMs',
    };
    const ctrl = { paused: false, cancelled: false, lastSnap: initialSnap };
    mockVaultScans.set(scanId, ctrl);
    const waitWhilePaused = async () => {
      while (ctrl.paused && !ctrl.cancelled) {
        await new Promise((r) => setTimeout(r, 40));
      }
      if (ctrl.cancelled) throw { code: 44, message: 'Scan cancelled.' };
    };

    try {
      const dirs = ['gba', 'snes', 'nds', 'gb'];
      for (let i = 0; i < dirs.length; i++) {
        await waitWhilePaused();
        ctrl.lastSnap = {
          ...ctrl.lastSnap,
          phase: 'discovering',
          dirs_scanned: i + 2,
          files_seen: (i + 1) * 3,
          roms_found: i + 1,
          top_dirs_done: i + 1,
          top_dirs_total: dirs.length,
          bytes_total: (i + 1) * 8_388_608,
          elapsed_ms: (i + 1) * delayMs,
          eta_seconds: Math.max(0, Math.round(((dirs.length - (i + 1)) * delayMs) / 1000)),
          current_path: `${dirs[i]}/scanning_${i + 1}.rom`,
        };
        await emit('tau://vault-scan-progress', ctrl.lastSnap);
        await new Promise((r) => setTimeout(r, delayMs));
      }

      if (compute) {
        for (let i = 1; i <= 4; i++) {
          await waitWhilePaused();
          ctrl.lastSnap = {
            ...ctrl.lastSnap,
            phase: 'hashing',
            items_done: i,
            items_total: 4,
            bytes_done: i * 8_388_608,
            bytes_total: 33_554_432,
            elapsed_ms: (dirs.length + i) * delayMs,
            eta_seconds: Math.max(0, Math.round(((4 - i) * delayMs) / 1000)),
            current_path: SEED_VAULT_ITEMS[i - 1]?.rel_path ?? `item_${i}.rom`,
          };
          await emit('tau://vault-scan-progress', ctrl.lastSnap);
          await new Promise((r) => setTimeout(r, delayMs));
        }
      }

      await waitWhilePaused();
      ctrl.lastSnap = {
        ...ctrl.lastSnap,
        phase: 'saving',
        elapsed_ms: (dirs.length + (compute ? 5 : 1)) * delayMs,
        eta_seconds: 0,
        current_path: 'Writing local library index…',
      };
      await emit('tau://vault-scan-progress', ctrl.lastSnap);

      let existingForSource = mockVaultItems.filter((it) => it.source_id === id);
      if (existingForSource.length === 0) {
        existingForSource = SEED_VAULT_ITEMS.map((it) => ({ ...it, source_id: id }));
        mockVaultItems = [...mockVaultItems, ...existingForSource];
      }
      if (compute) {
        mockVaultItems = mockVaultItems.map((it) =>
          it.source_id === id
            ? {
                ...it,
                hash_method: it.platform_id === 'snes' ? 'headerless_smc' : 'raw',
                raw_crc32: it.raw_crc32 ?? 'a1b2c3d4',
                raw_sha256: it.raw_sha256 ?? 'f'.repeat(64),
                normalized_crc32: it.normalized_crc32 ?? 'a1b2c3d4',
                normalized_sha256: it.normalized_sha256 ?? 'f'.repeat(64),
                dat_verified: true,
              }
            : it,
        );
      }

      ctrl.lastSnap = { ...ctrl.lastSnap, phase: 'done', current_path: '' };
      await emit('tau://vault-scan-progress', ctrl.lastSnap);
      // ?moved=1: files that were moved outside Omega are recognised.
      const moved = new URLSearchParams(window.location.search).get('moved')
        ? [
            { from: 'gba/Metroid Fusion (USA).gba', to: 'Game Boy Advance/Metroid Fusion (USA).gba' },
            { from: 'loose/tape.bin', to: 'msx/tape.bin' },
          ]
        : [];
      return { items: mockVaultItems.filter((it) => it.source_id === id), moved };
    } finally {
      mockVaultScans.delete(scanId);
    }
  },
  vault_list_items: (a) => {
    const plat = a.platformId ? String(a.platformId) : null;
    const q = a.query ? String(a.query).trim().toLowerCase() : '';
    return mockVaultItems.filter(
      (it) =>
        (!plat || it.platform_id === plat) &&
        (!q ||
          it.title.toLowerCase().includes(q) ||
          it.rel_path.toLowerCase().includes(q) ||
          (it.canonical_title ?? '').toLowerCase().includes(q)),
    );
  },
  vault_identify_file: (a) => {
    const p = String(a.path || '');
    const isSnes = /\.sfc$|\.smc$/i.test(p);
    return {
      identity: {
        platform_id: a.platformId ? String(a.platformId) : isSnes ? 'snes' : 'gba',
        hash_method: isSnes ? 'headerless_smc' : 'raw',
        bytes: 8_388_608,
        raw_crc32: 'deadbeef',
        raw_sha256: '1a2b3c4d'.repeat(8),
        normalized_crc32: 'cafe1234',
        normalized_sha256: '9f8e7d6c'.repeat(8),
        header_bytes_stripped: isSnes ? 512 : 0,
      },
      dat_match: {
        canonical_title: (p.split('/').pop() ?? 'Game').replace(/\.[^.]+$/, ''),
        rom_name: p.split('/').pop() ?? 'Game.gba',
        crc32: 'cafe1234',
        sha256: '9f8e7d6c'.repeat(8),
        region: 'USA',
        verified: true,
      },
    };
  },
  vault_preview_patch: (a) => {
    const base = String(a.baseRomPath || 'Game.gba');
    const patch = String(a.patchPath || 'Patch.bps');
    const baseName = base.split('/').pop() ?? 'Game.gba';
    const patchName = patch.split('/').pop() ?? 'Patch.bps';
    const ext = baseName.includes('.') ? baseName.split('.').pop() : 'gba';
    const patchStem = patchName.replace(/\.[^.]+$/, '') || 'patched';
    const fmt = /\.ips32$/i.test(patchName)
      ? 'ips32'
      : /\.ips$/i.test(patchName)
        ? 'ips'
        : /\.ups$/i.test(patchName)
          ? 'ups'
          : /\.(?:xdelta3?|vcdiff|delta)$/i.test(patchName)
            ? 'xdelta'
            : /\.ppf$/i.test(patchName)
              ? 'ppf'
              : /\.rup$/i.test(patchName)
                ? 'rup'
                : 'bps';
    const reqMode = (a.headerMode as import('./generated').HeaderMode) ?? 'auto';
    const isSmc = /\.(?:smc|sfc)$/i.test(baseName);
    const appliedMode: import('./generated').HeaderMode =
      reqMode === 'auto' ? (isSmc ? 'strip_smc512' : 'none') : reqMode;
    return {
      format: fmt,
      supported: true,
      base_bytes: 8_388_608,
      base_crc32: 'cafe1234',
      base_sha256: '9f8e7d6c'.repeat(8),
      patch_bytes: 65_536,
      expected_output_bytes: 8_388_608,
      suggested_output_name: `${patchStem}.${ext}`,
      warning: null,
      base_has_smc_header: isSmc,
      applied_header_mode: appliedMode,
      header_note:
        appliedMode === 'strip_smc512'
          ? 'Auto-detected 512-byte SNES SMC copier header — stripping header to match patch.'
          : null,
      can_undo: fmt === 'ppf',
    };
  },
  vault_preview_patch_chain: (a) => {
    const base = String(a.baseRomPath || 'Game.gba');
    const baseName = base.split('/').pop() ?? 'Game.gba';
    const ext = baseName.includes('.') ? baseName.split('.').pop() : 'gba';
    const paths = (a.patchPaths as string[]) ?? [];
    const modes = (a.headerModes as import('./generated').HeaderMode[] | null) ?? [];
    const steps: import('./generated').PatchChainStepPreview[] = paths.map((p, idx) => {
      const pname = String(p).split('/').pop() ?? `patch_${idx + 1}.bps`;
      return {
        patch_name: pname,
        format: /\.ips$/i.test(pname) ? 'ips' : 'bps',
        supported: true,
        applied_header_mode: modes[idx] ?? 'none',
        header_note: null,
        expected_output_bytes: 8_388_608,
        warning: null,
        can_undo: /\.ppf$/i.test(pname),
      };
    });
    const lastStem = (paths[paths.length - 1]?.split('/').pop() ?? 'patched').replace(/\.[^.]+$/, '');
    return {
      steps,
      all_supported: steps.length > 0,
      base_bytes: 8_388_608,
      base_crc32: 'cafe1234',
      base_sha256: '9f8e7d6c'.repeat(8),
      base_has_smc_header: /\.(?:smc|sfc)$/i.test(baseName),
      expected_output_bytes: steps.length > 0 ? 8_388_608 : null,
      suggested_output_name: `${lastStem}.${ext}`,
      warning: steps.length > 0 ? null : 'Add at least one patch file to preview.',
    };
  },
  vault_apply_patch: (a) => {
    const base = String(a.baseRomPath || 'Game.gba');
    const patch = String(a.patchPath || 'Patch.bps');
    const patchName = patch.split('/').pop() ?? 'Patch.bps';
    const outName = String(a.outputName || patchName.replace(/\.[^.]+$/, '') + '.gba');
    const dir = String(a.outputDir || base.split('/').slice(0, -1).join('/'));
    const fmt = /\.ips$/i.test(patchName) ? 'ips' : /\.ups$/i.test(patchName) ? 'ups' : 'bps';
    const rec: import('./generated').DerivationRecipe = {
      id: `drv-${mockDerivations.length + 1}`,
      base_rel: base,
      base_sha256: '9f8e7d6c'.repeat(8),
      patch_name: patchName,
      patch_format: fmt,
      output_rel: dir ? `${dir}/${outName}` : outName,
      output_sha256: 'abcd5678'.repeat(8),
      output_crc32: '55aa77cc',
      output_bytes: 8_388_608,
      created_at_unix: nowSecs(),
    };
    mockDerivations = [rec, ...mockDerivations];
    return rec;
  },
  vault_apply_patch_chain: (a) => {
    const base = String(a.baseRomPath || 'Game.gba');
    const paths = (a.patchPaths as string[]) ?? [];
    const names = paths.map((p) => String(p).split('/').pop() ?? 'patch.bps');
    const lastName = names[names.length - 1] ?? 'patched.bps';
    const outName = String(a.outputName || lastName.replace(/\.[^.]+$/, '') + '.gba');
    const dir = String(a.outputDir || base.split('/').slice(0, -1).join('/'));
    const rec: import('./generated').DerivationRecipe = {
      id: `drv-${mockDerivations.length + 1}`,
      base_rel: base,
      base_sha256: '9f8e7d6c'.repeat(8),
      patch_name: names.join(' -> '),
      patch_format: 'bps',
      output_rel: dir ? `${dir}/${outName}` : outName,
      output_sha256: 'abcd5678'.repeat(8),
      output_crc32: '55aa77cc',
      output_bytes: 8_388_608,
      created_at_unix: nowSecs(),
    };
    mockDerivations = [rec, ...mockDerivations];
    return rec;
  },
  vault_list_derivations: () => mockDerivations,
  vault_plan_bound_move: (a) => ({
    from_rel: String(a.fromRel),
    to_rel: String(a.toRel),
    blocked: false,
    block_reason: null,
    actions: [
      {
        kind: 'save_data',
        resolution: 're_key',
        from_rel: String(a.fromRel).replace(/\.[^.]+$/, '.sav'),
        to_rel: String(a.toRel).replace(/\.[^.]+$/, '.sav'),
        note: 'Re-key battery save atomically with ROM.',
      },
    ],
  }),
  vault_rename_file: (a) => {
    const sid = String(a.sourceId);
    const oldRel = String(a.relPath);
    const newName = String(a.newFilename).trim();
    const parts = oldRel.split('/');
    parts[parts.length - 1] = newName;
    const newRel = parts.join('/');
    const newTitle = newName.replace(/\.[^.]+$/, '') || newName;
    let found: import('./generated').VaultItemRecord | undefined;
    mockVaultItems = mockVaultItems.map((it) => {
      if (it.source_id === sid && it.rel_path === oldRel) {
        found = { ...it, rel_path: newRel, title: newTitle, updated_at_unix: nowSecs() };
        return found;
      }
      if (it.source_id === sid && it.parent_rel_path === oldRel) {
        return { ...it, parent_rel_path: newRel };
      }
      return it;
    });
    if (!found) throw new Error(`Vault item not found: ${oldRel}`);
    return found;
  },
  vault_move_to_platform: (a) => {
    const sid = String(a.sourceId);
    const rels = Array.isArray(a.relPaths) ? a.relPaths.map(String) : [];
    const plat = String(a.targetPlatformId).toLowerCase();
    const moveOnDisk = a.moveOnDisk !== false;
    const out: import('./generated').VaultItemRecord[] = [];
    mockVaultItems = mockVaultItems.map((it) => {
      if (it.source_id !== sid || !rels.includes(it.rel_path)) return it;
      const fname = it.rel_path.split('/').pop() ?? it.rel_path;
      const nextRel = moveOnDisk ? `${plat}/${fname}` : it.rel_path;
      const upd = { ...it, rel_path: nextRel, platform_id: plat, is_recognized: true, updated_at_unix: nowSecs() };
      out.push(upd);
      return upd;
    });
    return out;
  },
  vault_suggest_systems: (a) => {
    const mine = mockVaultItems.filter((it) => it.source_id === String(a.sourceId));
    const folders = new Map<string, import('./generated').VaultItemRecord[]>();
    for (const it of mine) {
      const i = it.rel_path.lastIndexOf('/');
      if (i > 0) folders.set(it.rel_path.slice(0, i + 1), [...(folders.get(it.rel_path.slice(0, i + 1)) ?? []), it]);
    }
    return [...folders].flatMap(([path, list]) => {
      const filed = list.filter((it) => it.platform_id);
      const unfiled = list.filter((it) => !it.platform_id);
      const best = filed.length >= 2 && filed.every((it) => it.platform_id === filed[0].platform_id) ? filed[0].platform_id : null;
      return best && unfiled.length ? [{ path, platform_id: best, files: unfiled.length, of: filed.length, agree: filed.length }] : [];
    });
  },
  vault_set_system: (a) => {
    const sid = String(a.sourceId);
    const path = String(a.path);
    const plat = a.platformId ? String(a.platformId).toLowerCase() : null;
    if (plat && mockUnlisted.some((f) => f.rel_path === path)) {
      mockUnlisted = mockUnlisted.filter((f) => f.rel_path !== path);
      const title = path.split('/').pop()!.replace(/\.[^.]+$/, '');
      mockVaultItems = [...mockVaultItems, { ...SEED_VAULT_ITEMS[2], source_id: sid, rel_path: path, title, canonical_title: null, internal_title: null }];
    }
    const out: import('./generated').VaultItemRecord[] = [];
    mockVaultItems = mockVaultItems.map((it) => {
      const covered = path === '' || it.rel_path === path || (path.endsWith('/') && it.rel_path.startsWith(path));
      if (it.source_id !== sid || !covered) return it;
      const upd = { ...it, platform_id: plat, is_recognized: !!plat, updated_at_unix: nowSecs() };
      out.push(upd);
      return upd;
    });
    return out;
  },
  vault_import_files: (a) => {
    const sid = String(a.sourceId);
    const paths = Array.isArray(a.sourcePaths) ? a.sourcePaths.map(String) : [];
    const targetPlat = a.targetPlatformId ? String(a.targetPlatformId).toLowerCase() : null;
    const added: import('./generated').VaultItemRecord[] = [];
    for (const p of paths) {
      const fname = p.split(/[/\\]/).pop() ?? p;
      const ext = fname.includes('.') ? fname.split('.').pop()!.toLowerCase() : '';
      const guessed = targetPlat ?? (['gba', 'gb', 'gbc', 'nds', 'snes', 'sfc', 'nes'].includes(ext) ? (ext === 'sfc' ? 'snes' : ext) : null);
      const folder = guessed ?? 'unrecognized';
      const rec: import('./generated').VaultItemRecord = {
        source_id: sid,
        rel_path: `${folder}/${fname}`,
        platform_id: guessed,
        title: fname.replace(/\.[^.]+$/, '') || fname,
        canonical_title: null,
        region: null,
        bytes: 524_288,
        hash_method: null,
        raw_crc32: null,
        raw_sha256: null,
        normalized_crc32: null,
        normalized_sha256: null,
        dat_verified: false,
        updated_at_unix: nowSecs(),
        internal_id: guessed === 'nds' ? 'AMCE' : guessed === 'gba' ? 'AGB-AGSE' : null,
        internal_title: fname.replace(/\.[^.]+$/, '').toUpperCase().slice(0, 12),
        parent_rel_path: null,
        mod_label: null,
        is_recognized: guessed !== null,
        system_file: false,
      };
      mockVaultItems = [...mockVaultItems.filter((x) => !(x.source_id === sid && x.rel_path === rec.rel_path)), rec];
      added.push(rec);
    }
    return added;
  },
  vault_card_missing_roms: (a) => {
    const plat = String(a.platformId ?? '').toLowerCase();
    const entries = Array.isArray(a.entries) ? (a.entries as import('./generated').CardMissingRom[]) : [];
    const known = new Set(
      mockVaultItems
        .filter((it) => !plat || (it.platform_id ?? '').toLowerCase() === plat)
        .map((it) => (it.rel_path.split('/').pop() ?? it.rel_path).toLowerCase()),
    );
    return entries.filter((e) => !known.has(e.name.toLowerCase()));
  },
  vault_pull_from_card_plan: (a) => {
    const sourceId = String(a.sourceId ?? mockLibrarySources[0]?.id ?? 'vault');
    const src = mockLibrarySources.find((s) => s.id === sourceId) ?? { id: sourceId, name: 'Mock Library' };
    const plat = String(a.platformId ?? 'rom').toLowerCase() || 'rom';
    const rels: string[] = Array.isArray(a.cardRelPaths) ? a.cardRelPaths.map(String) : [];
    const files: import('./generated').PullFromCardFile[] = rels.map((rel) => {
      const name = rel.split('/').pop() ?? rel;
      const ext = name.includes('.') ? name.split('.').pop()!.toUpperCase() : 'ROM';
      return {
        sha256: `sha-${name}`,
        game_id: rel,
        game_title: name.replace(/\.[^.]+$/, ''),
        label: ext,
        card_rel_path: rel,
        dest_rel_path: `${plat}/${name}`,
        bytes: 524_288,
        status: 'copy',
      };
    });
    return {
      plan_id: `vault-pull-${files.map((f) => f.card_rel_path).join(',')}`,
      source_id: src.id,
      source_name: src.name,
      dest_folder: plat,
      files,
      games_count: files.length,
      files_to_copy: files.length,
      already_in_library: 0,
      missing_on_card: 0,
      bytes_to_copy: files.reduce((n, f) => n + f.bytes, 0),
      blockers: files.length ? [] : ['Select at least one ROM to copy.'],
      notes: [],
    } satisfies import('./generated').PullFromCardPlan;
  },
  vault_pull_from_card_execute: (a) => {
    const sourceId = String(a.sourceId ?? mockLibrarySources[0]?.id ?? 'vault');
    const plat = String(a.platformId ?? 'rom').toLowerCase() || 'rom';
    const rels: string[] = Array.isArray(a.cardRelPaths) ? a.cardRelPaths.map(String) : [];
    for (const rel of rels) {
      const fname = rel.split('/').pop() ?? rel;
      handlers.vault_import_files({ sourceId, sourcePaths: [fname], targetPlatformId: plat });
    }
    return { games_imported: rels.length, files_copied: rels.length, already_present: 0, bytes_written: rels.length * 524_288, controls_imported: 0 } satisfies import('./generated').PullFromCardReport;
  },
  import_past: () => mockPast,
  vault_disc_sets: () => (queryDiscs() ? MOCK_DISCS : []),
  core_needed_files: () => [
    { filename: 'gba_bios.bin', folder_rel: 'Assets/gba/common', platform: 'gba', platform_name: 'Game Boy Advance', slot: 'BIOS', cores: ['Spiritualized.GBA', 'mincer_ray.GBA'], core_specific: false, required: true, size_exact: 16384, state: mockBios ? 'present' : 'missing' },
    { filename: 'kick13.rom', folder_rel: 'Assets/amiga/common', platform: 'amiga', platform_name: 'Amiga', slot: 'Kickstart', cores: ['Mazamars312.Amiga'], core_specific: false, required: true, size_exact: 262144, state: 'present' },
  ] satisfies import('./types').NeededFile[],
  vault_unlisted: () => (mockUnlisted.length ? [{ source_id: 'local-default', total: mockUnlisted.length, files: mockUnlisted }] : []),
  vault_bring_back: (a) => {
    mockUnlisted = mockUnlisted.filter((f) => f.rel_path !== String(a.relPath));
    return null;
  },
  import_scan: (a) => {
    const paths = Array.isArray(a.paths) ? a.paths.map(String) : [];
    return { session: String(a.session), found: mockFound(paths) };
  },
  import_cancel: () => null,
  import_database_plan: () => {
    const plan = handlers.game_database_plan({ sourceId: '' }) as object;
    return { ...plan, files: mockFoundFiles.filter((f) => f.group === 'likely' || f.group === 'needs_you').length };
  },
  import_database_check: () => {
    if (!mockEnricherConfig.use_game_databases) throw new Error('Turn on game databases first.');
    const hit = mockFoundFiles.find((f) => f.group === 'needs_you');
    if (!hit) return { report: { matches: [], checked: 0, matched: 0, refiled: 0, unsure: 0, downloaded: 0, failed: [] }, found: mockFoundFiles };
    mockFoundFiles = mockFoundFiles.map((f) => (f.id === hit.id ? { ...f, group: 'certain', why: 'database', system: 'snes', detail: 'One (World)' } : f));
    const matches = [{ rel_path: hit.rel, title: 'One (World)', platform_id: 'snes', set: 'No-Intro' }];
    return { report: { matches, checked: 3, matched: 1, refiled: 1, unsure: 0, downloaded: 1, failed: [] }, found: mockFoundFiles };
  },
  import_plan: (a) => mockImportPlan(a),
  import_execute: (a) => {
    const plan = mockImportPlan(a);
    if (String(a.token) !== plan.token) throw { code: 'E_PLAN', message: 'The files changed since the plan was made.' };
    const report = { job: 'mock-import-1', copied: 0, moved: 0, linked: 0, already: 0, failed: [] as string[], sources: [] as string[] };
    const wanted = a.destination as import('./generated').Destination | null;
    let library = wanted?.kind === 'library' ? wanted.value : '';
    if (wanted?.kind === 'new_folder') {
      library = `local-import-${mockLibrarySources.length + 1}`;
      mockLibrarySources = [...mockLibrarySources, { ...mockLibrarySources[0], id: library, kind: 'local_vault', name: wanted.value.split('/').pop() ?? 'Library', location: wanted.value, enabled: true }];
    }
    mockImported = [];
    for (const s of plan.steps) {
      if (s.handling === 'link') report.linked++;
      else if (s.handling === 'move') report.moved++;
      else report.copied++;
      const sid = s.handling === 'link' ? 'local-default' : library;
      if (!report.sources.includes(sid)) report.sources.push(sid);
      const [rec] = handlers.vault_import_files({ sourceId: sid, sourcePaths: [s.from], targetPlatformId: s.system }) as import('./generated').VaultItemRecord[];
      mockImported.push({ source: sid, rel: rec.rel_path });
    }
    mockPast = [{ job: report.job, created_at: nowSecs(), copied: report.copied, moved: report.moved, linked: report.linked, libraries: ['My games'], remaining: mockImported.length }, ...mockPast];
    return report;
  },
  import_undo: (a) => {
    const old = mockPast.find((p) => p.job === a.job);
    mockPast = mockPast.map((p) => (p === old ? { ...p, remaining: p.job === 'mock-import-old' ? 1 : 0 } : p));
    if (old?.job === 'mock-import-old') return { removed: 2, restored: 0, unlinked: 0, left: ['snes/Chrono Trigger (USA).sfc: the original is gone or changed, so this copy stays'] };
    const removed = mockImported.length;
    mockVaultItems = mockVaultItems.filter((x) => !mockImported.some((m) => m.source === x.source_id && m.rel === x.rel_path));
    mockImported = [];
    return { removed, restored: 0, unlinked: 0, left: [] };
  },
  vault_link_mod: (a) => {
    const sid = String(a.sourceId);
    const modRel = String(a.modRelPath);
    const parentRel = String(a.parentRelPath);
    const label = a.modLabel ? String(a.modLabel) : null;
    let found: import('./generated').VaultItemRecord | undefined;
    mockVaultItems = mockVaultItems.map((it) => {
      if (it.source_id === sid && it.rel_path === modRel) {
        found = { ...it, parent_rel_path: parentRel, mod_label: label, updated_at_unix: nowSecs() };
        return found;
      }
      return it;
    });
    if (!found) throw new Error(`Mod item not found: ${modRel}`);
    return found;
  },
  vault_unlink_mod: (a) => {
    const sid = String(a.sourceId);
    const modRel = String(a.modRelPath);
    let found: import('./generated').VaultItemRecord | undefined;
    mockVaultItems = mockVaultItems.map((it) => {
      if (it.source_id === sid && it.rel_path === modRel) {
        found = { ...it, parent_rel_path: null, mod_label: null, updated_at_unix: nowSecs() };
        return found;
      }
      return it;
    });
    if (!found) throw new Error(`Mod item not found: ${modRel}`);
    return found;
  },
  vault_identify_internal: (a) => {
    const sid = String(a.sourceId);
    const rel = String(a.relPath);
    let found: import('./generated').VaultItemRecord | undefined;
    mockVaultItems = mockVaultItems.map((it) => {
      if (it.source_id === sid && it.rel_path === rel) {
        const plat = it.platform_id || 'gba';
        const iid = plat === 'nds' ? 'IPKE' : plat === 'gba' ? 'AGB-AGSE' : 'DMG-ABCD';
        const ititle = it.title.toUpperCase().slice(0, 12);
        found = { ...it, platform_id: plat, internal_id: iid, internal_title: ititle, is_recognized: true, updated_at_unix: nowSecs() };
        return found;
      }
      return it;
    });
    if (!found) throw new Error(`Vault item not found: ${rel}`);
    return {
      item: found,
      header: {
        platform_id: found.platform_id,
        internal_id: found.internal_id ?? null,
        internal_title: found.internal_title ?? null,
        maker_code: '01',
        region_hint: 'USA',
        format_note: 'Mock ROM Header',
      },
      hasheous_title: mockEnricherConfig.lookup_hasheous ? (found.canonical_title ?? found.title) : null,
    };
  },
  vault_plan_reorganize: (a) => {
    const sid = String(a.sourceId);
    const plat = a.platformId ? String(a.platformId) : null;
    const moves: { old_rel_path: string; new_rel_path: string; platform_id: string | null; reason: string }[] = [];
    for (const it of mockVaultItems) {
      if (it.source_id !== sid) continue;
      if (plat && it.platform_id !== plat) continue;
      if (!it.platform_id) continue;
      const fname = it.rel_path.split('/').pop() ?? it.rel_path;
      const target = it.parent_rel_path ? `${it.platform_id}/mods/${fname}` : `${it.platform_id}/${fname}`;
      if (target !== it.rel_path) {
        moves.push({ old_rel_path: it.rel_path, new_rel_path: target, platform_id: it.platform_id, reason: 'Organize into canonical <platform>/ folder' });
      }
    }
    return { source_id: sid, moves, skipped: Math.max(0, mockVaultItems.length - moves.length), empty_dirs_to_prune: 0 };
  },
  vault_execute_reorganize: (a) => {
    const sid = String(a.sourceId);
    const moves = Array.isArray(a.moves) ? (a.moves as { old_rel_path: string; new_rel_path: string; platform_id: string | null }[]) : [];
    let moved = 0;
    for (const m of moves) {
      mockVaultItems = mockVaultItems.map((it) =>
        it.source_id === sid && it.rel_path === m.old_rel_path
          ? { ...it, rel_path: m.new_rel_path, platform_id: m.platform_id ?? it.platform_id, is_recognized: true }
          : it,
      );
      moved++;
    }
    return { moved, skipped: 0, pruned_dirs: 0 };
  },
  packs_catalog: () => {
    if ((globalThis as { __device?: string }).__device === 'game_bub') {
      mockPacks = mockPacks.map((p) => (p.id === 'game_bub' ? { ...p, enabled: true } : p));
    }
    return mockPacks;
  },
  packs_set_enabled: (a) => {
    const id = String(a.packId);
    const enabled = !!a.enabled;
    if (!enabled && id === 'analogue_pocket') {
      const otherEnabled = mockPacks.some((p) => p.kind === 'hardware' && p.id !== 'analogue_pocket' && p.enabled);
      if (!otherEnabled) {
        throw { code: 4, message: 'Analogue Pocket cannot be disabled while no other hardware system is enabled.' };
      }
    }
    mockPacks = mockPacks.map((p) => (p.id === id ? { ...p, enabled } : p));
    if (enabled && id === 'dspico') {
      mockPacks = mockPacks.map((p) => (p.id === 'pico_loader' ? { ...p, enabled: true } : p));
    }
    return mockPacks;
  },
  card_detect_candidates: (a) => {
    const card = String(a.card || CARD);
    const key = card.replace(/\/+$/, '');
    const isGameBubMode = (globalThis as { __device?: string }).__device === 'game_bub';
    if (!mockCardBindings.has(CARD)) {
      mockCardBindings.set(CARD, {
        card_key: CARD,
        card_label: 'Pocket',
        hardware_id: isGameBubMode ? 'game_bub' : 'analogue_pocket',
        revision_id: null,
        stack_id: null,
        layout_mode: 'keep_existing',
        confirmed_at: nowSecs() - 100,
      });
    }
    let existing = mockCardBindings.get(key) ?? null;
    const candidates: import('./generated').DetectionCandidate[] = /dspico/i.test(key)
      ? [{
          hardware_id: 'dspico',
          stack_id: 'pico_loader',
          confidence: 'high',
          reasons: ['Found /_picoboot.nds', 'Found /_pico/picoLoader9.bin', 'Found /_pico/aplist.bin'],
        }]
      : /blank/i.test(key)
        ? []
        : /ambiguous/i.test(key)
          ? [
              { hardware_id: 'analogue_pocket', stack_id: null, confidence: 'high', reasons: ['Found /Cores'] },
              { hardware_id: 'game_bub', stack_id: null, confidence: 'high', reasons: ['Found /cores'] },
            ]
          : [{
              hardware_id: isGameBubMode ? 'game_bub' : 'analogue_pocket',
              stack_id: null,
              confidence: 'high',
              reasons: ['Found system cores directory'],
            }];
    const highCandidates = candidates.filter((c) => c.confidence === 'high');
    if (!existing && highCandidates.length === 1) {
      const auto = highCandidates[0];
      mockPacks = mockPacks.map((p) =>
        p.id === auto.hardware_id || (auto.stack_id && p.id === auto.stack_id)
          ? { ...p, enabled: true }
          : p,
      );
      existing = {
        card_key: key,
        card_label: key.split('/').pop() ?? key,
        hardware_id: auto.hardware_id,
        revision_id: null,
        stack_id: auto.stack_id,
        layout_mode: 'keep_existing',
        confirmed_at: nowSecs(),
      };
      mockCardBindings.set(key, existing);
    }
    return { card_key: key, binding: existing, candidates, needs_wizard: !existing };
  },
  card_confirm_binding: (a) => {
    const card = String(a.card || CARD);
    const key = card.replace(/\/+$/, '');
    const hwId = String(a.hardwareId || 'analogue_pocket');
    const stId = a.stackId ? String(a.stackId) : null;
    mockPacks = mockPacks.map((p) =>
      p.id === hwId || (stId && p.id === stId) ? { ...p, enabled: true } : p,
    );
    const rec: import('./generated').CardBindingRecord = {
      card_key: key,
      card_label: key.split('/').pop() ?? key,
      hardware_id: hwId,
      revision_id: a.revisionId ? String(a.revisionId) : null,
      stack_id: stId,
      layout_mode: (a.layoutMode as import('./generated').CardLayoutMode) ?? 'keep_existing',
      confirmed_at: nowSecs(),
    };
    mockCardBindings.set(key, rec);
    return inspectMockTarget(key, rec);
  },
  offline_intent_queue: (a) => {
    const key = String(a.cardKey || CARD).replace(/\/+$/, '');
    const now = nowSecs();
    const rec: import('./generated').OfflineIntentRecord = {
      id: `intent-${now}-${mockIntentSeq++}`,
      card_key: key,
      card_label: String(a.cardLabel || key.split('/').pop() || key),
      target_id: String(a.targetId || 'analogue_pocket'),
      op_kind: (a.opKind as import('./generated').IntentOpKind) ?? 'copy_to_card',
      title: String(a.title || a.destRelPath || 'Queued item'),
      source_path: a.sourcePath ? String(a.sourcePath) : null,
      dest_rel_path: String(a.destRelPath || ''),
      expected_source_sha256: a.sourcePath ? 'a'.repeat(64) : null,
      expected_card_sha256: null,
      patch_spec: (a.patchSpec as import('./generated').SyncPatchSpec | null) ?? null,
      status: 'queued',
      created_at: now,
      updated_at: now,
      card_id: /\[older\]/.test(String(a.title)) ? null : 'mock-card',
    };
    mockOfflineIntents.push(rec);
    return rec;
  },
  offline_intent_queue_many: (a) =>
    (a.requests as import('./generated').IntentRequest[]).map((r) =>
      (handlers.offline_intent_queue as (args: Record<string, unknown>) => unknown)({
        cardKey: a.cardKey, cardLabel: a.cardLabel, targetId: a.targetId,
        opKind: r.op_kind, title: r.title, sourcePath: r.source_path, destRelPath: r.dest_rel_path, patchSpec: r.patch_spec,
      }),
    ),
  card_profiles: (a) => ({
    profiles: mockProfiles.map((p) => ({ ...p })),
    cards: MOCK_CARDS.map((c) => ({ ...c, profile_id: mockProfileOf[c.card_id] ?? null, connected: c.path === String(a.card ?? '').replace(/\/+$/, '') })),
  }),
  card_profile_save: (a) => {
    const profile = { ...(a.profile as import('./generated').CardProfile) };
    if (!profile.id) profile.id = `profile-${mockIntentSeq++}`;
    mockProfiles = [...mockProfiles.filter((p) => p.id !== profile.id), profile];
    return profile;
  },
  card_profile_delete: (a) => {
    mockProfiles = mockProfiles.filter((p) => p.id !== a.id);
    for (const [card, id] of Object.entries(mockProfileOf)) if (id === a.id) delete mockProfileOf[card];
    return null;
  },
  card_profile_use: (a) => {
    if (a.profileId) mockProfileOf[String(a.cardId)] = String(a.profileId);
    else delete mockProfileOf[String(a.cardId)];
    return null;
  },
  card_profile_review: (a) => mockProfileReview(a.wanted as import('./generated').ProfileWant[]),
  offline_intent_list: (a) => {
    const key = a.cardKey ? String(a.cardKey).replace(/\/+$/, '') : null;
    const includeHistory = !!a.includeHistory;
    return mockOfflineIntents.filter((i) => (!key || i.card_key === key) && (includeHistory || i.status === 'queued'));
  },
  offline_intent_dismiss: (a) => {
    const row = mockOfflineIntents.find((i) => i.id === String(a.id));
    if (!row) return false;
    row.status = 'dismissed';
    row.updated_at = nowSecs();
    return true;
  },
  offline_intent_same_card: (a) => {
    for (const i of mockOfflineIntents) if ((a.ids as string[]).includes(i.id)) i.card_id = a.same ? 'mock-card' : 'another-card';
  },
  offline_intent_reconcile: (a) => buildMockReconcilePlan(String(a.card || CARD)),
  offline_intent_execute: async (a) => {
    const card = String(a.card || CARD);
    const plan = buildMockReconcilePlan(card);
    if (plan.plan_id !== String(a.confirmation || '')) {
      throw { code: 9, message: 'Confirmation does not match current reconciliation plan.' };
    }
    const includeConflicts = !!a.includeConflicts;
    const ids = Array.isArray(a.intentIds) ? new Set(a.intentIds.map(String)) : null;
    let applied = 0;
    let already_satisfied = 0;
    let skipped = 0;
    let bytes_written = 0;
    // ?sendDelayMs= makes each file take that long, to see the progress and Stop.
    const wait = Number(new URLSearchParams(window.location.search).get('sendDelayMs') ?? 0);
    const jobId = String(a.jobId ?? '');
    let stopped = false;
    for (const [n, item] of plan.items.entries()) {
      await emit('tau://progress', { job_id: jobId, stage: 'copying', done: n, total: plan.items.length, path: item.intent.title });
      if (wait) await new Promise((r) => setTimeout(r, wait));
      if (n && mockStopped.has(jobId)) { stopped = true; break; }
      if (ids && !ids.has(item.intent.id)) {
        continue;
      }
      const target = mockOfflineIntents.find((i) => i.id === item.intent.id);
      if (item.verdict === 'already_satisfied') {
        if (target) { target.status = 'applied'; target.updated_at = nowSecs(); }
        already_satisfied++;
      } else if (item.verdict === 'ready' || (item.verdict === 'drift_conflict' && includeConflicts)) {
        if (target) { target.status = 'applied'; target.updated_at = nowSecs(); }
        if (item.intent.op_kind === 'copy_to_card' && /^Assets\/gba\/common\//i.test(item.intent.dest_rel_path)) {
          const fname = item.intent.dest_rel_path.split('/').pop();
          if (fname && !mockRoms.includes(fname)) mockRoms.push(fname);
        }
        if (item.intent.op_kind === 'remove_from_card') mockOnCard.delete(item.intent.dest_rel_path);
        else mockOnCard.set(item.intent.dest_rel_path, 'same');
        applied++;
        if (item.bytes_delta > 0) bytes_written += item.bytes_delta;
      } else {
        skipped++;
      }
    }
    return {
      applied,
      already_satisfied,
      skipped,
      bytes_written,
      stopped,
      backup_dir: null,
      activity_id: `intent-reconcile-${nowSecs()}`,
    };
  },
  card_inspect_target: (a) => {
    const card = String(a.card || CARD).replace(/\/+$/, '');
    return inspectMockTarget(card, mockCardBindings.get(card) ?? null);
  },
  card_list_bindings: () => {
    if (mockCardBindings.size === 0) {
      const isGameBubMode = (globalThis as { __device?: string }).__device === 'game_bub';
      mockCardBindings.set(CARD, {
        card_key: CARD,
        card_label: 'Pocket',
        hardware_id: isGameBubMode ? 'game_bub' : 'analogue_pocket',
        revision_id: null,
        stack_id: null,
        layout_mode: 'keep_existing',
        confirmed_at: nowSecs() - 100,
      });
    }
    return [...mockCardBindings.values()];
  },
  romm_connect_and_sync: (a) => {
    const baseUrl = String(a.baseUrl || '').trim().replace(/\/+$/, '');
    if (!/^https?:\/\//i.test(baseUrl)) {
      throw { code: 4, message: 'RomM server URL must start with http:// or https://.' };
    }
    const id = String(a.sourceId || 'romm-main');
    const name = String(a.name || 'Home RomM');
    const source: import('./generated').LibrarySourceConfig = {
      id,
      kind: 'romm',
      name,
      location: baseUrl,
      enabled: true,
      capabilities: {
        offline_available: false,
        supports_collections: true,
        supports_saves_sync: true,
        requires_auth: !!a.secretToken,
      },
    };
    mockLibrarySources = [...mockLibrarySources.filter((s) => s.id !== id), source];
    const syncedItem: import('./generated').VaultItemRecord = {
      source_id: id,
      rel_path: 'nds/Pokemon HeartGold Version (USA).nds',
      platform_id: 'nds',
      title: 'Pokemon HeartGold Version (USA)',
      canonical_title: 'Pokemon HeartGold Version (USA)',
      region: 'USA',
      bytes: 134_217_728,
      hash_method: null,
      raw_crc32: 'dead1234',
      raw_sha256: null,
      normalized_crc32: null,
      normalized_sha256: null,
      dat_verified: false,
      internal_id: 'IPKE',
      internal_title: 'POKEMON HG',
      parent_rel_path: null,
      mod_label: null,
      is_recognized: true,
      system_file: false,
      updated_at_unix: nowSecs(),
    };
    mockVaultItems = [...mockVaultItems.filter((it) => it.source_id !== id), syncedItem];
    return { source, items_synced: 1, platforms_count: 1 };
  },
  vault_filter_1g1r: (a) => {
    const sid = a.sourceId ? String(a.sourceId) : null;
    const pool = sid ? mockVaultItems.filter((it) => it.source_id === sid) : mockVaultItems;
    const byKey = new Map<string, import('./generated').VaultItemRecord>();
    for (const it of pool) {
      const base = (it.canonical_title || it.title).replace(/\s*\([^)]*\)/g, '').trim().toLowerCase();
      const k = `${it.platform_id ?? ''}:${base}`;
      const cur = byKey.get(k);
      if (!cur || ((it.region ?? '').includes('USA') && !(cur.region ?? '').includes('USA'))) {
        byKey.set(k, it);
      }
    }
    const kept_items = [...byKey.values()];
    return {
      total_count: pool.length,
      kept_count: kept_items.length,
      excluded_count: Math.max(0, pool.length - kept_items.length),
      kept_items,
    };
  },
  metadata_locks_list: (a) => mockMetadataLocks.filter((l) => l.item_key === String(a.itemKey)),
  metadata_lock_upsert: (a) => {
    const rec = {
      item_key: String(a.itemKey),
      field_name: String(a.fieldName),
      provider_id: String(a.providerId),
      locked: !!a.locked,
      value_json: String(a.valueJson),
      updated_at: nowSecs(),
    };
    mockMetadataLocks = [
      ...mockMetadataLocks.filter((l) => !(l.item_key === rec.item_key && l.field_name === rec.field_name)),
      rec,
    ];
    return rec;
  },
  vault_detect_mods: (a) => {
    const sid = String(a.sourceId || 'local-default');
    const items = mockVaultItems.filter((it) => it.source_id === sid && !it.parent_rel_path);
    return {
      source_id: sid,
      summary: {
        scanned_items: items.length,
        detected_count: 0,
        high_confidence_count: 0,
        matches: [],
      },
    };
  },
  vault_apply_detected_mods: (a) => {
    const sid = String(a.sourceId || 'local-default');
    const links = Array.isArray(a.links) ? a.links : [];
    let updated = 0;
    for (const l of links) {
      const target = mockVaultItems.find((it) => it.source_id === sid && it.rel_path === l.mod_rel_path);
      if (target) {
        target.parent_rel_path = l.parent_rel_path;
        target.mod_label = l.mod_label ?? null;
        updated++;
      }
    }
    return updated;
  },
  vault_mod_meta_list: (a) => {
    const sid = a.sourceId ? String(a.sourceId) : null;
    return sid ? mockModMetadata.filter((m) => m.source_id === sid) : mockModMetadata;
  },
  vault_mod_meta_upsert: (a) => {
    const rec = { ...(a.metadata as import('./tau-api').ModMetadataRecord), updated_at_unix: nowSecs() };
    mockModMetadata = [
      ...mockModMetadata.filter((m) => !(m.source_id === rec.source_id && m.rel_path === rec.rel_path)),
      rec,
    ];
    return rec;
  },
  vault_update_mod_patch: (a) => {
    const sid = String(a.sourceId || 'local-default');
    const modRel = String(a.modRelPath || '');
    const existing = mockVaultItems.find((it) => it.source_id === sid && it.rel_path === modRel) ?? mockVaultItems[0];
    const patchName = String(a.newPatchPath || 'patch.bps').split(/[/\\]/).pop() ?? 'patch.bps';
    const outName = String(a.outputName || patchName.replace(/\.[^.]+$/, '.smc'));
    const dir = modRel.includes('/') ? modRel.slice(0, modRel.lastIndexOf('/')) : 'snes';
    const newRel = `${dir}/${outName}`;
    const updated_item = { ...existing, rel_path: newRel, title: outName.replace(/\.[^.]+$/, ''), updated_at_unix: nowSecs() };
    if (a.replaceExisting) {
      mockVaultItems = mockVaultItems.map((it) => (it.source_id === sid && it.rel_path === modRel ? updated_item : it));
    } else {
      mockVaultItems = [...mockVaultItems, updated_item];
    }
    const recipe: import('./generated').DerivationRecipe = {
      id: `mock-drv-${nowSecs()}`,
      base_rel: existing.parent_rel_path ?? existing.rel_path,
      base_sha256: 'b'.repeat(64),
      patch_name: patchName,
      patch_format: 'bps',
      output_rel: newRel,
      output_sha256: 'c'.repeat(64),
      output_crc32: 'deadbeef',
      output_bytes: updated_item.bytes,
      created_at_unix: nowSecs(),
    };
    const meta: import('./tau-api').ModMetadataRecord = {
      source_id: sid,
      rel_path: newRel,
      display_name: updated_item.title,
      category: updated_item.mod_label ?? 'Hack',
      author: null,
      version: a.newVersion ? String(a.newVersion) : 'v1.1',
      release_date: null,
      source_url: null,
      language: null,
      difficulty: null,
      save_compatibility: 'unknown',
      hardware_compatibility: 'untested',
      retroachievements: 'unknown',
      summary: null,
      tags: [],
      patch_name: patchName,
      patch_format: 'bps',
      patch_sha256: 'd'.repeat(64),
      patch_path: String(a.newPatchPath || ''),
      base_rom_rel: existing.parent_rel_path ?? null,
      base_rom_crc32: 'cafe1234',
      base_rom_sha256: 'b'.repeat(64),
      derivation_id: recipe.id,
      patch_history: [{
        version: a.newVersion ? String(a.newVersion) : 'v1.1',
        patch_name: patchName,
        patch_format: 'bps',
        patch_sha256: 'd'.repeat(64),
        output_rel: newRel,
        output_crc32: 'deadbeef',
        output_sha256: 'c'.repeat(64),
        applied_at_unix: nowSecs(),
        note: a.updateNote ? String(a.updateNote) : null,
      }],
      updated_at_unix: nowSecs(),
    };
    mockDerivations = [recipe, ...mockDerivations];
    mockModMetadata = [...mockModMetadata.filter((m) => !(m.source_id === sid && m.rel_path === newRel)), meta];
    return { updated_item, recipe, metadata: meta, previous_rel_path: modRel, archived_backup_path: null };
  },
  vault_revert_ppf_mod: (a) => {
    const modRel = String(a.modRelPath || 'disc_mod.bin');
    const patchName = String(a.ppfPatchPath || 'fix.ppf').split(/[/\\]/).pop() ?? 'fix.ppf';
    const outName = String(a.outputName || modRel.replace(/(\.[^.]+)$/, ' (Reverted)$1'));
    const rec: import('./generated').DerivationRecipe = {
      id: `mock-undo-${nowSecs()}`,
      base_rel: modRel,
      base_sha256: 'd'.repeat(64),
      patch_name: `Revert ${patchName}`,
      patch_format: 'ppf',
      output_rel: outName,
      output_sha256: 'a'.repeat(64),
      output_crc32: '11223344',
      output_bytes: 8_388_608,
      created_at_unix: nowSecs(),
    };
    mockDerivations = [rec, ...mockDerivations];
    return rec;
  },
  vault_sync_recipe_create: (a) => {
    const sid = String(a.sourceId || 'local-default');
    const baseRel = String(a.baseRelPath || 'gba/Golden Sun (USA, Europe).gba');
    const stepsRaw = Array.isArray(a.steps) ? a.steps : [];
    const baseItem = mockVaultItems.find((it) => it.source_id === sid && it.rel_path === baseRel);
    const outName = String(a.outputFilename || baseRel.split('/').pop()?.replace(/(\.[^.]+)$/, ' (Patched)$1') || 'Patched.bin');
    const now = nowSecs();
    const rec: import('./generated').SyncPatchRecipe = {
      id: `rcp-mock-${now}-${Math.random().toString(36).slice(2, 6)}`,
      source_id: sid,
      base_rel_path: baseRel,
      platform_id: baseItem?.platform_id ?? 'gba',
      title: String(a.title || outName.replace(/\.[^.]+$/, '')),
      output_filename: outName,
      steps: stepsRaw.map((s: any, idx: number) => ({
        patch_path: String(s.patch_path || ''),
        patch_name: String(s.patch_path || '').split(/[/\\]/).pop() || `patch_${idx + 1}`,
        patch_sha256: 'e'.repeat(64),
        header_mode: (s.header_mode as import('./generated').HeaderMode) ?? 'auto',
      })),
      mod_label: a.modLabel ? String(a.modLabel) : null,
      version: a.version ? String(a.version) : null,
      expected_output_crc32: 'deadbeef',
      expected_output_sha256: 'f'.repeat(64),
      expected_output_bytes: baseItem?.bytes ?? 8_388_608,
      created_at_unix: now,
      updated_at_unix: now,
    };
    mockSyncRecipes = [rec, ...mockSyncRecipes];
    return rec;
  },
  vault_sync_recipe_list: (a) => {
    const sid = a.sourceId ? String(a.sourceId) : null;
    const base = a.baseRelPath ? String(a.baseRelPath) : null;
    return mockSyncRecipes.filter((r) => (!sid || r.source_id === sid) && (!base || r.base_rel_path === base));
  },
  vault_sync_recipe_delete: (a) => {
    const before = mockSyncRecipes.length;
    mockSyncRecipes = mockSyncRecipes.filter((r) => r.id !== String(a.id));
    return mockSyncRecipes.length < before;
  },
  vault_enricher_config_get: () => ({ ...mockEnricherConfig }),
  game_database_plan: (a) => {
    const todo = mockVaultItems.filter((i) => i.source_id === String(a.sourceId) && !i.dat_verified && i.platform_id);
    return {
      enabled: mockEnricherConfig.use_game_databases,
      files: todo.length,
      without_database: 0,
      databases: [
        { platform_id: 'gba', set: 'No-Intro', name: 'Nintendo - Game Boy Advance', approx_kb: 1021, downloaded: false },
        { platform_id: 'zxspectrum', set: 'TOSEC', name: 'Sinclair - ZX Spectrum', approx_kb: 19841, downloaded: true },
      ],
    };
  },
  game_database_check: (a) => {
    if (!mockEnricherConfig.use_game_databases) throw new Error('Turn on game databases first.');
    const matches: { rel_path: string; title: string; platform_id: string; set: string }[] = [];
    mockVaultItems = mockVaultItems.map((it) => {
      if (matches.length || it.source_id !== String(a.sourceId) || it.dat_verified || !it.platform_id) return it;
      const title = `${it.title} (World)`;
      matches.push({ rel_path: it.rel_path, title, platform_id: it.platform_id, set: 'No-Intro' });
      return { ...it, canonical_title: title, dat_verified: true };
    });
    return { matches, checked: 3, matched: matches.length, refiled: 0, unsure: 0, downloaded: 1, failed: [] };
  },
  vault_enricher_config_set: (a) => {
    if (a.config && typeof a.config === 'object') {
      mockEnricherConfig = { ...mockEnricherConfig, ...(a.config as Partial<import('./generated').EnricherConfig>) };
    }
    return { ...mockEnricherConfig };
  },
  vault_run_enrichers: (a) => ({
    source_id: String(a.sourceId || 'all-local'),
    headers_enriched: 1,
    platforms_recognized: 0,
    hashes_computed: mockEnricherConfig.compute_hashes ? mockVaultItems.length : 0,
    hasheous_matched: mockEnricherConfig.lookup_hasheous ? 1 : 0,
    mods_linked: 0,
    artwork_fetched: mockEnricherConfig.prefetch_artwork ? 1 : 0,
    cancelled: false,
    elapsed_ms: 120,
  }),
  vault_cancel_enrichers: () => true,
  vault_trash_move: (a) => {
    const sid = String(a.sourceId || 'local-default');
    const rels = Array.isArray(a.relPaths) ? a.relPaths.map(String) : [];
    const reason = a.reason ? String(a.reason) : 'Moved to Trash';
    const now = nowSecs();
    const moved: import('./generated').TrashQuarantineRecord[] = [];
    for (const rel of rels) {
      const idx = mockVaultItems.findIndex((it) => it.source_id === sid && it.rel_path === rel);
      if (idx === -1) continue;
      const item = mockVaultItems[idx];
      const fname = rel.split('/').pop() || 'file.bin';
      const id = `trash-${now}-${Math.random().toString(36).slice(2, 6)}`;
      const rec: import('./generated').TrashQuarantineRecord = {
        id,
        source_id: sid,
        original_rel_path: rel,
        trash_rel_path: `.tau-trash/${id}/${fname}`,
        platform_id: item.platform_id,
        title: item.title,
        bytes: item.bytes,
        sha256: item.normalized_sha256 ?? item.raw_sha256,
        reason,
        quarantined_at_unix: now,
      };
      mockVaultItems = mockVaultItems
        .filter((it) => !(it.source_id === sid && it.rel_path === rel))
        .map((it) => (it.parent_rel_path === rel ? { ...it, parent_rel_path: null } : it));
      mockTrash = [{ rec, item }, ...mockTrash];
      moved.push(rec);
    }
    return moved;
  },
  vault_trash_list: (a) => {
    const sid = a.sourceId ? String(a.sourceId) : null;
    return mockTrash.filter((t) => !sid || t.rec.source_id === sid).map((t) => t.rec);
  },
  vault_trash_restore: (a) => {
    const id = String(a.id);
    const entry = mockTrash.find((t) => t.rec.id === id);
    if (!entry) throw { code: 404, message: `Trash entry not found: ${id}` };
    mockTrash = mockTrash.filter((t) => t.rec.id !== id);
    const exists = mockVaultItems.some((it) => it.source_id === entry.item.source_id && it.rel_path === entry.item.rel_path);
    const restored_rel_path = exists
      ? entry.item.rel_path.replace(/(\.[^.]+)$/, ' (restored)$1')
      : entry.item.rel_path;
    const restored = { ...entry.item, rel_path: restored_rel_path, updated_at_unix: nowSecs() };
    mockVaultItems = [...mockVaultItems, restored];
    return { restored_rel_path, renamed_on_collision: exists, item: restored };
  },
  vault_trash_purge: (a) => {
    const idSet = new Set(Array.isArray(a.ids) ? a.ids.map(String) : []);
    let freed_bytes = 0;
    let purged_count = 0;
    mockTrash = mockTrash.filter((t) => {
      if (idSet.has(t.rec.id)) {
        purged_count++;
        freed_bytes += t.rec.bytes;
        return false;
      }
      return true;
    });
    return { purged_count, freed_bytes };
  },
  vault_trash_empty: (a) => {
    const sid = a.sourceId ? String(a.sourceId) : null;
    let freed_bytes = 0;
    let purged_count = 0;
    mockTrash = mockTrash.filter((t) => {
      if (!sid || t.rec.source_id === sid) {
        purged_count++;
        freed_bytes += t.rec.bytes;
        return false;
      }
      return true;
    });
    return { purged_count, freed_bytes };
  },
  vault_collections_list: () => mockCollections,
  vault_collection_upsert: (a) => {
    const incoming = a.record as import('./generated').LibraryCollectionRecord;
    const now = nowSecs();
    const rec: import('./generated').LibraryCollectionRecord = {
      ...incoming,
      id: incoming.id || `col-${now}-${Math.random().toString(36).slice(2, 6)}`,
      is_builtin: incoming.id?.startsWith('builtin-') ?? false,
      created_at_unix: incoming.created_at_unix || now,
      updated_at_unix: now,
    };
    const idx = mockCollections.findIndex((c) => c.id === rec.id);
    if (idx >= 0) mockCollections = mockCollections.map((c, i) => (i === idx ? rec : c));
    else mockCollections = [...mockCollections, rec];
    return rec;
  },
  vault_collection_delete: (a) => {
    const id = String(a.id);
    if (id.startsWith('builtin-')) return false;
    const before = mockCollections.length;
    mockCollections = mockCollections.filter((c) => c.id !== id);
    return mockCollections.length < before;
  },
  vault_collection_set_members: (a) => {
    const id = String(a.id);
    const keys: string[] = Array.isArray(a.itemKeys) ? a.itemKeys.map(String) : [];
    const idx = mockCollections.findIndex((c) => c.id === id);
    if (idx < 0) throw { code: 404, message: `Collection not found: ${id}` };
    const updated: import('./generated').LibraryCollectionRecord = {
      ...mockCollections[idx],
      item_keys: [...new Set(keys)],
      updated_at_unix: nowSecs(),
    };
    mockCollections = mockCollections.map((c, i) => (i === idx ? updated : c));
    return updated;
  },
  bit_config_get: () => ({
    ...mockBitConfig,
    profiles: mockBitConfig.profiles.map((p) => ({
      ...p,
      has_api_key: mockBitKeys.has(p.provider),
    })),
  }),
  bit_config_set: (a) => {
    const incoming = a.config as import('./generated').BitConfig;
    mockBitConfig = {
      ...incoming,
      profiles: incoming.profiles.map((p) => ({
        ...p,
        has_api_key: mockBitKeys.has(p.provider),
      })),
    };
    return mockBitConfig;
  },
  bit_online_notice: () => {
    const host = mockBitHostToAgree();
    const service = mockBitConfig.profiles.find((p) => p.provider === mockBitConfig.active_provider)?.label;
    return host ? { service, host } : null;
  },
  bit_online_allow: (a) => {
    const others = mockBitConfig.agreed_hosts.filter((h) => h !== a.host);
    mockBitConfig = { ...mockBitConfig, agreed_hosts: a.allow ? [...others, String(a.host)] : others };
    return mockBitConfig;
  },
  bit_set_api_key: (a) => {
    const provider = String(a.provider) as import('./generated').BitProviderKind;
    const key = String(a.apiKey || '').trim();
    if (key) mockBitKeys.add(provider);
    else mockBitKeys.delete(provider);
    return {
      ...mockBitConfig,
      profiles: mockBitConfig.profiles.map((p) => ({
        ...p,
        has_api_key: mockBitKeys.has(p.provider),
      })),
    };
  },
  bit_delete_api_key: (a) => {
    const provider = String(a.provider) as import('./generated').BitProviderKind;
    mockBitKeys.delete(provider);
    return {
      ...mockBitConfig,
      profiles: mockBitConfig.profiles.map((p) => ({
        ...p,
        has_api_key: mockBitKeys.has(p.provider),
      })),
    };
  },
  bit_list_models: (a) => {
    const provider = String(a.provider) as import('./generated').BitProviderKind;
    const prof = mockBitConfig.profiles.find((p) => p.provider === provider);
    if (provider === 'ollama') return ['llama3.2', 'qwen2.5:7b', 'gemma3:4b', 'mistral'];
    return prof ? [...prof.preset_models] : ['built-in'];
  },
  bit_test_connection: (a) => {
    const provider = String(a.provider) as import('./generated').BitProviderKind;
    const prof = mockBitConfig.profiles.find((p) => p.provider === provider);
    const needsKey = prof?.requires_api_key ?? false;
    if (needsKey && !mockBitKeys.has(provider)) {
      return {
        ok: false,
        provider,
        model: String(a.modelOverride || prof?.model || ''),
        latency_ms: 12,
        detail: 'Missing API key in OS Keychain.',
      };
    }
    return {
      ok: true,
      provider,
      model: String(a.modelOverride || prof?.model || 'built-in'),
      latency_ms: provider === 'offline' ? 0 : 142,
      detail: `Connected cleanly to ${prof?.label ?? provider}.`,
    };
  },
  bit_chat: (a) => {
    const history = (a.history || []) as import('./generated').BitMessage[];
    const lastUser = [...history].reverse().find((m) => m.role === 'user')?.content ?? '';
    const lower = lastUser.replace(/[\u2018\u2019]/g, "'").toLowerCase();
    const here = !!a.onThisComputer || !!mockBitHostToAgree();
    const provider = here ? 'offline' : mockBitConfig.active_provider;
    const prof = mockBitConfig.profiles.find((p) => p.provider === provider);

    if (lower.includes('trash') || lower.includes('quarantine')) {
      return {
        reply: `The Trash holds ${mockTrash.length} file(s).`,
        used_provider: provider,
        used_model: prof?.model ?? 'built-in',
        fell_back_offline: false,
        fallback_reason: null,
        plan: {
          kind: 'inspect_trash',
          summary: `Show the Trash (${mockTrash.length} files)`,
          query: '',
          target_card_id: null,
          target_card_label: null,
          target_device: null,
          matched_games: [],
          missing_cores: [],
          unsupported_platforms: [],
          collection_draft: null,
          trash_count: mockTrash.length,
          enricher_summary: null,
          compare_core_ids: [],
          compare_platform_name: null,
          warnings: [],
        },
      };
    }

    if (lower.includes('enrich')) {
      return {
        reply: `Ready to fill in covers and details for ${mockVaultItems.length} file(s).`,
        used_provider: provider,
        used_model: prof?.model ?? 'built-in',
        fell_back_offline: false,
        fallback_reason: null,
        plan: {
          kind: 'run_enrichers',
          summary: 'Fill in missing covers and details',
          query: '',
          target_card_id: null,
          target_card_label: null,
          target_device: null,
          matched_games: [],
          missing_cores: [],
          unsupported_platforms: [],
          collection_draft: null,
          trash_count: null,
          enricher_summary: `${mockVaultItems.length} indexed item(s) ready for metadata & boxart lookup.`,
          compare_core_ids: [],
          compare_platform_name: null,
          warnings: [],
        },
      };
    }

    const asksCompare =
      (/\bcores?\b/.test(lower) &&
        /\b(best|compare|comparison|diff|differences?|which|recommend|vs|versus|better|choose|pick|options|alternatives|what's|whats|good)\b/.test(
          lower,
        )) ||
      (/\b(compare|vs|versus)\b/.test(lower) && /\b(gba|snes|nes|gb|gbc|genesis|spectrum)\b/.test(lower));

    if (asksCompare) {
      const compareIds = ['mincer_ray.GBA', 'BitBird.GBA', 'K3V.GBA', 'Spiritualized.GBA'];
      const activeCard = a.activeCard ? String(a.activeCard) : CARD;
      return {
        reply: [
          'Top pick for Game Boy Advance: GBA (mincer_ray) by mincer_ray (v1.5.0) — Free to use, recently updated, extra hardware features.',
          '',
          'Key differences across 4 Game Boy Advance cores:',
          '• Most recent: mincer_ray.GBA (updated 2026-02-15, 2 release(s) in last 12m) vs Spiritualized.GBA (2022-08-29).',
          '• Features & options: mincer_ray.GBA offers Fast Forward, Turbo A/B, and verified RTC support.',
          '• BIOS: optional on mincer_ray.GBA and K3V.GBA whereas Spiritualized.GBA requires gba_bios.bin.',
          '',
          'Open the side-by-side comparison below to inspect BIOS, RTC, display modes, menu options, and release notes.',
        ].join('\n'),
        used_provider: provider,
        used_model: prof?.model ?? 'built-in',
        fell_back_offline: false,
        fallback_reason: null,
        plan: {
          kind: 'compare_cores',
          summary: 'Compare 4 Game Boy Advance cores',
          query: 'gba',
          target_card_id: activeCard,
          target_card_label: 'Analogue Pocket',
          target_device: String(a.activeDevice || 'pocket'),
          matched_games: [],
          missing_cores: [
            {
              platform_id: 'gba',
              platform_name: 'Game Boy Advance',
              affected_game_count: mockVaultItems.filter((it) => (it.platform_id ?? '').toLowerCase() === 'gba').length,
              recommended: {
                id: 'mincer_ray.GBA',
                name: 'GBA (mincer_ray)',
                author: 'mincer_ray',
                version: '1.5.0',
                requires_license: false,
                license_filename: null,
                firmware_required: false,
                score: 170,
                reason: 'No license key required, actively maintained (2026-02-15), extra features (Fast Forward, RTC)',
              },
              alternatives: [
                {
                  id: 'BitBird.GBA',
                  name: 'GBA (BitBird)',
                  author: 'BitBird',
                  version: '0.9.0',
                  requires_license: false,
                  license_filename: null,
                  firmware_required: true,
                  score: 155,
                  reason: 'No license key required, active 2026 build',
                },
                {
                  id: 'K3V.GBA',
                  name: 'GBA (K3V)',
                  author: 'K3V',
                  version: '1.0.0',
                  requires_license: false,
                  license_filename: null,
                  firmware_required: false,
                  score: 148,
                  reason: 'BIOS optional, RTC supported',
                },
                {
                  id: 'Spiritualized.GBA',
                  name: 'Game Boy Advance',
                  author: 'Spiritualized',
                  version: '1.2.0',
                  requires_license: false,
                  license_filename: null,
                  firmware_required: true,
                  score: 132,
                  reason: 'No license key required, sleep & Dock supported (last updated 2022-08-29)',
                },
              ],
              install_selected: true,
            },
          ],
          unsupported_platforms: [],
          collection_draft: null,
          trash_count: null,
          enricher_summary: null,
          compare_core_ids: compareIds,
          compare_platform_name: 'Game Boy Advance',
          warnings: [],
        },
      };
    }

    const cleanPrompt = (raw: string) =>
      raw
        .replace(/[\u2018\u2019]/g, "'")
        .toLowerCase()
        .replace(/[^a-z0-9'\s-]/g, ' ')
        .replace(/\b(what's|whats|what|which|where|do i have|do|i|have|any|these|those|them|filter|originals|original|search|for|all|games|roms|add|to|my|analogue|pocket|game|bub|dspico|mods|hacks|only|no)\b/g, ' ')
        .replace(/\s+/g, ' ')
        .trim();

    let queryTerm = cleanPrompt(lastUser);
    if (!queryTerm) {
      for (let i = history.length - 2; i >= 0; i--) {
        if (history[i].role === 'user') {
          const prevQ = cleanPrompt(history[i].content);
          if (prevQ) {
            queryTerm = prevQ;
            break;
          }
        }
      }
    }
    if (!queryTerm) queryTerm = 'zelda';
    const zeldaLike = queryTerm.includes('zelda');
    const mvLike = queryTerm.includes('metroidvania');
    const terms = zeldaLike
      ? ['zelda', 'link', 'minish cap', 'awakening', 'oracle']
      : mvLike
        ? ['metroid', 'samus', 'castlevania', 'aria of sorrow', 'shantae', 'cave story']
        : [queryTerm];
    const noModsFilter = lower.includes('no mod') || lower.includes('original');
    const onlyModsFilter = lower.includes('only mod') || lower.includes('hack');
    const matched = mockVaultItems
      .filter((it) => {
        const isMod = Boolean(it.parent_rel_path || it.mod_label);
        if (noModsFilter && isMod) return false;
        if (onlyModsFilter && !isMod) return false;
        return terms.some(
          (t) =>
            it.title.toLowerCase().includes(t) ||
            (it.canonical_title ?? '').toLowerCase().includes(t) ||
            it.rel_path.toLowerCase().includes(t),
        );
      })
      .slice(0, mockBitConfig.max_results)
      .map((it) => ({
        group_key: `${it.source_id}:${it.rel_path}`,
        title: it.title,
        platform_id: (it.platform_id ?? 'other').toLowerCase(),
        platform_name: (it.platform_id ?? 'other').toUpperCase(),
        region: it.region ?? 'USA',
        is_mod: Boolean(it.parent_rel_path || it.mod_label),
        supported_on_target: (it.platform_id ?? '') !== 'n64',
        selected_by_default: (it.platform_id ?? '') !== 'n64',
        core_installed: (it.platform_id ?? '') !== 'gba',
        missing_core_id: (it.platform_id ?? '') === 'gba' ? 'spiritualized.gba' : null,
        variant_count: 1,
      }));

    const wantsCard = lower.includes('pocket') || lower.includes('gamebub') || lower.includes('add') || lower.includes('card');
    const missingCores: import('./generated').BitMissingCore[] =
      wantsCard && matched.some((m) => m.platform_id === 'gba')
        ? [
            {
              platform_id: 'gba',
              platform_name: 'Game Boy Advance',
              affected_game_count: matched.filter((m) => m.platform_id === 'gba').length,
              recommended: {
                id: 'spiritualized.gba',
                name: 'GBA',
                author: 'Spiritualized',
                version: '1.2.0',
                requires_license: false,
                license_filename: null,
                firmware_required: true,
                score: 157,
                reason: 'No license key required, flagship core, sleep supported',
              },
              alternatives: [
                {
                  id: 'budude2.gba',
                  name: 'GBA (budude2)',
                  author: 'budude2',
                  version: '1.1.0',
                  requires_license: false,
                  license_filename: null,
                  firmware_required: false,
                  score: 143,
                  reason: 'No license key required, widely trusted maintainer, ready without extra BIOS',
                },
              ],
              install_selected: true,
            },
          ]
        : [];

    if (lower.includes('collection')) {
      return {
        reply: `Prepared Smart Collection draft matching ${matched.length} item(s).`,
        used_provider: provider,
        used_model: prof?.model ?? 'built-in',
        fell_back_offline: false,
        fallback_reason: null,
        plan: {
          kind: 'create_collection',
          summary: `Create Smart Collection "${queryTerm}"`,
          query: queryTerm,
          target_card_id: null,
          target_card_label: null,
          target_device: null,
          matched_games: matched,
          missing_cores: [],
          unsupported_platforms: [],
          collection_draft: {
            name: `${queryTerm.charAt(0).toUpperCase() + queryTerm.slice(1)} Collection`,
            description: `Smart collection created by Bit`,
            query: queryTerm,
            smart: true,
            platform_ids: [],
            include_mods: null,
          },
          trash_count: null,
          enricher_summary: null,
          compare_core_ids: [],
          compare_platform_name: null,
          warnings: [],
        },
      };
    }

    return {
      reply: wantsCard
        ? `Found ${matched.length} matching title(s) for "${queryTerm}".${missingCores.length ? ' GBA core is missing — I preselected Spiritualized GBA and included alternatives if you want to review.' : ''}`
        : `Found ${matched.length} matching title(s) in your library for "${queryTerm}".`,
      used_provider: provider,
      used_model: prof?.model ?? 'built-in',
      fell_back_offline: false,
      fallback_reason: null,
      plan: {
        kind: wantsCard ? 'add_to_card' : 'search_only',
        summary: wantsCard ? `Add ${matched.length} game(s) to Analogue Pocket` : `Search results for "${queryTerm}"`,
        query: queryTerm,
        target_card_id: wantsCard ? String(a.activeCard || CARD) : null,
        target_card_label: wantsCard ? 'Analogue Pocket' : null,
        target_device: wantsCard ? String(a.activeDevice || 'pocket') : null,
        matched_games: matched,
        missing_cores: missingCores,
        unsupported_platforms: [],
        collection_draft: null,
        trash_count: null,
        enricher_summary: null,
        compare_core_ids: missingCores.length ? ['mincer_ray.GBA', 'BitBird.GBA', 'K3V.GBA', 'Spiritualized.GBA'] : [],
        compare_platform_name: missingCores.length ? 'Game Boy Advance' : null,
        warnings: [],
      },
    };
  },
  bit_queue_to_card: (a) => {
    const keys: string[] = Array.isArray(a.groupKeys) ? a.groupKeys.map(String) : [];
    const cardKey = String(a.cardKey || CARD);
    const label = String(a.cardLabel || 'Analogue Pocket');
    const targetDevice = String(a.targetDevice || 'pocket');
    const now = nowSecs();
    let count = 0;
    for (const gk of keys) {
      const item = mockVaultItems.find((it) => `${it.source_id}:${it.rel_path}` === gk);
      if (!item) continue;
      mockOfflineIntents.push({
        id: `bit-mock-${now}-${++count}`,
        card_key: cardKey,
        card_label: label,
        target_id: targetDevice,
        op_kind: 'copy_to_card',
        title: item.title,
        source_path: `${item.source_id}/${item.rel_path}`,
        dest_rel_path: `Assets/${item.platform_id ?? 'other'}/common/${item.rel_path.split('/').pop()}`,
        expected_source_sha256: item.raw_sha256,
        expected_card_sha256: null,
        patch_spec: null,
        status: 'queued',
        created_at: now,
        updated_at: now,
        card_id: 'mock-card',
      });
    }
    return count;
  },
};

/** The host the active service still needs a yes for (the real rule is `BitConfig::host_to_agree`). */
function mockBitHostToAgree(): string | null {
  const url = mockBitConfig.profiles.find((p) => p.provider === mockBitConfig.active_provider)?.base_url;
  const host = url ? new URL(url).hostname : '';
  return !host || host === 'localhost' || mockBitConfig.agreed_hosts.includes(host) ? null : host;
}

const mockBitKeys = new Set<import('./generated').BitProviderKind>();
let mockBitConfig: import('./generated').BitConfig = {
  active_provider: 'offline',
  max_results: 50,
  agreed_hosts: [],
  profiles: [
    {
      provider: 'openai',
      label: 'OpenAI',
      base_url: 'https://api.openai.com/v1',
      model: 'gpt-6-luna',
      has_api_key: false,
      requires_api_key: true,
      preset_models: ['gpt-6-luna'],
    },
    {
      provider: 'anthropic',
      label: 'Claude (Anthropic)',
      base_url: 'https://api.anthropic.com/v1',
      model: 'claude-sonnet-5-6',
      has_api_key: false,
      requires_api_key: true,
      preset_models: ['claude-sonnet-5-6', 'claude-haiku-5-5', 'claude-opus-5-6'],
    },
    {
      provider: 'gemini',
      label: 'Google Gemini',
      base_url: 'https://generativelanguage.googleapis.com/v1beta',
      model: 'gemini-3.5-flash-lite',
      has_api_key: false,
      requires_api_key: true,
      preset_models: ['gemini-3.5-flash-lite', 'gemini-3.8-flash'],
    },
    {
      provider: 'ollama',
      label: 'Ollama (Local)',
      base_url: 'http://localhost:11434',
      model: 'llama3.2',
      has_api_key: false,
      requires_api_key: false,
      preset_models: ['llama3.2', 'qwen2.5:7b', 'mistral', 'gemma3:4b'],
    },
    {
      provider: 'openai_compatible',
      label: 'Local OpenAI-Compatible',
      base_url: 'http://localhost:1234/v1',
      model: 'local-model',
      has_api_key: false,
      requires_api_key: false,
      preset_models: ['local-model'],
    },
    {
      provider: 'offline',
      label: 'Built-in Offline Assistant',
      base_url: '',
      model: 'built-in',
      has_api_key: false,
      requires_api_key: false,
      preset_models: ['built-in'],
    },
  ],
};

export function installDevMock() {
  // Test hooks (dev only): simulate plugging the card in/out, changing its
  // contents behind the app's back, and switching how it is connected.
  (window as any).__tauMock = {
    setPlanDelay: (ms: number) => { planDelayMs = ms; },
    setMounted: (value: boolean) => { mounted = value; },
    addCardAlbum: (title: string) => { cardAlbums = [...cardAlbums, { ...album('Test Artist', title, 3, 100, 2001) }]; },
    setConnection: (value: typeof connection) => { connection = value; },
    setMaxTracks: (value: number) => { maxTracks = value; },
    setPlanWarnings: (list: { code: string; message: string }[]) => { planWarnings = list; },
    lastOptions: () => lastOptions,
    lastRequest: () => lastRequest,
    failNext: (code: number, message: string, phase = 'copy') => { failNext = { code, message, phase }; },
    seedHistory,
    addOldEntries: (n: number, daysAgo: number) => { for (let i = 0; i < n; i++) addEntry({ state: 'completed', context: { card: 'Pocket', items: [] } }, nowSecs() - daysAgo * 86400 - i); },
    historyCount: () => history.length,
    addMockRoms: (names: string[]) => { mockAdded.push(...names); },
    resetMockRoms: () => { mockAdded.length = 0; mockGone.length = 0; },
  };
  // Test hook: `?connection=card_reader` or `?connection=unknown` in the URL.
  const query = new URLSearchParams(location.search);
  if (query.get('history') === 'seed') seedHistory();
  // ?big=2000 adds that many generated albums to the local library (to test long lists).
  for (let i = 0; i < Number(query.get('big') ?? 0); i++) sourceAlbums.push(album(`Artist ${String(i % 97).padStart(2, '0')}`, `Album ${String(i).padStart(4, '0')}`, 8, 100 + (i % 50), 2000));
  const wanted = query.get('connection');
  if (wanted === 'card_reader' || wanted === 'unknown') connection = wanted;
  // The mock fakes Tauri's IPC, so `__TAURI_INTERNALS__` exists; this flag tells the drag-and-drop helper to use the browser's own events.
  (window as unknown as { __TAU_MOCK__?: boolean }).__TAU_MOCK__ = true;
  mockIPC((cmd, args) => {
    if (cmd.startsWith('plugin:dialog|')) return (args as any)?.options?.directory ? LIBRARY : '/mock/cover.jpg';
    const h = handlers[cmd];
    if (!h) { console.warn(`[dev-mock] unmocked command: ${cmd}`); throw { code: 'E_MOCK', message: `No mock for ${cmd}` }; }
    return h(args);
  }, { shouldMockEvents: true });
}


function lumOf(hex: string) {
  const f = (x: number) => { const v = x / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const n = parseInt(hex.slice(1), 16);
  return 0.2126 * f((n >> 16) & 255) + 0.7152 * f((n >> 8) & 255) + 0.0722 * f(n & 255);
}
function appearanceCheckMock(t: { name: string; dark: any; light: any }) {
  const problems: string[] = []; const checks: any[] = [];
  if (!/^[A-Z0-9 _-]{1,15}$/.test(t.name)) problems.push('The name must be 1 to 15 characters: capital letters, digits, space, _ or - (the Pocket\'s font is capitals only).');
  if (['TAU', 'OCEAN', 'GREEN'].includes(t.name)) problems.push(`“${t.name}” is already a built-in theme; pick another name.`);
  for (const pol of ['dark', 'light'] as const) {
    const c = t[pol].colors;
    for (const [text, back, need] of [['text_primary', 'surface', 4.5], ['text_secondary', 'surface', 3.0]] as const) {
      const a = lumOf(c[text]), b = lumOf(c[back]);
      const worst = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      checks.push({ polarity: pol, text, against: back, worst, needed: need, ok: worst >= need, player: '0.8' });
      if (worst < need) problems.push(`${pol === 'dark' ? 'Dark' : 'Light'}: ${text.replace('_', ' ')} on ${back} is too faint (${worst.toFixed(2)}, needs ${need}).`);
    }
    const a = lumOf(c.on_accent), b = lumOf(c.splash_bar);
    const worst = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
    checks.push({ polarity: pol, text: 'on_accent', against: 'accent', worst, needed: 4.5, ok: true, player: '0.9' });
  }
  return { problems, checks, dark_snapped: { ...t.dark.colors }, light_snapped: { ...t.light.colors }, dark_accent: t.dark.colors.splash_bar, light_accent: t.light.colors.splash_bar };
}

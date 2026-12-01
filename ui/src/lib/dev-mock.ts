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
  mc('jotego.jtcps1', 'Capcom CPS1', 'jotego', 'jtcores', 'Arcade', 'Capcom', 1988, 'c68f02e', '2026-10-11', true),
  mc('coc.bublbobl', 'Bubble Bobble', 'coc', 'bublbobl', 'Arcade', 'Taito', 1986, '1.0.0', '2026-09-26', true),
  mc('spiritualized.GB', 'Game Boy', 'spiritualized', 'gb', 'Handheld', 'Nintendo', 1989, '1.2.1', '2026-08-14', false, { dock_supported: false }),
  mc('Mazamars312.PCE', 'PC Engine', 'Mazamars312', 'pce', 'Console', 'NEC', 1987, '2.0.3', '2025-12-01'),
  mc('zz.NoRelease', 'Unreleased', 'zz', 'none', 'Computer', 'Nobody', 2026, '', ''),
  ...['Amiga', 'C64', 'ZX Spectrum', 'NES', 'Genesis', 'Neo Geo', 'Atari 2600', 'Intellivision', 'Vectrex', 'MSX', 'CPC', 'Apple II'].map((n, i) =>
    mc(`pack.${n.replace(/\W/g, '')}`, n, 'pack', n.toLowerCase().replace(/\W/g, ''), i % 3 ? 'Computer' : 'Console', 'Various', 1977 + i * 2, `1.${i}.0`, `2025-0${1 + (i % 9)}-1${i % 9}`)),
];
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
  amiga: plat('amiga', 'Amiga', 'Computer', 'Commodore', 1985), _none: { id: '_none', name: 'No platform', category: '', manufacturer: '', year: 0, has_image: false },
};
const crow = (id: string, platform: string, version: string, missing = 0) => ({ id, shortname: id.split('.')[1], author: id.split('.')[0], version, platform, platforms: [platform], missing });
let mockRole = 'real'; const mockNotes: { id: string; card: string; stamp: string; core_id: string; shortname: string; version: string; package: string; package_sha256: string; bitstreams: [string, string][]; backup_dir: string; files_written: number; text: string; lint_overrides: string[]; results: unknown[]; results_at: string | null }[] = [{ id: '20261014100500-0', card: 'Pocket', stamp: '2026-10-14T10:05:00', core_id: 'alfatreze.TAU DEV 112', shortname: 'TAU DEV 112', version: '0.6.0', package: 'TAU_DEV_112.zip', package_sha256: 'a'.repeat(64), bitstreams: [['Cores/alfatreze.TAU DEV 112/bitstream.rbf_r', 'b'.repeat(64)]], backup_dir: '/backups/omega/20261014-1005', files_written: 12, lint_overrides: [] as string[], text: '', results: [], results_at: null }]; let mockSince: string | null = '2026-10-14T19:30:00'; let mockBuildsDir: string | null = null; let mockSchemes: { name: string; field: string; template: string }[] = [];
const mockValidate = (t: string): string | null => { if (!t.trim()) return 'The template is empty.'; const toks = [...t.matchAll(/\{(\w+)\}/g)].map((m) => m[1]); if (toks.some((x) => !['series', 'n', 'major', 'minor', 'patch', 'pre', 'any'].includes(x))) return 'A token is not known.'; if (/\}\{/.test(t)) return 'Two tokens touch. Put some text between them so Omega knows where one ends.'; if (!toks.some((x) => ['n', 'major', 'minor', 'patch', 'pre'].includes(x))) return 'Nothing here orders the builds. Add {n}, a SemVer token or {pre}.'; return null; };
const mockDisabled: { id: string; shortname: string; version: string; disabled_at: number; reasons: string[] }[] = [];
const mockRemovedCores = new Set<string>();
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
  return { id, shortname: row.shortname, author: row.author, description: `${row.shortname} for the Analogue Pocket.`, url: `https://example.org/${row.shortname}`, version: row.version, date_release: '2026-01-02', firmware_required: '1.1', dock_supported: true, link_port: false, sleep_supported: false, platforms: p, slots, has_icon: true, has_interact: true };
};
const fe = (rel: string, bytes: number, kind: string, slot: string | null, extra: Record<string, unknown> = {}) => ({ rel_path: rel, name: rel.split('/').pop()!, bytes, modified: 1767225600, kind, slot, game: null, taken: null, group: kind === 'Rom' ? 'Game data' : '', purpose: '', purpose_source: '', support: false, ...extra });
const mockRoms: string[] = ['Advance Wars (USA).gba', 'Boktai 2 (USA).gba', 'Golden Sun (USA).gba', 'Metroid Fusion (USA).gba', 'Mother 3.gba', 'Zelda - Minish Cap (USA).gba'];
let mockGbPalettes: string[] = ['Analogue Palettes/Analogue Green.pal'];
let mockBios = false; const mockAdded: string[] = []; const mockGone: string[] = [];
const filesFor = (id: string) => {
  const d = detailFor(id); const gba = id === 'Spiritualized.GBA';
  const roms = gba ? [...mockRoms, ...mockAdded].filter((n) => !mockGone.includes(n)).map((n) => fe(n, 8 * MB, 'Rom', 'Cartridge')).concat(mockBios ? [fe('gba_bios.bin', 16384, 'Bios', 'BIOS', { group: 'BIOS and system', support: true, purpose_source: 'known', purpose: 'The Game Boy Advance boot ROM (16 KB). The core needs it to start any game. Slot "BIOS": required, exactly 16 KB.' })] : []).sort((a, b) => a.name.localeCompare(b.name)) : [];
  const folder = (role: string, label: string, rel: string, entries: unknown[], exists = true) => ({ folder: { role, platform: d.platforms[0]?.id ?? '', label, rel_path: rel }, exists, entries, total_files: entries.length, total_bytes: (entries as { bytes: number }[]).reduce((a, e) => a + e.bytes, 0), truncated: false });
  const pid = d.platforms[0]?.id ?? '_none';
  return {
    folders: [
      folder('AssetsShared', `Shared by every ${d.platforms[0]?.name ?? ''} core`, `Assets/${pid}/common`, roms),
      folder('AssetsCore', `Only ${d.shortname}`, `Assets/${pid}/${id}`, gba ? [fe('C2C03.PAL', 192, 'Bios', 'VS Pal', { group: 'Palettes', support: true, purpose_source: 'core', purpose: 'Colour palette for Nintendo Vs. System arcade games (the RP2C03 picture chip). Only used when playing Vs. System games. Slot "VS Pal": optional, exactly 192 bytes, only this core reads it.' }), fe('mpu.bin', 31616, 'Other', null, { group: 'Other files', support: true, purpose_source: 'guess', purpose: "Not named in the core's file list. It is in the core's own folder, so the core or its helper firmware probably reads it directly." })] : [], !!gba),
      folder('SavesShared', `Saves shared by every ${d.platforms[0]?.name ?? ''} core`, `Saves/${pid}/common`, gba ? [fe('Boktai 2 (USA).sav', 65536, 'Save', 'Save RAM', { game: 'Boktai 2 (USA)' }), fe('Mother 3.sav', 131072, 'Save', 'Save RAM', { game: 'Mother 3' })] : []),
      folder('SaveStates', 'Save states', `Memories/Save States/${id}`, gba ? [fe('20260101_120000_USR_00000000_Boktai 2 (USA).sta', 900000, 'State', null, { game: 'Boktai 2 (USA)', taken: '2026-01-01 12:00:00' })] : []),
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
let prefs = { history_keep_last: 100, history_keep_days: 365, remove_mode: 'backup', backup_dir: null as string | null, remove_explained: false, slow_alert_suppressed: false, check_updates: true, update_notice_shown: true, card_marker: 'ask', core_disable: (() => { try { return localStorage.getItem('tau.mock.coreDisable') ?? 'never'; } catch { return 'never'; } })(), core_keep: {} as Record<string, string[]>, developer_tools: (() => { try { return localStorage.getItem('tau.mock.devTools') === '1'; } catch { return false; } })(), speeds: {} as Record<string, number>, connections: {} as Record<string, string>, omega_channel: 'auto', marketplace_default_source: 'openfpga-library', enabled_image_packs: ['spiritualized1997/openFPGA-Platform-Art-Set', 'dyreschlock/pocket-platform-images#home'], trim: { enabled: true, threshold_db10: -600, lead_margin_ms: 200, tail_margin_ms: 500, min_ms: 2000 }, convert: { enabled: true, mode: 'auto', max_rate: 48000, flac_bits: 24, reduce_playable: false, mp3: { vbr: 0 }, lame_path: null as string | null, lame_dir: null as string | null, analysis_cache: null as string | null, replaygain: 'add_missing' } };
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
let mockLibrarySources: import('./generated').LibrarySourceConfig[] = [
  {
    id: 'local-default',
    kind: 'local_vault',
    name: 'Local Host Vault',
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

let mockVaultItems: import('./generated').VaultItemRecord[] = [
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
    updated_at_unix: nowSecs() - 2500,
  },
];

let mockDerivations: import('./generated').DerivationRecipe[] = [];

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
    const mode = typeof window !== 'undefined' ? new URLSearchParams(window.location.search).get('card_cores') : null;
    if (mode === 'tau') return cores.filter((c) => !c.id.toLowerCase().startsWith('harpmudd.'));
    if (mode === 'harpmudd') return cores.filter((c) => !c.id.toLowerCase().startsWith('tau.'));
    if (mode === 'none') return cores.filter((c) => !c.id.toLowerCase().startsWith('tau.') && !c.id.toLowerCase().startsWith('harpmudd.'));
    return cores;
  },
  read_persisted_settings: () => [],
  describe_persisted_layout: () => ({ layout: 'v2', migrated_words: [], values: [{ group: 'Audio', label: 'Volume', value: 73, text: '73 of 100' }, { group: 'Audio', label: 'ReplayGain', value: 1, text: 'track' }, { group: 'Appearance', label: 'Colour index', value: 7, text: '7' }, { group: 'Appearance', label: 'Mode', value: 0, text: 'Dark' }, { group: 'Meters', label: 'Selected meter', value: 6, text: '6' }] }),
  read_check_summary: () => null,
  read_qr_report: () => null,
  list_screenshots: () => [],
  read_core_icon: () => `data:image/svg+xml;utf8,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="36" height="36"><circle cx="18" cy="18" r="12" fill="white"/></svg>')}`,
  read_platform_image: (a) => mockCardBanners[String(a.platform || '')] ?? DEFAULT_MOCK_BANNER,
  // A 1x1 grey PNG, so cover previews have something to show.
  read_image_data_url: () => 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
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
  diag_read: () => ({
    summary: '# Tau diagnostics\n\nmock summary',
    reading: {
      card: '/Volumes/Pocket', total_bytes: 64e9, free_bytes: 20e9, shots_examined: 12, notes: [],
      cores: [{ id: 'alfatreze.TAU_DEV_67', version: '0.6.0', date_release: '2026-09-30', platform: 'tau_dev_67', persist_path: 'Settings/x', check: { profile: 'USER CHECK', run: 5, verdict: 'some checks failed', passed: ['SDRAM window test'], failed: ['Playback counters'], worst_access_cycles: 373, cold_cycles_per_word: 31.6, late_underruns: 1, draw_stall_ms: 4, last_load_s: 1.2, library_error: 0, cold_error: 0, firmware_minor: 6 }, check_note: null, files: [], index: { tracks: 77, albums: 8, artists: 5, playlists: 2, build_id: 1 }, media_files: 120, media_bytes: 5e8 }],
      shots: [{ filename: '20261002_191502.png', captured_at: null, note: null, report: { format: 1, profile: 'USER CHECK', verdict: 'all checks passed', tests: [{ id: 0, name: 'SDRAM window test', result: 'PASS', value: 89, busy_permille: null, audio_full: null }], entries: {}, unknown: [] } }],
    },
  }),
  diag_zip: (a) => `${a.destDir}/tau-diagnostics-alfatreze.TAU_DEV_67-0.6.0-2026-10-03.zip`,
  appearance_plan_install: (a) => ({
    id: 'mock-plan', destination: `${a.mediaRoot}/tau-assets.bin`, bytes: 144, sha256: 'x', themes: ((a.themes ?? []) as { name: string }[]).map((t) => t.name), presets: [],
    existing: mockAssetsOnCard ? { bytes: 144, sha256: 'y', themes: ['OLDER'], other_sections: ['METR'], readable: true } : null,
    readers: [{ core_id: 'alfatreze.TAU', version: '0.6.0', declares_slot: true }], interrupted_install: false,
    warnings: mockAssetsOnCard ? ['The file already there also holds METR, which is not carried over: it will be gone after this install (the backup keeps it).'] : [],
  }),
  appearance_install: (a) => { mockAssetsOnCard = true; return { destination: `${a.mediaRoot}/tau-assets.bin`, bytes_written: 144, replaced: false, backup: a.backup ?? null }; },
  // the mock runs as a dev build (0.5.1-dev.1): Stable and Preview offer a switch, Dev and Automatic offer nothing
  omega_update_check: () => { if (prefs.omega_channel === 'stable') return { current: '0.5.1-dev.1', version: '0.5.0', notes: 'Release', date: null, channel: 'stable', switch: true }; if (prefs.omega_channel === 'preview') return { current: '0.5.1-dev.1', version: '0.5.1-preview.1', notes: 'Preview build', date: null, channel: 'preview', switch: true }; throw { code: 7, message: 'Development builds are updated by hand. Choose Preview or Stable above to follow releases.' }; },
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
    renames: [{ from: 'Beyoncé', to: 'Beyonce' }], playlist_fixes: [{ file: 'All.m3u', lines: 2 }], stubs_to_remove: 3, refused: null, nothing_to_do: false }),
  execute_library_refresh: () => ({ backup_dir: '/backups/refresh-rp', renamed: 1, playlists_rewritten: 1, stubs_removed: 3, before: { present: true, valid: true, tracks: 120, root: '', root_matches: false, missing_files: 120 }, after: { present: true, valid: true, tracks: 122, root: '/Assets/tau/common/', root_matches: true, missing_files: 0 }, index_path: '/x/tau-library.tdb', nothing_to_do: false }),
  rollback_library_refresh: () => null,
  card_marker_status: () => ({ setting: prefs.card_marker, is_card: true, present: prefs.card_marker === 'on' }),
  set_card_marker: (a) => { prefs.card_marker = a.setting; return { setting: a.setting, is_card: true, present: a.setting === 'on' }; },
  remove_card_marker: () => ({ setting: prefs.card_marker, is_card: true, present: false }),
  marketplace_catalog: () => {
    // Failure modes for checking the error states by hand: set window.__mkt = 'fail' | 'offline' in the console.
    const mode = (globalThis as { __mkt?: string }).__mkt;
    if (mode === 'fail') throw { code: 'E_IO', message: 'Could not reach the server. Are you offline?' };
    // `slow` keeps the skeleton on screen for a moment (set window.__mkt = 'slow').
    if (mode === 'slow') return new Promise((resolve) => setTimeout(() => resolve({ notes: [], catalog: { cores: marketCores }, source: 'Network', fetched: Math.floor(Date.now() / 1000) }), 1500));
    return { notes: [], catalog: { cores: marketCores }, source: mode === 'offline' ? { Offline: 'Could not reach the server. Are you offline?' } : 'Network', fetched: Math.floor(Date.now() / 1000) - (mode === 'offline' ? 3 * 86400 : 120) };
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
  card_role: () => (mockRole), set_card_role: (a) => { mockRole = a.test ? 'test' : 'real'; return mockRole; },
  builds_config: () => ({ dir: mockBuildsDir, builtin: [{ name: 'Name and number (TAU DEV 12)', field: 'shortname', template: '{series} {n}' }, { name: 'SemVer pre-release (0.6.0-alpha.3)', field: 'version', template: '{major}.{minor}.{patch}-{pre}' }, { name: 'SemVer (0.6.0)', field: 'version', template: '{major}.{minor}.{patch}' }], custom: mockSchemes }),
  set_builds_config: (a) => { for (const s of (a.custom as { name: string; template: string }[])) { if (!s.name.trim()) throw { code: 7, message: 'Every scheme needs a name.' }; const e = mockValidate(s.template); if (e) throw { code: 7, message: `${s.name}: ${e}` }; } mockBuildsDir = (a.dir as string | null) || null; mockSchemes = a.custom as typeof mockSchemes; return handlers.builds_config(a); },
  try_scheme: (a) => { const e = mockValidate(a.template as string); if (e) return { error: e, placement: null }; const text = (a.field === 'core_id' ? a.coreId : a.field === 'shortname' ? a.shortname : a.field === 'version' ? a.version : a.file) as string; const toks: string[] = []; const re = new RegExp('^' + (a.template as string).replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{(\w+)\}/g, (_m, t) => { toks.push(t); return t === 'series' || t === 'any' ? '(.+?)' : t === 'pre' ? '([0-9A-Za-z.-]+)' : '(\\d+)'; }) + '$', 'i'); const m = re.exec(text.trim()); if (!m) return { error: null, placement: null }; const g = (t: string) => { const i = toks.indexOf(t); return i < 0 ? null : m[i + 1]; }; return { error: null, placement: { scheme: 'try', series: (g('series') ?? (a.coreId as string)).toLowerCase(), order: [+(g('major') ?? 0), +(g('minor') ?? 0), +(g('patch') ?? 0), +(g('n') ?? 0)], pre: g('pre') } }; },
  builds_list: () => { if (!mockBuildsDir) throw { code: 7, message: 'Choose the folder your builds are in first.' }; const e = (file: string, short: string, ver: string, n: number, extra: Record<string, unknown> = {}) => ({ path: `${mockBuildsDir}/${file}`, kind: file.endsWith('.zip') ? 'zip' : 'folder', file, core_id: `alfatreze.${short}`, shortname: short, version: ver, date_release: '2026-10-14', bytes: 4.8 * MB, modified: 1792000000 + n, placement: { scheme: 'Name and number (TAU DEV 12)', series: 'tau dev', order: [0, 0, 0, n], pre: null }, lint_errors: 0, lint_warnings: 0, error: null, ...extra }); return { dir: mockBuildsDir, rows: [
      { entry: e('TAU_DEV_113.zip', 'TAU DEV 113', '0.6.0', 113, { lint_warnings: 1 }), relation: 'newer', older: [{ id: 'alfatreze.TAU DEV 111', shortname: 'TAU DEV 111', version: '0.6.0' }, { id: 'alfatreze.TAU DEV 112', shortname: 'TAU DEV 112', version: '0.6.0' }] },
      { entry: e('TAU_DEV_112.zip', 'TAU DEV 112', '0.6.0', 112), relation: 'same', older: [{ id: 'alfatreze.TAU DEV 111', shortname: 'TAU DEV 111', version: '0.6.0' }] },
      { entry: e('TAU_DEV_110', 'TAU DEV 110', '0.6.0', 110), relation: 'not_installed', older: [{ id: 'alfatreze.TAU DEV 111', shortname: 'TAU DEV 111', version: '0.6.0' }, { id: 'alfatreze.TAU DEV 112', shortname: 'TAU DEV 112', version: '0.6.0' }, { id: 'alfatreze.TAU DEV 105', shortname: 'TAU DEV 105', version: '0.6.0' }] },
      { entry: { ...e('weird.zip', 'Weird', '1.0', 0), placement: null, lint_errors: 1 }, relation: 'not_installed', older: [] },
      { entry: { ...e('broken.zip', '', '', 0), core_id: '', placement: null, bytes: 0, error: 'This zip has no core.json.' }, relation: 'not_installed', older: [] },
    ] }; },
  build_zip: (a) => a.path as string,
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
  results_scan: () => { const t = (id: number, name: string, result: string, value = 0) => ({ id, name, result, value, busy_permille: null, audio_full: null });
    const rep = (profile: string, tests: ReturnType<typeof t>[], fw: string, underruns: number) => ({ format: 1, profile, tests, unknown: [], verdict: tests.some((x) => x.result === 'FAIL') ? 'some checks failed' : 'all checks passed', entries: { build: { firmware: fw, bitstream: 'bs-5', flags: 0, heap_gap: 9000 }, audio: { late_underruns: underruns, audio_full: true, stall_ms: 0, window_s: 30 } } });
    const shot = (name: string, at: string, report: unknown, _since: boolean, problem: string | null = null) => ({ filename: name, path: `/Volumes/Pocket/Memories/Screenshots/${name}`, captured_at: at, bytes: 40000, since_install: !mockSince || at >= mockSince, report, problem });
    const shots = [
      shot('20261014_201500.png', '2026-10-14T20:15:00', rep('STANDARD', [t(1, 'SDRAM window', 'PASS', 89), t(2, 'Track changes', 'FAIL'), t(3, 'Blit storm', 'PASS', 150)], 'fw-0.6.0+b2', 2), true),
      shot('20261014_201000.png', '2026-10-14T20:10:00', null, true),
      shot('20261014_200500.png', '2026-10-14T20:05:00', null, true, 'The pixel grid is damaged: 3 cells could not be read.'),
      shot('20261014_190000.png', '2026-10-14T19:00:00', rep('STANDARD', [t(1, 'SDRAM window', 'PASS', 89), t(2, 'Track changes', 'FAIL'), t(3, 'Blit storm', 'PASS', 150)], 'fw-0.6.0+b1', 0), false),
      shot('20261013_100000.png', '2026-10-13T10:00:00', rep('FULL', [t(1, 'SDRAM window', 'PASS', 89)], 'fw-0.6.0+b1', 0), false),
    ];
    const runs = [{ profile: 'STANDARD', latest: shots[0].filename, previous: shots[3].filename, since_install: shots[0].since_install, diff: [{ kind: 'build', label: 'Firmware', before: 'fw-0.6.0+b1', after: 'fw-0.6.0+b2', change: 'changed' }, { kind: 'metric', label: 'Late underruns', before: '0', after: '2', change: 'worse' }] }, { profile: 'FULL', latest: shots[4].filename, previous: null, since_install: shots[4].since_install, diff: [] }];
    return { since: mockSince, shots, runs }; },
  set_last_install: (a) => { mockSince = (a.stamp as string | null) ?? null; return null; },
  run_notes_list: () => mockNotes.map((n) => ({ ...n })),
  run_note_record: (a) => { const n = { lint_overrides: a.lintOverrides ?? [], id: `2026${mockNotes.length}-0`, card: 'Pocket', stamp: a.stamp, core_id: 'someone.Unlisted', shortname: 'Unlisted', version: '1.0.0', package: (a.zip as string).split('/').pop(), package_sha256: 'e'.repeat(64), bitstreams: [['Cores/someone.Unlisted/bitstream.rbf_r', 'f'.repeat(64)]], backup_dir: a.backupDir, files_written: a.filesWritten, text: '', results: [], results_at: null }; mockNotes.unshift(n as never); return n; },
  run_note_text: (a) => { const n = mockNotes.find((x) => x.id === a.id)!; n.text = a.text as string; return { ...n }; },
  run_note_delete: (a) => { const i = mockNotes.findIndex((x) => x.id === a.id); if (i >= 0) mockNotes.splice(i, 1); return null; },
  run_note_attach: (a) => { const n = mockNotes.find((x) => x.id === a.id)!; n.results = [{ profile: 'STANDARD', captured_at: '2026-10-14T20:15:00', verdict: 'some checks failed', failing: ['Track changes'], firmware: 'fw-0.6.0+b2', bitstream: 'bs-5', changes: [{ kind: 'metric', label: 'Late underruns', before: '0', after: '2', change: 'worse' }] }] as never; n.results_at = a.now as string; return { ...n }; },
  run_note_report: (a) => { const n = mockNotes.find((x) => x.id === a.id)!; return `# ${n.shortname} ${n.version} on Pocket\n\n- Installed: ${n.stamp.replace('T', ' ')}\n- Package: \`${n.package}\`\n\n## Note\n\n${n.text || '(none)'}\n`; },
  run_note_export: () => '/Users/dev/reports/run-Unlisted-1.md',
  lint_package: (a) => { const z = a.zip as string; const bad = /weird/.test(z); const warn = /warny/.test(z); const f = bad ? [{ id: 'L09', severity: 'Error', message: 'The bitstream file bitstream.rbf_r is missing or empty.', rule: 'core.json cores[].filename names the bitstream', fix: 'Add the converted bitstream next to core.json.' }] : warn ? [{ id: 'L05', severity: 'Warning', message: 'The description is 71 characters; the documented limit is 63.', rule: 'Analogue core.json: description at most 63 characters', fix: 'Shorten the description.' }] : []; return { core_id: 'x.Y', findings: f, errors: bad ? 1 : 0, warnings: warn ? 1 : 0, notes: 0 }; },
  check_source: (a) => { const t = a.path as string; const bad = /weird/.test(t); const f = bad ? [{ id: 'L09', severity: 'Error', message: 'The bitstream file bitstream.rbf_r is missing or empty.', rule: 'core.json cores[].filename names the bitstream', fix: 'Add the converted bitstream next to core.json.' }, { id: 'L04', severity: 'Warning', message: 'description is 71 characters; the documented limit is 63.', rule: 'Analogue core.json: description at most 63 characters', fix: 'Shorten description to 63 characters or fewer.' }] : []; return { title: t.split('/').pop(), lint: { core_id: 'x.Y', findings: f, errors: bad ? 1 : 0, warnings: bad ? 1 : 0, notes: 0 }, symptoms: [] }; },
  check_installed: (a) => { const id = a.coreId as string; const sym = id === 'solo.Thing' ? [{ id: 'M4', severity: 'Error', message: 'The folder is named solo.Thing, but core.json says Solo.Thing.', rule: 'Analogue docs: the Pocket lists only valid cores in Cores/<author>.<shortname>, from its menu cache', fix: 'Rename the folder to Solo.Thing, or fix author and shortname in core.json.' }, { id: 'M7', severity: 'Warning', message: "The Pocket's menu cache (System/corelist_cache.bin) is older than this core's files, so the menu may not have been rebuilt since it was installed.", rule: 'Analogue docs: the Pocket lists only valid cores in Cores/<author>.<shortname>, from its menu cache', fix: 'Clear the five menu cache files in System (an Omega install does this for you); the Pocket rebuilds its menu on the next start.' }] : []; return { title: id, lint: { core_id: id, findings: [], errors: 0, warnings: 0, notes: 0 }, symptoms: sym }; },
  check_card: () => [{ id: 'agg23.SNES', shortname: 'SNES', errors: 0, warnings: 0, notes: 0 }, { id: 'Spiritualized.GBA', shortname: 'GBA', errors: 0, warnings: 1, notes: 0 }, { id: 'solo.Thing', shortname: 'Thing', errors: 1, warnings: 0, notes: 0 }],
  carry_candidates: (a) => { const old = a.older as [string, string][]; if (!old.length) return []; const out: unknown[] = [{ kind: 'folder', from_id: old[0][0], from_name: old[0][1], platform: 'tau', source_rel: `Assets/tau/${old[0][0]}`, dest_rel: `Assets/tau/${a.newId}`, files: 14, bytes: 52 * MB, note: `${old[0][1]} kept these files in its own folder; the new build reads Assets/tau/${a.newId}.` }]; if (old[1]) out.push({ kind: 'shared', from_id: old[1][0], from_name: old[1][1], platform: 'tau', source_rel: '', dest_rel: '', files: 0, bytes: 0, note: `${old[1][1]} and the new build read the same music library (Assets/tau/common): nothing to carry.` }); if (old[2]) out.push({ kind: 'library', from_id: old[2][0], from_name: old[2][1], platform: 'tau_old', source_rel: 'Assets/tau_old/common', dest_rel: 'Assets/tau/common', files: 120, bytes: 900 * MB, note: `${old[2][1]} reads another library. Copying it rebuilds the index with the right root path.` }); return out; },
  carry_plan: (a) => ({ id: `carry-${a.fromId}`, source_rel: `Assets/${a.platform}/${a.fromId}`, dest_rel: `Assets/${a.platform}/${a.toId}`, items: [{ rel: 'a.bin', bytes: 4 * MB, state: 'new' }, { rel: 'b.bin', bytes: 4 * MB, state: 'new' }, { rel: 'c.pal', bytes: 192, state: 'identical' }, { rel: 'd.cfg', bytes: 10, state: 'different' }], new_files: 2, identical: 1, different: 1, bytes_to_write: 8 * MB, blocked: null }),
  carry_execute: () => ({ copied: 2, identical: 1, left_different: 1, bytes_written: 8 * MB }),
  plan_core_copy: () => ({ id: 'cc1', new_files: 120, updates: 0, unchanged: 0, bytes_to_write: 900 * MB, art_sidecars: 0, art_sidecar_previews: [], warnings: [] }),
  execute_core_copy: () => ({ plan_id: 'cc1', copied: 120, unchanged: 0, bytes_written: 900 * MB, deleted: 0, art_sidecars_written: 0, converted: 0, replaygain_tagged: 0, index_path: '/Volumes/Pocket/Assets/tau/common/tau-library.tdb', index_sha256: 'a'.repeat(64), warnings: [] }),
  builder_template_info: (a) => { const t = a.source as { kind: string; id?: string; path?: string }; const id = t.kind === 'card' ? t.id! : 'alfatreze.TAU DEV 112'; const short = id.split('.').slice(1).join('.') || 'Core'; return { core_id: id, shortname: t.kind === 'card' && id === 'Spiritualized.GBA' ? 'GBA DEV 1' : short, author: id.split('.')[0], version: '0.6.0-alpha.3', description: 'Test build of the player', platforms: ['tau'] }; },
  builder_template_view: (a) => { const t = a.source as { kind: string; id?: string }; const id = t.kind === 'card' ? t.id! : 'alfatreze.TAU DEV 112'; const author = id.split('.')[0]; const short = t.kind === 'card' && id === 'Spiritualized.GBA' ? 'GBA DEV 1' : (id.split('.').slice(1).join('.') || 'Core'); const full = `${author}.${short}`;
    return { core_id: full, shortname: short, author, description: 'Test build of the player', url: `https://example.org/${short}`, version: '0.6.0-alpha.3', date_release: '2026-10-14', firmware_required: '1.1', dock_supported: true, link_port: false, sleep_supported: null, platform_ids: ['gba'], platform: { id: 'gba', name: 'Game Boy Advance', category: 'Handheld', manufacturer: 'Nintendo', year: 2001 },
      files: [[`Cores/${full}/audio.json`, 120], [`Cores/${full}/core.json`, 900], [`Cores/${full}/data.json`, 800], [`Cores/${full}/icon.bin`, 2592], [`Cores/${full}/interact.json`, 1500], ['Platforms/_images/gba.bin', 169620], ['Platforms/gba.json', 160]], icon: thumb('icon-' + short), banner: thumb('banner-gba') }; },
  builder_preview_image: (a) => thumb(`${a.kind}-${a.path}-${a.fit}`),
  builder_next_name: (a) => { const t = a.text as string; let m = /^(.*\D)(\d+)$/.exec(t); if (a.field === 'version') { m = /^(.*\D)(\d+)$/.exec(t); } return m ? { scheme: a.field === 'version' ? 'SemVer pre-release (0.6.0-alpha.3)' : 'Name and number (TAU DEV 12)', next: m[1] + String(+m[2] + 1).padStart(m[2].length, '0') } : null; },
  builder_plan: (a) => { const sp = a.spec as { rbf: string; shortname: string; version: string; icon_png: string | null; extra: { dest: string }[]; edits?: { author: string | null; banner: { path: string } | null; platform: { id: string } | null } }; if (/\.sof$/i.test(sp.rbf)) throw { code: 55, message: 'A .sof is the JTAG programming file. Choose the raw binary file Quartus writes to output_files (.rbf): turn on Raw Binary File in Programming Files.' }; if (/\.rbf_r$/i.test(sp.rbf)) throw { code: 55, message: 'This is already a converted bitstream (.rbf_r). Choose the raw .rbf from Quartus: converting twice makes a bitstream the Pocket cannot load.' }; if (!sp.shortname.trim()) throw { code: 55, message: 'Give the build a shortname.' };
    const id = `${sp.edits?.author?.trim() || 'alfatreze'}.${sp.shortname.trim()}`; const f = (rel: string, bytes: number, origin: string) => ({ rel, bytes, origin, sha256: rel.length.toString(16).padStart(2, '0').repeat(32) });
    const files = [f(`Cores/${id}/core.json`, 1200, 'generated'), f(`Cores/${id}/data.json`, 800, 'template'), f(`Cores/${id}/bitstream.rbf_r`, 4194304, 'bitstream'), ...(sp.icon_png ? [f(`Cores/${id}/icon.bin`, 2592, 'icon')] : []), ...(sp.edits?.platform ? [f(`Platforms/${sp.edits.platform.id}.json`, 170, 'generated')] : []), ...(sp.edits?.banner ? [f('Platforms/_images/gba.bin', 169620, 'banner')] : []), ...sp.extra.map((e) => f(e.dest.replace('{id}', id), 3, 'extra'))];
    const bad = /bad/i.test(sp.shortname); const lint = { core_id: id, errors: bad ? 1 : 0, warnings: 1, notes: 0, findings: [...(bad ? [{ id: 'L11', severity: 'Error', message: 'audio.json is missing from the package.', rule: 'Analogue docs: the core folder holds seven JSON files', fix: 'Add it.' }] : []), { id: 'L04', severity: 'Warning', message: 'description is 71 characters; the documented limit is 63.', rule: 'Analogue core.json: description at most 63 characters', fix: 'Shorten description to 63 characters or fewer.' }] };
    return { core_id: id, files, raw_sha256: 'a'.repeat(64), converted_sha256: 'b'.repeat(64), bitstream_bytes: 4194304, lint, blocked: bad ? 'The core check found an error: audio.json is missing from the package. Add it.' : null }; },
  builder_build: (a) => { const sp = a.spec as { shortname: string }; const plan = handlers.builder_plan(a) as { core_id: string }; const dir = (a.outDir as string | null) || mockBuildsDir; if (!dir) throw { code: 7, message: 'Choose the folder to build into (the build folder on the Builds page is the usual one).' }; if (/dup/i.test(sp.shortname)) throw { code: 55, message: `${plan.core_id}.zip already exists in that folder. Change the shortname or choose another folder: a build is never overwritten.` }; return { zip: `${dir}/${plan.core_id}.zip`, record: `${dir}/${plan.core_id}.zip.build.json`, zip_bytes: 3.1 * MB, zip_sha256: 'c'.repeat(64), plan }; },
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
  persist_names: () => ({ 16: 'Halcyon EQ preset' }),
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
  game_art_set_override: (a) => {
    const plat = String(a.platformId || '').trim().toLowerCase();
    const rom = String(a.romName || '').trim();
    const key = mockGameKey(plat, rom);
    const isLocal = !!a.sourcePath;
    const kind = (a.libretroKind || 'boxart') as import('./types').GameArtKind;
    const label = isLocal ? (String(a.sourcePath).split('/').pop() || stripExt(rom)) : String(a.libretroName || stripExt(rom));
    const res: import('./types').GameArtResult = {
      rom_name: rom,
      platform_id: plat,
      game_key: key,
      data_url: mockGameCoverSvg(label, isLocal ? 'custom file' : `${kind} override`, isLocal ? '#f4a261' : '#8ecae6'),
      kind,
      source: isLocal ? 'override_local' : 'override_libretro',
      matched_name: label,
      libretro_system: a.libretroSystem ? String(a.libretroSystem) : null,
      has_override: true,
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
      if (l.includes('golden sun') || l.includes('mother')) return 'RPG';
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
    const genre = l.includes('advance wars') ? 'Strategy' : (l.includes('golden sun') || l.includes('mother')) ? 'RPG' : l.includes('zelda') ? 'Adventure' : 'Action';
    const developer = l.includes('advance wars') ? 'Intelligent Systems' : l.includes('golden sun') ? 'Camelot' : l.includes('boktai') ? 'Kojima Productions' : 'Nintendo R&D1';
    const publisher = 'Nintendo';
    const year = l.includes('boktai') ? '2004' : l.includes('mother 3') ? '2006' : '2002';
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
  get_prefs: () => ({ ...prefs, default_backup_dir: '~/Library/Application Support/Tau Omega/removed-backups', reports_dir: '~/Library/Application Support/Tau Omega/reports' }),
  set_prefs: (a) => { prefs = { ...a.prefs }; return { ...prefs, default_backup_dir: '~/Library/Application Support/Tau Omega/removed-backups', reports_dir: '~/Library/Application Support/Tau Omega/reports' }; },
  plan_sync: () => ({ id: 'mock-plan-1', new_files: 42, updates: 5, unchanged: 7133, bytes_to_write: 412_000_000, art_sidecars: 3, art_sidecar_previews: [], warnings: [] }),
  compare_media: () => ({ left: '/mock/a', right: '/mock/b', only_left: 2, only_right: 1, different: 1, identical: 10, differences: [{ relative: 'Music/x.mp3', state: 'only_left', left_bytes: 4e6, right_bytes: null }] }),
  cancel_job: () => null,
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
  core_modules_list: () => ([]),
  library_sources_list: () => mockLibrarySources,
  library_sources_upsert: (a) => {
    const src = a.source as import('./generated').LibrarySourceConfig;
    const idx = mockLibrarySources.findIndex((s) => s.id === src.id);
    if (idx >= 0) mockLibrarySources[idx] = src;
    else mockLibrarySources = [...mockLibrarySources, src];
    return null;
  },
  library_sources_delete: (a) => {
    mockLibrarySources = mockLibrarySources.filter((s) => s.id !== String(a.id));
    return null;
  },
  vault_scan_source: (a) => {
    const id = String(a.sourceId);
    const compute = !!a.computeHashes;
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
    return mockVaultItems.filter((it) => it.source_id === id);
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
    const fmt = /\.ips$/i.test(patchName) ? 'ips' : /\.ups$/i.test(patchName) ? 'ups' : 'bps';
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
    const existing = mockCardBindings.get(key) ?? null;
    const candidates: import('./generated').DetectionCandidate[] = /dspico/i.test(key)
      ? [{
          hardware_id: 'dspico',
          stack_id: 'pico_loader',
          confidence: 'high',
          reasons: ['Found /_picoboot.nds', 'Found /_pico/picoLoader9.bin', 'Found /_pico/aplist.bin'],
        }]
      : /blank/i.test(key)
        ? []
        : [{
            hardware_id: isGameBubMode ? 'game_bub' : 'analogue_pocket',
            stack_id: null,
            confidence: 'high',
            reasons: ['Found system cores directory'],
          }];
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
  card_inspect_target: (a) => {
    const card = String(a.card || CARD).replace(/\/+$/, '');
    return inspectMockTarget(card, mockCardBindings.get(card) ?? null);
  },
  card_list_bindings: () => [...mockCardBindings.values()],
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
  save_sync_plan: () => ({
    state: 'card_newer',
    recommended_direction: 'card_to_vault',
    card_sha256: 'aaaa1111'.repeat(8),
    vault_sha256: 'bbbb2222'.repeat(8),
    base_sha256: 'bbbb2222'.repeat(8),
    card_bytes: 524_288,
    vault_bytes: 65_536,
    normalized_bytes: 65_536,
    note: 'Card changed since last sync while Vault matches baseline (normalized across formats).',
  }),
  save_sync_execute: () => ({
    state: 'in_sync',
    recommended_direction: 'noop',
    card_sha256: 'aaaa1111'.repeat(8),
    vault_sha256: 'aaaa1111'.repeat(8),
    base_sha256: 'aaaa1111'.repeat(8),
    card_bytes: 65_536,
    vault_bytes: 65_536,
    normalized_bytes: 65_536,
    note: 'Card and Vault saves match byte-for-byte after format normalization.',
  }),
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
  if (['TAU', 'OCEAN'].includes(t.name)) problems.push(`“${t.name}” is already a built-in theme; pick another name.`);
  for (const pol of ['dark', 'light'] as const) {
    const c = t[pol].colors;
    for (const [text, back, need] of [['text_primary', 'surface', 4.5], ['text_secondary', 'surface', 3.0]] as const) {
      const a = lumOf(c[text]), b = lumOf(c[back]);
      const worst = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      checks.push({ polarity: pol, text, against: back, worst, needed: need, ok: worst >= need });
      if (worst < need) problems.push(`${pol === 'dark' ? 'Dark' : 'Light'}: ${text.replace('_', ' ')} on ${back} is too faint (${worst.toFixed(2)}, needs ${need}).`);
    }
  }
  return { problems, checks, dark_snapped: { ...t.dark.colors }, light_snapped: { ...t.light.colors } };
}

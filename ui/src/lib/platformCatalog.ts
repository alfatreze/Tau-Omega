/**
 * Canonical platform metadata, alias normalization, and flat-vector hardware illustrations
 * for the Library Platform Browser and Systems navigation.
 */

export type PlatformCategory = 'Handheld' | 'Console' | 'Computer' | 'Arcade' | 'Other';

export interface PlatformMeta {
  id: string;
  name: string;
  shortName: string;
  manufacturer: string;
  category: PlatformCategory;
  year?: number;
  aliases: string[];
}

const CATALOG_LIST: PlatformMeta[] = [
  // ---- Handhelds ----
  { id: 'gb', name: 'Game Boy', shortName: 'GB', manufacturer: 'Nintendo', category: 'Handheld', year: 1989, aliases: ['dmg', 'gameboy'] },
  { id: 'gbc', name: 'Game Boy Color', shortName: 'GBC', manufacturer: 'Nintendo', category: 'Handheld', year: 1998, aliases: ['gameboy color'] },
  { id: 'gba', name: 'Game Boy Advance', shortName: 'GBA', manufacturer: 'Nintendo', category: 'Handheld', year: 2001, aliases: ['gameboy advance'] },
  { id: 'nds', name: 'Nintendo DS', shortName: 'NDS', manufacturer: 'Nintendo', category: 'Handheld', year: 2004, aliases: ['ds', 'dspico', 'nintendo ds'] },
  { id: '3ds', name: 'Nintendo 3DS', shortName: '3DS', manufacturer: 'Nintendo', category: 'Handheld', year: 2011, aliases: ['n3ds', 'nintendo 3ds', 'nintendo3ds'] },
  { id: 'gg', name: 'Sega Game Gear', shortName: 'GG', manufacturer: 'Sega', category: 'Handheld', year: 1990, aliases: ['gamegear', 'game gear'] },
  { id: 'psp', name: 'PlayStation Portable', shortName: 'PSP', manufacturer: 'Sony', category: 'Handheld', year: 2004, aliases: [] },
  { id: 'lynx', name: 'Atari Lynx', shortName: 'Lynx', manufacturer: 'Atari', category: 'Handheld', year: 1989, aliases: ['atarilynx'] },
  { id: 'ngp', name: 'Neo Geo Pocket', shortName: 'NGP', manufacturer: 'SNK', category: 'Handheld', year: 1998, aliases: [] },
  { id: 'ngpc', name: 'Neo Geo Pocket Color', shortName: 'NGPC', manufacturer: 'SNK', category: 'Handheld', year: 1999, aliases: [] },
  { id: 'ws', name: 'WonderSwan', shortName: 'WS', manufacturer: 'Bandai', category: 'Handheld', year: 1999, aliases: [] },
  { id: 'wsc', name: 'WonderSwan Color', shortName: 'WSC', manufacturer: 'Bandai', category: 'Handheld', year: 2000, aliases: [] },
  { id: 'vb', name: 'Virtual Boy', shortName: 'VB', manufacturer: 'Nintendo', category: 'Handheld', year: 1995, aliases: ['virtualboy'] },
  { id: 'poke_mini', name: 'Pokémon Mini', shortName: 'Mini', manufacturer: 'Nintendo', category: 'Handheld', year: 2001, aliases: ['pokemini', 'pokemonmini'] },
  { id: 'gamate', name: 'Gamate', shortName: 'Gamate', manufacturer: 'Bit Corp', category: 'Handheld', year: 1990, aliases: [] },
  { id: 'supervision', name: 'Watara Supervision', shortName: 'Supervision', manufacturer: 'Watara', category: 'Handheld', year: 1992, aliases: ['watara'] },

  // ---- Consoles ----
  { id: 'nes', name: 'Nintendo Entertainment System', shortName: 'NES', manufacturer: 'Nintendo', category: 'Console', year: 1983, aliases: ['famicom', 'fc', 'fds'] },
  { id: 'snes', name: 'Super Nintendo Entertainment System', shortName: 'SNES', manufacturer: 'Nintendo', category: 'Console', year: 1990, aliases: ['sfc', 'super_famicom', 'super nintendo'] },
  { id: 'n64', name: 'Nintendo 64', shortName: 'N64', manufacturer: 'Nintendo', category: 'Console', year: 1996, aliases: [] },
  { id: 'gamecube', name: 'Nintendo GameCube', shortName: 'GC', manufacturer: 'Nintendo', category: 'Console', year: 2001, aliases: ['gc', 'ngc', 'gamecube'] },
  { id: 'wii', name: 'Nintendo Wii', shortName: 'Wii', manufacturer: 'Nintendo', category: 'Console', year: 2006, aliases: ['nintendo wii'] },
  { id: 'switch', name: 'Nintendo Switch', shortName: 'Switch', manufacturer: 'Nintendo', category: 'Console', year: 2017, aliases: ['nsw', 'nintendo switch', 'nintendoswitch'] },
  { id: 'genesis', name: 'Sega Mega Drive / Genesis', shortName: 'Genesis', manufacturer: 'Sega', category: 'Console', year: 1988, aliases: ['md', 'megadrive', 'mega drive'] },
  { id: 'sms', name: 'Sega Master System / Mark III', shortName: 'SMS', manufacturer: 'Sega', category: 'Console', year: 1985, aliases: ['master_system', 'master system', 'mark iii'] },
  { id: 'segacd', name: 'Sega CD', shortName: 'Sega CD', manufacturer: 'Sega', category: 'Console', year: 1991, aliases: ['mega_cd', 'megacd'] },
  { id: '32x', name: 'Sega 32X', shortName: '32X', manufacturer: 'Sega', category: 'Console', year: 1994, aliases: ['sega32x'] },
  { id: 'saturn', name: 'Sega Saturn', shortName: 'Saturn', manufacturer: 'Sega', category: 'Console', year: 1994, aliases: [] },
  { id: 'dreamcast', name: 'Sega Dreamcast', shortName: 'DC', manufacturer: 'Sega', category: 'Console', year: 1998, aliases: ['dc'] },
  { id: 'ps1', name: 'PlayStation', shortName: 'PS1', manufacturer: 'Sony', category: 'Console', year: 1994, aliases: ['psx', 'ps'] },
  { id: 'ps2', name: 'PlayStation 2', shortName: 'PS2', manufacturer: 'Sony', category: 'Console', year: 2000, aliases: ['playstation 2'] },
  { id: 'pce', name: 'PC Engine / TurboGrafx-16', shortName: 'PCE', manufacturer: 'NEC', category: 'Console', year: 1987, aliases: ['tg16', 'turbografx', 'pcecd', 'pce_cd'] },
  { id: 'a2600', name: 'Atari 2600', shortName: '2600', manufacturer: 'Atari', category: 'Console', year: 1977, aliases: ['atari2600', '2600'] },
  { id: 'a5200', name: 'Atari 5200', shortName: '5200', manufacturer: 'Atari', category: 'Console', year: 1982, aliases: ['atari5200', '5200'] },
  { id: 'a7800', name: 'Atari 7800', shortName: '7800', manufacturer: 'Atari', category: 'Console', year: 1986, aliases: ['atari7800', '7800'] },
  { id: 'intv', name: 'Intellivision', shortName: 'INTV', manufacturer: 'Mattel', category: 'Console', year: 1979, aliases: ['intellivision'] },
  { id: 'coleco', name: 'ColecoVision', shortName: 'Coleco', manufacturer: 'Coleco', category: 'Console', year: 1982, aliases: ['colecovision'] },
  { id: 'vectrex', name: 'Vectrex', shortName: 'Vectrex', manufacturer: 'GCE', category: 'Console', year: 1982, aliases: [] },
  { id: 'creativision', name: 'CreatiVision', shortName: 'CreatiVision', manufacturer: 'VTech', category: 'Console', year: 1981, aliases: [] },
  { id: 'pico8', name: 'PICO-8', shortName: 'PICO-8', manufacturer: 'Lexaloffle', category: 'Console', year: 2015, aliases: ['pico-8'] },

  // ---- Computers ----
  { id: 'dos', name: 'DOS', shortName: 'DOS', manufacturer: 'IBM PC', category: 'Computer', year: 1981, aliases: ['msdos', 'pc'] },
  { id: 'scummvm', name: 'ScummVM', shortName: 'ScummVM', manufacturer: 'ScummVM', category: 'Computer', year: 2001, aliases: ['scumm'] },
  { id: 'c64', name: 'Commodore C64 / 128', shortName: 'C64', manufacturer: 'Commodore', category: 'Computer', year: 1982, aliases: ['commodore64', 'c128'] },
  { id: 'amiga', name: 'Commodore Amiga', shortName: 'Amiga', manufacturer: 'Commodore', category: 'Computer', year: 1985, aliases: ['minimig'] },
  { id: 'amstrad', name: 'Amstrad CPC', shortName: 'CPC', manufacturer: 'Amstrad', category: 'Computer', year: 1984, aliases: ['cpc', 'amstrad_cpc'] },
  { id: 'msx', name: 'MSX', shortName: 'MSX', manufacturer: 'ASCII / Microsoft', category: 'Computer', year: 1983, aliases: ['msx2'] },
  { id: 'mac', name: 'Macintosh', shortName: 'Mac', manufacturer: 'Apple', category: 'Computer', year: 1984, aliases: ['macintosh', 'maclc'] },
  { id: 'trs80', name: 'TRS-80', shortName: 'TRS-80', manufacturer: 'Tandy', category: 'Computer', year: 1977, aliases: ['coco'] },

  // ---- Arcade ----
  { id: 'arcade', name: 'Arcade', shortName: 'Arcade', manufacturer: 'Various', category: 'Arcade', aliases: ['mame', 'fba', 'fbneo', 'cps1', 'cps2'] },
  { id: 'neogeo', name: 'Neo Geo', shortName: 'Neo Geo', manufacturer: 'SNK', category: 'Arcade', year: 1990, aliases: ['ng', 'aes', 'mvs'] },
];

export const ALL_CATALOG_PLATFORMS: readonly PlatformMeta[] = CATALOG_LIST;

const BY_KEY = new Map<string, PlatformMeta>();
for (const entry of CATALOG_LIST) {
  BY_KEY.set(entry.id, entry);
  for (const alias of entry.aliases) {
    BY_KEY.set(alias.toLowerCase(), entry);
  }
}

export function resolvePlatformMeta(id: string | null | undefined): PlatformMeta {
  const clean = (id ?? '').trim().toLowerCase();
  if (!clean) {
    return { id: 'other', name: 'Other', shortName: 'OTHER', manufacturer: 'Other', category: 'Other', aliases: [] };
  }
  const hit = BY_KEY.get(clean);
  if (hit) {
    return { ...hit, id: clean };
  }
  const upper = clean.toUpperCase();
  return {
    id: clean,
    name: upper,
    shortName: upper,
    manufacturer: 'Other',
    category: 'Other',
    aliases: [],
  };
}

const CORE_MATCH_CANONICAL: Record<string, string> = {
  sfc: 'snes',
  super_famicom: 'snes',
  md: 'genesis',
  megadrive: 'genesis',
  psx: 'ps1',
  tg16: 'pce',
  pcecd: 'pce',
  pce_cd: 'pce',
  atari2600: 'a2600',
  atari5200: 'a5200',
  atari7800: 'a7800',
  virtualboy: 'vb',
  famicom: 'nes',
  fds: 'nes',
  gamegear: 'gg',
  master_system: 'sms',
  mega_cd: 'segacd',
  pokemini: 'poke_mini',
  ng: 'neogeo',
  n3ds: '3ds',
  gc: 'gamecube',
  ngc: 'gamecube',
  nsw: 'switch',
};

export function normalizePlatformIdForCoreMatch(id: string | null | undefined): string {
  const clean = (id ?? '').trim().toLowerCase();
  if (!clean) return 'other';
  if (CORE_MATCH_CANONICAL[clean]) return CORE_MATCH_CANONICAL[clean];
  const hit = BY_KEY.get(clean);
  return hit ? hit.id : clean;
}

const ICON_CACHE = new Map<string, string>();

function hardwareBodySvg(canonId: string, category: PlatformCategory): string {
  switch (canonId) {
    case 'gb':
    case 'gbc':
    case 'ws':
    case 'wsc':
    case 'poke_mini':
    case 'supervision': {
      const shell = canonId === 'gbc' ? '#1c8ea8' : canonId === 'poke_mini' ? '#4a6fe3' : '#cfd4dc';
      const trim = canonId === 'gbc' ? '#126478' : '#7b8290';
      const btn = canonId === 'gbc' ? '#232833' : '#9c2559';
      return (
        `<rect x="28" y="8" width="40" height="64" rx="6" fill="${shell}" stroke="${trim}" stroke-width="1.6"/>` +
        `<rect x="33" y="13" width="30" height="23" rx="3" fill="#272b34"/>` +
        `<rect x="37" y="16" width="22" height="17" rx="1.5" fill="${canonId === 'gbc' ? '#6db9c9' : '#8fa84f'}"/>` +
        `<path d="M36 48v8M32 52h8" stroke="#252932" stroke-width="3.2" stroke-linecap="round"/>` +
        `<circle cx="57" cy="54" r="3" fill="${btn}"/>` +
        `<circle cx="62.5" cy="49.5" r="3" fill="${btn}"/>` +
        `<rect x="42" y="62" width="5" height="2.2" rx="1" transform="rotate(-22 44.5 63)" fill="#666d7a"/>` +
        `<rect x="49" y="62" width="5" height="2.2" rx="1" transform="rotate(-22 51.5 63)" fill="#666d7a"/>`
      );
    }
    case 'gba':
    case 'gg':
    case 'lynx':
    case 'ngp':
    case 'ngpc':
    case 'psp':
    case 'gamate': {
      const shell =
        canonId === 'gba' ? '#5856b8'
          : canonId === 'psp' ? '#1e2128'
            : canonId === 'gg' ? '#363b45'
              : '#4a5568';
      const bezel = '#1b1f27';
      const screen = canonId === 'psp' ? '#3b73b8' : '#6588c9';
      return (
        `<rect x="11" y="18" width="74" height="44" rx="15" fill="${shell}" stroke="#161920" stroke-width="1.6"/>` +
        `<rect x="29" y="22" width="38" height="33" rx="4" fill="${bezel}"/>` +
        `<rect x="33" y="26" width="30" height="23" rx="2" fill="${screen}"/>` +
        `<path d="M20 35v9M15.5 39.5h9" stroke="#d5dae3" stroke-width="2.8" stroke-linecap="round"/>` +
        `<circle cx="72" cy="41.5" r="2.8" fill="#d5dae3"/>` +
        `<circle cx="78" cy="36.5" r="2.8" fill="#d5dae3"/>`
      );
    }
    case 'nds':
    case '3ds':
      return (
        `<rect x="23" y="10" width="50" height="28" rx="4" fill="${canonId === '3ds' ? '#2c3342' : '#d8dde6'}" stroke="#7d8594" stroke-width="1.5"/>` +
        `<rect x="30" y="14" width="36" height="20" rx="2" fill="#4672b8"/>` +
        `<rect x="25" y="38" width="46" height="4" rx="1.5" fill="#9aa2b0"/>` +
        `<rect x="22" y="42" width="52" height="30" rx="5" fill="${canonId === '3ds' ? '#363f52' : '#e6eaf0'}" stroke="#7d8594" stroke-width="1.5"/>` +
        `<rect x="34" y="46" width="28" height="20" rx="2" fill="#5e8cd1"/>` +
        `<path d="M27.5 52v7M24 55.5h7" stroke="#4c5360" stroke-width="2.4" stroke-linecap="round"/>` +
        `<circle cx="67.5" cy="54" r="2" fill="#4c5360"/>` +
        `<circle cx="70" cy="58" r="2" fill="#4c5360"/>`
      );
    case 'switch':
      return (
        `<rect x="12" y="23" width="14" height="34" rx="5" fill="#2c8fd6" stroke="#15202b" stroke-width="1.4"/>` +
        `<rect x="70" y="23" width="14" height="34" rx="5" fill="#e04f47" stroke="#15202b" stroke-width="1.4"/>` +
        `<rect x="26" y="23" width="44" height="34" rx="2" fill="#21252e" stroke="#151820" stroke-width="1.4"/>` +
        `<rect x="30" y="27" width="36" height="26" rx="1.5" fill="#4d7ec4"/>` +
        `<circle cx="19" cy="33" r="2.6" fill="#181c24"/>` +
        `<circle cx="77" cy="44" r="2.6" fill="#181c24"/>`
      );
    case 'gamecube':
      return (
        `<rect x="26" y="18" width="44" height="44" rx="6" fill="#5c52b8" stroke="#2c2666" stroke-width="1.6"/>` +
        `<circle cx="48" cy="40" r="14" fill="#232630" stroke="#3c4152" stroke-width="1.5"/>` +
        `<rect x="34" y="13" width="28" height="6" rx="2" fill="#463e91"/>`
      );
    case 'wii':
      return (
        `<rect x="36" y="12" width="24" height="56" rx="4" fill="#e8ecf2" stroke="#7d8594" stroke-width="1.6"/>` +
        `<rect x="40" y="19" width="2.8" height="36" rx="1.4" fill="#5cb3f2"/>` +
        `<circle cx="48" cy="59" r="2.4" fill="#9aa2b0"/>`
      );
    case 'nes':
      return (
        `<rect x="14" y="23" width="68" height="34" rx="4" fill="#d7dbe2" stroke="#636a76" stroke-width="1.6"/>` +
        `<rect x="19" y="28" width="58" height="24" rx="2" fill="#2c3038"/>` +
        `<path d="M28 36v10M23 41h10" stroke="#15181e" stroke-width="3.6" stroke-linecap="square"/>` +
        `<rect x="40" y="42" width="16" height="5" rx="1.5" fill="#9ea5b1"/>` +
        `<rect x="41.5" y="43.5" width="5" height="2" rx="1" fill="#20232a"/>` +
        `<rect x="49.5" y="43.5" width="5" height="2" rx="1" fill="#20232a"/>` +
        `<rect x="59" y="38" width="7" height="7" rx="1.5" fill="#d9dfe8"/>` +
        `<circle cx="62.5" cy="41.5" r="2.4" fill="#d12f2f"/>` +
        `<rect x="68" y="38" width="7" height="7" rx="1.5" fill="#d9dfe8"/>` +
        `<circle cx="71.5" cy="41.5" r="2.4" fill="#d12f2f"/>`
      );
    case 'snes':
      return (
        `<path d="M29 24h38a14 14 0 0 1 14 16c0 9-6 15-14 15-5 0-9-3-12-3H41c-3 0-7 3-12 3-8 0-14-6-14-15a14 14 0 0 1 14-16Z" fill="#cfd4dc" stroke="#6d7482" stroke-width="1.6"/>` +
        `<circle cx="29" cy="40" r="10.5" fill="#adb4c0"/>` +
        `<path d="M29 35v10M24 40h10" stroke="#5b616e" stroke-width="3.2" stroke-linecap="round"/>` +
        `<circle cx="67" cy="40" r="11" fill="#9da4b2"/>` +
        `<circle cx="67" cy="34.5" r="2.6" fill="#9b8be0"/>` +
        `<circle cx="61.5" cy="40" r="2.6" fill="#9b8be0"/>` +
        `<circle cx="72.5" cy="40" r="2.6" fill="#5e47b8"/>` +
        `<circle cx="67" cy="45.5" r="2.6" fill="#5e47b8"/>` +
        `<rect x="43" y="41" width="5" height="2" rx="1" transform="rotate(-24 45.5 42)" fill="#636976"/>` +
        `<rect x="50" y="41" width="5" height="2" rx="1" transform="rotate(-24 52.5 42)" fill="#636976"/>`
      );
    case 'n64':
      return (
        `<path d="M16 32c0-7 5-12 12-12h40c7 0 12 5 12 12l2 22c0 4-4 7-7 4l-7-10H56l-4 17c-1 4-7 4-8 0l-4-17H28l-7 10c-3 3-7 0-7-4Z" fill="#9ca4b2" stroke="#535a66" stroke-width="1.5"/>` +
        `<path d="M26 29v8M22 33h8" stroke="#474d59" stroke-width="3" stroke-linecap="round"/>` +
        `<circle cx="48" cy="43" r="4" fill="#d8dde6" stroke="#5d6472" stroke-width="1.4"/>` +
        `<circle cx="48" cy="30" r="2.6" fill="#d13636"/>` +
        `<circle cx="63" cy="35" r="2.5" fill="#2d66d4"/>` +
        `<circle cx="67" cy="31" r="2.5" fill="#2aa35b"/>` +
        `<circle cx="71" cy="25" r="2" fill="#e6b835"/>` +
        `<circle cx="71" cy="31" r="2" fill="#e6b835"/>`
      );
    case 'genesis':
      return (
        `<path d="M28 24c12-4 28-4 40 0 9 3 14 11 13 21-1 8-8 12-15 9-6-3-10-4-18-4s-12 1-18 4c-7 3-14-1-15-9-1-10 4-18 13-21Z" fill="#252931" stroke="#0f1217" stroke-width="1.6"/>` +
        `<circle cx="29" cy="38" r="8" fill="#171a20"/>` +
        `<path d="M29 33.5v9M24.5 38h9" stroke="#767e8d" stroke-width="2.6" stroke-linecap="round"/>` +
        `<rect x="44" y="34" width="8" height="3" rx="1.5" fill="#8b94a3"/>` +
        `<circle cx="60" cy="42" r="2.3" fill="#cfd5e0"/>` +
        `<circle cx="66" cy="39" r="2.3" fill="#cfd5e0"/>` +
        `<circle cx="72" cy="36" r="2.3" fill="#cfd5e0"/>`
      );
    case 'sms':
      return (
        `<rect x="14" y="23" width="68" height="34" rx="4" fill="#252830" stroke="#12141a" stroke-width="1.6"/>` +
        `<rect x="19" y="28" width="58" height="24" rx="2" fill="#323742" stroke="#b93838" stroke-width="1"/>` +
        `<rect x="24" y="33" width="14" height="14" rx="2" fill="#191c22"/>` +
        `<circle cx="62" cy="40" r="3" fill="#d9dfe8"/>` +
        `<circle cx="71" cy="40" r="3" fill="#d9dfe8"/>`
      );
    case 'a2600':
      return (
        `<rect x="24" y="18" width="48" height="48" rx="6" fill="#23262e" stroke="#0e1015" stroke-width="1.6"/>` +
        `<circle cx="33" cy="27" r="4" fill="#d93829"/>` +
        `<circle cx="48" cy="44" r="14" fill="#15181e" stroke="#f0b63a" stroke-width="1.2" stroke-dasharray="2 2"/>` +
        `<circle cx="48" cy="44" r="5" fill="#393f4d"/>`
      );
    case 'a7800':
      return (
        `<rect x="33" y="10" width="30" height="58" rx="5" fill="#252932" stroke="#101218" stroke-width="1.6"/>` +
        `<rect x="36" y="13" width="24" height="18" rx="2" fill="#c9ced6"/>` +
        `<circle cx="48" cy="22" r="4" fill="#d63a2f"/>` +
        `<rect x="38" y="37" width="4" height="10" rx="1.5" fill="#d63a2f"/>` +
        `<rect x="54" y="37" width="4" height="10" rx="1.5" fill="#d63a2f"/>`
      );
    case 'ps1':
    case 'ps2':
      return (
        `<path d="M27 25h12l4 4h10l4-4h12c7 0 12 7 14 21 1 7-4 12-9 9l-8-8H30l-8 8c-5 3-10-2-9-9 2-14 7-21 14-21Z" fill="${canonId === 'ps2' ? '#242832' : '#b9c0cc'}" stroke="#5e6573" stroke-width="1.5"/>` +
        `<path d="M28 32v8M24 36h8" stroke="#535966" stroke-width="2.6" stroke-linecap="round"/>` +
        `<circle cx="67" cy="31" r="2.2" fill="#2fa377"/>` +
        `<circle cx="62" cy="36" r="2.2" fill="#d463a2"/>` +
        `<circle cx="72" cy="36" r="2.2" fill="#d44545"/>` +
        `<circle cx="67" cy="41" r="2.2" fill="#4c7dd9"/>`
      );
    case 'pce':
    case 'pico8':
      return (
        `<rect x="14" y="23" width="68" height="34" rx="5" fill="#e5e1d5" stroke="#7d786b" stroke-width="1.6"/>` +
        `<circle cx="29" cy="40" r="10" fill="#cac4b6"/>` +
        `<path d="M29 35v10M24 40h10" stroke="#3c3932" stroke-width="2.8" stroke-linecap="round"/>` +
        `<circle cx="62" cy="40" r="3.4" fill="#d94e34"/>` +
        `<circle cx="72" cy="40" r="3.4" fill="#d94e34"/>`
      );
    case 'dos':
    case 'scummvm':
    case 'mac':
      return (
        `<rect x="24" y="13" width="48" height="35" rx="4" fill="#d9d5c9" stroke="#736f65" stroke-width="1.5"/>` +
        `<rect x="30" y="18" width="36" height="24" rx="2" fill="${canonId === 'scummvm' ? '#49b588' : '#4a5562'}"/>` +
        `<rect x="19" y="51" width="58" height="14" rx="2.5" fill="#cbc7bb" stroke="#736f65" stroke-width="1.5"/>` +
        `<rect x="52" y="56" width="16" height="2.6" rx="1" fill="#4f4c45"/>`
      );
    case 'c64':
    case 'amstrad':
    case 'amiga':
    case 'msx':
    case 'trs80':
      return (
        `<rect x="14" y="24" width="68" height="32" rx="4" fill="#d9cfc0" stroke="#736a5c" stroke-width="1.6"/>` +
        `<rect x="20" y="34" width="56" height="16" rx="2" fill="#49423a"/>` +
        `<rect x="23" y="37" width="40" height="3" rx="1" fill="#dcd3c5"/>` +
        `<rect x="23" y="42" width="34" height="3" rx="1" fill="#dcd3c5"/>` +
        `<rect x="26" y="47" width="22" height="2" rx="1" fill="#dcd3c5"/>` +
        `<circle cx="70" cy="29" r="2" fill="#d13b2e"/>`
      );
    case 'arcade':
    case 'neogeo':
      return (
        `<path d="M27 12h42l4 16-6 10v28H29V38l-6-10Z" fill="#2c3342" stroke="#11151d" stroke-width="1.6"/>` +
        `<rect x="31" y="15" width="34" height="7" rx="1.5" fill="#e69238"/>` +
        `<rect x="32" y="25" width="32" height="18" rx="2" fill="#5184d4"/>` +
        `<rect x="24" y="43" width="48" height="6" rx="2" fill="#1e232e"/>` +
        `<circle cx="38" cy="42" r="2.8" fill="#d93829"/>` +
        `<circle cx="54" cy="45" r="2" fill="#58b967"/>` +
        `<circle cx="60" cy="45" r="2" fill="#e5b83b"/>`
      );
    default: {
      if (category === 'Handheld') {
        return (
          `<rect x="29" y="10" width="38" height="60" rx="6" fill="#4f596b" stroke="#222731" stroke-width="1.6"/>` +
          `<rect x="34" y="15" width="28" height="22" rx="2" fill="#6d92cf"/>` +
          `<path d="M38 48v8M34 52h8" stroke="#dce2ec" stroke-width="2.6" stroke-linecap="round"/>` +
          `<circle cx="57" cy="54" r="2.6" fill="#dce2ec"/>` +
          `<circle cx="61" cy="49" r="2.6" fill="#dce2ec"/>`
        );
      }
      if (category === 'Computer') {
        return (
          `<rect x="23" y="13" width="50" height="34" rx="4" fill="#c9ced6" stroke="#646b78" stroke-width="1.6"/>` +
          `<rect x="29" y="18" width="38" height="24" rx="2" fill="#425870"/>` +
          `<rect x="18" y="51" width="60" height="13" rx="2.5" fill="#b7bdc7" stroke="#646b78" stroke-width="1.5"/>`
        );
      }
      if (category === 'Arcade') {
        return hardwareBodySvg('arcade', 'Arcade');
      }
      return (
        `<rect x="14" y="24" width="68" height="32" rx="14" fill="#3a414f" stroke="#181c24" stroke-width="1.6"/>` +
        `<path d="M29 35v10M24 40h10" stroke="#d9dfe8" stroke-width="2.8" stroke-linecap="round"/>` +
        `<circle cx="61" cy="42" r="3" fill="#e06f3b"/>` +
        `<circle cx="69" cy="36" r="3" fill="#e06f3b"/>`
      );
    }
  }
}

export function platformHardwareIcon(id: string | null | undefined, category?: PlatformCategory): string {
  const canon = normalizePlatformIdForCoreMatch(id);
  const meta = resolvePlatformMeta(id);
  const cat = category ?? meta.category;
  const cacheKey = `${canon}|${cat}`;
  const hit = ICON_CACHE.get(cacheKey);
  if (hit) return hit;

  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 80">${hardwareBodySvg(canon, cat)}</svg>`;
  const url = `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
  ICON_CACHE.set(cacheKey, url);
  return url;
}

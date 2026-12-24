/**
 * Pure TypeScript helpers for grouping game files by base title, parsing variation tags
 * (regions, 1.* / Rev versions, patched / hack / translation / disc / language tags),
 * matching saves/screenshots across variations, and identifying known patchable ROM platforms.
 */

export interface GameVariantInput {
  name: string;
  relPath: string;
  folderRel: string;
  folderRole?: string;
  bytes: number;
  modified: number;
  platformId: string;
  platformName: string;
}

export interface GameSaveItem {
  name: string;
  label: string;
  kind: 'save' | 'state';
  bytes: number;
  modified: number;
  gameHint?: string | null;
  matchedRom?: string | null;
}

export interface ParsedVariantMeta {
  baseTitle: string;
  groupKey: string;
  regions: string[];
  version: string | null;
  patchTags: string[];
  languages: string[];
  disc: string | null;
  verified: boolean;
  otherTags: string[];
  isPatched: boolean;
}

export type GameVariantFile = GameVariantInput & ParsedVariantMeta;

export interface GameGroup {
  key: string;
  title: string;
  platformId: string;
  platformName: string;
  primary: GameVariantFile;
  variants: GameVariantFile[];
  totalBytes: number;
  regions: string[];
  hasPatched: boolean;
}

const REGION_CANONICAL: Record<string, string> = {
  usa: 'USA',
  u: 'USA',
  us: 'USA',
  europe: 'Europe',
  eur: 'Europe',
  e: 'Europe',
  japan: 'Japan',
  jpn: 'Japan',
  j: 'Japan',
  jp: 'Japan',
  world: 'World',
  w: 'World',
  korea: 'Korea',
  kor: 'Korea',
  k: 'Korea',
  australia: 'Australia',
  aus: 'Australia',
  a: 'Australia',
  france: 'France',
  fra: 'France',
  f: 'France',
  germany: 'Germany',
  ger: 'Germany',
  g: 'Germany',
  spain: 'Spain',
  spa: 'Spain',
  italy: 'Italy',
  ita: 'Italy',
  brazil: 'Brazil',
  bra: 'Brazil',
  china: 'China',
  chn: 'China',
  taiwan: 'Taiwan',
  asia: 'Asia',
  uk: 'UK',
  netherlands: 'Netherlands',
  sweden: 'Sweden',
  canada: 'Canada',
  ue: 'USA, Europe',
  ju: 'Japan, USA',
};

const LANGUAGE_CODES = new Set([
  'en', 'ja', 'fr', 'de', 'es', 'it', 'nl', 'pt', 'sv', 'no', 'da', 'fi', 'ko', 'zh', 'pl', 'ru',
]);

const PATCHED_KEYWORDS = [
  'patch', 'patched', 'hack', 'redux', 't-en', 't+', 'translation', 'translated',
  'english', 'msu-1', 'msu1', 'uncensored', 'fixed', 'fix', 'improvement', 'color',
  'fastrom', 'sa-1', 'randomizer', 'rando', 'mod', 'rebalanced', 'plus', 'dx',
];

const RELEASE_STATUS_KEYWORDS = [
  'beta', 'proto', 'prototype', 'demo', 'sample', 'unl', 'virtual console',
  'switch online', 'aftermarket', 'homebrew',
];

const KNOWN_PATCHER_PLATFORMS = new Set([
  'nes', 'fds', 'snes', 'sfc', 'gb', 'gbc', 'sgb', 'gba', 'genesis', 'md', 'megadrive',
  'sms', 'gg', 'sg1000', 'segacd', 'mega_cd', '32x', 'saturn', 'pce', 'pcecd', 'pce_cd',
  'tg16', 'pcfx', 'n64', 'nds', 'vb', 'ws', 'wsc', 'ngp', 'ngpc', 'neogeo', 'ng', 'lynx',
  'a2600', 'a5200', 'a7800', 'psx', 'ps1', 'coleco', 'intv', 'intellivision', 'supervision',
  'pokemini', 'msx', 'c64', 'amiga', 'atari_st', 'odyssey2', 'vectrex', 'channel_f',
  'creativision', 'gamate', 'megaduck', 'watara', 'gamegear', 'master_system', 'famicom',
  'super_famicom', 'virtualboy', 'megacd', 'wonderswan', '2600', '5200', '7800',
]);

export function stripRomExtension(filename: string): string {
  return filename.trim().replace(/\.[^./\\]{1,8}$/, '').trim();
}

function normalizeTitleKey(raw: string): string {
  return raw
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
}

function splitRegionsToken(token: string): string[] | null {
  const parts = token.split(',').map((p) => p.trim()).filter(Boolean);
  if (!parts.length) return null;
  const matched: string[] = [];
  for (const part of parts) {
    const key = part.toLowerCase();
    // Single-letter region shorthands like (U) only qualify if uppercase or standard multi-token
    if (key.length === 1 && part !== part.toUpperCase()) return null;
    const canon = REGION_CANONICAL[key];
    if (!canon) return null;
    for (const sub of canon.split(', ')) {
      if (!matched.includes(sub)) matched.push(sub);
    }
  }
  return matched;
}

function splitLanguagesToken(token: string): string[] | null {
  const parts = token.split(',').map((p) => p.trim()).filter(Boolean);
  if (!parts.length) return null;
  const out: string[] = [];
  for (const p of parts) {
    const base = p.split('-')[0].toLowerCase();
    if (!LANGUAGE_CODES.has(base)) return null;
    const formatted = p.length === 2 ? p[0].toUpperCase() + p[1].toLowerCase() : p;
    if (!out.includes(formatted)) out.push(formatted);
  }
  return out;
}

export function parseVariantFilename(filename: string): ParsedVariantMeta {
  const stem = stripRomExtension(filename);
  const tokens: { raw: string; bracketed: boolean }[] = [];
  const tokenRe = /\(([^()]+)\)|\[([^\[\]]+)\]/g;
  let m: RegExpExecArray | null;
  while ((m = tokenRe.exec(stem)) !== null) {
    const value = (m[1] ?? m[2] ?? '').trim();
    if (value) tokens.push({ raw: value, bracketed: !!m[2] });
  }

  const strippedTitle = stem
    .replace(/\([^()]*\)|\[[^\[\]]*\]/g, ' ')
    .replace(/\s+/g, ' ')
    .replace(/[\s-]+$/, '')
    .trim();

  const baseTitle = strippedTitle || stem || filename;
  const groupKey = normalizeTitleKey(baseTitle) || stem.toLowerCase();

  const regions: string[] = [];
  let version: string | null = null;
  const patchTags: string[] = [];
  const languages: string[] = [];
  let disc: string | null = null;
  let verified = false;
  const otherTags: string[] = [];
  let isPatched = false;

  for (const { raw, bracketed } of tokens) {
    const lower = raw.toLowerCase();

    if (raw === '!') {
      verified = true;
      continue;
    }

    if (/^(?:disc|disk|cd|side)\s*[a-z0-9]+$/i.test(raw)) {
      if (!disc) disc = raw;
      else otherTags.push(raw);
      continue;
    }

    if (
      /^(?:v|ver\.?\s*)?\d+(?:\.\d+)+[a-z]?$/i.test(raw) ||
      /^rev\.?\s*[a-z0-9.]+$/i.test(raw) ||
      /^prg\s*\d+$/i.test(raw) ||
      /^v\d+[a-z]?$/i.test(raw)
    ) {
      version = version ? `${version} · ${raw}` : raw;
      continue;
    }

    const langs = splitLanguagesToken(raw);
    if (langs) {
      for (const l of langs) if (!languages.includes(l)) languages.push(l);
      continue;
    }

    const regs = splitRegionsToken(raw);
    if (regs) {
      for (const r of regs) if (!regions.includes(r)) regions.push(r);
      continue;
    }

    const isPatchTag = PATCHED_KEYWORDS.some((kw) => lower.includes(kw));
    const isStatusTag = RELEASE_STATUS_KEYWORDS.some((kw) => lower.includes(kw));
    if (isPatchTag || isStatusTag || (bracketed && /^(?:t[+-]|h\d+|f\d+|p\d+|b\d+|o\d+|a\d+)/i.test(raw))) {
      if (!patchTags.includes(raw)) patchTags.push(raw);
      if (isPatchTag || /^t[+-]/i.test(raw)) isPatched = true;
      continue;
    }

    if (!otherTags.includes(raw)) otherTags.push(raw);
  }

  return {
    baseTitle,
    groupKey,
    regions,
    version,
    patchTags,
    languages,
    disc,
    verified,
    otherTags,
    isPatched,
  };
}

function primaryScore(v: GameVariantFile): number {
  let score = 0;
  if (!v.isPatched) score += 100;
  if (v.patchTags.length === 0) score += 25;
  if (v.verified) score += 20;
  if (v.regions.includes('USA')) score += 40;
  else if (v.regions.includes('World')) score += 35;
  else if (v.regions.includes('Europe')) score += 30;
  else if (v.regions.includes('Japan')) score += 20;
  if (!v.disc || /\b1\b/i.test(v.disc)) score += 5;
  return score;
}

export function groupGameEntries(entries: GameVariantInput[]): GameGroup[] {
  const map = new Map<string, GameVariantFile[]>();
  for (const entry of entries) {
    const parsed = parseVariantFilename(entry.name);
    const full: GameVariantFile = { ...entry, ...parsed };
    const key = `${entry.platformId.trim().toLowerCase()}::${parsed.groupKey}`;
    const list = map.get(key) ?? [];
    list.push(full);
    map.set(key, list);
  }

  const groups: GameGroup[] = [];
  for (const [key, variants] of map.entries()) {
    const sorted = [...variants].sort((a, b) => {
      const diff = primaryScore(b) - primaryScore(a);
      if (diff !== 0) return diff;
      if (a.name.length !== b.name.length) return a.name.length - b.name.length;
      return a.name.localeCompare(b.name);
    });
    const primary = sorted[0];
    const regions: string[] = [];
    let totalBytes = 0;
    let hasPatched = false;
    for (const v of sorted) {
      totalBytes += v.bytes;
      if (v.isPatched) hasPatched = true;
      for (const r of v.regions) {
        if (!regions.includes(r)) regions.push(r);
      }
    }
    groups.push({
      key,
      title: primary.baseTitle,
      platformId: primary.platformId,
      platformName: primary.platformName,
      primary,
      variants: sorted,
      totalBytes,
      regions,
      hasPatched,
    });
  }

  return groups.sort((a, b) => a.title.localeCompare(b.title));
}

/** The files that make up the best version of a game: one, or one for each disc it comes on. */
export function primaryFiles(group: GameGroup): GameVariantFile[] {
  const { primary } = group;
  if (!primary.disc) return [primary];
  const alike = (v: GameVariantFile) =>
    Number(v.regions.join() === primary.regions.join()) * 4 + Number(v.version === primary.version) * 2 + Number(v.isPatched === primary.isPatched);
  const best = new Map<string, GameVariantFile>();
  // Variants come best first, so a later one replaces an earlier one only when it matches the chosen version more closely.
  for (const v of group.variants) {
    if (!v.disc) continue;
    const disc = v.disc.toLowerCase().replace(/\s+/g, '');
    const known = best.get(disc);
    if (!known || alike(v) > alike(known)) best.set(disc, v);
  }
  return [...best.entries()].sort(([a], [b]) => a.localeCompare(b, undefined, { numeric: true })).map(([, v]) => v);
}

/** What a game with several files comes as: "2 discs", or "3 variants". */
export function filesLabel(group: GameGroup): string {
  const discs = primaryFiles(group).length;
  return discs > 1 ? `${discs} discs` : `${group.variants.length} variants`;
}

export function gameGroupKeyFor(platformId: string, filename: string): string {
  const parsed = parseVariantFilename(filename);
  return `${platformId.trim().toLowerCase()}::${parsed.groupKey}`;
}

export function matchesGameGroup(
  group: GameGroup,
  candidateNameOrStem: string | null | undefined,
  matchedRomRel?: string | null,
): boolean {
  if (matchedRomRel) {
    const normRel = matchedRomRel.trim().toLowerCase();
    if (group.variants.some((v) => v.relPath.toLowerCase() === normRel || v.name.toLowerCase() === normRel)) {
      return true;
    }
  }
  const candidate = (candidateNameOrStem ?? '').trim();
  if (!candidate) return false;
  const candParsed = parseVariantFilename(candidate);
  const candStem = stripRomExtension(candidate).toLowerCase();
  const groupBareKey = group.key.includes('::') ? group.key.slice(group.key.indexOf('::') + 2) : group.key;
  if (candParsed.groupKey && candParsed.groupKey === groupBareKey) return true;
  return group.variants.some((v) => stripRomExtension(v.name).toLowerCase() === candStem);
}

export function isKnownPatcherPlatform(platformId: string): boolean {
  const pid = (platformId ?? '').trim().toLowerCase();
  if (!pid || pid === '_none') return false;
  return KNOWN_PATCHER_PLATFORMS.has(pid);
}

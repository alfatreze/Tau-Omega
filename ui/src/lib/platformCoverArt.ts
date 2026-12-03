import { normalizePlatformIdForCoreMatch, resolvePlatformMeta } from './platformCatalog';

export type PlatformCoverShape = 'landscape' | 'square' | 'ds' | 'portrait' | 'tall';

export type PlatformMediaKind =
  | 'h-cart'
  | 'sq-cart'
  | 'wide-cart'
  | 'disc'
  | 'ds-card'
  | 'v-cart'
  | 'tall-case'
  | 'arcade'
  | 'diskette';

export interface PlatformCoverSpec {
  aspectRatio: string;
  numericRatio: number;
  minCardWidthPx: number;
  shape: PlatformCoverShape;
  mediaKind: PlatformMediaKind;
  accentHex: string;
}

const DEFAULT_COVER_CACHE = new Map<string, string>();

export function platformCoverSpec(platformId: string | null | undefined): PlatformCoverSpec {
  const canon = normalizePlatformIdForCoreMatch(platformId);

  switch (canon) {
    // Wide landscape boxes (SNES, N64, Virtual Boy)
    case 'snes':
      return {
        aspectRatio: '1.42 / 1',
        numericRatio: 1.42,
        minCardWidthPx: 204,
        shape: 'landscape',
        mediaKind: 'h-cart',
        accentHex: '#7c7cf0',
      };
    case 'n64':
      return {
        aspectRatio: '1.42 / 1',
        numericRatio: 1.42,
        minCardWidthPx: 204,
        shape: 'landscape',
        mediaKind: 'h-cart',
        accentHex: '#4ec496',
      };
    case 'vb':
      return {
        aspectRatio: '1.42 / 1',
        numericRatio: 1.42,
        minCardWidthPx: 204,
        shape: 'landscape',
        mediaKind: 'h-cart',
        accentHex: '#df5565',
      };

    // DS / 3DS wide-square cases
    case 'nds':
      return {
        aspectRatio: '1.12 / 1',
        numericRatio: 1.12,
        minCardWidthPx: 168,
        shape: 'ds',
        mediaKind: 'ds-card',
        accentHex: '#63b4ff',
      };
    case '3ds':
      return {
        aspectRatio: '1.12 / 1',
        numericRatio: 1.12,
        minCardWidthPx: 168,
        shape: 'ds',
        mediaKind: 'ds-card',
        accentHex: '#f06464',
      };

    // Square boxes & jewel cases
    case 'gb':
      return {
        aspectRatio: '1 / 1',
        numericRatio: 1,
        minCardWidthPx: 162,
        shape: 'square',
        mediaKind: 'sq-cart',
        accentHex: '#8da76f',
      };
    case 'gbc':
      return {
        aspectRatio: '1 / 1',
        numericRatio: 1,
        minCardWidthPx: 162,
        shape: 'square',
        mediaKind: 'sq-cart',
        accentHex: '#9d7bf0',
      };
    case 'gba':
      return {
        aspectRatio: '1 / 1',
        numericRatio: 1,
        minCardWidthPx: 162,
        shape: 'square',
        mediaKind: 'wide-cart',
        accentHex: '#6e7cf5',
      };
    case 'gg':
    case 'ngp':
    case 'ngpc':
    case 'poke_mini':
    case 'pico8':
      return {
        aspectRatio: '1 / 1',
        numericRatio: 1,
        minCardWidthPx: 162,
        shape: 'square',
        mediaKind: 'sq-cart',
        accentHex: '#5bc0be',
      };
    case 'ps1':
      return {
        aspectRatio: '1 / 1',
        numericRatio: 1,
        minCardWidthPx: 162,
        shape: 'square',
        mediaKind: 'disc',
        accentHex: '#7098ff',
      };
    case 'saturn':
    case 'dreamcast':
    case 'segacd':
      return {
        aspectRatio: '1 / 1',
        numericRatio: 1,
        minCardWidthPx: 162,
        shape: 'square',
        mediaKind: 'disc',
        accentHex: '#67aef5',
      };
    case 'pce':
      return {
        aspectRatio: '1 / 1',
        numericRatio: 1,
        minCardWidthPx: 162,
        shape: 'square',
        mediaKind: 'disc',
        accentHex: '#eb7d5b',
      };

    // Tall cases (PSP UMD & Switch)
    case 'psp':
      return {
        aspectRatio: '0.58 / 1',
        numericRatio: 0.58,
        minCardWidthPx: 136,
        shape: 'tall',
        mediaKind: 'tall-case',
        accentHex: '#6aa4f8',
      };
    case 'switch':
      return {
        aspectRatio: '0.62 / 1',
        numericRatio: 0.62,
        minCardWidthPx: 140,
        shape: 'tall',
        mediaKind: 'tall-case',
        accentHex: '#f0525c',
      };

    // Classic portrait boxes & cases
    case 'nes':
      return {
        aspectRatio: '0.72 / 1',
        numericRatio: 0.72,
        minCardWidthPx: 148,
        shape: 'portrait',
        mediaKind: 'v-cart',
        accentHex: '#e65a5a',
      };
    case 'genesis':
    case 'sms':
    case '32x':
      return {
        aspectRatio: '0.72 / 1',
        numericRatio: 0.72,
        minCardWidthPx: 148,
        shape: 'portrait',
        mediaKind: 'v-cart',
        accentHex: '#5a8ef0',
      };
    case 'gamecube':
    case 'wii':
    case 'ps2':
      return {
        aspectRatio: '0.72 / 1',
        numericRatio: 0.72,
        minCardWidthPx: 148,
        shape: 'portrait',
        mediaKind: 'disc',
        accentHex: '#7d83f2',
      };
    case 'ws':
    case 'wsc':
    case 'lynx':
    case 'a2600':
    case 'a5200':
    case 'a7800':
    case 'intv':
    case 'coleco':
    case 'vectrex':
    case 'creativision':
    case 'gamate':
    case 'supervision':
      return {
        aspectRatio: '0.72 / 1',
        numericRatio: 0.72,
        minCardWidthPx: 148,
        shape: 'portrait',
        mediaKind: 'v-cart',
        accentHex: '#e08d58',
      };
    case 'arcade':
    case 'neogeo':
      return {
        aspectRatio: '0.72 / 1',
        numericRatio: 0.72,
        minCardWidthPx: 148,
        shape: 'portrait',
        mediaKind: 'arcade',
        accentHex: '#ebb854',
      };
    case 'dos':
    case 'scummvm':
    case 'c64':
    case 'amiga':
    case 'amstrad':
    case 'msx':
    case 'mac':
    case 'trs80':
      return {
        aspectRatio: '0.72 / 1',
        numericRatio: 0.72,
        minCardWidthPx: 148,
        shape: 'portrait',
        mediaKind: 'diskette',
        accentHex: '#6cb8a6',
      };
    default:
      return {
        aspectRatio: '0.75 / 1',
        numericRatio: 0.75,
        minCardWidthPx: 150,
        shape: 'portrait',
        mediaKind: 'v-cart',
        accentHex: '#7b93b0',
      };
  }
}

export function platformCoverStyle(platformId: string | null | undefined): string {
  const spec = platformCoverSpec(platformId);
  return `--cover-aspect:${spec.aspectRatio};--card-min-w:${spec.minCardWidthPx}px;`;
}

function viewBoxForShape(shape: PlatformCoverShape): { w: number; h: number } {
  switch (shape) {
    case 'landscape':
      return { w: 284, h: 200 };
    case 'ds':
      return { w: 240, h: 214 };
    case 'square':
      return { w: 240, h: 240 };
    case 'tall':
      return { w: 180, h: 300 };
    case 'portrait':
    default:
      return { w: 200, h: 278 };
  }
}

function silhouetteSvg(kind: PlatformMediaKind, cx: number, cy: number): string {
  const stroke = 'rgba(255,255,255,0.14)';
  const subtleStroke = 'rgba(255,255,255,0.08)';
  const fill = 'rgba(255,255,255,0.025)';

  switch (kind) {
    case 'h-cart':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<rect x="-50" y="-31" width="100" height="62" rx="7" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<path d="M-34 -31 v-5 h68 v5" stroke="${subtleStroke}" stroke-width="1.4"/>`,
        `<line x1="-24" y1="-26" x2="24" y2="-26" stroke="${subtleStroke}" stroke-width="1.2"/>`,
        `<rect x="-36" y="-13" width="72" height="32" rx="4" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `</g>`,
      ].join('');
    case 'sq-cart':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<path d="M-34 -38 h56 l12 12 v64 a4 4 0 0 1 -4 4 h-64 a4 4 0 0 1 -4 -4 v-72 a4 4 0 0 1 4 -4 z" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<line x1="-26" y1="-30" x2="18" y2="-30" stroke="${subtleStroke}" stroke-width="1.2"/>`,
        `<rect x="-25" y="-17" width="50" height="44" rx="3.5" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `</g>`,
      ].join('');
    case 'wide-cart':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<path d="M-44 -20 c12 -7 76 -7 88 0 v42 a5 5 0 0 1 -5 5 h-78 a5 5 0 0 1 -5 -5 z" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<rect x="-31" y="-9" width="62" height="27" rx="3.5" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `</g>`,
      ].join('');
    case 'disc':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<circle cx="0" cy="0" r="40" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<circle cx="0" cy="0" r="14" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `<circle cx="0" cy="0" r="5" stroke="${stroke}" stroke-width="1.4"/>`,
        `<path d="M-26 -24 a35 35 0 0 1 20 -8" stroke="${subtleStroke}" stroke-width="1.2" stroke-linecap="round"/>`,
        `</g>`,
      ].join('');
    case 'ds-card':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<path d="M-32 -36 h64 a4 4 0 0 1 4 4 v58 l-10 10 h-58 a4 4 0 0 1 -4 -4 v-64 a4 4 0 0 1 4 -4 z" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<rect x="-24" y="-23" width="48" height="44" rx="3" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `<line x1="-18" y1="30" x2="10" y2="30" stroke="${subtleStroke}" stroke-width="1.2"/>`,
        `</g>`,
      ].join('');
    case 'tall-case':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<rect x="-30" y="-44" width="60" height="88" rx="6" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<line x1="-22" y1="-44" x2="-22" y2="44" stroke="${subtleStroke}" stroke-width="1.2"/>`,
        `<rect x="-12" y="-24" width="32" height="44" rx="3" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `</g>`,
      ].join('');
    case 'arcade':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<path d="M-30 -40 h60 l-4 18 v58 a4 4 0 0 1 -4 4 h-44 a4 4 0 0 1 -4 -4 v-58 z" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<rect x="-20" y="-17" width="40" height="30" rx="3" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `<circle cx="-12" cy="24" r="3" fill="${subtleStroke}"/>`,
        `<circle cx="6" cy="24" r="2.2" fill="${subtleStroke}"/>`,
        `<circle cx="14" cy="21" r="2.2" fill="${subtleStroke}"/>`,
        `</g>`,
      ].join('');
    case 'diskette':
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<path d="M-35 -36 h60 l10 10 v58 a4 4 0 0 1 -4 4 h-66 a4 4 0 0 1 -4 -4 v-64 a4 4 0 0 1 4 -4 z" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<rect x="-18" y="-36" width="36" height="22" rx="2" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `<rect x="-24" y="-3" width="48" height="33" rx="3" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `</g>`,
      ].join('');
    case 'v-cart':
    default:
      return [
        `<g transform="translate(${cx},${cy})" fill="none">`,
        `<rect x="-32" y="-40" width="64" height="80" rx="5" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/>`,
        `<line x1="-22" y1="-32" x2="22" y2="-32" stroke="${subtleStroke}" stroke-width="1.2"/>`,
        `<line x1="-22" y1="-27" x2="22" y2="-27" stroke="${subtleStroke}" stroke-width="1.2"/>`,
        `<rect x="-21" y="-14" width="42" height="41" rx="3" stroke="${subtleStroke}" stroke-width="1.3"/>`,
        `</g>`,
      ].join('');
  }
}

function escapeXml(str: string): string {
  return str
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

export function platformDefaultCoverUrl(platformId: string | null | undefined): string {
  const canon = normalizePlatformIdForCoreMatch(platformId);
  const cached = DEFAULT_COVER_CACHE.get(canon);
  if (cached) return cached;

  const spec = platformCoverSpec(canon);
  const meta = resolvePlatformMeta(canon);
  const { w, h } = viewBoxForShape(spec.shape);
  const cx = Math.round(w / 2);
  const cy = Math.round(h * 0.45);
  const label = escapeXml(meta.shortName.slice(0, 12).toUpperCase());
  const gradId = `bg-${canon.replace(/[^a-z0-9]/g, '') || 'default'}`;
  const glowId = `gl-${canon.replace(/[^a-z0-9]/g, '') || 'default'}`;

  const svg = [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}">`,
    `<defs>`,
    `<linearGradient id="${gradId}" x1="0" y1="0" x2="0" y2="1">`,
    `<stop offset="0%" stop-color="#191d25"/>`,
    `<stop offset="100%" stop-color="#101319"/>`,
    `</linearGradient>`,
    `<radialGradient id="${glowId}" cx="50%" cy="22%" r="68%">`,
    `<stop offset="0%" stop-color="${spec.accentHex}" stop-opacity="0.10"/>`,
    `<stop offset="100%" stop-color="${spec.accentHex}" stop-opacity="0"/>`,
    `</radialGradient>`,
    `</defs>`,
    `<rect width="${w}" height="${h}" fill="url(#${gradId})"/>`,
    `<rect width="${w}" height="${h}" fill="url(#${glowId})"/>`,
    `<rect x="6" y="6" width="${w - 12}" height="${h - 12}" rx="6" fill="none" stroke="rgba(255,255,255,0.05)" stroke-width="1"/>`,
    silhouetteSvg(spec.mediaKind, cx, cy),
    `<rect x="16" y="${h - 32}" width="18" height="2" rx="1" fill="${spec.accentHex}" fill-opacity="0.5"/>`,
    `<text x="16" y="${h - 16}" font-family="-apple-system,BlinkMacSystemFont,'SF Pro Text',sans-serif" font-size="10.5" font-weight="600" letter-spacing="1.6" fill="rgba(255,255,255,0.34)">${label}</text>`,
    `</svg>`,
  ].join('');

  const dataUrl = `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
  DEFAULT_COVER_CACHE.set(canon, dataUrl);
  return dataUrl;
}

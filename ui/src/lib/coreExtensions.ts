/**
 * Standard Core Plugin / Extension Registry for core-specific feature tabs (such as
 * Music, Playlists, Meter Lab, Halcyon EQ, Appearance, and Game Boy Palettes).
 * Register new core-specific plugins declaratively here rather than hardcoding per-core
 * branches inside `CoresView.svelte` or `App.svelte`.
 */
import type { ComponentType } from 'svelte';
import AppearanceView from './AppearanceView.svelte';
import CoreMusicPlugin from './CoreMusicPlugin.svelte';
import CorePlaylistsPlugin from './CorePlaylistsPlugin.svelte';
import FavoritesView from './FavoritesView.svelte';
import GbPalettesTab from './GbPalettesTab.svelte';
import HalcyonView from './HalcyonView.svelte';
import MetersView from './MetersView.svelte';
import { isHarpMuddCore, isTauAlphaCore, type MusicFeatures } from './musicFlagsStore';
import type { Core, DeviceKind } from './types';

export type CoreExtensionScope = 'core' | 'both';

export type CorePluginHost = {
  cardLabel: string;
  cores: Core[];
  audioCores: Core[];
  otherTargets: Core[];
  revision: number;
  refreshedAt: string;
  refresh: () => void | Promise<void>;
  openSettings: (tab?: 'general' | 'appearance' | 'sync' | 'artwork' | 'diagnostics') => void;
  connected: boolean | null;
  ejectedSafely: boolean;
  openHistory: (id?: string) => void;
};

export type CoreExtensionContext = {
  device: DeviceKind;
  coreId: string;
  platformIds: string[];
  core?: Core | null;
  musicFeatures?: MusicFeatures;
};

export type CoreExtensionRenderContext = {
  card: string;
  cardLabel: string;
  coreId: string;
  coreLabel: string;
  mediaRoot: string;
  core: Core | null;
  host: CorePluginHost | null;
};

export type CoreExtension = {
  id: string;
  label: string;
  scope: CoreExtensionScope;
  fillHeight?: boolean;
  defaultTab?: boolean;
  match: (ctx: CoreExtensionContext) => boolean;
  component: ComponentType;
  props: (ctx: CoreExtensionRenderContext) => Record<string, unknown>;
};

function isTauCoreContext(ctx: CoreExtensionContext): boolean {
  if (ctx.device !== 'analogue_pocket') return false;
  if (ctx.core) return isTauAlphaCore(ctx.core);
  const id = (ctx.coreId || '').toLowerCase();
  return (
    /^(alfatreze\.)?tau($|[ ._])/i.test(id) ||
    id.startsWith('tau.') ||
    ctx.platformIds.includes('tau')
  );
}

function isHarpMuddCoreContext(ctx: CoreExtensionContext): boolean {
  if (ctx.device !== 'analogue_pocket') return false;
  if (ctx.core) return isHarpMuddCore(ctx.core);
  const id = (ctx.coreId || '').toLowerCase();
  return id.startsWith('harpmudd.mp3player') || ctx.platformIds.includes('mp3player');
}

export const CORE_EXTENSIONS: CoreExtension[] = [
  {
    id: 'palettes',
    label: 'Palettes',
    scope: 'both',
    match: (ctx) => ctx.device === 'analogue_pocket' && ctx.platformIds.includes('gb'),
    component: GbPalettesTab,
    props: (ctx) => ({ card: ctx.card }),
  },
  {
    id: 'music',
    label: 'Music',
    scope: 'core',
    defaultTab: true,
    match: (ctx) =>
      (isTauCoreContext(ctx) && (ctx.musicFeatures?.tauAlpha ?? true)) ||
      (isHarpMuddCoreContext(ctx) && (ctx.musicFeatures?.harpmudd ?? true)),
    component: CoreMusicPlugin,
    props: (ctx) => ({ ctx }),
  },
  {
    id: 'favorites',
    label: 'Favorites',
    scope: 'core',
    match: (ctx) => isTauCoreContext(ctx) && (ctx.musicFeatures?.playlists ?? true),
    component: FavoritesView,
    props: (ctx) => ({ card: ctx.card, coreId: ctx.coreId }),
  },
  {
    id: 'playlists',
    label: 'Playlists',
    scope: 'core',
    match: (ctx) => isTauCoreContext(ctx) && (ctx.musicFeatures?.playlists ?? true),
    component: CorePlaylistsPlugin,
    props: (ctx) => ({ mediaRoot: ctx.mediaRoot, embedded: true }),
  },
  {
    id: 'meters',
    label: 'Meter Lab',
    scope: 'core',
    match: (ctx) => isTauCoreContext(ctx) && (ctx.musicFeatures?.meters ?? true),
    component: MetersView,
    props: (ctx) => ({
      mediaRoot: ctx.mediaRoot,
      cardLabel: ctx.cardLabel,
      card: ctx.card,
      embedded: true,
    }),
  },
  {
    id: 'halcyon',
    label: 'Halcyon EQ',
    scope: 'core',
    match: (ctx) => isTauCoreContext(ctx) && (ctx.musicFeatures?.halcyon ?? true),
    component: HalcyonView,
    props: (ctx) => ({
      mediaRoot: ctx.mediaRoot,
      cardLabel: ctx.cardLabel,
      embedded: true,
    }),
  },
  {
    id: 'appearance',
    label: 'Appearance',
    scope: 'core',
    match: (ctx) => isTauCoreContext(ctx) && (ctx.musicFeatures?.appearance ?? true),
    component: AppearanceView,
    props: (ctx) => ({
      mediaRoot: ctx.mediaRoot,
      cardLabel: ctx.cardLabel,
      embedded: true,
    }),
  },
];

export function extensionsForCore(ctx: CoreExtensionContext): CoreExtension[] {
  return CORE_EXTENSIONS.filter((ext) => ext.match(ctx));
}

export function extensionsForPlatform(device: DeviceKind, platformId: string): CoreExtension[] {
  return CORE_EXTENSIONS.filter(
    (ext) => ext.scope === 'both' && ext.match({ device, coreId: '', platformIds: [platformId] }),
  );
}

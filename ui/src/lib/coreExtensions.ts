/**
 * The screens behind the core plugins. Which plugin belongs to which core, the tab labels and their order come from the
 * plugin manifests (`crates/tau-modules`, D-033); this file only maps a view id to its component and props.
 */
import type { ComponentType } from 'svelte';
import AppearanceView from './AppearanceView.svelte';
import CoreMusicPlugin from './CoreMusicPlugin.svelte';
import CorePlaylistsPlugin from './CorePlaylistsPlugin.svelte';
import GbPalettesTab from './GbPalettesTab.svelte';
import HalcyonView from './HalcyonView.svelte';
import MetersView from './MetersView.svelte';
import type { MusicFeatures } from './musicFlagsStore';
import { matchingPlugins, PLUGINS } from './pluginMatch';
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
  openSettings: (tab?: 'general' | 'appearance' | 'library' | 'sync' | 'artwork') => void;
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
  component: ComponentType;
  props: (ctx: CoreExtensionRenderContext) => Record<string, unknown>;
};

type ViewScreen = Pick<CoreExtension, 'component' | 'props' | 'fillHeight'>;

const VIEW_SCREENS: Record<string, ViewScreen> = {
  palettes: { component: GbPalettesTab, props: (ctx) => ({ card: ctx.card }) },
  music: { component: CoreMusicPlugin, props: (ctx) => ({ ctx }) },
  playlists: {
    component: CorePlaylistsPlugin,
    props: (ctx) => ({ mediaRoot: ctx.mediaRoot, embedded: true }),
  },
  meters: {
    component: MetersView,
    props: (ctx) => ({ mediaRoot: ctx.mediaRoot, cardLabel: ctx.cardLabel, card: ctx.card, embedded: true }),
  },
  halcyon: {
    component: HalcyonView,
    props: (ctx) => ({ mediaRoot: ctx.mediaRoot, cardLabel: ctx.cardLabel, embedded: true }),
  },
  appearance: {
    component: AppearanceView,
    props: (ctx) => ({ mediaRoot: ctx.mediaRoot, cardLabel: ctx.cardLabel, embedded: true }),
  },
};

/** The music settings switch the two music plugins on and off; every other plugin is always on. */
function enabled(pluginId: string, features: MusicFeatures | undefined): boolean {
  if (pluginId === 'tau') return features?.tauAlpha ?? true;
  if (pluginId === 'harpmudd') return features?.harpmudd ?? true;
  return true;
}

export function extensionsForCore(ctx: CoreExtensionContext): CoreExtension[] {
  const views = new Map<string, CoreExtension & { order: number }>();
  for (const plugin of matchingPlugins(ctx)) {
    if (!enabled(plugin.id, ctx.musicFeatures)) continue;
    for (const view of plugin.views) {
      const screen = VIEW_SCREENS[view.id];
      if (!screen || views.has(view.id)) continue;
      views.set(view.id, {
        ...screen,
        id: view.id,
        label: view.label,
        order: view.order,
        scope: view.on_platform_page ? 'both' : 'core',
        defaultTab: view.default_tab,
      });
    }
  }
  return [...views.values()].sort((a, b) => a.order - b.order);
}

export function extensionsForPlatform(device: DeviceKind, platformId: string): CoreExtension[] {
  return extensionsForCore({ device, coreId: '', platformIds: [platformId] }).filter((ext) => ext.scope === 'both');
}

/** Views a manifest declares that have no screen here. Must be empty; checked by `plugin-match-test.cjs`. */
export function viewsWithoutScreen(): string[] {
  return PLUGINS.flatMap((p) => p.views.filter((v) => !VIEW_SCREENS[v.id]).map((v) => `${p.id}:${v.id}`));
}

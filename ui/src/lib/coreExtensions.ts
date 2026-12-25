/**
 * The screens behind the core plugins. Which plugin belongs to which core, the tab labels and their order come from the
 * plugin manifests (`crates/tau-modules`, D-033); this file only maps a view id to its component and props.
 */
import type { ComponentType } from 'svelte';
import AppearanceView from './AppearanceView.svelte';
import CoreMusicPlugin from './CoreMusicPlugin.svelte';
import CorePlaylistsPlugin from './CorePlaylistsPlugin.svelte';
import FavoritesView from './FavoritesView.svelte';
import GbPalettesTab from './GbPalettesTab.svelte';
import HalcyonView from './HalcyonView.svelte';
import MetersView from './MetersView.svelte';
import PluginLibraryView from './PluginLibraryView.svelte';
import type { SectionPlacement } from './generated';
import { matchingPlugins, PLUGINS } from './pluginMatch';
import { activationOf, placementOf, type PluginSettings } from './pluginSettingsStore';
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
  /** The user's plugin choices; without them every plugin is on and in its default place. */
  pluginSettings?: PluginSettings;
};

export type CoreExtensionRenderContext = {
  card: string;
  cardLabel: string;
  coreId: string;
  coreLabel: string;
  mediaRoot: string;
  core: Core | null;
  host: CorePluginHost | null;
  /** Set when the view is on a main-menu page, where it may offer to change the core. */
  chooseCore?: (coreId: string) => void;
};

export type CoreExtension = {
  id: string;
  label: string;
  scope: CoreExtensionScope;
  fillHeight?: boolean;
  defaultTab?: boolean;
  /** The view shows its own core picker, so the page around it does not. */
  ownsCorePicker?: boolean;
  component: ComponentType;
  props: (ctx: CoreExtensionRenderContext) => Record<string, unknown>;
};

type ViewScreen = Pick<CoreExtension, 'component' | 'props' | 'fillHeight' | 'ownsCorePicker'>;

const VIEW_SCREENS: Record<string, ViewScreen> = {
  // Every plugin that keeps a library gets the same screen for the view its manifest names.
  ...Object.fromEntries(
    PLUGINS.flatMap((p) =>
      p.library ? [[p.library.view, { component: PluginLibraryView, props: (ctx: CoreExtensionRenderContext) => ({ card: ctx.card, pluginId: p.id }) }]] : [],
    ),
  ),
  palettes: { component: GbPalettesTab, props: (ctx) => ({ card: ctx.card }) },
  music: { component: CoreMusicPlugin, ownsCorePicker: true, props: (ctx) => ({ ctx }) },
  favorites: { component: FavoritesView, props: (ctx) => ({ card: ctx.card, coreId: ctx.coreId }) },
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

const onCorePage = (placement: SectionPlacement) => placement !== 'main_menu';
const inMainMenu = (placement: SectionPlacement) => placement !== 'core_page';

/** The screens of the matching plugins whose section is placed where `wanted` says. */
function collect(ctx: CoreExtensionContext, wanted: (placement: SectionPlacement) => boolean, sectionId?: string): CoreExtension[] {
  const settings = ctx.pluginSettings ?? {};
  const views = new Map<string, CoreExtension & { order: number }>();
  for (const plugin of matchingPlugins(ctx)) {
    if (activationOf(settings, plugin.id) === 'off') continue;
    for (const section of plugin.sections) {
      if (sectionId && section.id !== sectionId) continue;
      if (!wanted(placementOf(settings, plugin.id, section))) continue;
      for (const view of plugin.views) {
        const screen = VIEW_SCREENS[view.id];
        if (!section.views.includes(view.id) || !screen || views.has(view.id)) continue;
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
  }
  return [...views.values()].sort((a, b) => a.order - b.order);
}

/** Tabs for a core page. */
export function extensionsForCore(ctx: CoreExtensionContext): CoreExtension[] {
  return collect(ctx, onCorePage);
}

/** Tabs of one main-menu section for a core. */
export function extensionsForSection(sectionId: string, ctx: CoreExtensionContext): CoreExtension[] {
  return collect(ctx, inMainMenu, sectionId);
}

/** Tabs of a main-menu section that work with no core at all, for when the card has none to offer. */
export function extensionsWithoutCore(sectionId: string, settings: PluginSettings): CoreExtension[] {
  return PLUGINS.filter((p) => activationOf(settings, p.id) !== 'off').flatMap((plugin) =>
    plugin.sections
      .filter((s) => s.id === sectionId && inMainMenu(placementOf(settings, plugin.id, s)))
      .flatMap((section) => plugin.views.filter((v) => v.needs === 'nothing' && section.views.includes(v.id) && VIEW_SCREENS[v.id]))
      .sort((a, b) => a.order - b.order)
      .map((v) => ({ ...VIEW_SCREENS[v.id], id: v.id, label: v.label, scope: 'core' as const, defaultTab: v.default_tab })),
  );
}

export function extensionsForPlatform(device: DeviceKind, platformId: string, pluginSettings?: PluginSettings): CoreExtension[] {
  return extensionsForCore({ device, coreId: '', platformIds: [platformId], pluginSettings }).filter((ext) => ext.scope === 'both');
}

export type MenuSection = { id: string; label: string; icon: string; order: number };

/** The main-menu entries the user asked for. Plugins that share a section id share one entry. */
export function menuSections(settings: PluginSettings): MenuSection[] {
  const found = new Map<string, MenuSection>();
  for (const plugin of PLUGINS) {
    if (activationOf(settings, plugin.id) === 'off') continue;
    for (const section of plugin.sections) {
      if (!found.has(section.id) && inMainMenu(placementOf(settings, plugin.id, section))) {
        found.set(section.id, { id: section.id, label: section.label, icon: section.icon, order: section.order });
      }
    }
  }
  return [...found.values()].sort((a, b) => a.order - b.order);
}

/** Views a manifest declares that have no screen here. Must be empty; checked by `plugin-match-test.cjs`. */
export function viewsWithoutScreen(): string[] {
  return PLUGINS.flatMap((p) => p.views.filter((v) => !VIEW_SCREENS[v.id]).map((v) => `${p.id}:${v.id}`));
}

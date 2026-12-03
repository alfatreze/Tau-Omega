/** The user's choices per core plugin: whether it is used, and where its sections show (D-033, D-034). Only choices
 * that differ from the plugin's own defaults are stored. */
import { get, writable } from 'svelte/store';
import type { ConversionSettings, ConverterManifest, SectionManifest, SectionPlacement } from './generated';
import { persistHostKey } from './hostState';

export type Activation = 'auto' | 'on' | 'off';
export type PluginSetting = { activation?: Activation; placement?: Record<string, SectionPlacement>; conversions?: ConversionSettings; providers?: string[] };
export type PluginSettings = Record<string, PluginSetting>;

const KEY = 'tau.plugins';
/** The earlier setting, which only covered the two music plugins; read once. */
const OLD_KEY = 'tau.musicFlags';

const isActivation = (v: unknown): v is Activation => v === 'auto' || v === 'on' || v === 'off';
const isPlacement = (v: unknown): v is SectionPlacement => v === 'core_page' || v === 'main_menu' || v === 'both';

function clean(raw: unknown): PluginSettings {
  const out: PluginSettings = {};
  if (!raw || typeof raw !== 'object') return out;
  for (const [id, value] of Object.entries(raw as Record<string, PluginSetting>)) {
    const entry: PluginSetting = {};
    if (isActivation(value?.activation) && value.activation !== 'auto') entry.activation = value.activation;
    const placement = Object.entries(value?.placement ?? {}).filter(([, p]) => isPlacement(p));
    if (placement.length) entry.placement = Object.fromEntries(placement);
    const auto = value?.conversions?.auto !== false;
    const converters = Object.entries(value?.conversions?.converters ?? {}).filter(([, on]) => typeof on === 'boolean');
    if (!auto || converters.length) entry.conversions = { auto, converters: Object.fromEntries(converters) };
    const providers = Array.isArray(value?.providers) ? value.providers.filter((p) => typeof p === 'string') : [];
    if (providers.length) entry.providers = providers;
    if (entry.activation || entry.placement || entry.conversions || entry.providers) out[id] = entry;
  }
  return out;
}

function parse(raw: string | null): unknown {
  try {
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

function load(): PluginSettings {
  if (typeof localStorage === 'undefined') return {};
  try {
    const raw = localStorage.getItem(KEY);
    if (raw !== null) return clean(parse(raw));
    const old = parse(localStorage.getItem(OLD_KEY)) as { tauAlpha?: Activation; harpmudd?: Activation } | null;
    if (!old) return {};
    const migrated = clean({ tau: { activation: old.tauAlpha }, harpmudd: { activation: old.harpmudd } });
    // Nothing is written for an all-default setting, so a value saved by the app can still be restored.
    if (Object.keys(migrated).length) localStorage.setItem(KEY, JSON.stringify(migrated));
    return migrated;
  } catch {
    return {};
  }
}

export const pluginSettings = writable<PluginSettings>(load());

export function refreshPluginSettings(): void {
  pluginSettings.set(load());
}

function save(next: PluginSettings): void {
  const value = clean(next);
  pluginSettings.set(value);
  try {
    localStorage.setItem(KEY, JSON.stringify(value));
  } catch {
    /* ignore storage errors */
  }
  void persistHostKey(KEY, value);
}

export function setActivation(pluginId: string, activation: Activation): void {
  const all = get(pluginSettings);
  save({ ...all, [pluginId]: { ...all[pluginId], activation } });
}

export function setPlacement(pluginId: string, sectionId: string, placement: SectionPlacement): void {
  const all = get(pluginSettings);
  save({ ...all, [pluginId]: { ...all[pluginId], placement: { ...all[pluginId]?.placement, [sectionId]: placement } } });
}

export const conversionsOf = (settings: PluginSettings, pluginId: string): ConversionSettings =>
  settings[pluginId]?.conversions ?? { auto: true, converters: {} };

export const wantsConverter = (settings: PluginSettings, pluginId: string, converter: ConverterManifest): boolean =>
  conversionsOf(settings, pluginId).converters[converter.id] ?? converter.default_on;

/** Online providers the user turned on. None are on unless chosen. */
export const providersOf = (settings: PluginSettings, pluginId: string): string[] => settings[pluginId]?.providers ?? [];

export function setProvider(pluginId: string, providerId: string, on: boolean): void {
  const all = get(pluginSettings);
  const others = providersOf(all, pluginId).filter((p) => p !== providerId);
  save({ ...all, [pluginId]: { ...all[pluginId], providers: on ? [...others, providerId] : others } });
}

export function setConversions(pluginId: string, conversions: ConversionSettings): void {
  const all = get(pluginSettings);
  save({ ...all, [pluginId]: { ...all[pluginId], conversions } });
}

export const activationOf = (settings: PluginSettings, pluginId: string): Activation => settings[pluginId]?.activation ?? 'auto';

/** A section with no core page behind it can only be in the main menu. */
export function placementOf(settings: PluginSettings, pluginId: string, section: SectionManifest): SectionPlacement {
  if (!section.core_page) return 'main_menu';
  return settings[pluginId]?.placement?.[section.id] ?? section.default_placement;
}

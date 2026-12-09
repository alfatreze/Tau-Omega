/**
 * Which cores play music, and whether music features are shown. Everything comes from the plugin manifests matched
 * against what each core says of itself, and the user's plugin choices (D-040). No core is named here.
 */
import { derived, writable } from 'svelte/store';
import type { PluginManifest } from './generated';
import { matchingPlugins, PLUGINS } from './pluginMatch';
import { activationOf, pluginSettings, type PluginSettings } from './pluginSettingsStore';
import type { Core } from './types';

const playsMusic = (p: PluginManifest) => p.views.some((v) => v.id === 'music');

/** The music plugins that belong to a core. */
export function musicPluginsOf(c: Core): string[] {
  return matchingPlugins({ device: 'analogue_pocket', coreId: c.id, platformIds: c.platforms, core: c })
    .filter(playsMusic)
    .map((p) => p.id);
}

export type MusicFeatures = {
  /** True when at least one music plugin is in use. */
  music: boolean;
  /** The user's choices these answers were made with. */
  settings: PluginSettings;
};

const detected = writable<string[]>([]);

export function syncDetectedMusicCores(cores: Core[]): void {
  detected.set([...new Set(cores.flatMap(musicPluginsOf))]);
}

export const musicFeatures = derived([pluginSettings, detected], ([$settings, $detected]): MusicFeatures => ({
  music: PLUGINS.filter(playsMusic).some((p) => {
    const mode = activationOf($settings, p.id);
    return mode === 'on' || (mode === 'auto' && $detected.includes(p.id));
  }),
  settings: $settings,
}));

/** Whether a core is offered for music: not when the user switched its plugin off. */
export function isMusicCoreAllowed(c: Core, features: MusicFeatures): boolean {
  const own = musicPluginsOf(c);
  return own.length ? own.some((id) => activationOf(features.settings, id) !== 'off') : features.music;
}

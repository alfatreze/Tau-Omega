import { derived, writable } from 'svelte/store';
import type { Core } from './types';
import { activationOf, pluginSettings, type Activation } from './pluginSettingsStore';

export type MusicCoreMode = Activation;
export type MusicCoreFlagsConfig = {
  tauAlpha: MusicCoreMode;
  harpmudd: MusicCoreMode;
};

export type MusicFeatures = {
  tauAlpha: boolean;
  harpmudd: boolean;
  /** True when at least one supported music core (Tau Alpha or HarpMudd) is active. */
  music: boolean;
  /** Playlist editor, Meter Lab, Pocket Appearance, and Halcyon EQ belong to Tau Alpha only. */
  playlists: boolean;
  meters: boolean;
  appearance: boolean;
  halcyon: boolean;
  detectedTauAlpha: boolean;
  detectedHarpMudd: boolean;
};

export const DEFAULT_MUSIC_FLAGS: MusicCoreFlagsConfig = {
  tauAlpha: 'auto',
  harpmudd: 'auto',
};

/** The two music plugins' on/off choices, kept with every plugin's settings. */
export const musicFlagsConfig = derived(pluginSettings, ($s): MusicCoreFlagsConfig => ({
  tauAlpha: activationOf($s, 'tau'),
  harpmudd: activationOf($s, 'harpmudd'),
}));

/** Identifies Tau Alpha family music cores on a card. */
export function isTauAlphaCore(
  c: Pick<Core, 'id' | 'author' | 'platform' | 'media_platform' | 'library_capable'>,
): boolean {
  if (c.library_capable) return true;
  const id = (c.id || '').toLowerCase();
  const plat = (c.platform || '').toLowerCase();
  const mediaPlat = (c.media_platform || '').toLowerCase();
  return (
    /^(alfatreze\.)?tau($|[ ._])/.test(id) ||
    id.startsWith('tau.') ||
    plat === 'tau' ||
    mediaPlat === 'tau'
  );
}

/** Identifies HarpMudd Mp3Player music cores without matching unrelated HarpMudd arcade cores. */
export function isHarpMuddCore(
  c: Pick<Core, 'id' | 'author' | 'platform' | 'media_platform' | 'library_capable' | 'playlist'>,
): boolean {
  if (c.library_capable) return false;
  const id = (c.id || '').toLowerCase();
  const author = (c.author || '').toLowerCase();
  const plat = (c.platform || '').toLowerCase();
  const mediaPlat = (c.media_platform || '').toLowerCase();
  if (id.startsWith('harpmudd.mp3player')) return true;
  if (plat === 'mp3player' || mediaPlat === 'mp3player') return true;
  return author === 'harpmudd' && !!c.playlist;
}

export const detectedMusicCores = writable<{ tauAlpha: boolean; harpmudd: boolean }>({
  tauAlpha: false,
  harpmudd: false,
});

export function syncDetectedMusicCores(cores: Core[]): void {
  detectedMusicCores.set({
    tauAlpha: cores.some(isTauAlphaCore),
    harpmudd: cores.some(isHarpMuddCore),
  });
}

function resolveFlag(mode: MusicCoreMode, detected: boolean): boolean {
  if (mode === 'on') return true;
  if (mode === 'off') return false;
  return detected;
}

export const musicFeatures = derived(
  [musicFlagsConfig, detectedMusicCores],
  ([$cfg, $det]): MusicFeatures => {
    const tauAlpha = resolveFlag($cfg.tauAlpha, $det.tauAlpha);
    const harpmudd = resolveFlag($cfg.harpmudd, $det.harpmudd);
    return {
      tauAlpha,
      harpmudd,
      music: tauAlpha || harpmudd,
      playlists: tauAlpha,
      meters: tauAlpha,
      appearance: tauAlpha,
      halcyon: tauAlpha,
      detectedTauAlpha: $det.tauAlpha,
      detectedHarpMudd: $det.harpmudd,
    };
  },
);

export function isMusicCoreAllowed(
  c: Pick<Core, 'id' | 'author' | 'platform' | 'media_platform' | 'library_capable' | 'playlist'>,
  features: Pick<MusicFeatures, 'tauAlpha' | 'harpmudd'>,
): boolean {
  if (isTauAlphaCore(c)) return features.tauAlpha;
  if (isHarpMuddCore(c)) return features.harpmudd;
  return features.tauAlpha || features.harpmudd;
}

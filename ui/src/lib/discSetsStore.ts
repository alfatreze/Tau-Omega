/** Which library files make up one disc: a `.cue` or `.gdi` and the tracks it names, as the last scan found them. */
import { get, writable } from 'svelte/store';
import type { VaultItemRecord } from './generated';
import { vaultDiscSets, type DiscSet } from './tau-api';

export interface DiscIndex {
  /** The tracks of each disc, by the key of the file that names them. */
  tracksOf: Map<string, { rel_path: string; bytes: number }[]>;
  /** Every track of every disc, by key. */
  tracks: Set<string>;
}

const keyOf = (it: Pick<VaultItemRecord, 'source_id' | 'rel_path'>) => `${it.source_id}:${it.rel_path}`;

export const discIndex = writable<DiscIndex>({ tracksOf: new Map(), tracks: new Set() });

/** Only discs whose own file is still listed count, so nothing disappears when that file is gone. */
export function indexDiscs(sets: DiscSet[], items: VaultItemRecord[]): DiscIndex {
  const listed = new Set(items.map(keyOf));
  const index: DiscIndex = { tracksOf: new Map(), tracks: new Set() };
  for (const s of sets) {
    const key = `${s.source_id}:${s.rel_path}`;
    if (!listed.has(key)) continue;
    index.tracksOf.set(key, s.parts);
    for (const p of s.parts) index.tracks.add(`${s.source_id}:${p.rel_path}`);
  }
  return index;
}

export async function loadDiscs(items: VaultItemRecord[]): Promise<void> {
  const sets = await vaultDiscSets().catch(() => [] as DiscSet[]);
  const next = indexDiscs(sets, items);
  if (next.tracksOf.size || get(discIndex).tracksOf.size) discIndex.set(next);
}

export const isTrack = (index: DiscIndex, it: VaultItemRecord) => index.tracks.has(keyOf(it));

/** The size of a game's file with the tracks that go along with it. */
export const bytesWithTracks = (index: DiscIndex, it: VaultItemRecord) =>
  (index.tracksOf.get(keyOf(it)) ?? []).reduce((sum, p) => sum + p.bytes, it.bytes);

/** Files that can be compared as copies of each other. Disc files cannot: two different discs often have the same text. */
export const comparable = (index: DiscIndex, items: VaultItemRecord[]) =>
  index.tracksOf.size ? items.filter((it) => !index.tracks.has(keyOf(it)) && !index.tracksOf.has(keyOf(it))) : items;

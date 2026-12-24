// The Library as games: which files are games, and which of them are one game. The Library page and card profiles share it.
import { get } from 'svelte/store';
import { bytesWithTracks, discIndex, isTrack, loadDiscs, type DiscIndex } from './discSetsStore';
import type { CollectionEvalContext } from './collectionsEval';
import { gameStatusMap } from './gameStatusStore';
import { groupGameEntries, type GameGroup } from './gameVariants';
import { normalizePlatformIdForCoreMatch, resolvePlatformMeta } from './platformCatalog';
import { vaultCollectionsList, vaultListItems, vaultModMetaList, vaultSyncRecipeList } from './tau-api';
import type { LibraryCollectionRecord, VaultItemRecord } from './generated';

export const itemKey = (it: Pick<VaultItemRecord, 'source_id' | 'rel_path'>) => `${it.source_id}:${it.rel_path}`;

/** Files that are games by themselves: not a mod, a track of a disc, a BIOS file or a file without a system. */
export const gameItems = (items: VaultItemRecord[], discs: DiscIndex) =>
  items.filter((it) => !it.parent_rel_path && !isTrack(discs, it) && !it.system_file && it.platform_id && it.is_recognized !== false);

/** Files grouped into games. The size of a disc counts its tracks. */
export const groupLibrary = (games: VaultItemRecord[], discs: DiscIndex): GameGroup[] =>
  groupGameEntries(
    games.map((it) => {
      const platformId = normalizePlatformIdForCoreMatch(it.platform_id);
      return {
        name: it.rel_path.split(/[/\\]/).filter(Boolean).pop() ?? it.rel_path,
        relPath: itemKey(it),
        folderRel: '',
        bytes: bytesWithTracks(discs, it),
        modified: it.updated_at_unix,
        platformId,
        platformName: resolvePlatformMeta(platformId).name,
      };
    }),
  );

export interface LibraryNow {
  groups: GameGroup[];
  collections: LibraryCollectionRecord[];
  ctx: CollectionEvalContext;
}

/** The whole library, read fresh. Fails rather than give half of it: a profile is compared with what it says. */
export async function loadLibraryNow(): Promise<LibraryNow> {
  const [items, collections, modMeta, syncRecipes] = await Promise.all([
    vaultListItems(null, null),
    vaultCollectionsList(),
    vaultModMetaList(null),
    vaultSyncRecipeList(null, null),
  ]);
  await loadDiscs(items);
  const discs = get(discIndex);
  return {
    groups: groupLibrary(gameItems(items, discs), discs),
    collections,
    ctx: {
      vaultByKey: new Map(items.map((it) => [itemKey(it), it])),
      modItems: items.filter((it) => !!it.parent_rel_path),
      modMetaByKey: new Map(modMeta.map((m) => [itemKey(m), m])),
      syncRecipes,
      statusMap: get(gameStatusMap),
    },
  };
}

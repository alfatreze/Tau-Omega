// Which library files a card profile asks for, and what to leave out when they do not fit (D-048). No calls, no state.
import { collectionItemKeyForGroup, evaluateCollectionGroups } from './collectionsEval';
import { primaryFiles, type GameGroup, type GameVariantFile } from './gameVariants';
import type { CardProfile, ProfileChange, ProfileEntry, ProfileVersions, ProfileWant } from './generated';
import type { LibraryNow } from './libraryGames';
import type { ListCore } from './listCores';

/** Kept free on the card, as sending does. */
const SPACE_MARGIN = 16 * 1024 * 1024;

export interface EntryContent {
  games: number;
  files: number;
  bytes: number;
}

export interface ProfileFiles {
  /** For each entry, everything it holds, also what an earlier entry has too. */
  entries: EntryContent[];
  wanted: ProfileWant[];
  /** The size of all wanted files, each counted once. */
  bytes: number;
  /** Patched versions of these games, which the Send window makes. */
  recipeIds: string[];
  /** Games that go through a core's own list instead. */
  through: { core: ListCore; games: number }[];
}

function gamesOf(entry: ProfileEntry, lib: LibraryNow): GameGroup[] {
  if (entry.kind === 'system') return lib.groups.filter((g) => g.platformId === entry.key);
  if (entry.kind === 'game') return lib.groups.filter((g) => collectionItemKeyForGroup(g) === entry.key);
  const collection = lib.collections.find((c) => c.id === entry.key);
  return collection ? evaluateCollectionGroups(collection, lib.groups, lib.ctx) : [];
}

function filesOf(game: GameGroup, versions: ProfileVersions, oneEach: Set<string>): GameVariantFile[] {
  if (versions === 'all') return game.variants;
  if (versions === 'one_per_game') return game.variants.filter((v) => oneEach.has(v.relPath));
  return primaryFiles(game);
}

/** `oneEach` are the files the "one version per game" filter keeps. */
export function filesFor(profile: CardProfile, lib: LibraryNow, oneEach: Set<string>, lists: ListCore[] = []): ProfileFiles {
  const never = new Set(profile.never.map((g) => g.key));
  const taken = new Set<string>();
  const through = new Map<string, Set<string>>();
  const out: ProfileFiles = { entries: [], wanted: [], bytes: 0, recipeIds: [], through: [] };
  profile.entries.forEach((entry, index) => {
    const content: EntryContent = { games: 0, files: 0, bytes: 0 };
    for (const game of gamesOf(entry, lib)) {
      const key = collectionItemKeyForGroup(game);
      if (never.has(key)) continue;
      const files = filesOf(game, entry.versions, oneEach);
      if (!files.length) continue;
      content.games += 1;
      const list = lists.find((l) => l.platform === game.platformId);
      if (list) through.set(list.coreId, (through.get(list.coreId) ?? new Set()).add(key));
      for (const file of files) {
        content.files += 1;
        content.bytes += file.bytes;
        const item = lib.ctx.vaultByKey.get(file.relPath);
        if (!item || list || taken.has(file.relPath)) continue;
        taken.add(file.relPath);
        out.bytes += file.bytes;
        const title = files.length > 1 && !file.disc ? file.name.replace(/\.[^.]+$/, '') : `${game.title}${file.disc ? ` (${file.disc})` : ''}`;
        out.wanted.push({ title, source_id: item.source_id, rel_path: item.rel_path, entry: index });
      }
    }
    out.entries.push(content);
  });
  out.recipeIds = lib.ctx.syncRecipes.filter((r) => taken.has(`${r.source_id}:${r.base_rel_path}`)).map((r) => r.id);
  out.through = lists.flatMap((core) => (through.has(core.coreId) ? [{ core, games: through.get(core.coreId)!.size }] : []));
  return out;
}

const added = (c: ProfileChange) => c.bytes_to_write - c.bytes_freed;

/** How many bytes the ticked changes are over what the card has free; 0 when they fit or the card cannot be measured. */
export function tooMuch(ticked: ProfileChange[], free: number | null): number {
  if (free === null) return 0;
  const need = ticked.reduce((sum, c) => sum + added(c), 0);
  return need > 0 ? Math.max(0, need + SPACE_MARGIN - free) : 0;
}

/** The entries to leave out so that the rest fits, from the end of the list. Empty when leaving them all out is not enough. */
export function entriesToLeaveOut(ticked: ProfileChange[], entryCount: number, over: number): number[] {
  const out: number[] = [];
  let left = over;
  for (let i = entryCount - 1; i >= 0 && left > 0; i--) {
    const bytes = ticked.reduce((sum, c) => sum + (c.entry === i ? added(c) : 0), 0);
    if (bytes <= 0) continue;
    out.push(i);
    left -= bytes;
  }
  return left > 0 ? [] : out;
}

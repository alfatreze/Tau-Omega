import { get, writable } from 'svelte/store';
import { gameArtResolveBatch, gameMetaResolveBatch } from './tau-api';
import type { GameArtResult, GameMeta } from './types';

export type CoreFilesViewMode = 'list' | 'grid';

const VIEW_MODE_KEY = 'tau.coreFiles.viewMode';

function readInitialViewMode(): CoreFilesViewMode {
  if (typeof localStorage === 'undefined') return 'list';
  return localStorage.getItem(VIEW_MODE_KEY) === 'grid' ? 'grid' : 'list';
}

/** Shared List / Grid preference across Pocket and Game Bub core file browsers (defaults to 'list'). */
export const coreFilesViewMode = writable<CoreFilesViewMode>(readInitialViewMode());
coreFilesViewMode.subscribe((mode) => {
  if (typeof localStorage !== 'undefined') {
    localStorage.setItem(VIEW_MODE_KEY, mode);
  }
});

/** Strip filename path and short alphanumeric extension for clean game card display. */
export function displayGameTitle(romName: string): string {
  const base = (romName.split(/[/\\]/).pop() ?? romName).trim();
  const dot = base.lastIndexOf('.');
  if (dot > 0) {
    const ext = base.slice(dot + 1);
    if (ext.length >= 1 && ext.length <= 8 && /^[a-z0-9]+$/i.test(ext)) {
      return base.slice(0, dot).trim();
    }
  }
  return base;
}

export function gameArtCacheKey(platformId: string, romName: string): string {
  return `${platformId.trim().toLowerCase()}::${romName.trim()}`;
}

/** Resolved per-game artwork keyed by `gameArtCacheKey(platformId, romName)`. `null` means looked up and not found. */
export const gameArtMap = writable<Record<string, GameArtResult | null>>({});

/** Resolved per-game metadata/genres keyed by `gameArtCacheKey(platformId, romName)`. */
export const gameMetaMap = writable<Record<string, GameMeta>>({});

export type EnrichPriority = 'visible' | 'platform' | 'background';
export type PriorityRank = 0 | 1 | 2;
export type GameEnrichStatus = 'queued' | 'fetching' | 'ready' | 'missing';

/** Per-game background enrichment state keyed by `gameArtCacheKey(platformId, romName)`. */
export const gameEnrichStatusMap = writable<Record<string, GameEnrichStatus>>({});

export interface EnrichQueueStats {
  active: boolean;
  queued: number;
  fetching: number;
  completed: number;
  total: number;
  activePlatform: string | null;
}

export const enrichQueueStats = writable<EnrichQueueStats>({
  active: false,
  queued: 0,
  fetching: 0,
  completed: 0,
  total: 0,
  activePlatform: null,
});

interface QueueEntry {
  key: string;
  platformId: string;
  romName: string;
  priority: PriorityRank;
  seq: number;
  needsArt: boolean;
  needsMeta: boolean;
  forceArt: boolean;
}

const PRIORITY_BATCH_SIZE: Record<PriorityRank, number> = {
  0: 6,
  1: 10,
  2: 8,
};

const pendingQueue = new Map<string, QueueEntry>();
const activeFetching = new Set<string>();
let nextSeq = 1;
let sweepTotal = 0;
let sweepCompleted = 0;
let activePlatformId: string | null = null;
let pumpTimer: ReturnType<typeof setTimeout> | null = null;
let pumping = false;

function isArtLookupEligible(platformId: string, romName: string): boolean {
  const p = platformId.trim().toLowerCase();
  const r = romName.trim();
  if (!p || !r || p === 'tau' || p === 'gamebub' || p === 'other') return false;
  return true;
}

function syncStats() {
  const queued = pendingQueue.size;
  const fetching = activeFetching.size;
  const active = queued > 0 || fetching > 0;
  if (!active) {
    sweepTotal = 0;
    sweepCompleted = 0;
  }
  const total = Math.max(sweepTotal, sweepCompleted + queued + fetching);
  enrichQueueStats.set({
    active,
    queued,
    fetching,
    completed: sweepCompleted,
    total,
    activePlatform: activePlatformId,
  });
}

function schedulePump(delayMs = 24) {
  if (pumping || pumpTimer !== null) return;
  pumpTimer = setTimeout(() => {
    pumpTimer = null;
    void pumpQueue();
  }, delayMs);
}

function stageItemIntoQueue(
  platformId: string,
  romName: string,
  priorityRank: PriorityRank,
  opts: { wantArt?: boolean; wantMeta?: boolean; forceArt?: boolean },
  statusBatch: Map<string, GameEnrichStatus>,
): boolean {
  if (!isArtLookupEligible(platformId, romName)) return false;
  const plat = platformId.trim().toLowerCase();
  const rom = romName.trim();
  const key = gameArtCacheKey(plat, rom);

  const artCur = get(gameArtMap);
  const metaCur = get(gameMetaMap);
  const wantArt = opts.wantArt ?? true;
  const wantMeta = opts.wantMeta ?? true;
  const forceArt = opts.forceArt ?? false;

  const needsArt = wantArt && (forceArt || !(key in artCur));
  const needsMeta = wantMeta && !(key in metaCur);

  if (!needsArt && !needsMeta) {
    if (key in artCur) {
      const targetStatus: GameEnrichStatus = artCur[key]?.data_url ? 'ready' : 'missing';
      if (get(gameEnrichStatusMap)[key] !== targetStatus) {
        statusBatch.set(key, targetStatus);
      }
    }
    return false;
  }

  if (activeFetching.has(key)) {
    return false;
  }

  const existing = pendingQueue.get(key);
  if (existing) {
    const promoted = priorityRank < existing.priority;
    if (promoted) {
      existing.priority = priorityRank;
      if (priorityRank === 0) {
        // Jump newly visible cards to the head of Tier 0.
        existing.seq = nextSeq++;
      }
    }
    existing.needsArt = existing.needsArt || needsArt;
    existing.needsMeta = existing.needsMeta || needsMeta;
    existing.forceArt = existing.forceArt || forceArt;
    return promoted;
  }

  pendingQueue.set(key, {
    key,
    platformId: plat,
    romName: rom,
    priority: priorityRank,
    seq: nextSeq++,
    needsArt,
    needsMeta,
    forceArt,
  });
  sweepTotal += 1;
  statusBatch.set(key, 'queued');
  return true;
}

function flushStatusBatch(statusBatch: Map<string, GameEnrichStatus>) {
  if (statusBatch.size === 0) return;
  gameEnrichStatusMap.update((cur) => {
    const next = { ...cur };
    for (const [key, status] of statusBatch.entries()) {
      next[key] = status;
    }
    return next;
  });
}

function pickNextBatch(): { priority: PriorityRank; platformId: string; entries: QueueEntry[] } | null {
  if (pendingQueue.size === 0) return null;

  let minPriority: PriorityRank = 2;
  for (const entry of pendingQueue.values()) {
    if (entry.priority < minPriority) {
      minPriority = entry.priority;
      if (minPriority === 0) break;
    }
  }

  let chosenPlatform: string | null = null;
  if (minPriority === 1 && activePlatformId) {
    for (const entry of pendingQueue.values()) {
      if (entry.priority === 1 && entry.platformId === activePlatformId) {
        chosenPlatform = activePlatformId;
        break;
      }
    }
  }

  const candidates: QueueEntry[] = [];
  for (const entry of pendingQueue.values()) {
    if (entry.priority !== minPriority) continue;
    if (!chosenPlatform) chosenPlatform = entry.platformId;
    if (entry.platformId !== chosenPlatform) continue;
    candidates.push(entry);
  }

  if (!chosenPlatform || candidates.length === 0) return null;

  if (minPriority === 0) {
    // Most recently scrolled-into-view items resolve first.
    candidates.sort((a, b) => b.seq - a.seq);
  } else {
    candidates.sort((a, b) => a.seq - b.seq);
  }

  const batchSize = PRIORITY_BATCH_SIZE[minPriority];
  const chosen = candidates.slice(0, batchSize);
  for (const entry of chosen) {
    pendingQueue.delete(entry.key);
  }

  return { priority: minPriority, platformId: chosenPlatform, entries: chosen };
}

function emptyMetaFor(platformId: string, romName: string): GameMeta {
  return {
    rom_name: romName,
    platform_id: platformId,
    genre: null,
    developer: null,
    publisher: null,
    release_year: null,
    region: null,
    matched_name: null,
  };
}

function waitMs(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function pumpQueue() {
  if (pumping) return;
  pumping = true;
  try {
    while (pendingQueue.size > 0) {
      const batch = pickNextBatch();
      if (!batch) break;

      const { priority, platformId, entries } = batch;
      for (const entry of entries) {
        activeFetching.add(entry.key);
      }

      gameEnrichStatusMap.update((cur) => {
        const next = { ...cur };
        for (const entry of entries) {
          next[entry.key] = 'fetching';
        }
        return next;
      });
      syncStats();

      const artEntries = entries.filter((e) => e.needsArt);
      const metaEntries = entries.filter((e) => e.needsMeta);
      const artRoms = artEntries.map((e) => e.romName);
      const metaRoms = metaEntries.map((e) => e.romName);
      const forceAny = artEntries.some((e) => e.forceArt);

      const [artSettled, metaSettled] = await Promise.all([
        artRoms.length
          ? gameArtResolveBatch(platformId, artRoms, 'boxart', forceAny).then(
              (res) => ({ ok: true as const, res }),
              () => ({ ok: false as const, res: [] as GameArtResult[] }),
            )
          : Promise.resolve({ ok: true as const, res: [] as GameArtResult[] }),
        metaRoms.length
          ? gameMetaResolveBatch(platformId, metaRoms).then(
              (res) => ({ ok: true as const, res }),
              () => ({ ok: false as const, res: [] as GameMeta[] }),
            )
          : Promise.resolve({ ok: true as const, res: [] as GameMeta[] }),
      ]);

      if (artRoms.length && artSettled.ok) {
        const hitMap = new Map<string, GameArtResult>();
        for (const res of artSettled.res) {
          hitMap.set(res.rom_name, res);
        }
        gameArtMap.update((cur) => {
          const next = { ...cur };
          for (const rom of artRoms) {
            next[gameArtCacheKey(platformId, rom)] = hitMap.get(rom) ?? null;
          }
          return next;
        });
      }

      if (metaRoms.length && metaSettled.ok) {
        const byRom = new Map<string, GameMeta>();
        for (const item of metaSettled.res) {
          byRom.set(item.rom_name, item);
        }
        gameMetaMap.update((cur) => {
          const next = { ...cur };
          for (const rom of metaRoms) {
            next[gameArtCacheKey(platformId, rom)] = byRom.get(rom) ?? emptyMetaFor(platformId, rom);
          }
          return next;
        });
      }

      const latestArt = get(gameArtMap);
      gameEnrichStatusMap.update((cur) => {
        const next = { ...cur };
        for (const entry of entries) {
          activeFetching.delete(entry.key);
          const artOk = !entry.needsArt || artSettled.ok;
          const metaOk = !entry.needsMeta || metaSettled.ok;
          if (!artOk && !metaOk) {
            // Allow future visits to retry if transient network error occurred.
            delete next[entry.key];
          } else {
            const artHit = latestArt[entry.key];
            if (artHit?.data_url) {
              next[entry.key] = 'ready';
            } else if (entry.key in latestArt && latestArt[entry.key] === null) {
              next[entry.key] = 'missing';
            } else if (artOk && metaOk) {
              next[entry.key] = 'ready';
            }
          }
        }
        return next;
      });

      sweepCompleted += entries.length;
      syncStats();

      if (pendingQueue.size > 0) {
        let hasVisibleWaiting = false;
        for (const queuedEntry of pendingQueue.values()) {
          if (queuedEntry.priority === 0) {
            hasVisibleWaiting = true;
            break;
          }
        }
        const yieldDelay = hasVisibleWaiting || priority === 0 ? 16 : priority === 1 ? 32 : 110;
        await waitMs(yieldDelay);
      }
    }
  } finally {
    pumping = false;
    if (pendingQueue.size > 0) {
      schedulePump(16);
    } else {
      syncStats();
    }
  }
}

/** Queues the entire scanned/synced library in Tier 3 (background) priority like Plex. */
export function enqueueBackgroundLibrarySync(items: { platformId: string; romName: string }[]) {
  if (!items.length) return;
  const statusBatch = new Map<string, GameEnrichStatus>();
  let queuedAny = false;
  for (const item of items) {
    if (
      stageItemIntoQueue(
        item.platformId,
        item.romName,
        2,
        { wantArt: true, wantMeta: true },
        statusBatch,
      )
    ) {
      queuedAny = true;
    }
  }
  flushStatusBatch(statusBatch);
  if (queuedAny) {
    syncStats();
    schedulePump(40);
  }
}

/** Promotes all uncached games in an opened platform view to Tier 2 (platform) priority. */
export function prioritizePlatformItems(platformId: string, romNames: string[]) {
  const plat = platformId.trim().toLowerCase();
  if (!plat || plat === 'tau' || plat === 'gamebub' || plat === 'other') return;
  activePlatformId = plat;
  const statusBatch = new Map<string, GameEnrichStatus>();
  let changed = false;
  for (const rom of romNames) {
    if (stageItemIntoQueue(plat, rom, 1, { wantArt: true, wantMeta: true }, statusBatch)) {
      changed = true;
    }
  }
  flushStatusBatch(statusBatch);
  syncStats();
  if (changed || pendingQueue.size > 0) {
    schedulePump(20);
  }
}

/** Demotes remaining Tier 2 items of a closed platform back to Tier 3 background sweep. */
export function deprioritizePlatform(platformId: string) {
  const plat = platformId.trim().toLowerCase();
  if (activePlatformId === plat) {
    activePlatformId = null;
  }
  for (const entry of pendingQueue.values()) {
    if (entry.platformId === plat && entry.priority === 1) {
      entry.priority = 2;
    }
  }
  syncStats();
}

/** Immediately promotes an on-screen game card to Tier 1 (visible) priority. */
export function promoteVisibleGame(platformId: string, romName: string) {
  const statusBatch = new Map<string, GameEnrichStatus>();
  const changed = stageItemIntoQueue(
    platformId,
    romName,
    0,
    { wantArt: true, wantMeta: true },
    statusBatch,
  );
  flushStatusBatch(statusBatch);
  if (changed) {
    syncStats();
    schedulePump(16);
  }
}

/** Fetches genre/region metadata for all ROMs in a platform/folder via Tier 2 priority. */
export async function requestGameGenres(platformId: string, romNames: string[]) {
  const plat = platformId.trim().toLowerCase();
  if (!plat || plat === 'tau' || plat === 'gamebub' || plat === 'other' || !romNames.length) return;
  const statusBatch = new Map<string, GameEnrichStatus>();
  let changed = false;
  for (const rom of romNames) {
    if (stageItemIntoQueue(plat, rom, 1, { wantArt: false, wantMeta: true }, statusBatch)) {
      changed = true;
    }
  }
  flushStatusBatch(statusBatch);
  if (changed) {
    syncStats();
    schedulePump(24);
  }
}

/** Queues a game ROM for high-priority cover art resolution. */
export function requestGameArt(platformId: string, romName: string, force = false) {
  const statusBatch = new Map<string, GameEnrichStatus>();
  const changed = stageItemIntoQueue(
    platformId,
    romName,
    0,
    { wantArt: true, wantMeta: false, forceArt: force },
    statusBatch,
  );
  flushStatusBatch(statusBatch);
  if (changed) {
    syncStats();
    schedulePump(16);
  }
}

export function setGameArtEntry(platformId: string, romName: string, result: GameArtResult) {
  const key = gameArtCacheKey(platformId, romName);
  pendingQueue.delete(key);
  activeFetching.delete(key);
  gameArtMap.update((cur) => ({ ...cur, [key]: result }));
  gameEnrichStatusMap.update((cur) => ({ ...cur, [key]: result.data_url ? 'ready' : 'missing' }));
  syncStats();
  if (typeof window !== 'undefined') {
    window.dispatchEvent(
      new CustomEvent('tau-game-art-changed', { detail: { platformId, romName } }),
    );
  }
}

export function clearGameArtEntry(platformId: string, romName: string) {
  const key = gameArtCacheKey(platformId, romName);
  pendingQueue.delete(key);
  activeFetching.delete(key);
  gameArtMap.update((cur) => {
    const next = { ...cur };
    delete next[key];
    return next;
  });
  gameEnrichStatusMap.update((cur) => {
    const next = { ...cur };
    delete next[key];
    return next;
  });
  syncStats();
  if (typeof window !== 'undefined') {
    window.dispatchEvent(
      new CustomEvent('tau-game-art-changed', { detail: { platformId, romName, reset: true } }),
    );
  }
}

/** Clear cached in-memory artwork entries (e.g. after changing global cover conditioning settings). */
export function clearAllGameArtCache() {
  gameArtMap.set({});
  gameEnrichStatusMap.set({});
}

/** Svelte action that immediately promotes visible/near-viewport game cards to Tier 1 priority. */
export function lazyGameArt(
  node: HTMLElement,
  params: { platformId: string; romName: string },
) {
  let cur = params;
  let observer: IntersectionObserver | null = null;

  const setup = () => {
    observer?.disconnect();
    observer = null;
    if (!isArtLookupEligible(cur.platformId, cur.romName)) return;
    if (typeof IntersectionObserver === 'undefined') {
      promoteVisibleGame(cur.platformId, cur.romName);
      return;
    }
    observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          promoteVisibleGame(cur.platformId, cur.romName);
          observer?.disconnect();
          observer = null;
        }
      },
      { rootMargin: '120px' },
    );
    observer.observe(node);
  };

  setup();
  return {
    update(next: { platformId: string; romName: string }) {
      if (next.platformId !== cur.platformId || next.romName !== cur.romName) {
        cur = next;
        setup();
      }
    },
    destroy() {
      observer?.disconnect();
    },
  };
}

import { writable } from 'svelte/store';
import { persistHostKey } from './hostState';

export type GameStatusId =
  | 'incomplete'
  | 'finished'
  | 'completed_100'
  | 'retired'
  | 'never_playing'
  | 'now_playing'
  | 'backlogged'
  | 'hidden';

export interface GameStatusOption {
  id: GameStatusId;
  label: string;
  icon: string;
  group: 1 | 2 | 3;
}

export const GAME_STATUS_OPTIONS: readonly GameStatusOption[] = [
  { id: 'incomplete', label: 'Incomplete', icon: 'clock-countdown', group: 1 },
  { id: 'finished', label: 'Finished', icon: 'flag-checkered', group: 1 },
  { id: 'completed_100', label: 'Completed 100%', icon: 'trophy', group: 1 },
  { id: 'retired', label: 'Retired', icon: 'flag-ban', group: 1 },
  { id: 'never_playing', label: 'Never Playing', icon: 'prohibit', group: 1 },
  { id: 'now_playing', label: 'Now Playing', icon: 'game-controller', group: 2 },
  { id: 'backlogged', label: 'Backlogged', icon: 'clock', group: 2 },
  { id: 'hidden', label: 'Hidden', icon: 'eye-slash', group: 3 },
];

export const GAME_STATUS_BY_ID: Record<GameStatusId, GameStatusOption> = Object.fromEntries(
  GAME_STATUS_OPTIONS.map((o) => [o.id, o]),
) as Record<GameStatusId, GameStatusOption>;

const STATUS_KEY = 'tau.gameStatus';

function readStored(): Record<string, GameStatusId> {
  if (typeof localStorage === 'undefined') return {};
  try {
    const raw = localStorage.getItem(STATUS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return {};
    const out: Record<string, GameStatusId> = {};
    for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof v === 'string' && v in GAME_STATUS_BY_ID) {
        out[k] = v as GameStatusId;
      }
    }
    return out;
  } catch {
    return {};
  }
}

function saveStored(next: Record<string, GameStatusId>) {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(STATUS_KEY, JSON.stringify(next));
    void persistHostKey(STATUS_KEY, next);
  } catch {
    // ignore quota errors
  }
}

export const gameStatusMap = writable<Record<string, GameStatusId>>(readStored());

export function refreshGameStatusFromStorage() {
  gameStatusMap.set(readStored());
}

export function gameStatusKey(platformId: string, groupKey: string): string {
  const cleanKey = groupKey.includes(':') ? groupKey.split(':').slice(1).join(':') : groupKey;
  return `${(platformId || '').trim().toLowerCase()}:${cleanKey.trim().toLowerCase()}`;
}

export function setGameStatus(key: string, status: GameStatusId | null) {
  gameStatusMap.update((cur) => {
    const next = { ...cur };
    if (status === null) {
      delete next[key];
    } else {
      next[key] = status;
    }
    saveStored(next);
    return next;
  });
}

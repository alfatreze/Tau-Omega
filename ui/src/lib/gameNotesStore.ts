import { writable } from 'svelte/store';
import { persistHostKey } from './hostState';

export interface GameNote {
  id: string;
  text: string;
  createdAt: number;
  updatedAt: number;
}

const STORAGE_KEY = 'tau.gameNotes';

function readStoredNotes(): Record<string, GameNote[]> {
  try {
    if (typeof localStorage === 'undefined') return {};
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, GameNote[]>) : {};
  } catch {
    return {};
  }
}

function writeStoredNotes(map: Record<string, GameNote[]>): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Ignore storage quota / privacy mode failures
  }
  void persistHostKey(STORAGE_KEY, map);
}

export function refreshGameNotesFromStorage(): void {
  gameNotesMap.set(readStoredNotes());
}

export const gameNotesMap = writable<Record<string, GameNote[]>>(readStoredNotes());

export function gameNotesKey(platformId: string, groupKey: string): string {
  const plat = platformId.trim().toLowerCase();
  const bare = groupKey.includes('::') ? groupKey.slice(groupKey.indexOf('::') + 2) : groupKey;
  return `${plat}::${bare.trim().toLowerCase()}`;
}

export function addGameNote(key: string, text: string): GameNote | null {
  const clean = text.trim();
  if (!key || !clean) return null;
  const now = Math.floor(Date.now() / 1000);
  const note: GameNote = {
    id: `${now}-${Math.random().toString(36).slice(2, 8)}`,
    text: clean,
    createdAt: now,
    updatedAt: now,
  };
  gameNotesMap.update((cur) => {
    const next = { ...cur, [key]: [note, ...(cur[key] ?? [])] };
    writeStoredNotes(next);
    return next;
  });
  return note;
}

export function updateGameNote(key: string, id: string, text: string): void {
  const clean = text.trim();
  if (!key || !id || !clean) return;
  const now = Math.floor(Date.now() / 1000);
  gameNotesMap.update((cur) => {
    const list = cur[key] ?? [];
    const nextList = list.map((n) => (n.id === id ? { ...n, text: clean, updatedAt: now } : n));
    const next = { ...cur, [key]: nextList };
    writeStoredNotes(next);
    return next;
  });
}

export function deleteGameNote(key: string, id: string): void {
  if (!key || !id) return;
  gameNotesMap.update((cur) => {
    const list = (cur[key] ?? []).filter((n) => n.id !== id);
    const next = { ...cur };
    if (list.length) next[key] = list;
    else delete next[key];
    writeStoredNotes(next);
    return next;
  });
}

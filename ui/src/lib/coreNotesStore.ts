import { writable } from 'svelte/store';
import { persistHostKey } from './hostState';

export type CoreNoteKind = 'issue' | 'note';

export interface CoreNote {
  id: string;
  text: string;
  kind: CoreNoteKind;
  version: string;
  resolved: boolean;
  createdAt: number;
  updatedAt: number;
}

const STORAGE_KEY = 'tau.coreNotes';

function readStoredNotes(): Record<string, CoreNote[]> {
  try {
    if (typeof localStorage === 'undefined') return {};
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, CoreNote[]>) : {};
  } catch {
    return {};
  }
}

function writeStoredNotes(map: Record<string, CoreNote[]>): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Ignore storage quota / privacy mode failures
  }
  void persistHostKey(STORAGE_KEY, map);
}

export function refreshCoreNotesFromStorage(): void {
  coreNotesMap.set(readStoredNotes());
}

export const coreNotesMap = writable<Record<string, CoreNote[]>>(readStoredNotes());

export function coreNotesKey(device: string, coreId: string): string {
  return `${(device || '').trim().toLowerCase()}::${(coreId || '').trim().toLowerCase()}`;
}

export function addCoreNote(
  key: string,
  text: string,
  kind: CoreNoteKind = 'issue',
  version = '',
): CoreNote | null {
  const clean = text.trim();
  if (!key || !clean) return null;
  const now = Math.floor(Date.now() / 1000);
  const note: CoreNote = {
    id: `${now}-${Math.random().toString(36).slice(2, 8)}`,
    text: clean,
    kind,
    version: version.trim(),
    resolved: false,
    createdAt: now,
    updatedAt: now,
  };
  coreNotesMap.update((cur) => {
    const next = { ...cur, [key]: [note, ...(cur[key] ?? [])] };
    writeStoredNotes(next);
    return next;
  });
  return note;
}

export function updateCoreNote(
  key: string,
  id: string,
  text: string,
  kind?: CoreNoteKind,
): void {
  const clean = text.trim();
  if (!key || !id || !clean) return;
  const now = Math.floor(Date.now() / 1000);
  coreNotesMap.update((cur) => {
    const list = cur[key] ?? [];
    const nextList = list.map((n) =>
      n.id === id
        ? { ...n, text: clean, kind: kind ?? n.kind, updatedAt: now }
        : n,
    );
    const next = { ...cur, [key]: nextList };
    writeStoredNotes(next);
    return next;
  });
}

export function toggleCoreNoteResolved(key: string, id: string): void {
  if (!key || !id) return;
  const now = Math.floor(Date.now() / 1000);
  coreNotesMap.update((cur) => {
    const list = cur[key] ?? [];
    const nextList = list.map((n) =>
      n.id === id ? { ...n, resolved: !n.resolved, updatedAt: now } : n,
    );
    const next = { ...cur, [key]: nextList };
    writeStoredNotes(next);
    return next;
  });
}

export function deleteCoreNote(key: string, id: string): void {
  if (!key || !id) return;
  coreNotesMap.update((cur) => {
    const list = (cur[key] ?? []).filter((n) => n.id !== id);
    const next = { ...cur };
    if (list.length) next[key] = list;
    else delete next[key];
    writeStoredNotes(next);
    return next;
  });
}

import { get, writable } from 'svelte/store';
import { persistHostKey } from './hostState';

const STORAGE_KEY = 'tau.coreFavorites';

function readStored(): string[] {
  try {
    if (typeof localStorage === 'undefined') return [];
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const seen = new Set<string>();
    const out: string[] = [];
    for (const item of parsed) {
      if (typeof item !== 'string') continue;
      const clean = item.trim();
      const lower = clean.toLowerCase();
      if (clean && !seen.has(lower)) {
        seen.add(lower);
        out.push(clean);
      }
    }
    return out;
  } catch {
    return [];
  }
}

function writeStored(list: string[]): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(list));
  } catch {
    // Ignore storage quota or privacy restrictions
  }
  void persistHostKey(STORAGE_KEY, list);
}

export function refreshCoreFavoritesFromStorage(): void {
  coreFavorites.set(readStored());
}

export const coreFavorites = writable<string[]>(readStored());

export function isFavoriteCore(favs: string[], coreId: string): boolean {
  const target = (coreId || '').trim().toLowerCase();
  if (!target) return false;
  return favs.some((id) => id.trim().toLowerCase() === target);
}

export function addFavoriteCores(coreIds: string[]): number {
  let added = 0;
  coreFavorites.update((cur) => {
    const seen = new Set(cur.map((id) => id.toLowerCase()));
    const next = [...cur];
    for (const raw of coreIds) {
      const clean = (raw || '').trim();
      const lower = clean.toLowerCase();
      if (clean && !seen.has(lower)) {
        seen.add(lower);
        next.push(clean);
        added += 1;
      }
    }
    if (added > 0) writeStored(next);
    return next;
  });
  return added;
}

export function removeFavoriteCores(coreIds: string[]): void {
  const drop = new Set(coreIds.map((id) => (id || '').trim().toLowerCase()).filter(Boolean));
  if (!drop.size) return;
  coreFavorites.update((cur) => {
    const next = cur.filter((id) => !drop.has(id.trim().toLowerCase()));
    if (next.length !== cur.length) writeStored(next);
    return next;
  });
}

export function toggleFavoriteCore(coreId: string): boolean {
  const clean = (coreId || '').trim();
  if (!clean) return false;
  const cur = get(coreFavorites);
  if (isFavoriteCore(cur, clean)) {
    removeFavoriteCores([clean]);
    return false;
  }
  addFavoriteCores([clean]);
  return true;
}

export function toggleFavoritePlatform(enabledCoreIds: string[]): boolean {
  const cleanIds = enabledCoreIds.map((id) => id.trim()).filter(Boolean);
  if (!cleanIds.length) return false;
  const cur = get(coreFavorites);
  const anyFav = cleanIds.some((id) => isFavoriteCore(cur, id));
  if (anyFav) {
    removeFavoriteCores(cleanIds);
    return false;
  }
  addFavoriteCores(cleanIds);
  return true;
}

export interface CoreDragState {
  active: boolean;
  coreIds: string[];
  label: string;
  x: number;
  y: number;
  overDropZone: boolean;
}

export const coreDrag = writable<CoreDragState | null>(null);

function isOverFavDrop(x: number, y: number): boolean {
  if (typeof document === 'undefined') return false;
  for (const el of document.elementsFromPoint(x, y)) {
    if ((el as HTMLElement).dataset?.favDrop === 'true') return true;
  }
  return false;
}

export interface CoreDragParams {
  coreIds: string[];
  label: string;
  onDropAdded?: (added: number, label: string) => void;
}

export function dragCoreToFavorites(node: HTMLElement, initial: CoreDragParams) {
  let params = initial;
  let pointerId: number | null = null;
  let startX = 0;
  let startY = 0;
  let started = false;
  let suppressClick = false;

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    if (!params.coreIds.length) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest('[data-no-drag]')) return;
    pointerId = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    started = false;
  }

  function onPointerMove(e: PointerEvent) {
    if (pointerId !== e.pointerId) return;
    const dx = e.clientX - startX;
    const dy = e.clientY - startY;
    if (!started) {
      if (Math.hypot(dx, dy) <= 8) return;
      started = true;
    }
    e.preventDefault();
    coreDrag.set({
      active: true,
      coreIds: params.coreIds,
      label: params.label,
      x: e.clientX,
      y: e.clientY,
      overDropZone: isOverFavDrop(e.clientX, e.clientY),
    });
  }

  function finish(e: PointerEvent) {
    if (pointerId !== e.pointerId) return;
    const wasStarted = started;
    pointerId = null;
    started = false;
    if (!wasStarted) return;

    const over = isOverFavDrop(e.clientX, e.clientY);
    coreDrag.set(null);
    suppressClick = true;
    setTimeout(() => {
      suppressClick = false;
    }, 150);

    if (over) {
      const added = addFavoriteCores(params.coreIds);
      params.onDropAdded?.(added, params.label);
    }
  }

  function onDragStart(e: DragEvent) {
    if (params.coreIds.length) e.preventDefault();
  }

  function onClickCapture(e: MouseEvent) {
    if (!suppressClick) return;
    e.preventDefault();
    e.stopPropagation();
  }

  node.addEventListener('pointerdown', onPointerDown);
  node.addEventListener('dragstart', onDragStart);
  node.addEventListener('click', onClickCapture, true);
  window.addEventListener('pointermove', onPointerMove);
  window.addEventListener('pointerup', finish);
  window.addEventListener('pointercancel', finish);

  return {
    update(next: CoreDragParams) {
      params = next;
    },
    destroy() {
      node.removeEventListener('pointerdown', onPointerDown);
      node.removeEventListener('dragstart', onDragStart);
      node.removeEventListener('click', onClickCapture, true);
      window.removeEventListener('pointermove', onPointerMove);
      window.removeEventListener('pointerup', finish);
      window.removeEventListener('pointercancel', finish);
    },
  };
}

// Persistent Library Vault scan state store (`D-030`, Pause / Resume / Cancel + ETA).
// Survives view switches so a full-view initial scan or background rescan keeps updating.
import { get, writable } from 'svelte/store';
import { newJobId, onVaultScanProgress } from './backend';
import { vaultScanCancel, vaultScanPause, vaultScanResume, vaultScanSource, type VaultScanOptions } from './tau-api';
import type { LibrarySourceConfig, MovedFile, VaultItemRecord } from './generated';
import type { VaultScanProgress } from './types';

export type ActiveVaultScanState = {
  running: boolean;
  scanId: string;
  progress: VaultScanProgress | null;
  error: string;
  cancelled: boolean;
};

const INITIAL: ActiveVaultScanState = {
  running: false,
  scanId: '',
  progress: null,
  error: '',
  cancelled: false,
};

export const activeVaultScan = writable<ActiveVaultScanState>(INITIAL);

/** The engine's code for a folder that suddenly shows far fewer games: a drive may not be connected. */
const LIBRARY_SHRANK = 57;
/** A scan that stopped to ask whether a much shorter list is right. */
export const shrunkScan = writable<{ source: LibrarySourceConfig; message: string; accept: () => Promise<VaultItemRecord[] | null> } | null>(null);

/** Files the last scan of each folder found somewhere else than before, by folder id. */
export const movedFiles = writable<Record<string, { name: string; moves: MovedFile[] }>>({});

let listenerReady = false;
let elapsedTimer: ReturnType<typeof setInterval> | null = null;

function ensureScanListener() {
  if (listenerReady) return;
  listenerReady = true;
  void onVaultScanProgress((ev) => {
    activeVaultScan.update((cur) => {
      if (!cur.running || cur.scanId !== ev.scan_id) return cur;
      return {
        ...cur,
        progress: ev,
        cancelled: ev.phase === 'cancelled',
      };
    });
  }).catch(() => {});
}

function startElapsedTicker() {
  stopElapsedTicker();
  elapsedTimer = setInterval(() => {
    activeVaultScan.update((cur) => {
      if (!cur.running || !cur.progress || cur.progress.paused) return cur;
      return {
        ...cur,
        progress: {
          ...cur.progress,
          elapsed_ms: cur.progress.elapsed_ms + 1000,
        },
      };
    });
  }, 1000);
}

function stopElapsedTicker() {
  if (elapsedTimer) {
    clearInterval(elapsedTimer);
    elapsedTimer = null;
  }
}

export async function startVaultScan(
  source: LibrarySourceConfig,
  options: VaultScanOptions = {},
  onComplete?: (items: VaultItemRecord[]) => void | Promise<void>,
): Promise<VaultItemRecord[] | null> {
  if (get(activeVaultScan).running) return null;
  ensureScanListener();
  const scanId = newJobId();
  activeVaultScan.set({
    running: true,
    scanId,
    progress: {
      scan_id: scanId,
      source_id: source.id,
      source_name: source.name,
      location: source.location,
      phase: 'discovering',
      paused: false,
      compute_hashes: !!options.fingerprints,
      dirs_scanned: 0,
      files_seen: 0,
      roms_found: 0,
      top_dirs_done: 0,
      top_dirs_total: 0,
      items_done: 0,
      items_total: 0,
      bytes_done: 0,
      bytes_total: 0,
      elapsed_ms: 0,
      eta_seconds: null,
      current_path: source.location,
    },
    error: '',
    cancelled: false,
  });
  startElapsedTicker();

  try {
    const { items, moved } = await vaultScanSource(source.id, options, scanId);
    stopElapsedTicker();
    activeVaultScan.set(INITIAL);
    movedFiles.update(({ [source.id]: _, ...rest }) => (moved.length ? { ...rest, [source.id]: { name: source.name, moves: moved } } : rest));
    if (onComplete) await onComplete(items);
    return items;
  } catch (err) {
    stopElapsedTicker();
    const cur = get(activeVaultScan);
    const code = err && typeof err === 'object' && 'code' in err ? Number((err as { code?: number }).code) : 0;
    const msg = err && typeof err === 'object' && 'message' in err ? String((err as { message?: unknown }).message) : String(err);
    if (code === LIBRARY_SHRANK) {
      activeVaultScan.set(INITIAL);
      shrunkScan.set({
        source,
        message: msg,
        accept: () => startVaultScan(source, { ...options, acceptFewer: true }, onComplete),
      });
      return null;
    }
    const isCancel = cur.cancelled || code === 44 || /cancel/i.test(msg);
    activeVaultScan.set({
      running: false,
      scanId: '',
      progress: null,
      error: isCancel ? '' : msg,
      cancelled: isCancel,
    });
    return null;
  }
}

export async function pauseVaultScan(): Promise<void> {
  const cur = get(activeVaultScan);
  if (!cur.running || !cur.scanId) return;
  await vaultScanPause(cur.scanId).catch(() => false);
}

export async function resumeVaultScan(): Promise<void> {
  const cur = get(activeVaultScan);
  if (!cur.running || !cur.scanId) return;
  await vaultScanResume(cur.scanId).catch(() => false);
}

export async function cancelVaultScan(): Promise<void> {
  const cur = get(activeVaultScan);
  if (!cur.running || !cur.scanId) return;
  activeVaultScan.update((s) => ({ ...s, cancelled: true }));
  await vaultScanCancel(cur.scanId).catch(() => false);
}

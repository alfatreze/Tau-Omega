import { invoke } from './backend';

const HOST_UI_NAMESPACE = 'ui';

export const HOST_MIGRATED_KEYS = [
  'tau.coreFavorites',
  'tau.coreNotes',
  'tau.gameNotes',
  'tau.gameStatus',
  'tau.musicFlags',
  'tau.plugins',
] as const;

export async function persistHostKey(key: string, value: unknown): Promise<void> {
  try {
    await invoke<void>('host_kv_set', {
      namespace: HOST_UI_NAMESPACE,
      key,
      valueJson: JSON.stringify(value),
    });
  } catch {
    // Host persistence is best-effort during browser-only or early startup transitions.
  }
}

/**
 * Synchronizes durable UI preferences between browser `localStorage` and the Host SQLite store:
 * 1. Pushes any local keys missing in SQLite via `host_kv_import_batch` (never clobbering SQLite).
 * 2. Restores keys already saved in SQLite back into `localStorage` if local storage was empty.
 */
export async function hydrateHostState(onHydrated?: () => void): Promise<void> {
  if (typeof localStorage === 'undefined') return;
  try {
    const localEntries: Record<string, string> = {};
    for (const key of HOST_MIGRATED_KEYS) {
      const raw = localStorage.getItem(key);
      if (raw !== null && raw.trim() !== '') {
        localEntries[key] = raw;
      }
    }
    if (Object.keys(localEntries).length > 0) {
      await invoke<number>('host_kv_import_batch', {
        namespace: HOST_UI_NAMESPACE,
        entries: localEntries,
      });
    }
    const stored = await invoke<Record<string, string>>('host_kv_list', {
      namespace: HOST_UI_NAMESPACE,
    });
    let restoredAny = false;
    for (const [key, valueJson] of Object.entries(stored ?? {})) {
      const existing = localStorage.getItem(key);
      if ((existing === null || existing === '') && typeof valueJson === 'string') {
        localStorage.setItem(key, valueJson);
        restoredAny = true;
      }
    }
    if (restoredAny) {
      onHydrated?.();
    }
  } catch {
    // Non-fatal: stores continue operating from localStorage cache.
  }
}

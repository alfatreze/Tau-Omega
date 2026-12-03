// Persistent Auto-Enricher job state store (headers -> hashes/Hasheous -> mod linking -> artwork).
import { get, writable } from 'svelte/store';
import { errorMessage, newJobId, onVaultEnrichProgress } from './backend';
import { vaultCancelEnrichers, vaultRunEnrichers } from './tau-api';
import type { EnricherConfig, EnricherProgress, EnricherReport } from './generated';

export type ActiveVaultEnrichState = {
  running: boolean;
  cancelled: boolean;
  jobId: string;
  progress: EnricherProgress | null;
  lastReport: EnricherReport | null;
  error: string;
};

const INITIAL: ActiveVaultEnrichState = {
  running: false,
  cancelled: false,
  jobId: '',
  progress: null,
  lastReport: null,
  error: '',
};

export const activeVaultEnrich = writable<ActiveVaultEnrichState>(INITIAL);

let listenerReady = false;

function ensureListener() {
  if (listenerReady) return;
  listenerReady = true;
  void onVaultEnrichProgress((ev) => {
    activeVaultEnrich.update((cur) => {
      if (!cur.running || cur.jobId !== ev.job_id) return cur;
      return {
        ...cur,
        progress: ev,
        cancelled: ev.stage === 'cancelled',
      };
    });
  }).catch(() => {});
}

export async function startVaultEnrich(args: {
  sourceId?: string | null;
  platformId?: string | null;
  configOverride?: EnricherConfig | null;
  onComplete?: (report: EnricherReport) => void | Promise<void>;
} = {}): Promise<EnricherReport | null> {
  if (get(activeVaultEnrich).running) return null;
  ensureListener();
  const jobId = newJobId();
  activeVaultEnrich.set({
    running: true,
    cancelled: false,
    jobId,
    progress: {
      job_id: jobId,
      source_id: args.sourceId ?? 'all-local',
      stage: 'headers',
      items_done: 0,
      items_total: 0,
      headers_enriched: 0,
      hashes_enriched: 0,
      mods_linked: 0,
      artwork_fetched: 0,
      current_item: null,
    },
    lastReport: null,
    error: '',
  });
  try {
    const report = await vaultRunEnrichers({
      sourceId: args.sourceId ?? null,
      platformId: args.platformId ?? null,
      configOverride: args.configOverride ?? null,
      jobId,
    });
    activeVaultEnrich.set({
      running: false,
      cancelled: report.cancelled,
      jobId: '',
      progress: null,
      lastReport: report,
      error: '',
    });
    if (args.onComplete) await args.onComplete(report);
    return report;
  } catch (err) {
    activeVaultEnrich.set({
      running: false,
      cancelled: false,
      jobId: '',
      progress: null,
      lastReport: null,
      error: errorMessage(err),
    });
    return null;
  }
}

export async function cancelVaultEnrich(): Promise<void> {
  const cur = get(activeVaultEnrich);
  if (!cur.running || !cur.jobId) return;
  activeVaultEnrich.update((s) => ({ ...s, cancelled: true }));
  await vaultCancelEnrichers(cur.jobId).catch(() => {});
}

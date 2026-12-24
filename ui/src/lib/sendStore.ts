// Sending files to a card: puts them on the waiting list in one go, then sends them, with progress and Stop.
// One send at a time: the card takes one writer.
import { get, writable } from 'svelte/store';
import { cancelJob, newJobId, onProgress } from './backend';
import { offlineIntentExecute, offlineIntentQueueMany } from './tau-api';
import { plural } from './format';
import type { CardBindingRecord, IntentRequest, ReconcileExecuteReport } from './generated';

export type Sending = { jobId: string; stage: 'reading' | 'sending'; done: number; total: number; what: string; stopping: boolean };
export const sending = writable<Sending | null>(null);

let listening: Promise<unknown> | null = null;
function listen() {
  listening ??= onProgress((ev) => {
    sending.update((s) =>
      s && s.jobId === ev.job_id
        ? { ...s, stage: ev.stage === 'copying' ? 'sending' : 'reading', done: ev.done, total: ev.total ?? 0, what: ev.path ?? '' }
        : s,
    );
  }).catch(() => (listening = null));
  return listening;
}

/** Runs something that reports progress and can be stopped; `SendProgress` shows it. */
export async function watched<T>(run: (jobId: string) => Promise<T>): Promise<T> {
  await listen();
  const jobId = newJobId();
  sending.set({ jobId, stage: 'reading', done: 0, total: 0, what: '', stopping: false });
  try {
    return await run(jobId);
  } finally {
    sending.set(null);
  }
}

/** Finishes the file being written, then stops. The rest stays on the waiting list. */
export async function stopSending(): Promise<void> {
  const s = get(sending);
  if (!s) return;
  sending.set({ ...s, stopping: true });
  await cancelJob(s.jobId);
}

export const queueForCard = (card: Pick<CardBindingRecord, 'card_key' | 'card_label' | 'hardware_id'>, requests: IntentRequest[]) =>
  watched((jobId) =>
    offlineIntentQueueMany({ cardKey: card.card_key, cardLabel: card.card_label, targetId: card.hardware_id, requests, jobId }),
  );

export const sendWaiting = (args: { card: string; confirmation: string; includeConflicts: boolean; intentIds?: string[] | null }) =>
  watched((jobId) => offlineIntentExecute({ ...args, jobId }));

/** What a send did, in one sentence. */
export function sentSummary(report: ReconcileExecuteReport): string {
  const parts = [`${report.applied} sent`, `${report.already_satisfied} already on the card`];
  if (report.skipped) parts.push(`${report.skipped} not sent and still waiting`);
  return report.stopped
    ? `Stopped: ${plural(report.applied, 'file')} sent. The rest is still waiting, and you can send it later.`
    : `Done: ${parts.join(', ')}.`;
}

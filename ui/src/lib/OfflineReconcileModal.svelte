<script lang="ts">
  import { createEventDispatcher } from 'svelte';
  import { Badge, Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { plural, size } from './coresFormat';
  import type { ReconcileExecuteReport, ReconcilePlan, ReconcileVerdict } from './generated';
  import { offlineIntentDismiss } from './tau-api';
  import { sendWaiting } from './sendStore';
  import SendProgress from './SendProgress.svelte';
  import { refreshOfflineReconcile } from './systemStore';

  export let card = '';
  export let plan: ReconcilePlan;

  const dispatch = createEventDispatcher<{ close: void; applied: ReconcileExecuteReport }>();

  let includeConflicts = false;
  let busy = false;
  let error = '';

  const TONE: Record<ReconcileVerdict, 'accent' | 'neutral' | 'warn' | 'danger'> = {
    ready: 'accent',
    already_satisfied: 'neutral',
    drift_conflict: 'warn',
    blocked_missing_source: 'danger',
  };

  const LABEL: Record<ReconcileVerdict, string> = {
    ready: 'Ready',
    already_satisfied: 'Already on card',
    drift_conflict: 'Changed on the card',
    blocked_missing_source: 'File not found here',
  };

  $: actionableCount =
    plan.ready_count + plan.satisfied_count + (includeConflicts ? plan.conflict_count : 0);

  async function dismiss(id: string) {
    busy = true;
    error = '';
    try {
      await offlineIntentDismiss(id);
      const next = await refreshOfflineReconcile(card);
      if (!next || next.items.length === 0) {
        dispatch('close');
      }
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function applyAll() {
    busy = true;
    error = '';
    try {
      const report = await sendWaiting({
        card,
        confirmation: plan.plan_id,
        includeConflicts,
      });
      await refreshOfflineReconcile(card);
      dispatch('applied', report);
      dispatch('close');
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  eyebrow="WAITING TO BE SENT"
  title={`Send what is waiting to ${plan.card_label}`}
  size="lg"
  {busy}
  closeLabel="Later"
  on:close={() => dispatch('close')}
>
  <p class="or-sub">
    Card path: <code>{plan.card_key}</code> · {plural(plan.items.length, 'file')}
    {#if plan.bytes_to_write > 0} · {size(plan.bytes_to_write)} to write{/if}
  </p>

  {#each plan.warnings as w}
    <p class="or-warn" role="note">{w}</p>
  {/each}

  <ul class="or-list" aria-label="Waiting to be sent">
    {#each plan.items as it (it.intent.id)}
      <li>
        <div class="or-row-main">
          <strong>{it.intent.title}</strong>
          <small>
            <code>{it.intent.dest_rel_path}</code> · {it.reason}
            {#if it.intent.op_kind === 'patch_and_copy_to_card' && it.intent.patch_spec?.steps?.length}
              · Patches: {it.intent.patch_spec.steps.map((s) => s.patch_name).join(' + ')}
            {/if}
          </small>
        </div>
        {#if it.intent.op_kind === 'patch_and_copy_to_card'}
          <Badge tone="info" size="sm">Patch on sync</Badge>
        {/if}
        <Badge tone={TONE[it.verdict]} size="sm">{LABEL[it.verdict]}</Badge>
        <Button variant="ghost" size="xs" disabled={busy} on:click={() => dismiss(it.intent.id)}>
          Dismiss
        </Button>
      </li>
    {/each}
  </ul>

  {#if plan.conflict_count > 0}
    <label class="or-check">
      <input type="checkbox" bind:checked={includeConflicts} />
      <span>Replace files that changed on the card (they are backed up on this computer first)</span>
    </label>
  {/if}

  <p class="or-safe">
    Replaced files are backed up on this computer first, and every copy is checked.
  </p>

  <SendProgress />
  {#if error}<p class="or-err" role="alert">{error}</p>{/if}

  <svelte:fragment slot="footer">
    <Button
      variant="primary"
      size="md"
      disabled={busy || actionableCount === 0}
      on:click={applyAll}
    >
      {busy ? 'Working…' : `Apply ${plural(actionableCount, 'change')} to card`}
    </Button>
  </svelte:fragment>
</Modal>

<style>
  .or-sub{margin:0 0 10px;font-size:12.5px;color:var(--text-secondary)}
  .or-warn{margin:8px 0;padding:8px 11px;border-radius:9px;background:var(--warn-bg);border:1px solid var(--warn-border);color:var(--warn-text);font-size:12px}
  .or-list{list-style:none;margin:10px 0;padding:0;border:1px solid var(--border);border-radius:10px;max-height:280px;overflow:auto}
  .or-list li{display:flex;gap:10px;align-items:center;padding:10px 12px;border-bottom:1px solid var(--border)}
  .or-list li:last-child{border:0}
  .or-row-main{flex:1;min-width:0;display:grid;gap:2px}
  .or-row-main strong{font-size:13px;color:var(--text)}
  .or-row-main small{font-size:12px;color:var(--text-muted);overflow-wrap:anywhere}
  .or-check{display:flex;gap:8px;align-items:center;margin:10px 0 4px;font-size:12.5px;color:var(--text)}
  .or-safe{margin:8px 0 0;font-size:11.5px;color:var(--text-muted);line-height:1.5}
  .or-err{margin:8px 0 0;color:var(--danger-text);font-size:12.5px}
  code{font-size:11.5px;background:var(--bg-input);border-radius:5px;padding:1px 5px}
</style>

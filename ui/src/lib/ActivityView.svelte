<script lang="ts">
  import { onMount } from 'svelte';
  import { Badge, Button, EmptyState, Icon } from '@ui';
  import type { ActivityRecord, DurabilityStage } from './generated';
  import type { HistoryEntry } from './types';
  import { activityList } from './tau-api';
  import { errorMessage } from './backend';

  export let historyEntries: HistoryEntry[] = [];
  export let refreshHistory: () => Promise<void> | void = () => {};
  export let openCards: () => void = () => {};

  type UnifiedActivityItem = {
    source: 'sqlite' | 'journal';
    record: ActivityRecord;
  };

  const LADDER: { stage: DurabilityStage; label: string; hint: string }[] = [
    { stage: 'planned', label: 'Planned', hint: 'Deterministic diff locked' },
    { stage: 'staged', label: 'Staged', hint: 'Backups & staging ready' },
    { stage: 'committed', label: 'Committed', hint: 'Journaled & written' },
    { stage: 'flushed', label: 'Flushed', hint: 'Volume cache synced' },
    { stage: 'verified', label: 'Verified', hint: 'Readback hash checked' },
    { stage: 'safe_to_eject', label: 'Safe to eject', hint: 'Ready for removal' },
  ];

  const STAGE_ORDER: Record<DurabilityStage, number> = {
    planned: 0,
    staged: 1,
    committed: 2,
    flushed: 3,
    verified: 4,
    safe_to_eject: 5,
    needs_recovery: -1,
  };

  let sqliteRecords: ActivityRecord[] = [];
  let loading = false;
  let notice = '';
  let filter: 'all' | 'active' | 'problems' = 'all';
  let selectedId = '';

  function journalToRecord(e: HistoryEntry): ActivityRecord {
    const failed = e.state === 'failed' || (e.state === 'running' && Date.now() / 1000 - e.recorded_at_unix > 3600);
    return {
      id: `journal:${e.path}`,
      kind: e.kind === 'core_copy' || e.kind === 'core_move' ? 'card_transfer' : 'library_sync',
      title: e.context?.card ? `Sync · ${e.context.card}` : 'Library sync journal',
      detail: `${e.copied ?? 0} copied · ${e.edited ?? 0} edited · ${e.deleted ?? 0} removed`,
      target_device: null,
      card_label: e.context?.card ?? null,
      stage: failed ? 'needs_recovery' : e.state === 'completed' ? 'verified' : 'committed',
      status: failed ? 'needs_recovery' : e.state === 'completed' ? 'completed' : 'running',
      created_at_unix: e.recorded_at_unix,
      updated_at_unix: e.recorded_at_unix,
      completed_at_unix: e.state === 'completed' ? e.recorded_at_unix : null,
      error_code: e.error_code ?? null,
      error_message: e.error ?? null,
      evidence: {
        plan_token: e.plan_id,
        backup_path: null,
        journal_path: e.path,
        bytes_written: e.bytes_written ?? 0,
        verified_files: e.copied ?? 0,
        flushed_at_unix: e.state === 'completed' ? e.recorded_at_unix : null,
        verified_at_unix: e.state === 'completed' ? e.recorded_at_unix : null,
        ejected_at_unix: null,
        host_verified_only: true,
      },
    };
  }

  export async function reload() {
    loading = true;
    notice = '';
    try {
      const [rows] = await Promise.all([activityList(100, false), Promise.resolve(refreshHistory())]);
      sqliteRecords = rows ?? [];
    } catch (err) {
      notice = `Could not load activity log: ${errorMessage(err)}`;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void reload();
  });

  $: items = (() => {
    const seenIds = new Set<string>();
    const combined: UnifiedActivityItem[] = [];
    for (const r of sqliteRecords) {
      seenIds.add(r.id);
      combined.push({ source: 'sqlite', record: r });
    }
    for (const h of historyEntries) {
      const rec = journalToRecord(h);
      if (!seenIds.has(rec.id)) {
        combined.push({ source: 'journal', record: rec });
      }
    }
    combined.sort((a, b) => b.record.updated_at_unix - a.record.updated_at_unix);
    return combined;
  })();

  $: problemsCount = items.filter(
    (x) =>
      x.record.stage === 'needs_recovery' ||
      x.record.status === 'needs_recovery' ||
      x.record.status === 'failed',
  ).length;

  $: activeCount = items.filter(
    (x) => x.record.status === 'pending' || x.record.status === 'running',
  ).length;

  $: shown = items.filter((x) => {
    if (filter === 'problems') {
      return (
        x.record.stage === 'needs_recovery' ||
        x.record.status === 'needs_recovery' ||
        x.record.status === 'failed'
      );
    }
    if (filter === 'active') {
      return x.record.status === 'pending' || x.record.status === 'running';
    }
    return true;
  });

  $: if (shown.length && !shown.some((x) => x.record.id === selectedId)) {
    selectedId = shown[0].record.id;
  }

  $: current = shown.find((x) => x.record.id === selectedId) ?? shown[0] ?? null;

  function statusTone(r: ActivityRecord): 'accent' | 'warn' | 'danger' | 'info' | 'neutral' {
    if (r.stage === 'needs_recovery' || r.status === 'needs_recovery' || r.status === 'failed') {
      return 'danger';
    }
    if (r.status === 'completed') return 'accent';
    if (r.status === 'running' || r.status === 'pending') return 'info';
    return 'neutral';
  }

  function statusLabel(r: ActivityRecord): string {
    if (r.stage === 'needs_recovery' || r.status === 'needs_recovery') return 'Needs recovery';
    if (r.status === 'failed') return 'Didn’t finish';
    if (r.status === 'cancelled') return 'Cancelled';
    if (r.status === 'running') return 'In progress';
    if (r.status === 'pending') return 'Planned';
    return r.stage === 'safe_to_eject' ? 'Safe to eject' : 'Verified';
  }

  function stepState(stepStage: DurabilityStage, currentStage: DurabilityStage): 'done' | 'current' | 'pending' | 'broken' {
    if (currentStage === 'needs_recovery') {
      return stepStage === 'planned' || stepStage === 'staged' ? 'done' : stepStage === 'committed' ? 'broken' : 'pending';
    }
    const stepIdx = STAGE_ORDER[stepStage];
    const curIdx = STAGE_ORDER[currentStage];
    if (curIdx === stepIdx) return currentStage === 'safe_to_eject' ? 'done' : 'current';
    return stepIdx < curIdx ? 'done' : 'pending';
  }

  function fmtSize(bytes: number): string {
    if (!bytes) return '0 B';
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1000))} KB`;
  }

  function fmtWhen(unix: number): string {
    return new Date(unix * 1000).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' });
  }
</script>

<section class="page act" aria-labelledby="act-title">
  <header class="act-head">
    <div>
      <p class="eyebrow">W1 SAFETY &amp; DURABILITY</p>
      <h1 id="act-title">Activity</h1>
      <p class="lede">Track every planned change, readback check, backup snapshot, and recovery step across devices.</p>
    </div>
    <div class="act-actions">
      <Button variant="ghost" on:click={() => reload()} disabled={loading}>
        <Icon name="arrow-clockwise" size={14} />
        Refresh
      </Button>
    </div>
  </header>

  {#if notice}
    <p class="act-notice" role="status">{notice}</p>
  {/if}

  {#if items.length}
    <div class="act-filters" role="group" aria-label="Filter activities">
      <button class:on={filter === 'all'} aria-pressed={filter === 'all'} on:click={() => (filter = 'all')}>
        All ({items.length})
      </button>
      <button class:on={filter === 'active'} aria-pressed={filter === 'active'} on:click={() => (filter = 'active')}>
        In progress ({activeCount})
      </button>
      <button class:on={filter === 'problems'} aria-pressed={filter === 'problems'} on:click={() => (filter = 'problems')}>
        Needs recovery ({problemsCount})
      </button>
    </div>

    <div class="act-grid">
      <ul class="act-list" aria-label="Operations">
        {#each shown as entry (entry.record.id)}
          {@const rec = entry.record}
          <li>
            <button
              class="act-row"
              class:cur={current?.record.id === rec.id}
              aria-current={current?.record.id === rec.id ? 'true' : undefined}
              on:click={() => (selectedId = rec.id)}
            >
              <span class="act-row-icon" class:danger={statusTone(rec) === 'danger'} aria-hidden="true">
                <Icon
                  name={statusTone(rec) === 'danger' ? 'warning' : rec.status === 'completed' ? 'check' : 'clock-counter-clockwise'}
                  size={15}
                />
              </span>
              <span class="act-row-main">
                <strong>{rec.title}</strong>
                <small>{statusLabel(rec)}{rec.card_label ? ` · ${rec.card_label}` : ''} · {fmtWhen(rec.updated_at_unix)}</small>
              </span>
            </button>
          </li>
        {:else}
          <li class="act-none">No matching entries in this view.</li>
        {/each}
      </ul>

      {#if current}
        {@const rec = current.record}
        <article class="act-detail" aria-labelledby="act-detail-title">
          <div class="act-detail-head">
            <div>
              <p class="eyebrow">{rec.kind.replace(/_/g, ' ').toUpperCase()}</p>
              <h2 id="act-detail-title">{rec.title}</h2>
              <p class="act-sub">{rec.detail}</p>
            </div>
            <Badge tone={statusTone(rec)} size="md">{statusLabel(rec)}</Badge>
          </div>

          <div class="ladder-box" aria-label="Durability Evidence Ladder">
            <div class="ladder-top">
              <span class="ladder-title">Durability evidence ladder</span>
              <span class="ladder-scope">
                {rec.evidence.host_verified_only
                  ? 'Host-verified bytes (device boot visibility depends on target)'
                  : 'Verified & finalized for removal'}
              </span>
            </div>
            <ol class="ladder">
              {#each LADDER as step}
                {@const st = stepState(step.stage, rec.stage)}
                <li class={`step is-${st}`}>
                  <span class="step-dot" aria-hidden="true">
                    {#if st === 'done'}
                      <Icon name="check" size={12} />
                    {:else if st === 'broken'}
                      <Icon name="warning" size={12} />
                    {/if}
                  </span>
                  <div class="step-copy">
                    <strong>{step.label}</strong>
                    <small>{step.hint}</small>
                  </div>
                </li>
              {/each}
            </ol>
          </div>

          {#if rec.stage === 'needs_recovery' || rec.status === 'needs_recovery' || rec.status === 'failed'}
            <div class="recovery-card" role="note">
              <div class="recovery-title">
                <Icon name="warning" size={16} />
                <strong>Needs recovery — your backup &amp; host journal are intact</strong>
              </div>
              <p>
                {rec.error_message ?? 'This write stopped before full readback verification completed. No card files were removed silently.'}
              </p>
              <div class="recovery-actions">
                <Button variant="primary" size="sm" on:click={openCards}>Review target card</Button>
              </div>
            </div>
          {/if}

          <dl class="act-facts">
            {#if rec.card_label}
              <div><dt>Target card</dt><dd>{rec.card_label}</dd></div>
            {/if}
            <div><dt>Bytes written</dt><dd>{fmtSize(rec.evidence.bytes_written)}</dd></div>
            <div><dt>Files verified</dt><dd>{rec.evidence.verified_files}</dd></div>
            {#if rec.evidence.plan_token}
              <div><dt>Plan token</dt><dd class="mono">{rec.evidence.plan_token}</dd></div>
            {/if}
            {#if rec.evidence.backup_path}
              <div><dt>Pre-change backup</dt><dd class="mono">{rec.evidence.backup_path}</dd></div>
            {/if}
            {#if rec.evidence.journal_path}
              <div><dt>Host journal</dt><dd class="mono">{rec.evidence.journal_path}</dd></div>
            {/if}
          </dl>
        </article>
      {/if}
    </div>
  {:else if !loading}
    <EmptyState
      icon="clock-counter-clockwise"
      title="No recorded activity yet"
      description="Planned installs, library syncs, verified card transfers, and recovery checkpoints will appear here."
    >
      <Button variant="primary" on:click={openCards}>Open card overview</Button>
    </EmptyState>
  {/if}
</section>

<style>
  .act { display: flex; flex-direction: column; gap: 18px; }
  .act-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
  .act-head h1 { margin: 2px 0 4px; font-size: 24px; }
  .act-notice { margin: 0; font-size: 13px; color: var(--text-muted); }
  .act-filters { display: flex; gap: 8px; flex-wrap: wrap; }
  .act-filters button {
    padding: 6px 12px; border-radius: 999px; font-size: 12.5px; font-weight: 600;
    background: var(--bg-card); border: 1px solid var(--border); color: var(--text-secondary); cursor: pointer;
  }
  .act-filters button.on {
    background: var(--accent-soft-bg); border-color: var(--accent-soft-border); color: var(--accent-soft-text);
  }
  .act-grid { display: grid; grid-template-columns: minmax(250px, 320px) 1fr; gap: 18px; align-items: start; }
  @media (max-width: 860px) { .act-grid { grid-template-columns: 1fr; } }
  .act-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .act-row {
    width: 100%; display: flex; align-items: flex-start; gap: 10px; padding: 10px 12px;
    border-radius: 10px; border: 1px solid var(--border); background: var(--bg-card); text-align: left; cursor: pointer;
  }
  .act-row.cur { border-color: var(--accent); background: var(--accent-soft-bg); }
  .act-row-icon {
    flex: none; width: 26px; height: 26px; border-radius: 7px; display: grid; place-items: center;
    background: var(--bg-elevated); color: var(--accent);
  }
  .act-row-icon.danger { background: var(--danger-bg); color: var(--danger-text); }
  .act-row-main { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .act-row-main strong { font-size: 13.5px; color: var(--text); }
  .act-row-main small { font-size: 12px; color: var(--text-muted); }
  .act-none { padding: 14px; font-size: 13px; color: var(--text-muted); }
  .act-detail {
    border: 1px solid var(--border); border-radius: 14px; background: var(--bg-card); padding: 20px;
    display: flex; flex-direction: column; gap: 18px;
  }
  .act-detail-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  .act-detail-head h2 { margin: 2px 0 4px; font-size: 19px; }
  .act-sub { margin: 0; font-size: 13.5px; color: var(--text-secondary); }
  .ladder-box {
    border: 1px solid var(--border); border-radius: 12px; background: var(--bg-elevated); padding: 14px;
    display: flex; flex-direction: column; gap: 12px;
  }
  .ladder-top { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  .ladder-title { font-size: 12.5px; font-weight: 700; text-transform: uppercase; letter-spacing: .04em; color: var(--text-secondary); }
  .ladder-scope { font-size: 12px; color: var(--text-muted); }
  .ladder {
    list-style: none; margin: 0; padding: 0;
    display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 8px;
  }
  @media (max-width: 980px) { .ladder { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .step {
    padding: 10px; border-radius: 9px; border: 1px solid var(--border); background: var(--bg-card);
    display: flex; flex-direction: column; gap: 6px;
  }
  .step.is-done { border-color: var(--accent-soft-border); background: var(--accent-soft-bg); }
  .step.is-current { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .step.is-broken { border-color: var(--danger-text); background: var(--danger-bg); }
  .step-dot {
    width: 20px; height: 20px; border-radius: 999px; display: grid; place-items: center;
    background: var(--bg-elevated); color: var(--text-muted);
  }
  .step.is-done .step-dot, .step.is-current .step-dot { background: var(--accent-solid); color: #fff; }
  .step.is-broken .step-dot { background: var(--danger-text); color: #fff; }
  .step-copy { display: flex; flex-direction: column; gap: 2px; }
  .step-copy strong { font-size: 12.5px; color: var(--text); }
  .step-copy small { font-size: 11px; color: var(--text-muted); line-height: 1.3; }
  .recovery-card {
    border: 1px solid var(--danger-text); background: var(--danger-bg); border-radius: 12px;
    padding: 14px; display: flex; flex-direction: column; gap: 8px;
  }
  .recovery-title { display: flex; align-items: center; gap: 8px; color: var(--danger-text); font-size: 14px; }
  .recovery-card p { margin: 0; font-size: 13px; color: var(--text); }
  .recovery-actions { display: flex; gap: 8px; }
  .act-facts { display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: 12px; margin: 0; }
  .act-facts dt { font-size: 11.5px; text-transform: uppercase; letter-spacing: .04em; color: var(--text-muted); }
  .act-facts dd { margin: 2px 0 0; font-size: 13px; color: var(--text); word-break: break-word; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>

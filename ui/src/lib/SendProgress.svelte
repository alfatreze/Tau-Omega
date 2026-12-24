<script lang="ts">
  // What a send is doing, with Stop. Stopping finishes the current file.
  import { Button } from '@ui';
  import { sending, stopSending } from './sendStore';

  $: percent = $sending?.total ? Math.round((100 * $sending.done) / $sending.total) : null;
</script>

{#if $sending}
  <div class="snd" role="status" data-testid="send-progress">
    <div class="snd-row">
      <span>
        {#if $sending.stopping}
          Stopping after this file…
        {:else if $sending.stage === 'sending'}
          Sending {Math.min($sending.done + 1, $sending.total)} of {$sending.total}
        {:else}
          Checking files{$sending.total ? `: ${$sending.done + 1} of ${$sending.total}` : '…'}
        {/if}
        {#if $sending.what}<small>{$sending.what}</small>{/if}
      </span>
      <Button variant="secondary" size="sm" disabled={$sending.stopping} on:click={stopSending}>Stop</Button>
    </div>
    <div class="snd-track" role="progressbar" aria-label="Sending to the card" aria-valuemin="0" aria-valuemax="100" aria-valuenow={percent ?? undefined}>
      <div class="snd-fill" style={`width: ${percent ?? 0}%`}></div>
    </div>
  </div>
{/if}

<style>
  .snd { display: grid; gap: 8px; margin: 12px 0; padding: 12px; border: 1px solid var(--border); border-radius: 10px; background: var(--bg-subtle); font-size: 13px; }
  .snd-row { display: flex; gap: 12px; align-items: center; justify-content: space-between; }
  .snd-row > span { display: grid; gap: 2px; min-width: 0; }
  .snd small { color: var(--text-muted); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .snd-track { height: 6px; border-radius: 3px; background: var(--border); overflow: hidden; }
  .snd-fill { height: 100%; background: var(--accent); transition: width 0.15s; }
</style>

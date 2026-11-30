<script lang="ts">
  // Review before anything is deleted: which files, who else reads them, that each is copied away first. Then Remove.
  import { createEventDispatcher, onMount } from 'svelte';
  import { Badge, Button, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { executeCoreRemove, planCoreRemove } from './tau-api';
  import { plural, size } from './coresFormat';
  import type { RemoveFilesPlan, RemoveFilesReport } from './types';
  export let card: string; export let coreId: string; export let coreName = ''; export let files: string[];
  const dispatch = createEventDispatcher<{ close: void; done: RemoveFilesReport }>();

  let plan: RemoveFilesPlan | null = null; let report: RemoveFilesReport | null = null; let busy = false; let error = '';
  onMount(async () => {
    busy = true;
    try { plan = await planCoreRemove(card, coreId, files); } catch (e) { error = errorMessage(e); } finally { busy = false; }
  });
  async function remove() {
    if (!plan || plan.blocked) return;
    busy = true; error = '';
    try { report = await executeCoreRemove(card, coreId, files, plan.id); dispatch('done', report); }
    catch (e) { error = `Nothing more was removed. ${errorMessage(e)}`; }
    finally { busy = false; }
  }
</script>
<Modal
  eyebrow="REMOVE FILES"
  title={report ? 'Removed' : `Remove from ${coreName || coreId}`}
  titleId="rs-title"
  size="lg"
  className="rs"
  {busy}
  closeLabel={report ? 'Done' : 'Cancel'}
  autofocusClose={true}
  on:close={() => dispatch('close')}
>
  {#if report}
    <p class="rs-ok" role="status">{plural(report.removed, 'file')} removed ({size(report.bytes_removed)}). Copies are kept in <code>{report.backup_dir}</code> in case you need them back.</p>
  {:else}
    {#if error}<p class="rs-err" role="alert">{error}</p>{/if}
    {#if busy && !plan}<p class="rs-note" role="status">Checking the files…</p>{/if}
    {#if plan}
      <p class="rs-sum" role="status" aria-live="polite">{plural(plan.items.length, 'file')} · {size(plan.total_bytes)} to remove from the card</p>
      {#each plan.warnings as w}<p class="rs-warn" role="note">{w}</p>{/each}
      <ul class="rs-list" aria-label="Files to remove">
        {#each plan.items as it}
          <li><span class="rs-name" title={it.rel_path}>{it.rel_path}</span>
            {#if it.needed_by}<Badge tone="warn">needed: {it.needed_by}</Badge>{/if}
            {#if it.shared_with.length}<Badge title={it.shared_with.join(', ')}>also read by {plural(it.shared_with.length, 'other core')}</Badge>{/if}
            <span class="rs-size">{size(it.bytes)}</span></li>
        {/each}
      </ul>
      {#if plan.blocked}<p class="rs-note" role="status">{plan.blocked}</p>{/if}
      <p class="rs-safe">Nothing is removed until you press Remove. Each file is first copied to a backup folder outside the card and checked; if a copy does not verify, that file stays.</p>
    {/if}
  {/if}
  <svelte:fragment slot="footer">
    {#if !report && plan}
      <Button variant="danger-solid" size="md" disabled={busy || !!plan.blocked} on:click={remove}>{busy ? 'Removing…' : `Remove ${plural(plan.items.length, 'file')}`}</Button>
    {/if}
  </svelte:fragment>
</Modal>
<style>
  .rs-sum{font-size:13px;color:var(--text);margin:6px 0}.rs-note{font-size:12px;color:var(--text-secondary);margin:8px 0}.rs-err{color:var(--danger-text);font-size:12.5px}
  .rs-warn{border:1px solid var(--warn-border);background:var(--warn-bg);color:var(--warn-text);border-radius:9px;padding:8px 11px;font-size:12px;margin:8px 0}
  .rs-list{list-style:none;margin:10px 0;padding:0;border:1px solid var(--border);border-radius:9px;max-height:260px;overflow:auto}
  .rs-list li{display:flex;gap:8px;align-items:center;padding:8px 12px;border-bottom:1px solid var(--border);font-size:12.5px}.rs-list li:last-child{border:0}
  .rs-name{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.rs-size{color:var(--text-muted);font-size:12px;flex:none}
  .rs-safe{font-size:11.5px;color:var(--text-muted);line-height:1.5;margin:8px 0}.rs-ok{font-size:13.5px;line-height:1.6;color:var(--text)}
  code{font-size:11.5px;background:var(--bg-input);border-radius:5px;padding:1px 5px;overflow-wrap:anywhere}
</style>

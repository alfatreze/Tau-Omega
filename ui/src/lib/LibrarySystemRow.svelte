<script lang="ts">
  /** The user's say about what system a file is, or every file in its folder (D-040). */
  import { createEventDispatcher } from 'svelte';
  import { Button, Select } from '@ui';
  import { ALL_CATALOG_PLATFORMS } from './platformCatalog';

  export let relPath: string;
  export let platform: string;
  export let moveOnDisk: boolean;
  export let busy = false;

  const dispatch = createEventDispatcher<{ apply: void; folder: void; auto: { path: string }; cancel: void }>();
  let wholeFolder = false;
  $: folder = relPath.includes('/') ? relPath.slice(0, relPath.lastIndexOf('/') + 1) : '';
</script>

<li class="lfv-subrow" data-testid="lfv-system-row">
  <label>
    <span>System</span>
    <Select ariaLabel="Move to platform" bind:value={platform}>
      {#each ALL_CATALOG_PLATFORMS as p (p.id)}
        <option value={p.id}>{p.name}</option>
      {/each}
    </Select>
  </label>
  {#if folder}
    <label class="lfv-chk">
      <input type="checkbox" bind:checked={wholeFolder} />
      <span>Every file in <code>{folder}</code></span>
    </label>
  {/if}
  {#if !wholeFolder}
    <label class="lfv-chk">
      <input type="checkbox" bind:checked={moveOnDisk} />
      <span>Move file into <code>{platform}/</code> on disk</span>
    </label>
  {/if}
  <Button variant="primary" size="xs" disabled={busy} on:click={() => dispatch(wholeFolder ? 'folder' : 'apply')}>Apply</Button>
  <Button
    variant="secondary"
    size="xs"
    disabled={busy}
    title="Forget your choice and file by name, folder and contents"
    on:click={() => dispatch('auto', { path: wholeFolder ? folder : relPath })}>Let Omega decide</Button
  >
  <Button variant="ghost" size="xs" on:click={() => dispatch('cancel')}>Cancel</Button>
</li>

<style>
  .lfv-subrow {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    padding: 9px 14px; background: var(--bg-elevated); border-bottom: 1px solid var(--border);
    font-size: 12px; color: var(--text-secondary);
  }
  label { display: inline-flex; align-items: center; gap: 6px; }
  .lfv-chk { cursor: pointer; font-size: 12.5px; }
</style>

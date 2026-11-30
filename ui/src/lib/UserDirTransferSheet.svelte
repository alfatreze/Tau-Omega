<script lang="ts">
  // Reviewed add/remove sheet for systems that place ROMs into user-chosen folders (e.g. Game Bub).
  import { createEventDispatcher, onMount } from 'svelte';
  import { modal } from './a11y';
  import { errorMessage } from './backend';
  import { plural, size } from './coresFormat';
  import {
    gamebubExecuteAddFiles,
    gamebubExecuteDeleteFiles,
    gamebubPlanAddFiles,
    gamebubPlanDeleteFiles,
  } from './tau-api';
  import UiButton from './UiButton.svelte';
  import type { GameBubAddPlan, GameBubDeletePlan } from './types';

  export let card: string;
  export let coreId: string;
  export let coreName = '';
  export let mode: 'add' | 'remove';
  export let sources: string[] = [];
  export let destFolder = 'ROMs';
  export let relPaths: string[] = [];

  const dispatch = createEventDispatcher<{ close: void; done: void }>();

  let busy = false;
  let error = '';
  let replace = false;
  let addPlan: GameBubAddPlan | null = null;
  let deletePlan: GameBubDeletePlan | null = null;

  async function planAdd() {
    if (!sources.length) return;
    busy = true;
    error = '';
    try {
      addPlan = await gamebubPlanAddFiles(card, coreId, destFolder, sources, replace);
    } catch (e) {
      addPlan = null;
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function planDelete() {
    if (!relPaths.length) return;
    busy = true;
    error = '';
    try {
      deletePlan = await gamebubPlanDeleteFiles(card, coreId, relPaths);
    } catch (e) {
      deletePlan = null;
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function confirmAdd() {
    if (!addPlan) return;
    busy = true;
    error = '';
    try {
      await gamebubExecuteAddFiles(card, coreId, destFolder, sources, replace, addPlan.id);
      dispatch('done');
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function confirmDelete() {
    if (!deletePlan) return;
    busy = true;
    error = '';
    try {
      await gamebubExecuteDeleteFiles(card, coreId, deletePlan.rel_paths, deletePlan.id);
      dispatch('done');
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (mode === 'add') void planAdd();
    else void planDelete();
  });
</script>

<div class="ud-backdrop" role="presentation" on:click={() => !busy && dispatch('close')}></div>
<div
  class="ud-sheet"
  role="dialog"
  tabindex="-1"
  aria-modal="true"
  aria-labelledby="ud-title"
  use:modal
  on:keydown={(e) => e.key === 'Escape' && !busy && dispatch('close')}
>
  <header class="ud-head">
    <div>
      <p class="eyebrow">{mode === 'add' ? 'ADD FILES' : 'REMOVE FILES'}</p>
      <h2 id="ud-title">
        {mode === 'add' ? `Add to ${coreName || coreId}` : `Remove from ${coreName || coreId}`}
      </h2>
    </div>
    <UiButton variant="ghost" size="sm" disabled={busy} on:click={() => dispatch('close')}>
      Cancel
    </UiButton>
  </header>

  {#if error}
    <p class="ud-err" role="alert">{error}</p>
  {/if}

  {#if mode === 'add'}
    {#if busy && !addPlan}
      <p class="ud-note" role="status">Checking the files…</p>
    {:else if addPlan}
      <div class="ud-fields">
        <label>
          <span>Destination folder (relative to card)</span>
          <input type="text" bind:value={destFolder} on:change={planAdd} disabled={busy} />
        </label>
        <label class="ud-check">
          <input type="checkbox" bind:checked={replace} on:change={planAdd} disabled={busy} />
          <span>Overwrite existing files</span>
        </label>
      </div>
      {#if addPlan.items.length}
        <p class="ud-sum">
          {addPlan.new_files} new{addPlan.replaced_files ? `, ${addPlan.replaced_files} replacing existing (backed up first)` : ''} · {size(addPlan.bytes_to_write)} into <code>/{addPlan.dest_folder || ''}</code>
        </p>
        <ul class="ud-list" aria-label="Files to add">
          {#each addPlan.items as item (item.dest_rel)}
            <li>
              <span class="ud-name">{item.dest_rel}</span>
              <span class="ud-size">{size(item.bytes)}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="ud-note">No eligible files to add.</p>
      {/if}
      {#if addPlan.skipped.length}
        <p class="ud-warn" role="note">Skipped: {addPlan.skipped.join('; ')}</p>
      {/if}
      <div class="ud-actions">
        <UiButton variant="primary" size="md" disabled={busy || !addPlan.items.length} on:click={confirmAdd}>
          {busy ? 'Copying…' : `Copy ${plural(addPlan.items.length, 'file')}`}
        </UiButton>
      </div>
    {/if}
  {:else}
    {#if busy && !deletePlan}
      <p class="ud-note" role="status">Checking selected files…</p>
    {:else if deletePlan}
      <p class="ud-sum">
        Removes {plural(deletePlan.rel_paths.length, 'file')} ({size(deletePlan.total_bytes)}). Each file is backed up outside the card and verified before removal.
      </p>
      <ul class="ud-list" aria-label="Files to remove">
        {#each deletePlan.rel_paths as rel (rel)}
          <li><span class="ud-name"><code>/{rel}</code></span></li>
        {/each}
      </ul>
      <div class="ud-actions">
        <UiButton variant="danger" size="md" disabled={busy} on:click={confirmDelete}>
          {busy ? 'Removing…' : `Remove ${plural(deletePlan.rel_paths.length, 'file')}`}
        </UiButton>
      </div>
    {/if}
  {/if}
</div>

<style>
  .ud-backdrop {
    position: fixed;
    inset: 0;
    background: var(--shadow);
    z-index: 100;
  }
  .ud-sheet {
    position: fixed;
    z-index: 101;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: min(640px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    overflow: auto;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 22px 24px;
    box-sizing: border-box;
    display: grid;
    gap: 12px;
  }
  .ud-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }
  .ud-head h2 {
    margin: 2px 0 0;
  }
  .ud-fields {
    display: grid;
    gap: 10px;
  }
  .ud-fields label {
    display: grid;
    gap: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }
  .ud-fields input[type='text'] {
    font: inherit;
    font-size: 12.5px;
    color: var(--text);
    background: var(--bg-input);
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    padding: 7px 10px;
  }
  .ud-check {
    display: flex !important;
    flex-direction: row !important;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    color: var(--text);
  }
  .ud-sum {
    margin: 0;
    font-size: 13px;
    color: var(--text);
  }
  .ud-note {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }
  .ud-err {
    margin: 0;
    font-size: 12.5px;
    color: var(--danger-text);
  }
  .ud-warn {
    margin: 0;
    border: 1px solid var(--warn-border);
    background: var(--warn-bg);
    color: var(--warn-text);
    border-radius: 9px;
    padding: 8px 11px;
    font-size: 12px;
  }
  .ud-list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: 9px;
    max-height: 240px;
    overflow: auto;
  }
  .ud-list li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
    font-size: 12.5px;
  }
  .ud-list li:last-child {
    border: 0;
  }
  .ud-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ud-size {
    color: var(--text-muted);
    flex: none;
  }
  .ud-actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 4px;
  }
</style>

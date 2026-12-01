<script lang="ts">
  import { createEventDispatcher } from 'svelte';
  import { open as pick } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, Input, Modal } from '@ui';
  import { errorMessage } from './backend';
  import { plural, size } from './coresFormat';
  import {
    executeDeleteCoreMedia,
    executeRenameCoreMedia,
    exportCoreMedia,
    planDeleteCoreMedia,
    planRenameCoreMedia,
  } from './tau-api';
  import type { MediaDeletePlan, MediaRenamePlan, MediaScope } from './types';

  export let card = '';
  export let coreId = '';
  export let scope: MediaScope = 'save';

  const dispatch = createEventDispatcher<{
    changed: { action: 'export' | 'rename' | 'delete'; relPath: string; newRelPath?: string; message: string };
    notice: string;
  }>();

  let busy = false;
  let error = '';

  let deleteFiles: string[] = [];
  let deletePlan: MediaDeletePlan | null = null;

  let renameRel = '';
  let renameNewName = '';
  let renamePlan: MediaRenamePlan | null = null;

  export async function exportItem(relPath: string): Promise<void> {
    if (!card || !coreId) return;
    error = '';
    try {
      const dest = await pick({ directory: true, title: 'Choose export folder outside SD card' });
      if (typeof dest !== 'string') return;
      busy = true;
      const rep = await exportCoreMedia(card, coreId, scope, [relPath], dest);
      const msg = `Exported ${plural(rep.exported, 'file')} (${size(rep.bytes_exported)}) to ${dest}`;
      dispatch('notice', msg);
      dispatch('changed', { action: 'export', relPath, message: msg });
    } catch (e) {
      error = errorMessage(e);
      dispatch('notice', error);
    } finally {
      busy = false;
    }
  }

  export async function openDelete(files: string[]): Promise<void> {
    if (!card || !coreId || !files.length) return;
    deleteFiles = [...files];
    deletePlan = null;
    error = '';
    busy = true;
    try {
      deletePlan = await planDeleteCoreMedia(card, coreId, scope, deleteFiles);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  export function openRename(relPath: string): void {
    if (!card || !coreId) return;
    renameRel = relPath;
    renameNewName = relPath.split('/').pop() ?? relPath;
    renamePlan = null;
    error = '';
  }

  async function previewRename(): Promise<void> {
    if (!renameRel || !renameNewName.trim()) return;
    busy = true;
    error = '';
    try {
      renamePlan = await planRenameCoreMedia(card, coreId, scope, renameRel, renameNewName.trim());
    } catch (e) {
      renamePlan = null;
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function confirmRename(): Promise<void> {
    if (!renamePlan || renamePlan.blocked) return;
    busy = true;
    error = '';
    try {
      const rep = await executeRenameCoreMedia(
        card,
        coreId,
        scope,
        renameRel,
        renameNewName.trim(),
        renamePlan.id,
      );
      const msg = `Renamed to ${rep.new_rel_path.split('/').pop()} (backup kept in ${rep.backup_dir})`;
      renameRel = '';
      renamePlan = null;
      dispatch('changed', {
        action: 'rename',
        relPath: rep.old_rel_path,
        newRelPath: rep.new_rel_path,
        message: msg,
      });
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  async function confirmDelete(): Promise<void> {
    if (!deletePlan || deletePlan.blocked) return;
    busy = true;
    error = '';
    try {
      const rep = await executeDeleteCoreMedia(card, coreId, scope, deleteFiles, deletePlan.id);
      const msg = `Deleted ${plural(rep.removed, 'file')} (${size(rep.bytes_removed)}); verified backup kept in ${rep.backup_dir}`;
      const rel = deleteFiles[0] ?? '';
      deleteFiles = [];
      deletePlan = null;
      dispatch('changed', { action: 'delete', relPath: rel, message: msg });
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if deleteFiles.length}
  <Modal
    eyebrow={scope === 'screenshot' ? 'DELETE SCREENSHOT' : 'DELETE SAVE'}
    title={scope === 'screenshot' ? 'Delete screenshot from card' : 'Delete save from card'}
    size="md"
    {busy}
    closeLabel="Cancel"
    autofocusClose={true}
    on:close={() => {
      deleteFiles = [];
      deletePlan = null;
    }}
  >
    {#if error}<p class="cm-err" role="alert">{error}</p>{/if}
    {#if busy && !deletePlan}
      <p class="cm-note" role="status">Checking file before removing…</p>
    {:else if deletePlan}
      <p class="cm-sum">{plural(deletePlan.items.length, 'file')} · {size(deletePlan.total_bytes)}</p>
      {#each deletePlan.warnings as w}<p class="cm-warn" role="note">{w}</p>{/each}
      <ul class="cm-list" aria-label="Files to delete">
        {#each deletePlan.items as it}
          <li>
            <span class="cm-path">{it.rel_path}</span>
            {#if it.shared_with.length}
              <Badge title={it.shared_with.join(', ')}>also read by {plural(it.shared_with.length, 'other core')}</Badge>
            {/if}
            <span class="cm-size">{size(it.bytes)}</span>
          </li>
        {/each}
      </ul>
      <p class="cm-safe">
        Each file is first copied to an outside-card backup folder and verified by SHA-256 before deletion.
      </p>
    {/if}
    <svelte:fragment slot="footer">
      {#if deletePlan}
        <Button
          variant="danger-solid"
          size="md"
          disabled={busy || !!deletePlan.blocked}
          on:click={confirmDelete}
        >
          {busy ? 'Deleting…' : 'Delete file'}
        </Button>
      {/if}
    </svelte:fragment>
  </Modal>
{/if}

{#if renameRel}
  <Modal
    eyebrow={scope === 'screenshot' ? 'RENAME SCREENSHOT' : 'RENAME SAVE'}
    title={scope === 'screenshot' ? 'Rename screenshot' : 'Rename save file'}
    size="md"
    {busy}
    closeLabel="Cancel"
    on:close={() => {
      renameRel = '';
      renamePlan = null;
    }}
  >
    <div class="cm-ren">
      <p class="cm-note">Current path: <code>{renameRel}</code></p>
      <label class="cm-field">
        <span>New file name</span>
        <Input
          ariaLabel="New file name"
          bind:value={renameNewName}
          placeholder="Enter new file name"
          on:input={() => (renamePlan = null)}
        />
      </label>
      {#if error}<p class="cm-err" role="alert">{error}</p>{/if}
      {#if renamePlan}
        <div class="cm-plan" role="status">
          <p class="cm-sum">New path: <code>{renamePlan.new_rel_path}</code></p>
          {#each renamePlan.warnings as w}<p class="cm-warn">{w}</p>{/each}
          <p class="cm-safe">A verified backup of the original file is saved outside the card before renaming.</p>
        </div>
      {/if}
    </div>
    <svelte:fragment slot="footer">
      {#if !renamePlan}
        <Button variant="primary" size="md" disabled={busy || !renameNewName.trim()} on:click={previewRename}>
          {busy ? 'Checking…' : 'Review rename'}
        </Button>
      {:else}
        <Button variant="primary" size="md" disabled={busy || !!renamePlan.blocked} on:click={confirmRename}>
          {busy ? 'Renaming…' : 'Confirm rename'}
        </Button>
      {/if}
    </svelte:fragment>
  </Modal>
{/if}

<style>
  .cm-err{color:var(--danger-text);font-size:12.5px;margin:6px 0}
  .cm-note{font-size:12px;color:var(--text-secondary);margin:4px 0}
  .cm-sum{font-size:13px;color:var(--text);margin:6px 0}
  .cm-warn{border:1px solid var(--warn-border);background:var(--warn-bg);color:var(--warn-text);border-radius:9px;padding:8px 11px;font-size:12px;margin:8px 0}
  .cm-list{list-style:none;margin:10px 0;padding:0;border:1px solid var(--border);border-radius:9px}
  .cm-list li{display:flex;gap:8px;align-items:center;padding:8px 12px;border-bottom:1px solid var(--border);font-size:12.5px}
  .cm-list li:last-child{border:0}
  .cm-path{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .cm-size{color:var(--text-muted);font-size:12px;flex:none}
  .cm-safe{font-size:11.5px;color:var(--text-muted);line-height:1.5;margin:8px 0 0}
  .cm-ren,.cm-field,.cm-plan{display:grid;gap:8px}
  .cm-field span{font-size:12px;color:var(--text-secondary)}
  code{font-size:11.5px;background:var(--bg-input);border-radius:5px;padding:1px 5px;overflow-wrap:anywhere}
</style>

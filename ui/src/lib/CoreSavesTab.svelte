<script lang="ts">
  // Saves and save states of one core: export, rename, delete, and dated copies on this computer.
  import { Badge, Button, EmptyState, Icon, OverflowMenu } from '@ui';
  import CoreMediaActionModals from './CoreMediaActionModals.svelte';
  import CoreSaveCopies from './CoreSaveCopies.svelte';
  import type { UnmatchedSaveItem } from './coreAdapter';
  import { day, plural, size } from './coresFormat';
  import type { CoreFiles, FileEntry, FolderListing } from './types';
  export let card = '';
  export let coreId = '';
  export let files: CoreFiles;
  export let unmatchedSaves: UnmatchedSaveItem[] = [];
  export let emptyHint = '';
  export let changed: () => void = () => {};

  let showUnmatched = false;
  let statusMessage = '';
  let actionModals: CoreMediaActionModals | undefined;

  $: saves = files.folders.filter((f) => f.folder.role === 'SavesShared' || f.folder.role === 'SavesCore');
  $: states = files.folders.find((f) => f.folder.role === 'SaveStates');
  const sorted = (l: FolderListing, byTaken: boolean): FileEntry[] => [...l.entries].sort((a, b) => (byTaken ? (b.taken ?? '').localeCompare(a.taken ?? '') : b.modified - a.modified));
  $: nothing = !saves.some((f) => f.entries.length) && !(states?.entries.length);

  function menuFor(folderRel: string, entry: FileEntry) {
    const fullRel = `${folderRel}/${entry.rel_path}`;
    return [
      { id: 'export', label: 'Export…', onSelect: () => { void actionModals?.exportItem(fullRel); } },
      { id: 'rename', label: 'Rename…', onSelect: () => { actionModals?.openRename(fullRel); } },
      { id: 'delete', label: 'Delete…', danger: true, onSelect: () => { void actionModals?.openDelete([fullRel]); } },
    ];
  }
</script>
<CoreMediaActionModals
  bind:this={actionModals}
  {card}
  {coreId}
  scope="save"
  on:notice={(e) => (statusMessage = e.detail)}
  on:changed={(e) => {
    statusMessage = e.detail.message;
    if (e.detail.action !== 'export') changed();
  }}
/>
<div class="cs">
  {#if statusMessage}
    <p class="cs-status" role="status">{statusMessage}</p>
  {/if}
  {#if nothing}
    <EmptyState title="No saves yet" description={emptyHint || "Play this core and save in the game (or make a save state from the Pocket's menu) and they will show up here."} />
  {/if}
  {#each saves.filter((f) => f.entries.length) as f (f.folder.rel_path)}
    <section class="cs-sec" aria-labelledby={`cs-${f.folder.role}`}>
      <h3 id={`cs-${f.folder.role}`}>{f.folder.label}</h3>
      <p class="cs-sub"><code>{f.folder.rel_path}</code> · {plural(f.total_files, 'save')}, {size(f.total_bytes)}</p>
      <ul class="cs-list" aria-label={f.folder.label}>
        {#each sorted(f, false) as e (e.rel_path)}
          <li>
            <span class="cs-fi" aria-hidden="true"><Icon name="memory" size={16} /></span>
            <span class="cs-name" title={e.rel_path}>{e.game ?? e.name}</span>
            {#if e.slot}<Badge>{e.slot}</Badge>{/if}
            <span class="cs-size">{size(e.bytes)}</span>
            <span class="cs-date">{day(e.modified)}</span>
            {#if card && coreId}
              <OverflowMenu label={`Actions for ${e.name}`} items={menuFor(f.folder.rel_path, e)} />
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/each}
  {#if states?.entries.length}
    <section class="cs-sec" aria-labelledby="cs-states">
      <h3 id="cs-states">Save states</h3>
      <p class="cs-sub"><code>{states.folder.rel_path}</code> · {plural(states.total_files, 'save state')}, {size(states.total_bytes)}</p>
      <ul class="cs-list" aria-label="Save states">
        {#each sorted(states, true) as e (e.rel_path)}
          <li>
            <span class="cs-fi" aria-hidden="true"><Icon name="clock-counter-clockwise" size={16} /></span>
            <span class="cs-name" title={e.name}>{e.game ?? e.name}</span>
            <Badge>Save state</Badge>
            <span class="cs-size">{size(e.bytes)}</span>
            <span class="cs-date">{e.taken ? e.taken.slice(0, 16) : day(e.modified)}</span>
            {#if card && coreId}
              <OverflowMenu label={`Actions for ${e.name}`} items={menuFor(states.folder.rel_path, e)} />
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
  <CoreSaveCopies {card} {coreId} hasSaves={!nothing} {changed} />
  {#if files.save_backups.length}
    <p class="cs-note" role="note">{plural(files.save_backups.length, 'Pocket Sync save backup')} ({size(files.save_backups.reduce((a, b) => a + b.bytes, 0))}) {files.save_backups.length === 1 ? 'is' : 'are'} in <code>Saves/</code>. They are backups of every core's saves together, so they are not listed here.</p>
  {/if}
  {#if unmatchedSaves.length}
    <div class="cs-unmatched">
      <Button variant="ghost" size="sm" on:click={() => (showUnmatched = !showUnmatched)}>
        {showUnmatched ? 'Hide' : 'Show'} {plural(unmatchedSaves.length, 'unmatched save file')}
      </Button>
      {#if showUnmatched}
        <ul class="cs-list" aria-label="Unmatched save files">
          {#each unmatchedSaves as s (s.rel_path)}
            <li>
              <span class="cs-fi" aria-hidden="true"><Icon name="memory" size={16} /></span>
              <span class="cs-name" title={s.rel_path}>{s.name} <small><code>/{s.rel_path}</code></small></span>
              <span class="cs-size">{size(s.bytes)}</span>
              <span class="cs-date">{day(s.modified)}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
</div>
<style>
  .cs{display:grid;gap:18px}
  .cs-status{margin:0;padding:8px 12px;border-radius:9px;background:var(--bg-subtle);border:1px solid var(--border);font-size:12.5px;color:var(--accent-soft-text)}
  .cs-unmatched{display:grid;gap:8px;justify-items:stretch}
  .cs-unmatched :global(button){justify-self:start}
  .cs-sec{background:transparent;border:0;border-radius:0;padding:0}.cs-sec + .cs-sec{padding-top:18px;border-top:1px solid var(--border-subtle)}.cs-sec h3{margin:0 0 2px;font-size:15px}
  .cs-sub{margin:0 0 10px;font-size:12px;color:var(--text-muted)}
  .cs-list{list-style:none;margin:0;padding:0;border:1px solid var(--border-subtle);border-radius:10px;background:var(--bg-card)}
  .cs-list li{display:flex;align-items:center;gap:8px;padding:9px 12px;border-bottom:1px solid var(--bg-hover);font-size:12.5px}.cs-list li:last-child{border:0}
  .cs-fi{flex:none;display:inline-grid;place-items:center;width:26px;height:26px;border-radius:8px;background:var(--bg-card);color:var(--accent)}
  .cs-name{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--text)}.cs-size{width:70px;text-align:right;color:var(--text-secondary)}.cs-date{width:112px;text-align:right;color:var(--text-muted);font-size:11.5px}
  .cs-note{font-size:12px;color:var(--text-muted);line-height:1.55}
  code{font-size:11.5px;background:var(--bg-input);border-radius:5px;padding:1px 5px}
  @media(max-width:720px){.cs-date{display:none}}
</style>

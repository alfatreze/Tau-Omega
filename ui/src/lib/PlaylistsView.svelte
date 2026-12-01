<script lang="ts">
  import { Badge, Button, EmptyState } from '@ui';
  import type { MediaScan, PlaylistPlan } from './types';
  export let path = ''; export let result: MediaScan | null = null; export let notice = ''; export let output = ''; export let selected = ''; export let choose: () => void; export let scan: () => void; export let exportList: () => void; export let chooseOutput: () => void;

  export let selectedPlaylistDetail: { name: string; file: string; tracks: string[] } | null = null;
  export let reorderTracks: string[] = [];
  export let moveTrack: (index: number, delta: -1 | 1) => void;
  export let reorderPlan: PlaylistPlan | null = null; export let reorderNotice = '';
  export let reviewReorder: () => void; export let confirmReorder: () => void;

  export let renameNewFile = ''; export let renamePlan: PlaylistPlan | null = null; export let renameNotice = '';
  export let reviewRename: () => void; export let confirmRename: () => void;

  export let createFile = ''; export let createTracksText = ''; export let createPlan: PlaylistPlan | null = null; export let createNotice = '';
  export let reviewCreate: () => void; export let confirmCreate: () => void;

  export let embedded = false;
  export let importSource = ''; export let importDestFile = ''; export let importPlan: PlaylistPlan | null = null; export let importNotice = '';
  export let chooseImportSource: () => void; export let reviewImport: () => void; export let confirmImport: () => void;
</script>
<section class="page" class:embedded aria-labelledby={embedded ? undefined : 'playlists-title'} aria-label={embedded ? 'Playlists' : undefined}>
  {#if embedded}
    <p class="lede embedded-lede">Read, create, rename, reorder, and import ordinary <code>.m3u</code> files. Every change is planned and reviewed before anything is written.</p>
  {:else}
    <header><div><p class="eyebrow">PLAYLISTS</p><h1 id="playlists-title">Playlists</h1><p class="lede">Read, create, rename, reorder, and import ordinary `.m3u` files. Every change is planned and reviewed before anything is written.</p></div></header>
  {/if}
  <section class="settings-card"><div class="picker-row"><input bind:value={path} placeholder="/Users/me/Music"/><Button on:click={choose}>Choose</Button><Button variant="primary" on:click={scan}>Scan</Button></div><p class="notice" role="status">{notice}</p></section>

  {#if result}
    <section class="core-list">{#each result.playlists as playlist}<article><div class="core-icon">♪</div><div><h3>{playlist.name}</h3><p>{playlist.tracks.length} tracks · {playlist.file}</p></div><Badge tone={selected === playlist.name ? 'accent' : 'neutral'}>{selected === playlist.name ? 'Selected' : 'Imported'}</Badge><Button variant="ghost" on:click={() => selected = playlist.name}>Select</Button></article>{/each}</section>

    <section class="settings-card"><h2>Export playlist</h2><div class="picker-row"><input bind:value={output} placeholder="/Users/me/Desktop/playlist.m3u"/><Button on:click={chooseOutput}>Choose</Button><Button variant="primary" disabled={!selected || !output} on:click={exportList}>Export</Button></div><p class="notice">{selected ? `Selected: ${selected}` : 'Select a playlist first.'}</p></section>

    <!-- Existing .m3u filenames in this media root, for the rename/create/import
         destination fields below -- picked from the folder's own scan result
         rather than a new "list files" command, since scanMedia already knows
         every playlist file here. A plain <input list=…> keeps free typing for
         a brand-new name while suggesting the ones that already exist. -->
    <datalist id="playlist-file-suggestions">{#each result.playlists as playlist}<option value={playlist.file}></option>{/each}</datalist>

    {#if selectedPlaylistDetail}
      <section class="settings-card">
        <div style="width:100%">
          <h2>Reorder "{selectedPlaylistDetail.name}"</h2>
          <p>Rewrites {selectedPlaylistDetail.file} with this track order. The source library is never changed.</p>
          <ol class="track-order">
            {#each reorderTracks as track, i}
              <li><span>{track}</span><span class="track-order-buttons"><Button variant="ghost" size="xs" disabled={i === 0} on:click={() => moveTrack(i, -1)}>↑</Button><Button variant="ghost" size="xs" disabled={i === reorderTracks.length - 1} on:click={() => moveTrack(i, 1)}>↓</Button></span></li>
            {/each}
          </ol>
          <Button variant="primary" on:click={reviewReorder}>Review order</Button>
          {#if reorderPlan}<div class="plan-inline"><p>{reorderPlan.tracks.length} tracks{reorderPlan.overwrites_existing ? ' · replaces the existing file' : ''}</p><Button variant="danger" on:click={confirmReorder}>Confirm and save</Button></div>{/if}
          <p class="notice" role="status">{reorderNotice}</p>
        </div>
      </section>

      <section class="settings-card">
        <div style="width:100%">
          <h2>Rename "{selectedPlaylistDetail.name}"</h2>
          <div class="picker-row"><input bind:value={renameNewFile} list="playlist-file-suggestions" placeholder="NewName.m3u"/><Button variant="primary" disabled={!renameNewFile.trim()} on:click={reviewRename}>Review rename</Button></div>
          {#if renamePlan}<div class="plan-inline"><p>{selectedPlaylistDetail.file} → {renamePlan.file}</p><Button variant="danger" on:click={confirmRename}>Confirm and rename</Button></div>{/if}
          <p class="notice" role="status">{renameNotice}</p>
        </div>
      </section>
    {/if}

    <section class="settings-card">
      <div style="width:100%">
        <h2>Create a playlist</h2>
        <p>One track's media-relative path per line (as shown in the Library screen).</p>
        <div class="picker-row"><input bind:value={createFile} list="playlist-file-suggestions" placeholder="My Mix.m3u"/></div>
        <textarea bind:value={createTracksText} placeholder="Artist/Album/01 - Track.mp3"></textarea>
        <Button variant="primary" disabled={!createFile.trim() || !createTracksText.trim()} on:click={reviewCreate}>Review</Button>
        {#if createPlan}<div class="plan-inline"><p>{createPlan.tracks.length} tracks{createPlan.overwrites_existing ? ' · replaces an existing file' : ''}</p><Button variant="danger" on:click={confirmCreate}>Confirm and create</Button></div>{/if}
        <p class="notice" role="status">{createNotice}</p>
      </div>
    </section>

    <section class="settings-card">
      <div style="width:100%">
        <h2>Import a playlist</h2>
        <p>Matches each line of an external `.m3u` against tracks already in this media root by path or filename; anything unmatched is listed, not silently kept.</p>
        <div class="picker-row"><input bind:value={importSource} placeholder="/Users/me/Music/exported.m3u"/><Button on:click={chooseImportSource}>Choose</Button></div>
        <div class="picker-row"><input bind:value={importDestFile} list="playlist-file-suggestions" placeholder="Imported.m3u"/><Button variant="primary" disabled={!importSource.trim() || !importDestFile.trim()} on:click={reviewImport}>Review</Button></div>
        {#if importPlan}
          <div class="plan-inline"><p>{importPlan.tracks.length} matched · {importPlan.dropped.length} dropped{importPlan.overwrites_existing ? ' · replaces an existing file' : ''}</p><Button variant="danger" on:click={confirmImport}>Confirm and import</Button></div>
          {#if importPlan.dropped.length}<ul class="dropped-list">{#each importPlan.dropped as line}<li>{line}</li>{/each}</ul>{/if}
        {/if}
        <p class="notice" role="status">{importNotice}</p>
      </div>
    </section>

    {#if result.warnings.length}<section class="settings-card"><h2>Import warnings</h2><ul>{#each result.warnings as warning}<li>{warning.message}</li>{/each}</ul></section>{/if}
  {:else}
    <EmptyState icon="disc" title="No playlists scanned" description="Choose a media folder to inspect its playlists." />
  {/if}
</section>
<style>
  .page.embedded { padding: 4px 0 16px; max-width: none; margin: 0; }
  .embedded-lede { margin: 0 0 14px; font-size: 13.5px; }
  .track-order { list-style: none; margin: 10px 0; padding: 0; border: 1px solid var(--border); border-radius: 9px; overflow: hidden; max-height: 320px; overflow-y: auto; }
  .track-order li { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 9px 12px; border-bottom: 1px solid var(--bg-card); font-size: 12px; color: var(--text-secondary); background: var(--bg-input); }
  .track-order li:last-child { border-bottom: 0; }
  .track-order-buttons :global(button) { padding: 4px 9px; font-size: 12px; }
  .plan-inline { display: flex; align-items: center; gap: 14px; margin-top: 12px; padding: 12px 14px; background: var(--bg-input); border: 1px solid var(--border-strong); border-radius: 9px; }
  .plan-inline p { margin: 0; color: var(--text-secondary); font-size: 12px; flex: 1; }
  .dropped-list { margin: 10px 0 0; padding-left: 20px; color: var(--warn-text); font-size: 12px; }
  textarea { width: 100%; min-height: 88px; margin: 10px 0; color: var(--text); background: var(--bg-input); border: 1px solid var(--border-strong); border-radius: 8px; padding: 11px 12px; font: inherit; font-size: 13px; resize: vertical; }
</style>

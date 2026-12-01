<script lang="ts">
  /**
   * Self-contained core plugin adapter for `.m3u` Playlist management scoped to a core's media root.
   */
  import { open, save } from '@tauri-apps/plugin-dialog';
  import PlaylistsView from './PlaylistsView.svelte';
  import {
    errorMessage,
    executePlaylistImport,
    executePlaylistRename,
    executePlaylistWrite,
    exportPlaylist,
    newJobId,
    planPlaylistImport,
    planPlaylistRename,
    planPlaylistWrite,
    scanMedia,
  } from './tau-api';
  import type { MediaScan, PlaylistPlan } from './types';

  export let mediaRoot = '';
  export let embedded = true;

  let path = '';
  let loadedRoot = '';
  let result: MediaScan | null = null;
  let notice = 'Choose a media root to inspect playlists.';
  let output = '';
  let selected = '';
  let lastSelected = '';

  let reorderTracks: string[] = [];
  let reorderPlan: PlaylistPlan | null = null;
  let reorderNotice = '';

  let renameNewFile = '';
  let renamePlan: PlaylistPlan | null = null;
  let renameNotice = '';

  let createFile = '';
  let createTracksText = '';
  let createPlan: PlaylistPlan | null = null;
  let createNotice = '';

  let importSource = '';
  let importDestFile = '';
  let importPlan: PlaylistPlan | null = null;
  let importNotice = '';

  $: if (mediaRoot && mediaRoot !== loadedRoot) {
    loadedRoot = mediaRoot;
    path = mediaRoot;
    selected = '';
    lastSelected = '';
    result = null;
    reorderPlan = null;
    renamePlan = null;
    createPlan = null;
    importPlan = null;
    void scan();
  }

  $: selectedPlaylistDetail = result?.playlists.find((p) => p.name === selected) ?? null;

  $: if (selected !== lastSelected) {
    lastSelected = selected;
    reorderTracks = selectedPlaylistDetail ? [...selectedPlaylistDetail.tracks] : [];
    reorderPlan = null;
    reorderNotice = '';
    renamePlan = null;
    renameNotice = '';
  }

  async function choose() {
    const picked = await open({ directory: true, defaultPath: path || undefined });
    if (typeof picked === 'string') {
      path = picked;
    }
  }

  async function chooseOutput() {
    const chosen = await save({
      defaultPath: output || 'playlist.m3u',
      filters: [{ name: 'Playlist', extensions: ['m3u'] }],
    });
    if (chosen) output = chosen;
  }

  async function chooseImportSource() {
    const picked = await open({
      directory: false,
      multiple: false,
      filters: [{ name: 'Playlist', extensions: ['m3u', 'm3u8'] }],
    });
    if (typeof picked === 'string') importSource = picked;
  }

  async function scan() {
    if (!path.trim()) {
      notice = 'Choose a media root to inspect playlists.';
      return;
    }
    try {
      result = await scanMedia(path, newJobId());
      notice = `${result.playlists.length} playlists found. Nothing was changed.`;
      const refreshedDetail = result.playlists.find((p) => p.name === selected) ?? null;
      reorderTracks = refreshedDetail ? [...refreshedDetail.tracks] : [];
    } catch (error) {
      result = null;
      notice = `Could not scan this folder: ${errorMessage(error)}`;
    }
  }

  async function exportList() {
    try {
      await exportPlaylist(path, selected, output);
      notice = `Exported ${selected}. Nothing in the source library was changed.`;
    } catch (error) {
      notice = `Could not export playlist: ${errorMessage(error)}`;
    }
  }

  function moveTrack(index: number, delta: -1 | 1) {
    const target = index + delta;
    if (target < 0 || target >= reorderTracks.length) return;
    const copy = [...reorderTracks];
    [copy[index], copy[target]] = [copy[target], copy[index]];
    reorderTracks = copy;
    reorderPlan = null;
  }

  async function reviewReorder() {
    if (!selectedPlaylistDetail) return;
    reorderPlan = null;
    reorderNotice = '';
    try {
      reorderPlan = await planPlaylistWrite(path, selectedPlaylistDetail.file, reorderTracks);
      reorderNotice = `Plan ${reorderPlan.id} is ready for review. Nothing has been written.`;
    } catch (error) {
      reorderNotice = `Could not plan this change: ${errorMessage(error)}`;
    }
  }

  async function confirmReorder() {
    if (!reorderPlan || !selectedPlaylistDetail) return;
    try {
      await executePlaylistWrite(path, selectedPlaylistDetail.file, reorderTracks, reorderPlan.id);
      reorderNotice = 'Saved. Nothing else was changed.';
      reorderPlan = null;
      await scan();
    } catch (error) {
      reorderNotice = `Nothing was reported as complete: ${errorMessage(error)}`;
    }
  }

  async function reviewRename() {
    if (!selectedPlaylistDetail || !renameNewFile.trim()) return;
    renamePlan = null;
    renameNotice = '';
    try {
      renamePlan = await planPlaylistRename(path, selectedPlaylistDetail.file, renameNewFile.trim());
      renameNotice = `Plan ${renamePlan.id} is ready for review. Nothing has been written.`;
    } catch (error) {
      renameNotice = `Could not plan this rename: ${errorMessage(error)}`;
    }
  }

  async function confirmRename() {
    if (!renamePlan || !selectedPlaylistDetail) return;
    try {
      await executePlaylistRename(
        path,
        selectedPlaylistDetail.file,
        renameNewFile.trim(),
        renamePlan.id,
      );
      renameNotice = 'Renamed. Nothing else was changed.';
      renamePlan = null;
      renameNewFile = '';
      selected = '';
      await scan();
    } catch (error) {
      renameNotice = `Nothing was reported as complete: ${errorMessage(error)}`;
    }
  }

  async function reviewCreate() {
    createPlan = null;
    createNotice = '';
    const tracks = createTracksText
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean);
    try {
      createPlan = await planPlaylistWrite(path, createFile.trim(), tracks);
      createNotice = `Plan ${createPlan.id} is ready for review. Nothing has been written.`;
    } catch (error) {
      createNotice = `Could not plan this playlist: ${errorMessage(error)}`;
    }
  }

  async function confirmCreate() {
    if (!createPlan) return;
    const tracks = createTracksText
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean);
    try {
      await executePlaylistWrite(path, createFile.trim(), tracks, createPlan.id);
      createNotice = 'Created. Nothing else was changed.';
      createPlan = null;
      createFile = '';
      createTracksText = '';
      await scan();
    } catch (error) {
      createNotice = `Nothing was reported as complete: ${errorMessage(error)}`;
    }
  }

  async function reviewImport() {
    importPlan = null;
    importNotice = '';
    try {
      importPlan = await planPlaylistImport(path, importSource, importDestFile.trim());
      importNotice = `Plan ${importPlan.id} is ready for review: ${importPlan.tracks.length} matched, ${importPlan.dropped.length} dropped.`;
    } catch (error) {
      importNotice = `Could not plan this import: ${errorMessage(error)}`;
    }
  }

  async function confirmImport() {
    if (!importPlan) return;
    try {
      await executePlaylistImport(path, importSource, importDestFile.trim(), importPlan.id);
      importNotice = 'Imported. Nothing else was changed.';
      importPlan = null;
      importSource = '';
      importDestFile = '';
      await scan();
    } catch (error) {
      importNotice = `Nothing was reported as complete: ${errorMessage(error)}`;
    }
  }
</script>

<PlaylistsView
  {embedded}
  bind:path
  {result}
  {notice}
  bind:output
  bind:selected
  {choose}
  {scan}
  {exportList}
  {chooseOutput}
  {selectedPlaylistDetail}
  {reorderTracks}
  {moveTrack}
  {reorderPlan}
  {reorderNotice}
  {reviewReorder}
  {confirmReorder}
  bind:renameNewFile
  {renamePlan}
  {renameNotice}
  {reviewRename}
  {confirmRename}
  bind:createFile
  bind:createTracksText
  {createPlan}
  {createNotice}
  {reviewCreate}
  {confirmCreate}
  bind:importSource
  bind:importDestFile
  {importPlan}
  {importNotice}
  {chooseImportSource}
  {reviewImport}
  {confirmImport}
/>

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import LibraryDatabaseCheck from './LibraryDatabaseCheck.svelte';
  import LibrarySystemRow from './LibrarySystemRow.svelte';
  import { Badge, Button, EmptyState, Icon, Input, Modal, OverflowMenu, Select, type OverflowMenuItem } from '@ui';
  import type {
    EnricherConfig,
    Suggestion,
    LibrarySourceConfig,
    TrashQuarantineRecord,
    VaultItemRecord,
  } from './generated';
  import {
    vaultExecuteReorganize,
    vaultIdentifyInternal,
    vaultImportFiles,
    vaultLinkMod,
    vaultMoveToPlatform,
    vaultSetSystem,
    vaultSuggestSystems,
    vaultPlanReorganize,
    vaultRenameFile,
    vaultTrashEmpty,
    vaultTrashMove,
    vaultTrashPurge,
    vaultTrashRestore,
    vaultUnlinkMod,
    type VaultReorgPlan,
  } from './tau-api';
  import { startVaultEnrich } from './vaultEnrichStore';
  import {
    ALL_CATALOG_PLATFORMS,
    normalizePlatformIdForCoreMatch,
    resolvePlatformMeta,
  } from './platformCatalog';
  import { onFileDrop } from './dropTarget';
  import { errorMessage } from './backend';
  import {
    findVaultDuplicates,
    vaultItemKey,
    type DuplicateGroup,
    type DuplicateMatchKind,
  } from './vaultDuplicates';
  import ModDetectModal from './ModDetectModal.svelte';

  export let items: VaultItemRecord[] = [];
  export let trashItems: TrashQuarantineRecord[] = [];
  export let enricherConfig: EnricherConfig | null = null;
  export let sources: LibrarySourceConfig[] = [];
  export let platformScope: string | null = null;
  export let initialScope: 'unrecognized' | 'all' | 'folders' | 'duplicates' | 'trash' | null = null;
  export let initialScopeTick = 0;
  export let onChanged: () => Promise<void> | void = async () => {};
  export let onNotice: (msg: string) => void = () => {};

  type ScopeMode = 'unrecognized' | 'all' | 'folders' | 'duplicates' | 'trash';

  let scope: ScopeMode = initialScope ?? (platformScope ? 'all' : 'unrecognized');
  let lastInitialScopeTick = initialScopeTick;
  $: if (initialScopeTick !== lastInitialScopeTick) {
    lastInitialScopeTick = initialScopeTick;
    if (initialScope) scope = initialScope;
  }

  let dupFilter: 'all' | DuplicateMatchKind = 'all';
  let keepOverrides: Record<string, string> = {};
  let trashAllDupsOpen = false;
  let query = '';
  let platFilter = platformScope ?? '';
  let importPlat = platformScope ?? '';
  let busy = false;
  let dragging = false;

  let purgeConfirmId = '';
  let emptyTrashOpen = false;

  let editingRelKey = '';
  let renameDraft = '';

  let moveTargetKey = '';
  let movePlat = platformScope ?? 'gba';
  let moveOnDisk = true;

  let modTargetKey = '';
  let modParentRel = '';
  let modLabelDraft = '';

  let reorgModalOpen = false;
  let reorgCanonical = false;
  let reorgPlan: VaultReorgPlan | null = null;
  let reorgBusy = false;
  let modDetectOpen = false;
  let databaseCheckOpen = false;

  $: localSources = sources.filter((s) => s.kind === 'local_vault');
  let selectedSourceId = '';
  $: if (localSources.length && !localSources.some((s) => s.id === selectedSourceId)) {
    selectedSourceId = localSources[0].id;
  }
  $: activeSourceId = selectedSourceId || sources[0]?.id || '';

  $: scopedItems = platformScope
    ? items.filter((it) => normalizePlatformIdForCoreMatch(it.platform_id) === platformScope)
    : items;

  $: scopedTrashItems = platformScope
    ? trashItems.filter((t) => normalizePlatformIdForCoreMatch(t.platform_id) === platformScope)
    : trashItems;

  $: totalTrashBytes = scopedTrashItems.reduce((sum, t) => sum + t.bytes, 0);

  $: unrecognizedCount = scopedItems.filter(needsSystem).length;
  $: duplicateSummary = findVaultDuplicates(scopedItems);
  $: filteredDuplicateGroups = (() => {
    const q = query.trim().toLowerCase();
    return duplicateSummary.groups.filter((g) => {
      if (dupFilter !== 'all' && g.kind !== dupFilter) return false;
      if (!q) return true;
      return (
        g.displayTitle.toLowerCase().includes(q) ||
        g.items.some(
          (it) =>
            it.rel_path.toLowerCase().includes(q) ||
            (it.internal_id ?? '').toLowerCase().includes(q) ||
            (it.internal_title ?? '').toLowerCase().includes(q),
        )
      );
    });
  })();

  function keptKeyForGroup(g: DuplicateGroup): string {
    const override = keepOverrides[g.id];
    if (override && g.items.some((it) => vaultItemKey(it) === override)) return override;
    return g.recommendedKeepKey;
  }

  $: extraDuplicateItems = filteredDuplicateGroups.flatMap((g) => {
    const keepKey = keptKeyForGroup(g);
    return g.items.filter((it) => vaultItemKey(it) !== keepKey);
  });

  $: filteredDuplicateBytes = extraDuplicateItems.reduce((sum, it) => sum + Math.max(0, it.bytes), 0);

  $: if (!platformScope && unrecognizedCount === 0 && scope === 'unrecognized' && scopedItems.length > 0) {
    // Keep user explicit choice unless initial load has 0 unrecognized items
  }

  $: visibleItems = (() => {
    const q = query.trim().toLowerCase();
    return scopedItems.filter((it) => {
      if (scope === 'unrecognized' && !needsSystem(it)) return false;
      if (scope === 'all' && platFilter && normalizePlatformIdForCoreMatch(it.platform_id) !== platFilter) {
        return false;
      }
      if (!q) return true;
      return (
        it.rel_path.toLowerCase().includes(q) ||
        it.title.toLowerCase().includes(q) ||
        (it.internal_id ?? '').toLowerCase().includes(q) ||
        (it.internal_title ?? '').toLowerCase().includes(q) ||
        (it.canonical_title ?? '').toLowerCase().includes(q)
      );
    });
  })();

  interface FolderBucket {
    folder: string;
    items: VaultItemRecord[];
    totalBytes: number;
  }

  $: folderBuckets = ((): FolderBucket[] => {
    const map = new Map<string, VaultItemRecord[]>();
    for (const it of visibleItems) {
      const idx = it.rel_path.lastIndexOf('/');
      const folder = idx > 0 ? it.rel_path.slice(0, idx) : '(Vault Root)';
      const bucket = map.get(folder) ?? [];
      bucket.push(it);
      map.set(folder, bucket);
    }
    return [...map.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([folder, list]) => ({
        folder,
        items: list,
        totalBytes: list.reduce((n, x) => n + x.bytes, 0),
      }));
  })();

  // A BIOS or boot file is not a game, so it never waits for a system.
  function needsSystem(it: VaultItemRecord): boolean {
    return !it.system_file && (!it.is_recognized || !it.platform_id);
  }

  function itemKey(it: VaultItemRecord): string {
    return `${it.source_id}:${it.rel_path}`;
  }

  function fileNameOnly(p: string): string {
    return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
  }

  function fmtBytes(bytes: number): string {
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  async function importFromPicker() {
    if (!activeSourceId) {
      onNotice('Add a Local ROM folder source first before importing files.');
      return;
    }
    try {
      const picked = await open({
        multiple: true,
        directory: false,
        title: 'Import ROMs or files into Library',
      });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      if (!paths.length) return;
      busy = true;
      const added = await vaultImportFiles(activeSourceId, paths, importPlat || null);
      await onChanged();
      onNotice(`Imported ${added.length} ${added.length === 1 ? 'file' : 'files'} into your library.`);
      if (enricherConfig?.run_after_import) {
        void startVaultEnrich({ sourceId: activeSourceId, onComplete: onChanged });
      }
    } catch (err) {
      onNotice(`Import failed: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  const offDrop = onFileDrop((e) => {
    if (e.type === 'leave') {
      dragging = false;
      return;
    }
    if (e.type === 'over') {
      dragging = true;
      return;
    }
    if (e.type === 'drop') {
      dragging = false;
      if (!activeSourceId || !e.paths.length) return;
      busy = true;
      void vaultImportFiles(activeSourceId, e.paths, importPlat || null)
        .then(async (added) => {
          await onChanged();
          onNotice(`Imported ${added.length} dropped ${added.length === 1 ? 'file' : 'files'}.`);
          if (enricherConfig?.run_after_import) {
            void startVaultEnrich({ sourceId: activeSourceId, onComplete: onChanged });
          }
        })
        .catch((err) => onNotice(`Drop import failed: ${errorMessage(err)}`))
        .finally(() => (busy = false));
    }
  });
  onDestroy(offDrop);

  async function moveToTrash(it: VaultItemRecord) {
    busy = true;
    try {
      await vaultTrashMove(it.source_id, [it.rel_path], 'Moved to trash from Files & Imports');
      await onChanged();
      onNotice(`Moved "${fileNameOnly(it.rel_path)}" to Trash quarantine.`);
    } catch (err) {
      onNotice(`Could not move to Trash: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function restoreTrashItem(rec: TrashQuarantineRecord) {
    busy = true;
    try {
      const res = await vaultTrashRestore(rec.id);
      await onChanged();
      onNotice(
        res.renamed_on_collision
          ? `Restored as "${fileNameOnly(res.restored_rel_path)}" (avoided filename collision).`
          : `Restored "${fileNameOnly(res.restored_rel_path)}".`,
      );
    } catch (err) {
      onNotice(`Restore failed: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function purgeTrashItem(rec: TrashQuarantineRecord) {
    busy = true;
    try {
      const rep = await vaultTrashPurge([rec.id]);
      purgeConfirmId = '';
      await onChanged();
      onNotice(`Permanently deleted ${rep.purged_count} file (${fmtBytes(rep.freed_bytes)} freed).`);
    } catch (err) {
      onNotice(`Purge failed: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function emptyTrashNow() {
    busy = true;
    try {
      const rep = await vaultTrashEmpty(null, null);
      emptyTrashOpen = false;
      await onChanged();
      onNotice(`Emptied Trash: ${rep.purged_count} files deleted (${fmtBytes(rep.freed_bytes)} freed).`);
    } catch (err) {
      onNotice(`Could not empty Trash: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function commitRename(it: VaultItemRecord) {
    const clean = renameDraft.trim();
    if (!clean || clean === fileNameOnly(it.rel_path)) {
      editingRelKey = '';
      return;
    }
    busy = true;
    try {
      const updated = await vaultRenameFile(it.source_id, it.rel_path, clean);
      editingRelKey = '';
      await onChanged();
      onNotice(`Renamed to ${fileNameOnly(updated.rel_path)}.`);
    } catch (err) {
      onNotice(`Rename failed: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  let suggestions: Suggestion[] = [];
  $: if (scope === 'unrecognized' && activeSourceId) void loadSuggestions(activeSourceId, items);
  async function loadSuggestions(sourceId: string, _items: VaultItemRecord[]) {
    const found = await vaultSuggestSystems(sourceId).catch(() => [] as Suggestion[]);
    if (sourceId === activeSourceId) suggestions = found;
  }

  async function acceptSuggestion(s: Suggestion) {
    busy = true;
    try {
      await vaultSetSystem(activeSourceId, s.path, s.platform_id);
      await onChanged();
      onNotice(`Files in ${s.path}: ${resolvePlatformMeta(s.platform_id).name}.`);
    } catch (err) {
      onNotice(`Could not change the system: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  const folderOf = (relPath: string) => relPath.slice(0, relPath.lastIndexOf('/') + 1);

  /** Records a choice about a file or folder without moving anything, or with `null` takes it back. */
  async function commitSystem(it: VaultItemRecord, path: string, platformId: string | null) {
    busy = true;
    try {
      await vaultSetSystem(it.source_id, path, platformId);
      moveTargetKey = '';
      await onChanged();
      const what = path.endsWith('/') ? `Files in ${path}` : `"${fileNameOnly(path)}"`;
      onNotice(platformId ? `${what}: ${resolvePlatformMeta(platformId).name}.` : `${what}: filed by Omega again.`);
    } catch (err) {
      onNotice(`Could not change the system: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function commitMovePlatform(it: VaultItemRecord) {
    if (!movePlat) return;
    busy = true;
    try {
      await vaultMoveToPlatform(it.source_id, [it.rel_path], movePlat, moveOnDisk);
      moveTargetKey = '';
      await onChanged();
      onNotice(`Assigned "${fileNameOnly(it.rel_path)}" to ${resolvePlatformMeta(movePlat).name}.`);
    } catch (err) {
      onNotice(`Move failed: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function commitLinkMod(it: VaultItemRecord) {
    if (!modParentRel) return;
    busy = true;
    try {
      await vaultLinkMod(it.source_id, it.rel_path, modParentRel, modLabelDraft.trim() || null);
      modTargetKey = '';
      modLabelDraft = '';
      await onChanged();
      onNotice(`Linked "${fileNameOnly(it.rel_path)}" as a mod.`);
    } catch (err) {
      onNotice(`Could not link mod: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function unlinkMod(it: VaultItemRecord) {
    busy = true;
    try {
      await vaultUnlinkMod(it.source_id, it.rel_path);
      await onChanged();
      onNotice(`Unlinked "${fileNameOnly(it.rel_path)}" into a standalone game.`);
    } catch (err) {
      onNotice(`Could not unlink mod: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function identifyOne(it: VaultItemRecord) {
    busy = true;
    try {
      const res = await vaultIdentifyInternal(it.source_id, it.rel_path);
      await onChanged();
      const bits: string[] = [];
      if (res.item.internal_id) bits.push(`ID ${res.item.internal_id}`);
      if (res.item.internal_title) bits.push(`"${res.item.internal_title}"`);
      if (res.hasheous_title) bits.push(`Matched: ${res.hasheous_title}`);
      onNotice(bits.length ? `Identified ${fileNameOnly(it.rel_path)}: ${bits.join(' · ')}` : `Inspected ${fileNameOnly(it.rel_path)} (no embedded ROM ID found).`);
    } catch (err) {
      onNotice(`Internal identify failed: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function identifyBatch(list: VaultItemRecord[]) {
    if (!list.length) return;
    busy = true;
    let identified = 0;
    try {
      for (const it of list.slice(0, 40)) {
        try {
          const res = await vaultIdentifyInternal(it.source_id, it.rel_path);
          if (res.item.internal_id || res.hasheous_title || res.item.platform_id) identified++;
        } catch {
          // continue batch
        }
      }
      await onChanged();
      onNotice(`Identified internal headers/hashes for ${identified} of ${Math.min(list.length, 40)} files.`);
    } finally {
      busy = false;
    }
  }

  async function openReorgModal() {
    if (!activeSourceId) return;
    reorgModalOpen = true;
    await refreshReorgPlan();
  }

  async function refreshReorgPlan() {
    if (!activeSourceId) return;
    reorgBusy = true;
    try {
      reorgPlan = await vaultPlanReorganize(activeSourceId, platformScope, reorgCanonical);
    } catch (err) {
      onNotice(`Could not build reorganize plan: ${errorMessage(err)}`);
    } finally {
      reorgBusy = false;
    }
  }

  async function executeReorg() {
    if (!reorgPlan || !reorgPlan.moves.length) return;
    reorgBusy = true;
    try {
      const rep = await vaultExecuteReorganize(reorgPlan.source_id, reorgPlan.moves);
      reorgModalOpen = false;
      reorgPlan = null;
      await onChanged();
      onNotice(`Reorganized ${rep.moved} file${rep.moved === 1 ? '' : 's'} (pruned ${rep.pruned_dirs} empty folders).`);
    } catch (err) {
      onNotice(`Reorganize failed: ${errorMessage(err)}`);
    } finally {
      reorgBusy = false;
    }
  }

  async function trashExtraDuplicates() {
    if (!extraDuplicateItems.length) {
      trashAllDupsOpen = false;
      return;
    }
    busy = true;
    try {
      const bySource = new Map<string, string[]>();
      for (const it of extraDuplicateItems) {
        const list = bySource.get(it.source_id) ?? [];
        list.push(it.rel_path);
        bySource.set(it.source_id, list);
      }
      const totalCount = extraDuplicateItems.length;
      const freed = filteredDuplicateBytes;
      for (const [sourceId, relPaths] of bySource.entries()) {
        await vaultTrashMove(sourceId, relPaths, 'Duplicate ROM moved to trash');
      }
      trashAllDupsOpen = false;
      await onChanged();
      onNotice(`Moved ${totalCount} duplicate ${totalCount === 1 ? 'file' : 'files'} (${fmtBytes(freed)}) to Trash quarantine.`);
    } catch (err) {
      onNotice(`Could not move duplicates to Trash: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  // The menu itself is disabled while work runs. Items must not be: they are built once per row and would stay greyed.
  function fileRowMenuItems(
    it: VaultItemRecord,
    opts: { isDuplicate?: boolean; isKept?: boolean; onKeep?: () => void } = {},
  ): OverflowMenuItem[] {
    const k = itemKey(it);
    const menu: OverflowMenuItem[] = [];
    if (opts.isDuplicate && !opts.isKept && opts.onKeep) {
      menu.push({
        id: 'keep',
        label: 'Keep this copy',
        onSelect: opts.onKeep,
      });
    }
    menu.push(
      {
        id: 'identify',
        label: 'Identify header & hash',
        onSelect: () => void identifyOne(it),
      },
      {
        id: 'rename',
        label: 'Rename',
        onSelect: () => {
          moveTargetKey = '';
          modTargetKey = '';
          editingRelKey = k;
          renameDraft = fileNameOnly(it.rel_path);
        },
      },
      {
        id: 'move',
        label: it.platform_id ? 'Change system…' : 'Choose system…',
        onSelect: () => {
          modTargetKey = '';
          moveTargetKey = moveTargetKey === k ? '' : k;
          movePlat = it.platform_id || platformScope || 'gba';
        },
      },
    );
    if (it.parent_rel_path) {
      menu.push({
        id: 'unlink-mod',
        label: 'Unlink mod',
        onSelect: () => void unlinkMod(it),
      });
    } else {
      menu.push({
        id: 'set-mod',
        label: 'Set as mod…',
        onSelect: () => {
          moveTargetKey = '';
          modTargetKey = modTargetKey === k ? '' : k;
          const cands = scopedItems.filter((x) => !x.parent_rel_path && x.rel_path !== it.rel_path);
          modParentRel = cands[0]?.rel_path ?? '';
          modLabelDraft = '';
        },
      });
    }
    menu.push({
      id: 'trash',
      label: 'Move to Trash',
      danger: true,
      onSelect: () => void moveToTrash(it),
    });
    return menu;
  }
</script>

<section class="lfv" class:dragging data-testid="lib-files-triage" aria-label="Vault files and imports">
  <div class="lfv-dropzone" role="region" aria-label="Import and organize files">
    <div class="lfv-drop-copy">
      <Icon name="download-simple" size={20} className="lfv-drop-ic" />
      <div>
        <strong>Drop ROMs here or import files</strong>
        <small> tau inspects internal ROM headers &amp; file extensions automatically, flags unrecognized files, and lets you move or reorganize folders safely.</small>
      </div>
    </div>
    <div class="lfv-drop-ctrls">
      <label class="lfv-plat-pick">
        <span class="sr">Target import platform</span>
        <Select ariaLabel="Target import platform" bind:value={importPlat}>
          <option value="">Auto-detect platform</option>
          {#each ALL_CATALOG_PLATFORMS as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </Select>
      </label>
      <Button variant="primary" size="sm" disabled={busy || !activeSourceId} on:click={importFromPicker}>
        <Icon name="plus" size={13} />
        Import files…
      </Button>
      <Button variant="secondary" size="sm" disabled={busy || !activeSourceId} on:click={() => (databaseCheckOpen = true)}>
        <Icon name="check" size={13} />
        Check databases…
      </Button>
      <Button variant="secondary" size="sm" disabled={busy || !activeSourceId} on:click={() => (modDetectOpen = true)}>
        <Icon name="stack" size={13} />
        Detect mods…
      </Button>
      <Button variant="secondary" size="sm" disabled={busy || scopedItems.length === 0} on:click={() => (scope = 'duplicates')}>
        <Icon name="magnifying-glass" size={13} />
        Find duplicates
      </Button>
      <Button variant="secondary" size="sm" disabled={busy || !activeSourceId} on:click={openReorgModal}>
        <Icon name="folder" size={13} />
        Reorganize folders…
      </Button>
    </div>
  </div>

  <div class="lfv-bar">
    <div class="lfv-seg" role="group" aria-label="File view">
      {#if !platformScope}
        <button
          type="button"
          class="lfv-seg-btn"
          class:active={scope === 'unrecognized'}
          aria-pressed={scope === 'unrecognized'}
          on:click={() => (scope = 'unrecognized')}
        >
          Unrecognized ({unrecognizedCount})
        </button>
      {/if}
      <button
        type="button"
        class="lfv-seg-btn"
        class:active={scope === 'all'}
        aria-pressed={scope === 'all'}
        on:click={() => (scope = 'all')}
      >
        All files ({scopedItems.length})
      </button>
      <button
        type="button"
        class="lfv-seg-btn"
        class:active={scope === 'folders'}
        aria-pressed={scope === 'folders'}
        on:click={() => (scope = 'folders')}
      >
        Original folders ({folderBuckets.length})
      </button>
      <button
        type="button"
        class="lfv-seg-btn"
        class:active={scope === 'duplicates'}
        aria-pressed={scope === 'duplicates'}
        on:click={() => (scope = 'duplicates')}
      >
        Duplicates ({duplicateSummary.groupCount})
      </button>
      <button
        type="button"
        class="lfv-seg-btn"
        class:active={scope === 'trash'}
        aria-pressed={scope === 'trash'}
        on:click={() => (scope = 'trash')}
      >
        Trash ({scopedTrashItems.length})
      </button>
    </div>

    <div class="lfv-bar-right">
      {#if scope === 'all' && !platformScope}
        <Select ariaLabel="Filter by platform" bind:value={platFilter}>
          <option value="">All platforms</option>
          {#each ALL_CATALOG_PLATFORMS as p (p.id)}
            <option value={p.id}>{p.name}</option>
          {/each}
        </Select>
      {:else if scope === 'duplicates'}
        <Select ariaLabel="Filter duplicates" bind:value={dupFilter}>
          <option value="all">All matches</option>
          <option value="exact_hash">Exact copies (hash)</option>
          <option value="internal_id">Same ROM ID</option>
          <option value="title_match">Same title &amp; size/region</option>
        </Select>
      {/if}
      <div class="lfv-search">
        <Input type="search" placeholder="Search files or internal ID…" bind:value={query} />
      </div>
      {#if scope === 'unrecognized' && visibleItems.length > 0}
        <Button variant="secondary" size="sm" disabled={busy} on:click={() => identifyBatch(visibleItems)}>
          <Icon name="sparkle" size={13} />
          Identify all by internal ID
        </Button>
      {/if}
    </div>
  </div>

  {#if scope === 'unrecognized' && suggestions.length > 0}
    <ul class="lfv-suggest" data-testid="lfv-suggestions" aria-label="Suggested systems">
      {#each suggestions as s (s.path)}
        <li>
          <span>
            <strong>{s.path}</strong>: {s.agree} of {s.of} filed files here are {resolvePlatformMeta(s.platform_id).name}. Put the
            {s.files} unfiled {s.files === 1 ? 'file' : 'files'} there too?
          </span>
          <Button variant="primary" size="xs" disabled={busy} on:click={() => acceptSuggestion(s)}>
            Use {resolvePlatformMeta(s.platform_id).name}
          </Button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if scope === 'trash'}
    <div class="lfv-trash-head">
      <div>
        <strong>Safe Trash Quarantine (.tau-trash)</strong>
        <small class="mono">
          {scopedTrashItems.length} quarantined {scopedTrashItems.length === 1 ? 'file' : 'files'} · {fmtBytes(totalTrashBytes)} reclaimable
        </small>
      </div>
      {#if scopedTrashItems.length > 0}
        <Button variant="danger" size="sm" disabled={busy} on:click={() => (emptyTrashOpen = true)}>
          <Icon name="trash" size={14} />
          Empty Trash…
        </Button>
      {/if}
    </div>
    {#if scopedTrashItems.length === 0}
      <EmptyState
        icon="trash"
        title="Trash quarantine is empty"
        description="Files moved to Trash are held safely in .tau-trash with full metadata until you restore or permanently delete them."
      />
    {:else}
      <ul class="lfv-list lfv-list-card" aria-label="Quarantined trash items">
        {#each scopedTrashItems as tr (tr.id)}
          <li class="lfv-row" data-testid="lfv-trash-row">
            <div class="lfv-row-main">
              <div class="lfv-title-line">
                <strong>{fileNameOnly(tr.original_rel_path)}</strong>
                <Badge tone={tr.platform_id ? 'accent' : 'neutral'} size="sm">
                  {tr.platform_id ? resolvePlatformMeta(tr.platform_id).shortName : 'Other'}
                </Badge>
                <Badge tone="warn" size="sm">{tr.reason}</Badge>
              </div>
              <small class="mono lfv-path">
                Original: {tr.original_rel_path} · {fmtBytes(tr.bytes)} · Quarantined {new Date(tr.quarantined_at_unix * 1000).toLocaleDateString()}
              </small>
            </div>
            <div class="lfv-row-actions">
              {#if purgeConfirmId === tr.id}
                <Button variant="danger" size="xs" disabled={busy} on:click={() => purgeTrashItem(tr)}>
                  Delete forever
                </Button>
                <Button variant="ghost" size="xs" on:click={() => (purgeConfirmId = '')}>Cancel</Button>
              {:else}
                <OverflowMenu
                  variant="ghost"
                  size="xs"
                  label={`Options for ${fileNameOnly(tr.original_rel_path)}`}
                  disabled={busy}
                  items={[
                    {
                      id: 'restore',
                      label: 'Restore file',
                      disabled: busy,
                      onSelect: () => void restoreTrashItem(tr),
                    },
                    {
                      id: 'purge',
                      label: 'Delete forever…',
                      danger: true,
                      disabled: busy,
                      onSelect: () => (purgeConfirmId = tr.id),
                    },
                  ]}
                />
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  {:else if scope === 'duplicates'}
    <div class="lfv-trash-head" data-testid="lfv-duplicates-view">
      <div>
        <strong>Duplicate ROM Scanner</strong>
        <small class="mono">
          {filteredDuplicateGroups.length} {filteredDuplicateGroups.length === 1 ? 'group' : 'groups'} · {extraDuplicateItems.length} extra {extraDuplicateItems.length === 1 ? 'copy' : 'copies'} · {fmtBytes(filteredDuplicateBytes)} reclaimable
        </small>
      </div>
      {#if extraDuplicateItems.length > 0}
        <Button variant="danger" size="sm" disabled={busy} on:click={() => (trashAllDupsOpen = true)}>
          <Icon name="trash" size={14} />
          Move extra copies to Trash…
        </Button>
      {/if}
    </div>
    {#if filteredDuplicateGroups.length === 0}
      <EmptyState
        icon="check"
        title="No duplicates found"
        description="Checked exact hashes, embedded ROM IDs, and matching titles & file sizes across your library."
      />
    {:else}
      <div class="lfv-folders">
        {#each filteredDuplicateGroups as grp (grp.id)}
          {@const keptKey = keptKeyForGroup(grp)}
          <section class="lfv-folder-card" aria-label={grp.displayTitle}>
            <header class="lfv-folder-head">
              <div class="lfv-folder-name">
                <strong>{grp.displayTitle}</strong>
                <Badge tone="accent" size="sm">{resolvePlatformMeta(grp.platformId).shortName}</Badge>
                <Badge tone={grp.kind === 'exact_hash' ? 'warn' : 'info'} size="sm">{grp.reasonLabel}</Badge>
              </div>
              <Badge tone="neutral" size="sm">{grp.items.length} copies · {fmtBytes(grp.reclaimableBytes)} reclaimable</Badge>
            </header>
            <ul class="lfv-list">
              {#each grp.items as it (itemKey(it))}
                {@const k = itemKey(it)}
                {@const isKept = k === keptKey}
                <li class="lfv-row" class:lfv-row-kept={isKept}>
                  <div class="lfv-row-main">
                    {#if editingRelKey === k}
                      <div class="lfv-inline-edit">
                        <input
                          type="text"
                          aria-label="New filename"
                          bind:value={renameDraft}
                          on:keydown={(e) => {
                            if (e.key === 'Enter') void commitRename(it);
                            else if (e.key === 'Escape') editingRelKey = '';
                          }}
                        />
                        <Button variant="primary" size="xs" disabled={busy} on:click={() => commitRename(it)}>Save</Button>
                        <Button variant="ghost" size="xs" on:click={() => (editingRelKey = '')}>Cancel</Button>
                      </div>
                    {:else}
                      <div class="lfv-title-line">
                        <strong>{fileNameOnly(it.rel_path)}</strong>
                        <Badge tone={isKept ? 'accent' : 'neutral'} size="sm">{isKept ? 'Keep' : 'Extra copy'}</Badge>
                        {#if it.internal_id}<Badge tone="info" size="sm">{it.internal_id}</Badge>{/if}
                        {#if it.dat_verified}<span title={it.canonical_title ?? undefined}><Badge tone="accent" size="sm">Verified</Badge></span>{/if}
                      </div>
                      <small class="mono lfv-path">
                        {it.rel_path} · {fmtBytes(it.bytes)}
                        {it.internal_title ? ` · Header: ${it.internal_title}` : ''}
                      </small>
                    {/if}
                  </div>
                  <div class="lfv-row-actions">
                    <OverflowMenu
                      variant="ghost"
                      size="xs"
                      label={`Options for ${fileNameOnly(it.rel_path)}`}
                      disabled={busy}
                      items={fileRowMenuItems(it, {
                        isDuplicate: true,
                        isKept,
                        onKeep: () => {
                          keepOverrides = { ...keepOverrides, [grp.id]: k };
                        },
                      })}
                    />
                  </div>
                </li>
                {#if moveTargetKey === k}
                  <LibrarySystemRow
                    relPath={it.rel_path}
                    bind:platform={movePlat}
                    bind:moveOnDisk
                    {busy}
                    on:apply={() => commitMovePlatform(it)}
                    on:folder={() => commitSystem(it, folderOf(it.rel_path), movePlat)}
                    on:auto={(e) => commitSystem(it, e.detail.path, null)}
                    on:cancel={() => (moveTargetKey = '')}
                  />
                {/if}
                {#if modTargetKey === k}
                  {@const baseCandidates = items.filter((x) => !x.parent_rel_path && x.rel_path !== it.rel_path)}
                  <li class="lfv-subrow">
                    <label>
                      <span>Original game</span>
                      <Select ariaLabel="Original parent game" bind:value={modParentRel}>
                        {#each baseCandidates.slice(0, 120) as cand (itemKey(cand))}
                          <option value={cand.rel_path}>{cand.title} ({cand.platform_id ?? 'other'})</option>
                        {/each}
                      </Select>
                    </label>
                    <label>
                      <span>Mod label (optional)</span>
                      <input type="text" placeholder="e.g. Translation, Randomizer, v1.2" bind:value={modLabelDraft} />
                    </label>
                    <Button variant="primary" size="xs" disabled={busy || !modParentRel} on:click={() => commitLinkMod(it)}>Link mod</Button>
                    <Button variant="ghost" size="xs" on:click={() => (modTargetKey = '')}>Cancel</Button>
                  </li>
                {/if}
              {/each}
            </ul>
          </section>
        {/each}
      </div>
    {/if}
  {:else if visibleItems.length === 0}
    <EmptyState
      icon={scope === 'unrecognized' ? 'check' : 'folder'}
      title={scope === 'unrecognized' ? 'No unrecognized files' : 'No matching files'}
      description={scope === 'unrecognized'
        ? 'Every indexed file in your library is mapped to a known platform.'
        : 'Drop new files above or adjust your search filter.'}
    />
  {:else if scope === 'folders'}
    <div class="lfv-folders">
      {#each folderBuckets as b (b.folder)}
        <section class="lfv-folder-card" aria-label={b.folder}>
          <header class="lfv-folder-head">
            <div class="lfv-folder-name">
              <Icon name="folder" size={16} />
              <strong class="mono">{b.folder}</strong>
            </div>
            <Badge tone="neutral" size="sm">{b.items.length} files · {fmtBytes(b.totalBytes)}</Badge>
          </header>
          <ul class="lfv-list">
            {#each b.items as it (itemKey(it))}
              {@const k = itemKey(it)}
              <li class="lfv-row">
                <div class="lfv-row-main">
                  {#if editingRelKey === k}
                    <div class="lfv-inline-edit">
                      <input
                        type="text"
                        aria-label="New filename"
                        bind:value={renameDraft}
                        on:keydown={(e) => {
                          if (e.key === 'Enter') void commitRename(it);
                          else if (e.key === 'Escape') editingRelKey = '';
                        }}
                      />
                      <Button variant="primary" size="xs" disabled={busy} on:click={() => commitRename(it)}>Save</Button>
                      <Button variant="ghost" size="xs" on:click={() => (editingRelKey = '')}>Cancel</Button>
                    </div>
                  {:else}
                    <strong>{fileNameOnly(it.rel_path)}</strong>
                    <div class="lfv-badges">
                      {#if it.platform_id || !it.system_file}
                        <Badge tone={it.platform_id ? 'accent' : 'warn'} size="sm">
                          {it.platform_id ? resolvePlatformMeta(it.platform_id).shortName : 'Unrecognized'}
                        </Badge>
                      {/if}
                      {#if it.system_file}<Badge tone="neutral" size="sm">BIOS</Badge>{/if}
                      {#if it.internal_id}<Badge tone="info" size="sm">{it.internal_id}</Badge>{/if}
                      {#if it.parent_rel_path}<Badge tone="neutral" size="sm">Mod of {fileNameOnly(it.parent_rel_path)}</Badge>{/if}
                      <small class="mono">{fmtBytes(it.bytes)}</small>
                    </div>
                  {/if}
                </div>
                <div class="lfv-row-actions">
                  <OverflowMenu
                    variant="ghost"
                    size="xs"
                    label={`Options for ${fileNameOnly(it.rel_path)}`}
                    disabled={busy}
                    items={fileRowMenuItems(it)}
                  />
                </div>
              </li>
              {#if moveTargetKey === k}
                <LibrarySystemRow
                  relPath={it.rel_path}
                  bind:platform={movePlat}
                  bind:moveOnDisk
                  {busy}
                  on:apply={() => commitMovePlatform(it)}
                  on:folder={() => commitSystem(it, folderOf(it.rel_path), movePlat)}
                  on:auto={(e) => commitSystem(it, e.detail.path, null)}
                  on:cancel={() => (moveTargetKey = '')}
                />
              {/if}
              {#if modTargetKey === k}
                {@const baseCandidates = items.filter((x) => !x.parent_rel_path && x.rel_path !== it.rel_path)}
                <li class="lfv-subrow">
                  <label>
                    <span>Original game</span>
                    <Select ariaLabel="Original parent game" bind:value={modParentRel}>
                      {#each baseCandidates.slice(0, 120) as cand (itemKey(cand))}
                        <option value={cand.rel_path}>{cand.title} ({cand.platform_id ?? 'other'})</option>
                      {/each}
                    </Select>
                  </label>
                  <label>
                    <span>Mod label (optional)</span>
                    <input type="text" placeholder="e.g. Translation, Randomizer, v1.2" bind:value={modLabelDraft} />
                  </label>
                  <Button variant="primary" size="xs" disabled={busy || !modParentRel} on:click={() => commitLinkMod(it)}>Link mod</Button>
                  <Button variant="ghost" size="xs" on:click={() => (modTargetKey = '')}>Cancel</Button>
                </li>
              {/if}
            {/each}
          </ul>
        </section>
      {/each}
    </div>
  {:else}
    <ul class="lfv-list lfv-list-card" aria-label="Library files">
      {#each visibleItems.slice(0, 150) as it (itemKey(it))}
        {@const k = itemKey(it)}
        <li class="lfv-row" data-testid="lfv-file-row">
          <div class="lfv-row-main">
            {#if editingRelKey === k}
              <div class="lfv-inline-edit">
                <input
                  type="text"
                  aria-label="New filename"
                  bind:value={renameDraft}
                  on:keydown={(e) => {
                    if (e.key === 'Enter') void commitRename(it);
                    else if (e.key === 'Escape') editingRelKey = '';
                  }}
                />
                <Button variant="primary" size="xs" disabled={busy} on:click={() => commitRename(it)}>Save</Button>
                <Button variant="ghost" size="xs" on:click={() => (editingRelKey = '')}>Cancel</Button>
              </div>
            {:else}
              <div class="lfv-title-line">
                <strong>{fileNameOnly(it.rel_path)}</strong>
                {#if it.platform_id || !it.system_file}
                  <Badge tone={it.platform_id ? 'accent' : 'warn'} size="sm">
                    {it.platform_id ? resolvePlatformMeta(it.platform_id).shortName : 'Unrecognized'}
                  </Badge>
                {/if}
                {#if it.system_file}<Badge tone="neutral" size="sm">BIOS</Badge>{/if}
                {#if it.internal_id}<Badge tone="info" size="sm">{it.internal_id}</Badge>{/if}
                {#if it.parent_rel_path}
                  <Badge tone="neutral" size="sm">Mod: {fileNameOnly(it.parent_rel_path)}</Badge>
                {/if}
              </div>
              <small class="mono lfv-path">
                {it.rel_path} · {fmtBytes(it.bytes)}
                {it.internal_title ? ` · Header: ${it.internal_title}` : ''}
                {it.canonical_title ? ` · DAT: ${it.canonical_title}` : ''}
              </small>
            {/if}
          </div>
          <div class="lfv-row-actions">
            <OverflowMenu
              variant="ghost"
              size="xs"
              label={`Options for ${fileNameOnly(it.rel_path)}`}
              disabled={busy}
              items={fileRowMenuItems(it)}
            />
          </div>
        </li>
        {#if moveTargetKey === k}
          <LibrarySystemRow
            relPath={it.rel_path}
            bind:platform={movePlat}
            bind:moveOnDisk
            {busy}
            on:apply={() => commitMovePlatform(it)}
            on:folder={() => commitSystem(it, folderOf(it.rel_path), movePlat)}
            on:auto={(e) => commitSystem(it, e.detail.path, null)}
            on:cancel={() => (moveTargetKey = '')}
          />
        {/if}
        {#if modTargetKey === k}
          {@const baseCandidates = items.filter((x) => !x.parent_rel_path && x.rel_path !== it.rel_path)}
          <li class="lfv-subrow">
            <label>
              <span>Original game</span>
              <Select ariaLabel="Original parent game" bind:value={modParentRel}>
                {#each baseCandidates.slice(0, 120) as cand (itemKey(cand))}
                  <option value={cand.rel_path}>{cand.title} ({cand.platform_id ?? 'other'})</option>
                {/each}
              </Select>
            </label>
            <label>
              <span>Mod label (optional)</span>
              <input type="text" placeholder="e.g. Translation, Randomizer, v1.2" bind:value={modLabelDraft} />
            </label>
            <Button variant="primary" size="xs" disabled={busy || !modParentRel} on:click={() => commitLinkMod(it)}>Link mod</Button>
            <Button variant="ghost" size="xs" on:click={() => (modTargetKey = '')}>Cancel</Button>
          </li>
        {/if}
      {/each}
    </ul>
  {/if}
</section>

{#if trashAllDupsOpen}
  <Modal
    eyebrow="DUPLICATE CLEANUP"
    title="Move extra duplicate copies to Trash?"
    size="sm"
    {busy}
    closeLabel="Cancel"
    on:close={() => (trashAllDupsOpen = false)}
  >
    <p class="lfv-reorg-note">
      This keeps the recommended primary copy of each group and moves <strong>{extraDuplicateItems.length}</strong> extra {extraDuplicateItems.length === 1 ? 'copy' : 'copies'} ({fmtBytes(filteredDuplicateBytes)}) to safe <code>.tau-trash</code> quarantine, where you can restore them anytime.
    </p>
    <svelte:fragment slot="footer">
      <Button variant="danger" size="md" disabled={busy || extraDuplicateItems.length === 0} on:click={trashExtraDuplicates}>
        {busy ? 'Moving…' : `Move ${extraDuplicateItems.length} to Trash`}
      </Button>
    </svelte:fragment>
  </Modal>
{/if}

{#if emptyTrashOpen}
  <Modal
    eyebrow="PERMANENT DELETE"
    title="Empty Trash quarantine?"
    size="sm"
    {busy}
    closeLabel="Cancel"
    on:close={() => (emptyTrashOpen = false)}
  >
    <p class="lfv-reorg-note">
      This permanently deletes all <strong>{scopedTrashItems.length}</strong> quarantined files ({fmtBytes(totalTrashBytes)}) from disk. This action cannot be undone.
    </p>
    <svelte:fragment slot="footer">
      <Button variant="danger" size="md" disabled={busy} on:click={emptyTrashNow}>
        {busy ? 'Emptying…' : 'Empty Trash forever'}
      </Button>
    </svelte:fragment>
  </Modal>
{/if}

{#if databaseCheckOpen}
  <LibraryDatabaseCheck sourceId={activeSourceId} {onChanged} onClose={() => (databaseCheckOpen = false)} />
{/if}

{#if modDetectOpen}
  <ModDetectModal
    open={modDetectOpen}
    sourceId={activeSourceId}
    platformId={platformScope}
    platformName={platformScope ? resolvePlatformMeta(platformScope).name : null}
    onClose={() => (modDetectOpen = false)}
    onApplied={async (count) => {
      await onChanged();
      onNotice(`Stacked ${count} detected ${count === 1 ? 'mod' : 'mods'}.`);
    }}
  />
{/if}

{#if reorgModalOpen}
  <Modal
    eyebrow="AUTOMATIC VAULT REORGANIZATION"
    title="Reorganize folders & filenames"
    ariaLabel="Reorganize folders preview"
    size="lg"
    on:close={() => (reorgModalOpen = false)}
  >
    <div class="lfv-reorg">
      <p class="lfv-reorg-note">
        Moves recognized ROMs into clean platform folders (<code>&lt;platform&gt;/</code> and <code>&lt;platform&gt;/mods/</code>), keeps unrecognized files untouched, and prunes empty directories.
      </p>
      <label class="lfv-chk">
        <input type="checkbox" bind:checked={reorgCanonical} on:change={refreshReorgPlan} />
        <span>Also rename files to matched canonical / DAT titles when known</span>
      </label>

      {#if reorgBusy && !reorgPlan}
        <p class="lfv-reorg-note">Building reorganization plan…</p>
      {:else if reorgPlan}
        <div class="lfv-reorg-stats">
          <Badge tone="accent">{reorgPlan.moves.length} file{reorgPlan.moves.length === 1 ? '' : 's'} to move</Badge>
          <Badge tone="neutral">{reorgPlan.skipped} already organized / skipped</Badge>
          <Badge tone="neutral">{reorgPlan.empty_dirs_to_prune} empty folders to prune</Badge>
        </div>
        {#if reorgPlan.moves.length === 0}
          <p class="lfv-reorg-note">Your library folders are already cleanly organized.</p>
        {:else}
          <ul class="lfv-reorg-list">
            {#each reorgPlan.moves.slice(0, 60) as m (m.old_rel_path)}
              <li>
                <div class="mono">{m.old_rel_path} → <strong>{m.new_rel_path}</strong></div>
                <small>{m.reason}</small>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}

      <div class="lfv-reorg-foot">
        <Button variant="ghost" size="sm" on:click={() => (reorgModalOpen = false)}>Cancel</Button>
        <Button variant="primary" size="sm" disabled={reorgBusy || !reorgPlan || reorgPlan.moves.length === 0} on:click={executeReorg}>
          {reorgBusy ? 'Reorganizing…' : `Apply ${reorgPlan?.moves.length ?? 0} moves`}
        </Button>
      </div>
    </div>
  </Modal>
{/if}

<style>
  .lfv { display: flex; flex-direction: column; gap: 14px; }
  .lfv.dragging .lfv-dropzone { border-color: var(--accent); background: var(--accent-soft-bg); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }

  .lfv-dropzone {
    display: flex; justify-content: space-between; align-items: center; gap: 14px; flex-wrap: wrap;
    padding: 14px 16px; border-radius: 12px; border: 1px dashed var(--border-strong); background: var(--bg-card);
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .lfv-drop-copy { display: flex; align-items: center; gap: 12px; flex: 1 1 280px; }
  .lfv-drop-copy strong { display: block; font-size: 13.5px; color: var(--text); }
  .lfv-drop-copy small { font-size: 12px; color: var(--text-muted); }
  .lfv-drop-copy :global(.lfv-drop-ic) { color: var(--accent); flex: none; }
  .lfv-drop-ctrls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }

  .lfv-bar { display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap; }
  .lfv-seg {
    display: inline-flex; height: var(--ctrl-h-sm); padding: 2px; gap: 2px;
    border-radius: var(--ctrl-radius); border: 1px solid var(--border-strong); background: var(--bg-input);
  }
  .lfv-seg-btn {
    height: calc(var(--ctrl-h-sm) - 6px); padding: 0 10px; border: 0; border-radius: 6px;
    background: transparent; color: var(--text-muted); font: inherit; font-size: 12px; font-weight: 500; cursor: pointer;
  }
  .lfv-seg-btn.active { background: var(--bg-hover); color: var(--accent); font-weight: 600; }
  .lfv-bar-right { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; flex: 1 1 240px; justify-content: flex-end; }
  .lfv-search { min-width: 210px; }

  .lfv-folders { display: flex; flex-direction: column; gap: 12px; }
  .lfv-folder-card {
    border: 1px solid var(--border); border-radius: 12px; background: var(--bg-card); overflow: visible;
  }
  .lfv-folder-head {
    display: flex; justify-content: space-between; align-items: center; gap: 10px;
    padding: 10px 14px; background: var(--bg-elevated); border-bottom: 1px solid var(--border);
    border-radius: 12px 12px 0 0;
  }
  .lfv-folder-name { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; color: var(--text); }

  .lfv-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .lfv-list-card { border: 1px solid var(--border); border-radius: 12px; background: var(--bg-card); overflow: visible; }
  .lfv-row {
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    padding: 10px 14px; border-bottom: 1px solid var(--border);
  }
  .lfv-row-kept { background: color-mix(in srgb, var(--accent-soft-bg) 55%, transparent); }
  .lfv-row:last-child { border-bottom: 0; }
  .lfv-row-main { flex: 1 1 300px; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .lfv-title-line, .lfv-badges { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .lfv-title-line strong { font-size: 13.5px; color: var(--text); overflow-wrap: anywhere; }
  .lfv-path { color: var(--text-muted); word-break: break-all; }
  .lfv-row-actions { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; }

  .lfv-inline-edit, .lfv-subrow {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
  }
  .lfv-subrow {
    padding: 9px 14px; background: var(--bg-elevated); border-bottom: 1px solid var(--border);
    font-size: 12px; color: var(--text-secondary);
  }
  .lfv-subrow label { display: inline-flex; align-items: center; gap: 6px; }
  .lfv-inline-edit input, .lfv-subrow input[type='text'] {
    padding: 5px 8px; border-radius: 7px; border: 1px solid var(--border-strong);
    background: var(--bg-input); color: var(--text); font: inherit; font-size: 12.5px;
  }
  .lfv-suggest { list-style: none; margin: 0 0 10px; padding: 0; display: grid; gap: 6px; }
  .lfv-suggest li {
    display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap;
    padding: 8px 12px; border-radius: 9px; border: 1px solid var(--border); background: var(--bg-elevated);
    font-size: 12.5px; color: var(--text-secondary);
  }
  .lfv-chk { display: inline-flex; align-items: center; gap: 6px; cursor: pointer; font-size: 12.5px; color: var(--text-secondary); }

  .lfv-reorg { display: flex; flex-direction: column; gap: 12px; }
  .lfv-reorg-note { margin: 0; font-size: 13px; color: var(--text-secondary); }
  .lfv-reorg-stats { display: flex; gap: 8px; flex-wrap: wrap; }
  .lfv-reorg-list {
    list-style: none; margin: 0; padding: 0; max-height: 280px; overflow: auto;
    border: 1px solid var(--border); border-radius: 9px; background: var(--bg-elevated);
  }
  .lfv-reorg-list li {
    padding: 8px 10px; border-bottom: 1px solid var(--border); display: grid; gap: 2px;
  }
  .lfv-reorg-list li:last-child { border-bottom: 0; }
  .lfv-reorg-list small { font-size: 11.5px; color: var(--text-muted); }
  .lfv-reorg-foot { display: flex; justify-content: flex-end; gap: 8px; padding-top: 6px; }
  .lfv-trash-head {
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    padding: 10px 14px; border: 1px solid var(--border); border-radius: 10px; background: var(--bg-elevated);
  }
  .lfv-trash-head strong { display: block; font-size: 13px; color: var(--text); }
  .lfv-trash-head small { font-size: 12px; color: var(--text-muted); }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>

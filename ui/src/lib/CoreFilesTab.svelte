<script lang="ts">
  // Files of one core: ROMs, BIOS, tapes, disks in the two asset folders, with List/Grid views,
  // category filtering, opt-in multiselect, click-to-inspect game details, and drag-and-drop.
  import { onDestroy } from 'svelte';
  import { open as pick } from '@tauri-apps/plugin-dialog';
  import AddFilesSheet from './AddFilesSheet.svelte';
  import GameArtworkPickerSheet from './GameArtworkPickerSheet.svelte';
  import LibraryPullModal from './LibraryPullModal.svelte';
  import CardToLibraryModal from './CardToLibraryModal.svelte';
  import { vaultCardMissingRoms } from './tau-api';
  import type { CardMissingRom } from './generated';
  import { cardBindingStore } from './systemStore';
  import { showToast } from './toastStore';
  import { Badge, Button, Icon, Input, OverflowMenu, Select, ViewToggle } from '@ui';
  import RemoveFilesSheet from './RemoveFilesSheet.svelte';
  import UserDirTransferSheet from './UserDirTransferSheet.svelte';
  import VirtualList from './VirtualList.svelte';
  import { defaultCapabilitiesFor, joinFolderRel } from './coreAdapter';
  import { KIND_LABEL, day, plural, size } from './coresFormat';
  import { onFileDrop, zoneAt } from './dropTarget';
  import {
    coreFilesViewMode,
    displayGameTitle,
    gameArtCacheKey,
    gameArtMap,
    gameEnrichStatusMap,
    gameMetaMap,
    lazyGameArt,
    requestGameGenres,
  } from './gameArtStore';
  import { platformCoverStyle, platformDefaultCoverUrl } from './platformCoverArt';
  import { fileIcon } from './iconFor';
  import type { AddDestination, CoreCapabilities, CoreDetail, CoreFiles, DeviceKind, FileEntry, FolderListing } from './types';

  export let card: string;
  export let device: DeviceKind = 'analogue_pocket';
  export let capabilities: CoreCapabilities = defaultCapabilitiesFor(device);
  export let detail: CoreDetail;
  export let files: CoreFiles;
  export let pinnedFolder: string | null = null;
  export let romExtensions: string[] = [];
  export let missingBitstreams: string[] = [];
  export let onPinFolder: (() => void) | null = null;
  export let onClearPin: (() => void) | null = null;
  /** Called after files were added so the page reloads the listing. */
  export let changed: () => void;
  export let selectedGameRel = '';
  export let onSelectGame: (item: FileEntry, folder: FolderListing) => void = () => {};

  let dragging = false;
  let hot = '';
  let sheet: { sources: string[]; destination: AddDestination; platform: string } | null = null;
  let removing: string[] | null = null;
  let userTransfer:
    | { mode: 'add'; sources: string[]; destFolder: string }
    | { mode: 'remove'; relPaths: string[] }
    | null = null;
  let selectMode = false;
  let picked: Record<string, string[]> = {};
  let artTarget: { platformId: string; platformName: string; romName: string } | null = null;
  let pullFolder: FolderListing | null = null;
  let missingByFolder: Record<string, CardMissingRom[]> = {};
  let dismissedMissingFolder: Record<string, string> = {};
  let missingCheckSeq: Record<string, number> = {};
  let syncToLibraryTarget: {
    platformId: string;
    platformName: string;
    missingRoms: CardMissingRom[];
  } | null = null;

  const joinCardRel = (folderRel: string, entryRel: string) =>
    folderRel ? `${folderRel.replace(/\/+$/, '')}/${entryRel.replace(/^\/+/, '')}` : entryRel;

  const missingFor = (folderRel: string, map: Record<string, CardMissingRom[]>) =>
    map[folderRel] ?? [];

  async function checkMissingInCardFolders(cardPath: string, folders: FolderListing[]) {
    if (!cardPath) {
      missingByFolder = {};
      return;
    }
    await Promise.all(
      folders.map(async (f) => {
        const key = f.folder.rel_path;
        const gameEntries = f.entries.filter(isGameEntry);
        if (!f.folder.platform || !gameEntries.length) {
          if (key in missingByFolder) {
            const next = { ...missingByFolder };
            delete next[key];
            missingByFolder = next;
          }
          return;
        }
        const seq = (missingCheckSeq[key] ?? 0) + 1;
        missingCheckSeq[key] = seq;
        try {
          const missing = await vaultCardMissingRoms(
            cardPath,
            f.folder.platform,
            gameEntries.map((e) => ({
              name: e.name,
              card_rel_path: joinCardRel(f.folder.rel_path, e.rel_path),
              folder_rel: f.folder.rel_path,
              bytes: e.bytes,
              kind: e.kind,
              modified: e.modified,
            })),
          );
          if (missingCheckSeq[key] !== seq) return;
          missingByFolder = { ...missingByFolder, [key]: missing };
        } catch {
          if (missingCheckSeq[key] !== seq) return;
          if (key in missingByFolder) {
            const next = { ...missingByFolder };
            delete next[key];
            missingByFolder = next;
          }
        }
      }),
    );
  }

  const isGameEntry = (item: FileEntry) =>
    item.kind === 'Rom' || item.kind === 'Disk' || item.kind === 'Tape';
  const togglePick = (z: string, rel: string) => {
    const cur = picked[z] ?? [];
    picked = {
      ...picked,
      [z]: cur.includes(rel) ? cur.filter((r) => r !== rel) : [...cur, rel],
    };
  };
  function toggleSelectMode() {
    selectMode = !selectMode;
    if (!selectMode) picked = {};
  }
  function selectAllInFolder(f: FolderListing, list: FileEntry[]) {
    const z = zoneId(f);
    const allRels = list.map((e) => e.rel_path);
    const cur = picked[z] ?? [];
    picked = {
      ...picked,
      [z]: cur.length === allRels.length ? [] : allRels,
    };
  }

  let query: Record<string, string> = {};
  let sortBy: Record<string, 'name' | 'size' | 'date'> = {};
  let catFilter: Record<string, string> = {};

  // Games only: a core's BIOS and configuration files are listed under Settings.
  $: games = files.folders.map((f) => {
    const entries = f.entries.filter((e) => !e.support);
    return f.truncated
      ? { ...f, entries }
      : {
          ...f,
          entries,
          total_files: entries.length,
          total_bytes: entries.reduce((n, e) => n + e.bytes, 0),
        };
  });
  $: assets = games.filter(
    (f) =>
      f.folder.role === 'AssetsShared' ||
      (f.folder.role === 'AssetsCore' && (f.entries.length || f.truncated)),
  );
  $: for (const f of assets) {
    const romNames = f.entries.filter(isGameEntry).map((e) => e.name);
    if (romNames.length) void requestGameGenres(f.folder.platform, romNames);
  }
  $: void checkMissingInCardFolders(card, assets);

  const zoneId = (f: FolderListing) => `${f.folder.role}:${f.folder.platform}`;
  const dest = (f: FolderListing): AddDestination =>
    f.folder.role === 'AssetsShared' ? 'Shared' : 'CoreOnly';
  const platformName = (id: string) => detail.platforms.find((p) => p.id === id)?.name ?? id;

  function genreOf(
    platformId: string,
    item: FileEntry,
    metaMap: Record<string, { genre: string | null }>,
  ): string | null {
    if (!isGameEntry(item)) return null;
    return metaMap[gameArtCacheKey(platformId, item.name)]?.genre ?? null;
  }

  function folderGenres(
    f: FolderListing,
    metaMap: Record<string, { genre: string | null }>,
  ): { name: string; count: number }[] {
    const counts = new Map<string, number>();
    let missing = 0;
    for (const item of f.entries) {
      if (!isGameEntry(item)) continue;
      const g = genreOf(f.folder.platform, item, metaMap);
      if (g) counts.set(g, (counts.get(g) ?? 0) + 1);
      else missing++;
    }
    if (!counts.size) return [];
    const list = [...counts.entries()]
      .sort((a, b) => a[0].localeCompare(b[0]))
      .map(([name, count]) => ({ name, count }));
    if (missing > 0) list.push({ name: '__other__', count: missing });
    return list;
  }

  function entries(
    f: FolderListing,
    q0: string | undefined,
    cat0: string | undefined,
    by: 'name' | 'size' | 'date' | undefined,
    metaMap: Record<string, { genre: string | null }>,
  ): FileEntry[] {
    const q = (q0 ?? '').trim().toLowerCase();
    const cat = cat0 ?? '';
    const list = f.entries.filter((e) => {
      if (cat) {
        const g = genreOf(f.folder.platform, e, metaMap);
        if (cat === '__other__' ? g !== null : g !== cat) return false;
      }
      if (!q) return true;
      const g = genreOf(f.folder.platform, e, metaMap) ?? '';
      return `${e.rel_path} ${e.slot ?? ''} ${KIND_LABEL[e.kind]} ${g}`
        .toLowerCase()
        .includes(q);
    });
    return by === 'size'
      ? [...list].sort((a, b) => b.bytes - a.bytes)
      : by === 'date'
        ? [...list].sort((a, b) => b.modified - a.modified)
        : list;
  }

  function begin(paths: string[], zone: string) {
    const f =
      assets.find((a) => zoneId(a) === zone) ??
      assets.find((a) => a.folder.role === 'AssetsShared') ??
      assets[0];
    if (!f || !paths.length) return;
    sheet = { sources: paths, destination: dest(f), platform: f.folder.platform };
  }

  const off = onFileDrop((e) => {
    if (sheet || capabilities.rom_transfer_mode !== 'fixed_platform_dir') return;
    if (e.type === 'leave') {
      dragging = false;
      hot = '';
      return;
    }
    dragging = true;
    hot = zoneAt(e.x, e.y);
    if (e.type === 'drop') {
      dragging = false;
      const zone = hot;
      hot = '';
      begin(e.paths, zone);
    }
  });
  onDestroy(off);

  async function choose(f: FolderListing, folder: boolean) {
    const useUserDir = capabilities.rom_transfer_mode === 'user_chosen_dir';
    const r = await pick({
      multiple: !folder,
      directory: folder,
      title: folder ? 'Add a folder' : 'Add files',
      filters: !folder && useUserDir && romExtensions.length ? [{ name: 'Compatible ROMs', extensions: romExtensions }] : undefined,
    });
    const paths = r == null ? [] : Array.isArray(r) ? r : [r as string];
    if (!paths.length) return;
    if (useUserDir) {
      userTransfer = {
        mode: 'add',
        sources: paths,
        destFolder: pinnedFolder || f.folder.rel_path || detail.shortname || 'ROMs',
      };
      return;
    }
    begin(paths, zoneId(f));
  }

  /** The missing-file strip opens the picker aimed at the folder a file must be in. */
  export async function chooseFor(folderRel: string) {
    const f = assets.find((a) => a.folder.rel_path === folderRel) ?? assets[0];
    if (f) await choose(f, false);
  }
</script>

<div class="cf" class:dragging>
  {#if files.missing.length || missingBitstreams.length}
    <section class="cf-need" aria-labelledby="cf-need-t">
      <h3 id="cf-need-t">Needs attention</h3>
      <ul>
        {#each missingBitstreams as bs}
          <li>
            <span>
              <strong>{bs}</strong>
              <span class="cf-sub">Missing bitstream in <code>/cores/{detail.id}/</code>.</span>
            </span>
          </li>
        {/each}
        {#each files.missing as m}
          <li>
            <span>
              <strong>{m.filename}</strong>
              <span class="cf-sub">
                ({m.slot}{m.size_exact ? `, exactly ${size(m.size_exact)}` : ''}) is missing. Put it in <code>{m.folder_rel}</code>.
              </span>
            </span>
            {#if capabilities.rom_transfer_mode === 'fixed_platform_dir'}
              <Button variant="secondary" size="sm" on:click={() => chooseFor(m.folder_rel)}>
                Add {m.filename}…
              </Button>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  {#each assets as f (zoneId(f))}
    {@const zid = zoneId(f)}
    {@const genres = folderGenres(f, $gameMetaMap)}
    {@const list = entries(f, query[zid], catFilter[zid], sortBy[zid], $gameMetaMap)}
    {@const zonePicked = picked[zid] ?? []}
    {@const menuItems = [
      ...(f.entries.length
        ? [
            {
              id: 'select',
              label: selectMode ? 'Exit selection' : 'Select files',
              active: selectMode,
              onSelect: toggleSelectMode,
            },
          ]
        : []),
      ...(capabilities.rom_transfer_mode === 'fixed_platform_dir'
        ? [
            {
              id: 'add-folder',
              label: 'Add folder…',
              onSelect: () => choose(f, true),
            },
          ]
        : []),
      ...(capabilities.rom_transfer_mode === 'user_chosen_dir' && onPinFolder
        ? [
            {
              id: 'pin-folder',
              label: 'Pin folder…',
              onSelect: onPinFolder,
            },
            ...(pinnedFolder && onClearPin
              ? [
                  {
                    id: 'clear-pin',
                    label: 'Clear pinned folder',
                    onSelect: onClearPin,
                  },
                ]
              : []),
          ]
        : []),
    ]}
    <section class="cf-folder" class:hot={hot === zid} data-drop-zone={zid} aria-label={f.folder.label}>
      <header class="cf-head">
        <h3>{f.folder.label}</h3>
        <span class="cf-meta">
          {plural(f.total_files, 'file')}{f.total_bytes ? ` · ${size(f.total_bytes)}` : ''}{f.exists ? '' : ' · not created yet'}
        </span>
        {#if f.folder.rel_path}<code class="cf-path-pill">{f.folder.rel_path}</code>{/if}
      </header>

      <div class="cf-tools">
        {#if f.entries.length}
          <label class="cf-search">
            <span class="sr">Search {f.folder.label}</span>
            <Input type="search" placeholder="Search these files" bind:value={query[zid]} />
          </label>
          {#if genres.length}
            <label class="cf-select">
              <span class="sr">Filter by category</span>
              <Select
                ariaLabel="Filter by category"
                value={catFilter[zid] ?? ''}
                on:change={(e) => (catFilter = { ...catFilter, [zid]: e.currentTarget.value })}
              >
                <option value="">All categories</option>
                {#each genres as g (g.name)}
                  <option value={g.name}>
                    {g.name === '__other__' ? 'Other' : g.name} ({g.count})
                  </option>
                {/each}
              </Select>
            </label>
          {/if}
          <label class="cf-select">
            <span class="sr">Sort</span>
            <Select
              ariaLabel="Sort"
              value={sortBy[zid] ?? 'name'}
              on:change={(e) =>
                (sortBy = {
                  ...sortBy,
                  [zid]: e.currentTarget.value as 'name' | 'size' | 'date',
                })}
            >
              <option value="name">Name</option>
              <option value="size">Largest</option>
              <option value="date">Newest</option>
            </Select>
          </label>
          <ViewToggle value={$coreFilesViewMode} onChange={(v) => coreFilesViewMode.set(v)} />
        {/if}
        <span class="cf-actions">
          {#if card && f.folder.platform && missingFor(f.folder.rel_path, missingByFolder).length}
            <Button
              variant="ghost"
              size="sm"
              data-testid="cf-sync-to-library-btn"
              on:click={() =>
                (syncToLibraryTarget = {
                  platformId: f.folder.platform,
                  platformName: f.folder.label || f.folder.platform,
                  missingRoms: missingFor(f.folder.rel_path, missingByFolder),
                })}
            >
              Sync to Library…
            </Button>
          {/if}
          {#if card && f.folder.platform}
            <Button variant="ghost" size="sm" data-testid="cf-pull-library-btn" on:click={() => (pullFolder = f)}>
              Pull from Library…
            </Button>
          {/if}
          <Button variant="secondary" size="sm" on:click={() => choose(f, false)}>
            Add files…
          </Button>
          {#if menuItems.length}
            <OverflowMenu label={`More options for ${f.folder.label}`} items={menuItems} />
          {/if}
        </span>
      </div>

      {#if card && f.folder.platform && missingFor(f.folder.rel_path, missingByFolder).length && dismissedMissingFolder[f.folder.rel_path] !== `${card}:${missingFor(f.folder.rel_path, missingByFolder).length}`}
        {@const missingList = missingFor(f.folder.rel_path, missingByFolder)}
        <div class="cf-pull-banner" role="region" aria-label={`ROMs in ${f.folder.label} not in library`} data-testid="cf-card-only-banner">
          <div class="cf-pull-copy">
            <strong>
              {missingList.length} {missingList.length === 1 ? 'ROM' : 'ROMs'} on this card {missingList.length === 1 ? 'is' : 'are'} not in your library.
            </strong>
            <span>Review and select files to copy safely into Tau Omega.</span>
          </div>
          <div class="cf-pull-actions">
            <Button
              variant="primary"
              size="sm"
              on:click={() =>
                (syncToLibraryTarget = {
                  platformId: f.folder.platform,
                  platformName: f.folder.label || f.folder.platform,
                  missingRoms: missingList,
                })}
            >
              Review &amp; sync to library…
            </Button>
            <Button
              variant="ghost"
              size="sm"
              on:click={() =>
                (dismissedMissingFolder = {
                  ...dismissedMissingFolder,
                  [f.folder.rel_path]: `${card}:${missingList.length}`,
                })}
            >
              Dismiss
            </Button>
          </div>
        </div>
      {/if}

      {#if f.entries.length}

        {#if selectMode}
          <div class="cf-selbar" role="region" aria-label="Selection actions">
            <span>{zonePicked.length} selected</span>
            <div class="cf-sel-btns">
              {#if list.length}
                <Button variant="ghost" size="sm" on:click={() => selectAllInFolder(f, list)}>
                  {zonePicked.length === list.length ? 'Clear selection' : `Select all (${list.length})`}
                </Button>
              {/if}
              {#if zonePicked.length}
                <Button
                  variant="danger"
                  size="sm"
                  on:click={() => {
                    const rels = zonePicked.map((r) => joinFolderRel(f.folder.rel_path, r));
                    if (capabilities.rom_transfer_mode === 'user_chosen_dir') {
                      userTransfer = { mode: 'remove', relPaths: rels };
                    } else {
                      removing = rels;
                    }
                  }}
                >
                  Remove {zonePicked.length} selected…
                </Button>
              {/if}
              <Button variant="secondary" size="sm" on:click={toggleSelectMode}>
                Cancel
              </Button>
            </div>
          </div>
        {/if}

        {#if list.length}
          {#if $coreFilesViewMode === 'grid'}
            <div class="cf-grid" style={platformCoverStyle(f.folder.platform)} role="list" aria-label={f.folder.label}>
              {#each list as item (item.rel_path)}
                {@const artPlat = isGameEntry(item) ? f.folder.platform : ''}
                {@const artKey = artPlat ? gameArtCacheKey(artPlat, item.name) : ''}
                {@const art = artPlat ? $gameArtMap[artKey] : null}
                {@const enrichStatus = artPlat ? $gameEnrichStatusMap[artKey] : undefined}
                {@const g = genreOf(f.folder.platform, item, $gameMetaMap)}
                {@const fullRel = joinFolderRel(f.folder.rel_path, item.rel_path)}
                {@const isSelected = selectMode && zonePicked.includes(item.rel_path)}
                <article
                  class="cf-card"
                  class:selected={isSelected}
                  class:active-game={!selectMode && selectedGameRel === fullRel}
                  role="listitem"
                  use:lazyGameArt={{ platformId: artPlat, romName: item.name }}
                >
                  <div class="cf-cover">
                    <button
                      type="button"
                      class="cf-cover-hit"
                      aria-label={selectMode ? `Select ${item.rel_path}` : `Open details for ${item.name}`}
                      aria-pressed={selectMode ? isSelected : undefined}
                      on:click={() => (selectMode ? togglePick(zid, item.rel_path) : onSelectGame(item, f))}
                    >
                      {#if art?.data_url}
                        <img src={art.data_url} alt={displayGameTitle(item.name)} loading="lazy" />
                      {:else if artPlat}
                        <img
                          src={platformDefaultCoverUrl(artPlat)}
                          alt={displayGameTitle(item.name)}
                          loading="lazy"
                          class="is-default-cover"
                        />
                      {:else}
                        <span class="cf-cover-fallback" aria-hidden="true">
                          <Icon name={fileIcon(item.name, item.group, item.kind)} size={32} />
                        </span>
                      {/if}
                    </button>
                    {#if artPlat && (enrichStatus === 'queued' || enrichStatus === 'fetching')}
                      <span
                        class="cf-sync-badge"
                        class:is-fetching={enrichStatus === 'fetching'}
                        title={enrichStatus === 'fetching' ? 'Updating cover & metadata…' : 'Waiting for cover & metadata update'}
                        aria-label={enrichStatus === 'fetching' ? 'Updating cover and metadata' : 'Waiting for cover and metadata'}
                      >
                        <span class="cf-sync-glyph" aria-hidden="true"></span>
                      </span>
                    {/if}
                    {#if isGameEntry(item)}
                      <button
                        type="button"
                        class="cf-card-art"
                        aria-label={`Change artwork for ${item.name}`}
                        title="Change artwork"
                        on:click|stopPropagation={() =>
                          (artTarget = {
                            platformId: f.folder.platform,
                            platformName: platformName(f.folder.platform),
                            romName: item.name,
                          })}
                      >
                        Art
                      </button>
                    {/if}
                  </div>
                  <button
                    type="button"
                    class="cf-card-meta"
                    on:click={() => (selectMode ? togglePick(zid, item.rel_path) : onSelectGame(item, f))}
                  >
                    <strong title={item.rel_path}>{displayGameTitle(item.name)}</strong>
                    <small>{size(item.bytes)}{g ? ` · ${g}` : ''}</small>
                  </button>
                </article>
              {/each}
            </div>
          {:else}
            <div class="cf-list" style={`height:${Math.min(list.length, 800) * 40}px`}>
              <VirtualList items={list} rowHeight={40} key={(e) => e.rel_path} label={f.folder.label} let:item>
                {@const artPlat = isGameEntry(item) ? f.folder.platform : ''}
                {@const artKey = artPlat ? gameArtCacheKey(artPlat, item.name) : ''}
                {@const art = artPlat ? $gameArtMap[artKey] : null}
                {@const enrichStatus = artPlat ? $gameEnrichStatusMap[artKey] : undefined}
                {@const g = genreOf(f.folder.platform, item, $gameMetaMap)}
                {@const fullRel = joinFolderRel(f.folder.rel_path, item.rel_path)}
                {@const isSelected = selectMode && zonePicked.includes(item.rel_path)}
                <div
                  class="cf-row"
                  class:selected={isSelected}
                  class:active-game={!selectMode && selectedGameRel === fullRel}
                  role="listitem"
                  use:lazyGameArt={{ platformId: artPlat, romName: item.name }}
                >
                  {#if selectMode}
                    <input
                      type="checkbox"
                      class="cf-pick"
                      aria-label={`Select ${item.rel_path}`}
                      checked={isSelected}
                      on:change={() => togglePick(zid, item.rel_path)}
                    />
                  {/if}
                  <button
                    type="button"
                    class="cf-row-main"
                    on:click={() => (selectMode ? togglePick(zid, item.rel_path) : onSelectGame(item, f))}
                  >
                    <span class="cf-fi" aria-hidden="true">
                      {#if art?.data_url}
                        <img class="cf-thumb" src={art.data_url} alt="" loading="lazy" />
                      {:else if artPlat}
                        <img class="cf-thumb" src={platformDefaultCoverUrl(artPlat)} alt="" loading="lazy" />
                      {:else}
                        <Icon name={fileIcon(item.name, item.group, item.kind)} size={17} />
                      {/if}
                      {#if artPlat && (enrichStatus === 'queued' || enrichStatus === 'fetching')}
                        <span class="cf-thumb-sync" class:is-fetching={enrichStatus === 'fetching'}></span>
                      {/if}
                    </span>
                    <span class="cf-name" title={item.purpose ? `${item.rel_path}: ${item.purpose}` : item.rel_path}>
                      {item.rel_path}
                    </span>
                  </button>
                  {#if isGameEntry(item)}
                    <button
                      type="button"
                      class="cf-art-btn"
                      aria-label={`Change artwork for ${item.name}`}
                      title="Change artwork"
                      on:click|stopPropagation={() =>
                        (artTarget = {
                          platformId: f.folder.platform,
                          platformName: platformName(f.folder.platform),
                          romName: item.name,
                        })}
                    >
                      Art
                    </button>
                  {/if}
                  {#if g}<Badge tone="neutral" className="cf-genre">{g}</Badge>{/if}
                  <Badge tone={item.kind === 'Rom' || item.kind === 'Bios' ? 'accent' : 'neutral'}>
                    {KIND_LABEL[item.kind]}
                  </Badge>
                  <span class="cf-size">{size(item.bytes)}</span>
                  <span class="cf-date">{day(item.modified)}</span>
                </div>
              </VirtualList>
            </div>
          {/if}
          {#if f.truncated}
            <p class="cf-sub">Showing the first {f.entries.length} of {f.total_files} files. Search to narrow them.</p>
          {/if}
        {:else}
          <p class="cf-empty">Nothing matches the current search or category filter.</p>
        {/if}
      {:else}
        <div class="cf-drop">
          <p>
            {#if capabilities.rom_transfer_mode === 'user_chosen_dir'}
              <strong>No files found.</strong>
              {romExtensions.length
                ? `No files matching ${romExtensions.map((e) => `.${e}`).join(', ')} were found${pinnedFolder ? ` under /${pinnedFolder}` : ' on this card'}.`
                : 'Use Add files… or Pin folder… from the options menu.'}
            {:else}
              <strong>{f.folder.role === 'AssetsShared' ? 'No files yet.' : 'Nothing only for this core.'}</strong>
              Drop ROMs, disks or tapes here{f.folder.role === 'AssetsShared' ? ` and every ${platformName(f.folder.platform)} core can use them` : ' and only this core will see them'}.
            {/if}
          </p>
        </div>
      {/if}
      {#if dragging}<div class="cf-hint" aria-hidden="true">Drop to add to {f.folder.rel_path}</div>{/if}
    </section>
  {/each}

  {#if capabilities.rom_transfer_mode === 'fixed_platform_dir' && assets.some((f) => f.folder.role === 'AssetsShared' && f.entries.length)}
    <p class="cf-sub">Tip: drop files anywhere on this page to add them to the shared folder.</p>
  {/if}
</div>

{#if userTransfer}
  <UserDirTransferSheet
    {card}
    coreId={detail.id}
    coreName={detail.shortname}
    mode={userTransfer.mode}
    sources={userTransfer.mode === 'add' ? userTransfer.sources : []}
    destFolder={userTransfer.mode === 'add' ? userTransfer.destFolder : 'ROMs'}
    relPaths={userTransfer.mode === 'remove' ? userTransfer.relPaths : []}
    on:close={() => (userTransfer = null)}
    on:done={() => {
      userTransfer = null;
      picked = {};
      selectMode = false;
      changed();
    }}
  />
{/if}

{#if removing}
  <RemoveFilesSheet
    {card}
    coreId={detail.id}
    coreName={detail.shortname}
    files={removing}
    on:close={() => (removing = null)}
    on:done={() => {
      picked = {};
      selectMode = false;
      changed();
    }}
  />
{/if}

{#if sheet}
  <AddFilesSheet
    {card}
    coreId={detail.id}
    platform={sheet.platform}
    platformName={platformName(sheet.platform)}
    coreName={detail.shortname}
    sources={sheet.sources}
    destination={sheet.destination}
    on:close={() => (sheet = null)}
    on:done={changed}
  />
{/if}

{#if artTarget}
  <GameArtworkPickerSheet
    platformId={artTarget.platformId}
    platformName={artTarget.platformName}
    romName={artTarget.romName}
    current={$gameArtMap[gameArtCacheKey(artTarget.platformId, artTarget.romName)] ?? null}
    close={() => (artTarget = null)}
  />
{/if}

{#if pullFolder && card}
  <LibraryPullModal
    {card}
    cardLabel={$cardBindingStore?.card_label ?? (card.split(/[/\\]/).filter(Boolean).pop() || card)}
    hardwareId={$cardBindingStore?.hardware_id ?? (device === 'game_bub' ? 'game_bub' : 'analogue_pocket')}
    platformId={pullFolder.folder.platform}
    destFolderRel={pullFolder.folder.rel_path}
    existingFilenames={pullFolder.entries.map((e) => e.name)}
    gameGroup={null}
    onClose={() => (pullFolder = null)}
    onPulled={(msg) => {
      showToast(msg, 'success');
      changed();
    }}
  />
{/if}

{#if syncToLibraryTarget && card}
  <CardToLibraryModal
    mode="core"
    {card}
    platformId={syncToLibraryTarget.platformId}
    platformName={syncToLibraryTarget.platformName}
    missingRoms={syncToLibraryTarget.missingRoms}
    onClose={() => (syncToLibraryTarget = null)}
    onSynced={() => {
      syncToLibraryTarget = null;
      void checkMissingInCardFolders(card, assets);
      changed();
    }}
  />
{/if}

<style>
  .cf{display:grid;gap:16px;position:relative}
  .cf-need{border:1px solid var(--warn-border);background:var(--warn-bg);border-radius:11px;padding:12px 14px}.cf-need h3{margin:0 0 6px;font-size:13px;color:var(--warn-text)}
  .cf-need ul{list-style:none;margin:0;padding:0;display:grid;gap:6px}.cf-need li{display:flex;justify-content:space-between;gap:12px;align-items:center;font-size:12.5px;color:var(--warn-text)}
  .cf-folder{position:relative;background:transparent;border:0;border-radius:0;padding:0}
  .cf-folder + .cf-folder{padding-top:20px;border-top:1px solid var(--border-subtle)}
  .cf-folder.hot{outline:2px dashed var(--accent);outline-offset:8px;border-radius:12px}
  .cf-head{display:flex;align-items:baseline;gap:10px;flex-wrap:wrap;margin:0 0 12px}.cf-head h3{margin:0;font-size:15px}
  .cf-meta{font-size:12.5px;color:var(--text-muted)}
  .cf-path-pill{font-size:11.5px;color:var(--text-secondary);background:var(--bg-input);border-radius:6px;padding:2px 7px}
  .cf-sub{font-size:12px;color:var(--text-muted);margin:6px 0}
  .cf-tools{display:flex;gap:8px;margin:0 0 14px;align-items:center;flex-wrap:nowrap}
  .cf-search{display:flex;flex:1 1 260px;max-width:380px;min-width:140px}
  .cf-select{display:inline-flex;flex:none}
  .cf-actions{display:inline-flex;align-items:center;gap:8px;flex:none;margin-left:auto}
  .cf-selbar{display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap;margin:0 0 8px;padding:8px 12px;border-radius:9px;background:var(--bg-app);border:1px solid var(--border);font-size:12.5px;color:var(--text)}
  .cf-sel-btns{display:flex;gap:6px;align-items:center}
  .cf-list{display:flex;flex-direction:column;border:1px solid var(--border-subtle);border-radius:10px;overflow:hidden;background:var(--bg-card)}
  .cf-row{height:40px;box-sizing:border-box;display:flex;align-items:center;gap:8px;padding:0 12px;border-bottom:1px solid var(--bg-hover);font-size:12.5px}
  .cf-row.selected,.cf-row.active-game{background:var(--accent-soft-bg)}
  .cf-row-main{flex:1;min-width:0;display:flex;align-items:center;gap:8px;background:transparent;padding:0;text-align:left;color:inherit;font:inherit;cursor:pointer}
  .cf-row-main:hover .cf-name{color:var(--accent)}
  .cf-pick{flex:none;accent-color:var(--accent);width:15px;height:15px}
  .cf-fi{position:relative;flex:none;display:inline-grid;place-items:center;width:28px;height:28px;border-radius:6px;background:var(--bg-card);color:var(--accent);overflow:hidden}
  .cf-thumb{width:100%;height:100%;object-fit:cover;display:block}
  .cf-thumb-sync{position:absolute;top:2px;right:2px;width:6px;height:6px;border-radius:999px;background:rgba(255,255,255,0.62);box-shadow:0 0 0 1.5px rgba(15,17,22,0.85);animation:cf-dot-pulse 2.2s ease-in-out infinite}
  .cf-thumb-sync.is-fetching{background:var(--accent)}
  .cf-name{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--text)}.cf-size{width:70px;text-align:right;color:var(--text-secondary);flex:none}.cf-date{width:78px;text-align:right;color:var(--text-muted);font-size:11.5px;flex:none}
  :global(.cf-genre){font-size:11px}
  .cf-art-btn{flex:none;padding:2px 8px;font-size:11px;background:var(--bg-card);color:var(--text-secondary);border:1px solid var(--border-strong);border-radius:6px;opacity:0;transition:opacity .12s ease}
  .cf-row:hover .cf-art-btn,.cf-art-btn:focus-visible{opacity:1;color:var(--accent);border-color:var(--accent)}
  .cf-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(var(--card-min-w,156px),1fr));gap:14px}
  .cf-card{background:var(--bg-card);border:1px solid var(--border-subtle);border-radius:10px;overflow:hidden;display:flex;flex-direction:column;transition:border-color .14s ease}
  .cf-card:hover{border-color:var(--border-strong)}
  .cf-card.selected{border-color:var(--accent);background:var(--accent-soft-bg);box-shadow:0 0 0 1px var(--accent)}
  .cf-card.active-game{border-color:var(--accent);background:var(--accent-soft-bg)}
  .cf-cover{position:relative;width:100%;aspect-ratio:var(--cover-aspect,1/1);background:var(--bg-sidebar);overflow:hidden}
  .cf-cover-hit{width:100%;height:100%;padding:0;background:transparent;display:grid;place-items:center;cursor:pointer}
  .cf-cover img{width:100%;height:100%;object-fit:cover;display:block}
  .cf-cover img.is-default-cover{opacity:0.94}
  .cf-sync-badge{position:absolute;top:8px;left:8px;width:18px;height:18px;border-radius:999px;background:rgba(15,17,22,0.72);border:1px solid rgba(255,255,255,0.14);display:inline-grid;place-items:center;pointer-events:none;z-index:2;backdrop-filter:blur(4px)}
  .cf-sync-glyph{width:6px;height:6px;border-radius:999px;background:rgba(255,255,255,0.56);animation:cf-dot-pulse 2.2s ease-in-out infinite}
  .cf-sync-badge.is-fetching .cf-sync-glyph{width:10px;height:10px;background:transparent;border:1.5px solid rgba(255,255,255,0.22);border-top-color:var(--accent);animation:cf-ring-spin 0.85s linear infinite}
  @keyframes cf-dot-pulse{0%,100%{opacity:0.45}50%{opacity:0.95}}
  @keyframes cf-ring-spin{to{transform:rotate(360deg)}}
  @media(prefers-reduced-motion:reduce){.cf-sync-glyph,.cf-sync-badge.is-fetching .cf-sync-glyph,.cf-thumb-sync{animation:none}}
  .cf-cover-fallback{color:var(--text-faint)}
  .cf-card-art{position:absolute;top:8px;right:8px;padding:2px 8px;font-size:11px;background:color-mix(in srgb,var(--bg-surface) 92%,transparent);color:var(--text-strong);border:1px solid var(--border-strong);border-radius:6px;opacity:0;transition:opacity .12s ease;z-index:2}
  .cf-card:hover .cf-card-art,.cf-card:focus-within .cf-card-art{opacity:1}
  .cf-card-art:hover{border-color:var(--accent);color:var(--accent)}
  .cf-card-meta{display:grid;gap:2px;min-width:0;padding:10px 11px 11px;background:transparent;text-align:left;font:inherit;cursor:pointer}
  .cf-card-meta strong{font-size:12.5px;color:var(--text);display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;line-height:1.3}
  .cf-card-meta small{font-size:11px;color:var(--text-muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .cf-drop{border:1.5px dashed var(--border-strong);border-radius:10px;padding:22px 16px;text-align:center;color:var(--text-secondary);font-size:13px}.cf-drop p{margin:0}
  .cf-empty{font-size:12.5px;color:var(--text-secondary)}
  .cf-hint{position:absolute;inset:0;display:grid;place-items:center;background:color-mix(in srgb,var(--bg-surface) 88%,transparent);border-radius:12px;font-size:14px;font-weight:700;color:var(--accent);pointer-events:none}
  .cf-folder.hot .cf-hint{background:color-mix(in srgb,var(--accent-soft-bg) 92%,transparent)}
  .sr{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}
  code{font-size:11.5px;background:var(--bg-input);border-radius:5px;padding:1px 5px}
  @media(max-width:760px){.cf-tools{flex-wrap:wrap}}
  @media(max-width:720px){.cf-date{display:none}}
  .cf-pull-banner{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:10px 14px;margin:0 0 12px;padding:10px 13px;border:1px solid color-mix(in srgb,var(--accent) 42%,var(--border));border-radius:10px;background:var(--accent-soft-bg)}
  .cf-pull-copy{display:flex;flex-direction:column;gap:2px;font-size:12.5px;min-width:0}.cf-pull-copy strong{color:var(--text)}.cf-pull-copy span{color:var(--text-muted)}
  .cf-pull-actions{display:flex;flex-wrap:wrap;align-items:center;gap:6px;flex:none}
</style>

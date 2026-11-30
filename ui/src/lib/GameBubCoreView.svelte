<script lang="ts">
  // Dedicated core view for Game Bub cards (`/cores/<id>/core.json`, `files.json`, `settings.json`).
  // Supports extension-filtered ROM scanning, stem-matched companion saves/save states,
  // optional per-core pinned folder, reviewed Add/Remove, and Plex-style banner artwork.
  import { open } from '@tauri-apps/plugin-dialog';
  import ArtworkPickerSheet from './ArtworkPickerSheet.svelte';
  import GameArtworkPickerSheet from './GameArtworkPickerSheet.svelte';
  import GameView from './GameView.svelte';
  import { gameGroupKeyFor, groupGameEntries, type GameSaveItem } from './gameVariants';
  import { errorMessage } from './backend';
  import { day, plural, size } from './coresFormat';
  import { coresSelection, refreshCores } from './coresStore';
  import {
    coreFilesViewMode,
    displayGameTitle,
    gameArtCacheKey,
    gameArtMap,
    gameMetaMap,
    lazyGameArt,
    requestGameGenres,
  } from './gameArtStore';
  import Icon from './Icon.svelte';
  import { platformFallbackArt } from './platformArt';
  import { showToast } from './toastStore';
  import {
    artworkReadOverride,
    gamebubCoreFiles,
    gamebubExecuteAddFiles,
    gamebubExecuteDeleteFiles,
    gamebubExecuteRemove,
    gamebubInspectCard,
    gamebubPlanAddFiles,
    gamebubPlanDeleteFiles,
    gamebubPlanRemove,
    gamebubSetRomFolder,
    systemCoreProfile,
  } from './tau-api';
  import type {
    GameBubAddPlan,
    GameBubCoreFilesView,
    GameBubDeletePlan,
    GameBubInstalledCore,
    GameBubRemovePlan,
    GameBubRomEntry,
  } from './types';

  export let card = '';
  export let coreId = '';
  export let reloadCard: () => void = () => {};

  let tab: 'files' | 'saves' | 'settings' | 'core' = 'files';
  let info: GameBubInstalledCore | null = null;
  let filesView: GameBubCoreFilesView | null = null;
  let loading = true;
  let error = '';
  let loadedFor = '';
  let overrideBanner: string | null = null;
  let inferredPlatform = '';
  let showArtPicker = false;
  let gameArtTarget: { platformId: string; platformName: string; romName: string } | null = null;

  // ROM search, category filter, multiselect, details sidebar, and reviewed add/remove state
  let romQuery = '';
  let romCategory = '';
  let selectMode = false;
  let selectedRoms: string[] = [];
  let activeGameKey = '';
  let activeVariantRel = '';
  let showUnmatched = false;
  let fileError = '';
  let fileBusy = false;

  let addSources: string[] = [];
  let addDestFolder = '';
  let addReplace = false;
  let addPlan: GameBubAddPlan | null = null;
  let deletePlan: GameBubDeletePlan | null = null;

  let removePlan: GameBubRemovePlan | null = null;
  let removeBusy = false;
  let removeError = '';

  async function refreshFiles(c: string, id: string) {
    try {
      filesView = await gamebubCoreFiles(c, id);
    } catch {
      filesView = null;
    }
  }

  async function load(c: string, id: string) {
    loadedFor = `${c}|${id}`;
    loading = true;
    error = '';
    info = null;
    filesView = null;
    overrideBanner = null;
    inferredPlatform = '';
    removePlan = null;
    removeError = '';
    selectedRoms = [];
    selectMode = false;
    romCategory = '';
    activeGameKey = '';
    activeVariantRel = '';
    addPlan = null;
    deletePlan = null;
    fileError = '';
    showUnmatched = false;
    tab = 'files';
    try {
      const [view, ov, profile, fv] = await Promise.all([
        gamebubInspectCard(c),
        artworkReadOverride(`game_bub:core:${id}`).catch(() => null),
        systemCoreProfile(c, 'game_bub', id).catch(() => null),
        gamebubCoreFiles(c, id).catch(() => null),
      ]);
      if (loadedFor !== `${c}|${id}`) return;
      info = view.cores.find((x) => x.core.id.toLowerCase() === id.toLowerCase()) ?? null;
      overrideBanner = ov;
      inferredPlatform = profile?.platform_ids?.[0] ?? '';
      filesView = fv;
      if (!info) error = `Core “${id}” was not found under /cores/ on this card.`;
    } catch (e) {
      if (loadedFor === `${c}|${id}`) error = errorMessage(e);
    } finally {
      if (loadedFor === `${c}|${id}`) loading = false;
    }
  }

  $: if (card && coreId && `${card}|${coreId}` !== loadedFor) void load(card, coreId);

  $: missingCount = (info?.missing_bitstreams.length ?? 0) + (info?.missing_required_files.length ?? 0);
  $: fixedFiles = info?.files.filter((f) => !!f.filename) ?? [];
  $: romSlots = info?.files.filter((f) => f.user_selected) ?? [];
  $: dependentFiles = info?.files.filter((f) => f.dependent_on_0 && !f.filename && !f.user_selected) ?? [];

  $: if (inferredPlatform && filesView?.roms.length) {
    void requestGameGenres(
      inferredPlatform,
      filesView.roms.map((r) => r.name),
    );
  }

  function romGenre(
    rom: GameBubRomEntry,
    plat: string,
    metaMap: Record<string, { genre: string | null }>,
  ): string | null {
    if (!plat) return null;
    return metaMap[gameArtCacheKey(plat, rom.name)]?.genre ?? null;
  }

  $: romGenres = (() => {
    if (!inferredPlatform || !filesView?.roms.length) return [];
    const counts = new Map<string, number>();
    let missing = 0;
    for (const r of filesView.roms) {
      const g = romGenre(r, inferredPlatform, $gameMetaMap);
      if (g) counts.set(g, (counts.get(g) ?? 0) + 1);
      else missing++;
    }
    if (!counts.size) return [];
    const list = [...counts.entries()]
      .sort((a, b) => a[0].localeCompare(b[0]))
      .map(([name, count]) => ({ name, count }));
    if (missing > 0) list.push({ name: '__other__', count: missing });
    return list;
  })();

  $: q = romQuery.trim().toLowerCase();
  $: filteredRoms = (filesView?.roms ?? []).filter((r) => {
    const g = romGenre(r, inferredPlatform, $gameMetaMap);
    if (romCategory) {
      if (romCategory === '__other__' ? g !== null : g !== romCategory) return false;
    }
    if (!q) return true;
    return `${r.name} ${r.folder_rel} ${g ?? ''}`.toLowerCase().includes(q);
  });
  $: romFolders = (() => {
    const map = new Map<string, GameBubRomEntry[]>();
    for (const r of filteredRoms) {
      const key = r.folder_rel || '';
      const arr = map.get(key) ?? [];
      arr.push(r);
      map.set(key, arr);
    }
    return [...map.entries()];
  })();

  $: realSaves = (filesView?.saves ?? []).filter((s) => s.kind === 'save');
  $: saveStates = (filesView?.saves ?? []).filter((s) => s.kind !== 'save');
  $: unmatched = filesView?.unmatched_saves ?? [];

  $: gbPlatId = inferredPlatform || coreId;
  $: gbPlatName = info?.core.name || info?.core.id || coreId;
  $: gameGroups = filesView?.roms.length
    ? groupGameEntries(
        filesView.roms.map((r) => ({
          name: r.name,
          relPath: r.rel_path,
          folderRel: r.folder_rel,
          bytes: r.bytes,
          modified: r.modified,
          platformId: gbPlatId,
          platformName: gbPlatName,
        })),
      )
    : [];
  $: activeGameGroup = activeGameKey ? (gameGroups.find((g) => g.key === activeGameKey) ?? null) : null;

  $: gbAllSaves = (filesView?.saves ?? []).map(
    (s): GameSaveItem => ({
      name: s.name,
      label: s.slot_label || (s.kind === 'save' ? 'Save' : 'Save state'),
      kind: s.kind === 'save' ? 'save' : 'state',
      bytes: s.bytes,
      modified: s.modified,
      gameHint: s.game_stem || s.name,
      matchedRom: s.matched_rom,
    }),
  );

  function toggleSelectMode() {
    selectMode = !selectMode;
    if (!selectMode) {
      selectedRoms = [];
      deletePlan = null;
    }
  }

  function openRomDetails(rom: GameBubRomEntry) {
    activeGameKey = gameGroupKeyFor(gbPlatId, rom.name);
    activeVariantRel = rom.rel_path;
  }

  async function removeSingleRom(relPath: string) {
    if (!card || !info) return;
    activeGameKey = '';
    activeVariantRel = '';
    selectedRoms = [relPath];
    selectMode = true;
    tab = 'files';
    await startDeleteRoms();
  }

  $: defaultAddFolder = (() => {
    if (filesView?.pinned_folder) return filesView.pinned_folder;
    const first = filesView?.roms[0]?.folder_rel;
    if (first) return first;
    const label = (info?.core.name || coreId).replace(/[/\\:]/g, ' ').trim();
    return label ? `ROMs/${label}` : 'ROMs';
  })();

  function toggleRom(rel: string) {
    deletePlan = null;
    selectedRoms = selectedRoms.includes(rel)
      ? selectedRoms.filter((p) => p !== rel)
      : [...selectedRoms, rel];
  }

  async function pinFolder() {
    if (!card || !info) return;
    fileError = '';
    const picked = await open({ directory: true, defaultPath: card });
    if (!picked || Array.isArray(picked)) return;
    const normCard = card.replace(/\/+$/, '');
    const normPicked = picked.replace(/\/+$/, '');
    if (normPicked !== normCard && !normPicked.startsWith(`${normCard}/`)) {
      fileError = 'Choose a folder inside the open Game Bub card.';
      return;
    }
    const rel = normPicked === normCard ? null : normPicked.slice(normCard.length + 1);
    fileBusy = true;
    try {
      await gamebubSetRomFolder(card, info.core.id, rel);
      await refreshFiles(card, info.core.id);
      showToast(rel ? `Pinned ROM scan to /${rel}.` : 'Scanning entire card.', 'info');
    } catch (e) {
      fileError = errorMessage(e);
    } finally {
      fileBusy = false;
    }
  }

  async function clearPin() {
    if (!card || !info) return;
    fileError = '';
    fileBusy = true;
    try {
      await gamebubSetRomFolder(card, info.core.id, null);
      await refreshFiles(card, info.core.id);
      showToast('Scanning entire card by file extension.', 'info');
    } catch (e) {
      fileError = errorMessage(e);
    } finally {
      fileBusy = false;
    }
  }

  async function chooseAddRoms() {
    if (!card || !info) return;
    fileError = '';
    deletePlan = null;
    const exts = filesView?.rom_extensions ?? [];
    const picked = await open({
      multiple: true,
      filters: exts.length ? [{ name: 'Compatible ROMs', extensions: exts }] : undefined,
    });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    if (!paths.length) return;
    addSources = paths;
    addDestFolder = defaultAddFolder;
    addReplace = false;
    await planAdd();
  }

  async function planAdd() {
    if (!card || !info || !addSources.length) return;
    fileBusy = true;
    fileError = '';
    try {
      addPlan = await gamebubPlanAddFiles(card, info.core.id, addDestFolder, addSources, addReplace);
    } catch (e) {
      fileError = errorMessage(e);
      addPlan = null;
    } finally {
      fileBusy = false;
    }
  }

  async function confirmAdd() {
    if (!card || !info || !addPlan) return;
    fileBusy = true;
    fileError = '';
    try {
      const rep = await gamebubExecuteAddFiles(
        card,
        info.core.id,
        addDestFolder,
        addSources,
        addReplace,
        addPlan.id,
      );
      showToast(`Added ${plural(rep.written, 'ROM')} (${size(rep.bytes_written)}) to /${addPlan.dest_folder || ''}.`);
      addPlan = null;
      addSources = [];
      await refreshFiles(card, info.core.id);
    } catch (e) {
      fileError = errorMessage(e);
    } finally {
      fileBusy = false;
    }
  }

  async function startDeleteRoms() {
    if (!card || !info || !selectedRoms.length) return;
    fileBusy = true;
    fileError = '';
    addPlan = null;
    try {
      deletePlan = await gamebubPlanDeleteFiles(card, info.core.id, selectedRoms);
    } catch (e) {
      fileError = errorMessage(e);
      deletePlan = null;
    } finally {
      fileBusy = false;
    }
  }

  async function confirmDeleteRoms() {
    if (!card || !info || !deletePlan) return;
    fileBusy = true;
    fileError = '';
    try {
      const rep = await gamebubExecuteDeleteFiles(
        card,
        info.core.id,
        deletePlan.rel_paths,
        deletePlan.id,
      );
      showToast(`Removed ${plural(rep.removed, 'file')}. Backed up outside the card.`);
      if (activeVariantRel && deletePlan.rel_paths.includes(activeVariantRel)) {
        activeVariantRel = '';
      }
      deletePlan = null;
      selectedRoms = [];
      selectMode = false;
      await refreshFiles(card, info.core.id);
    } catch (e) {
      fileError = errorMessage(e);
    } finally {
      fileBusy = false;
    }
  }

  async function startRemove() {
    if (!card || !info) return;
    removeBusy = true;
    removeError = '';
    try {
      removePlan = await gamebubPlanRemove(card, info.core.id);
    } catch (e) {
      removeError = errorMessage(e);
    } finally {
      removeBusy = false;
    }
  }

  async function confirmRemove() {
    if (!card || !info || !removePlan) return;
    removeBusy = true;
    removeError = '';
    const name = info.core.name || info.core.id;
    try {
      await gamebubExecuteRemove(card, info.core.id, removePlan.id);
      removePlan = null;
      await refreshCores(card);
      reloadCard();
      showToast(`Removed ${name} from card.`);
      coresSelection.set({ platform: '', core: '' });
    } catch (e) {
      removeError = errorMessage(e);
    } finally {
      removeBusy = false;
    }
  }
</script>

<header class="gb-head">
  <nav class="crumbs" aria-label="Where you are">
    <button class="quiet" on:click={() => { activeGameKey = ''; coresSelection.set({ platform: '', core: '' }); }}>Cores</button>
    {#if activeGameGroup}
      <span aria-hidden="true">›</span>
      <button class="quiet" on:click={() => { activeGameKey = ''; activeVariantRel = ''; }}>{info?.core.name || coreId}</button>
      <span aria-hidden="true">›</span>
      <span class="crumb-cur">{activeGameGroup.title}</span>
    {/if}
  </nav>
</header>

{#if removeError}<p class="gb-err" role="alert">{removeError}</p>{/if}

{#if removePlan}
  <div class="gb-rm-plan" role="region" aria-label="Remove core review">
    <strong>Remove {removePlan.name || removePlan.core_id} from this card?</strong>
    <p>
      Deletes {removePlan.files_to_remove.length} {removePlan.files_to_remove.length === 1 ? 'file' : 'files'} under <code>/cores/{info?.folder}</code> after saving a verified backup outside the card. Your ROMs and saves elsewhere on the card are untouched.
    </p>
    <div class="gb-rm-btns">
      <button class="primary danger" disabled={removeBusy} on:click={confirmRemove}>
        {removeBusy ? 'Removing…' : 'Remove core'}
      </button>
      <button class="quiet" disabled={removeBusy} on:click={() => (removePlan = null)}>Cancel</button>
    </div>
  </div>
{/if}

{#if error}
  <div class="gb-empty">
    <div class="gb-empty-ic" aria-hidden="true">!</div>
    <h2>This core could not be read</h2>
    <p>{error}</p>
    <button class="primary" on:click={() => load(card, coreId)}>Try again</button>
  </div>
{:else if loading || !info}
  <p class="gb-note" role="status">Reading core metadata…</p>
{:else if activeGameGroup}
  <div class="gb-game-scroll">
    <GameView
      {card}
      {coreId}
      games={gameGroups}
      activeKey={activeGameGroup.key}
      initialVariantRel={activeVariantRel}
      allSaves={gbAllSaves}
      supportsCardScreenshots={false}
      canAddVariation={true}
      canRemove={true}
      onSelectGame={(k) => { activeGameKey = k; activeVariantRel = ''; }}
      onBack={() => { activeGameKey = ''; activeVariantRel = ''; }}
      onOpenArtwork={(platformId, platformName, romName) => { gameArtTarget = { platformId, platformName, romName }; }}
      onAddVariation={() => { activeGameKey = ''; void chooseAddRoms(); }}
      onRemoveFiles={(relPaths) => { if (relPaths[0]) void removeSingleRom(relPaths[0]); }}
    />
  </div>
{:else}
  <div class="gb-main">
    <div class="gb-hero-shell">
      <div class="gb-head-card">
        <div class="gb-hero-info">
          <div class="gb-hero-top">
            <span class="gb-head-logo" aria-hidden="true">
              {(info.core.name || coreId).slice(0, 2).toUpperCase()}
            </span>
            <div class="gb-head-id">
              <div class="gb-chips">
                <span class="gb-plat-chip">Game Bub</span>
                {#if info.core.version}
                  <span class="chip">v{info.core.version}</span>
                {/if}
              </div>
              <h1 id="cores-title">{info.core.name || coreId}</h1>
              <p class="lede">
                {info.core.author ? `${info.core.author} · ` : ''}{coreId}
              </p>
            </div>
          </div>
          {#if info.core.description}
            <p class="gb-hero-desc">{info.core.description}</p>
          {/if}
        </div>
        <div class="gb-head-art">
          <img
            src={overrideBanner ||
              platformFallbackArt({
                id: inferredPlatform || coreId,
                name: info.core.name || coreId,
                category: 'Handheld',
                manufacturer: info.core.author || 'Game Bub',
              })}
            alt=""
          />
          <button type="button" class="gb-head-art-edit" on:click={() => (showArtPicker = true)}>
            Change image
          </button>
        </div>
      </div>

      <div class="tabs" role="tablist" aria-label="Core sections">
        <button id="gb-tab-files" role="tab" class:current={tab === 'files'} aria-selected={tab === 'files'} on:click={() => (tab = 'files')}>
          Files{#if filesView?.roms.length}<span class="gb-tab-n">{filesView.roms.length}</span>{/if}
          {#if missingCount}<span class="tab-dot" role="img" aria-label="Needs attention"></span>{/if}
        </button>
        <button id="gb-tab-saves" role="tab" class:current={tab === 'saves'} aria-selected={tab === 'saves'} on:click={() => (tab = 'saves')}>
          Saves{#if filesView?.saves.length}<span class="gb-tab-n">{filesView.saves.length}</span>{/if}
        </button>
        <button id="gb-tab-settings" role="tab" class:current={tab === 'settings'} aria-selected={tab === 'settings'} on:click={() => (tab = 'settings')}>
          Settings{#if info.settings.length}<span class="gb-tab-n">{info.settings.length}</span>{/if}
        </button>
        <button id="gb-tab-core" role="tab" class:current={tab === 'core'} aria-selected={tab === 'core'} on:click={() => (tab = 'core')}>
          Core
        </button>
      </div>
    </div>

    <div class="gb-scroll" role="tabpanel">
      {#if tab === 'files'}
        {#if filesView}
          <section class="gb-summary" aria-label="On this card">
            <h3 class="gb-sum-title">On this card</h3>
            <dl class="gb-sum-grid">
              <div><dt>Games</dt><dd>{plural(filesView.roms.length, 'file')}</dd></div>
              <div><dt>Saves</dt><dd>{plural(realSaves.length, 'save')} · {plural(saveStates.length, 'save state')}</dd></div>
              <div><dt>Disk used</dt><dd>{size(filesView.total_rom_bytes + filesView.total_save_bytes)}</dd></div>
            </dl>
          </section>
        {/if}
        {#if missingCount > 0}
            <section class="gb-card warn">
              <h3>Needs attention</h3>
              {#if info.missing_bitstreams.length}
                <p class="gb-warn-text">Missing bitstream{info.missing_bitstreams.length === 1 ? '' : 's'}: <code>{info.missing_bitstreams.join(', ')}</code></p>
              {/if}
              {#if info.missing_required_files.length}
                <p class="gb-warn-text">Missing required file{info.missing_required_files.length === 1 ? '' : 's'}: <code>{info.missing_required_files.join(', ')}</code> (place in <code>/cores/{info.folder}/</code>)</p>
              {/if}
            </section>
          {/if}

          <div class="gb-pin-bar">
            <div class="gb-pin-info">
              <strong>
                {filesView?.pinned_folder ? `Pinned to /${filesView.pinned_folder}` : 'Scanning entire card'}
              </strong>
              <small>
                {filesView?.rom_extensions.length
                  ? `Showing ${filesView.rom_extensions.map((e) => `.${e}`).join(' ')}`
                  : 'Pin a folder to list files for this core'}
              </small>
            </div>
            <div class="gb-pin-btns">
              <button class="quiet" type="button" disabled={fileBusy} on:click={pinFolder}>Pin folder…</button>
              {#if filesView?.pinned_folder}
                <button class="quiet" type="button" disabled={fileBusy} on:click={clearPin}>Clear pin</button>
              {/if}
            </div>
          </div>

          <div class="gb-file-bar">
            <label class="sr" for="gb-rom-search">Search ROMs</label>
            <input
              id="gb-rom-search"
              type="search"
              bind:value={romQuery}
              placeholder="Search ROMs or folders…"
            />
            {#if romGenres.length}
              <label class="sr" for="gb-cat-filter">Filter by category</label>
              <select id="gb-cat-filter" aria-label="Filter by category" bind:value={romCategory}>
                <option value="">All categories</option>
                {#each romGenres as g (g.name)}
                  <option value={g.name}>{g.name === '__other__' ? 'Other' : g.name} ({g.count})</option>
                {/each}
              </select>
            {/if}
            {#if filesView?.roms.length}
              <button
                type="button"
                class="quiet"
                class:active-btn={selectMode}
                aria-pressed={selectMode}
                on:click={toggleSelectMode}
              >
                {selectMode ? 'Done' : 'Select'}
              </button>
            {/if}
            <div class="gb-view-toggle" role="group" aria-label="View mode">
              <button type="button" class:active={$coreFilesViewMode === 'list'} aria-pressed={$coreFilesViewMode === 'list'} on:click={() => coreFilesViewMode.set('list')}>List</button>
              <button type="button" class:active={$coreFilesViewMode === 'grid'} aria-pressed={$coreFilesViewMode === 'grid'} on:click={() => coreFilesViewMode.set('grid')}>Grid</button>
            </div>
            {#if selectMode && selectedRoms.length}
              <button class="quiet danger" type="button" disabled={fileBusy} on:click={startDeleteRoms}>
                Remove ({selectedRoms.length})
              </button>
            {/if}
            <button class="picker" type="button" disabled={fileBusy} on:click={chooseAddRoms}>
              Add ROMs…
            </button>
          </div>

          {#if fileError}<p class="gb-err" role="alert">{fileError}</p>{/if}

          {#if addPlan}
            <div class="gb-plan" role="region" aria-label="Add ROMs review">
              <strong>Add {plural(addPlan.items.length, 'ROM')} to <code>/{addPlan.dest_folder || ''}</code></strong>
              <div class="gb-plan-dest">
                <label>
                  <span>Destination folder (relative to card)</span>
                  <input type="text" bind:value={addDestFolder} on:change={planAdd} />
                </label>
                <label class="gb-check">
                  <input type="checkbox" bind:checked={addReplace} on:change={planAdd} />
                  <span>Overwrite existing files</span>
                </label>
              </div>
              {#if addPlan.items.length}
                <p>
                  {addPlan.new_files} new{addPlan.replaced_files ? `, ${addPlan.replaced_files} replacing existing (backed up first)` : ''} · {size(addPlan.bytes_to_write)}
                </p>
              {:else}
                <p>No eligible files to add.</p>
              {/if}
              {#if addPlan.skipped.length}
                <p class="gb-warn-text">Skipped: {addPlan.skipped.join('; ')}</p>
              {/if}
              <div class="gb-rm-btns">
                {#if addPlan.items.length}
                  <button class="primary" type="button" disabled={fileBusy} on:click={confirmAdd}>
                    {fileBusy ? 'Copying…' : `Copy ${plural(addPlan.items.length, 'file')}`}
                  </button>
                {/if}
                <button class="quiet" type="button" disabled={fileBusy} on:click={() => { addPlan = null; addSources = []; }}>
                  Cancel
                </button>
              </div>
            </div>
          {/if}

          {#if deletePlan}
            <div class="gb-rm-plan" role="region" aria-label="Remove ROMs review">
              <strong>Remove {plural(deletePlan.rel_paths.length, 'selected file')}?</strong>
              <p>
                Frees {size(deletePlan.total_bytes)}. Each file is backed up outside the card and verified before removal.
              </p>
              <div class="gb-rm-btns">
                <button class="primary danger" type="button" disabled={fileBusy} on:click={confirmDeleteRoms}>
                  {fileBusy ? 'Removing…' : 'Remove files'}
                </button>
                <button class="quiet" type="button" disabled={fileBusy} on:click={() => (deletePlan = null)}>
                  Cancel
                </button>
              </div>
            </div>
          {/if}

          {#if !filesView?.roms.length}
            <div class="gb-empty">
              <div class="gb-empty-ic" aria-hidden="true">
                <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>
              </div>
              <strong>No matching ROMs on this card</strong>
              <p>
                {filesView?.rom_extensions.length
                  ? `No files matching ${filesView.rom_extensions.map((e) => `.${e}`).join(', ')} were found${filesView?.pinned_folder ? ` under /${filesView.pinned_folder}` : ' anywhere on this card'}.`
                  : 'Pin a folder containing ROMs for this core, or add ROM files directly.'}
              </p>
              <button class="primary" type="button" on:click={chooseAddRoms}>Add ROMs…</button>
            </div>
          {:else if !romFolders.length}
            <div class="gb-empty compact">
              <strong>Nothing matches “{romQuery}”</strong>
              <p>Try a different filename or folder name.</p>
            </div>
          {:else}
            {#each romFolders as [folder, items] (folder)}
              <section class="gb-card">
                <div class="gb-folder-head">
                  <h3><code>/{folder || '(card root)'}</code></h3>
                  <small>{plural(items.length, 'file')} · {size(items.reduce((a, b) => a + b.bytes, 0))}</small>
                </div>
                {#if $coreFilesViewMode === 'grid'}
                  <div class="gb-rom-grid" role="list" aria-label={`ROMs in /${folder || 'root'}`}>
                    {#each items as rom (rom.rel_path)}
                      {@const art = inferredPlatform ? $gameArtMap[gameArtCacheKey(inferredPlatform, rom.name)] : null}
                      {@const g = romGenre(rom, inferredPlatform, $gameMetaMap)}
                      <article
                        class="gb-rom-card"
                        class:selected={selectedRoms.includes(rom.rel_path)}
                        class:active-game={!selectMode && activeVariantRel === rom.rel_path}
                        role="listitem"
                        use:lazyGameArt={{ platformId: inferredPlatform, romName: rom.name }}
                      >
                        <div class="gb-rom-cover">
                          <button
                            type="button"
                            class="gb-cover-hit"
                            aria-label={selectMode ? `Select ${rom.rel_path}` : `Open details for ${rom.name}`}
                            on:click={() => (selectMode ? toggleRom(rom.rel_path) : openRomDetails(rom))}
                          >
                            {#if art?.data_url}
                              <img src={art.data_url} alt={displayGameTitle(rom.name)} />
                            {:else}
                              <span class="gb-cover-fallback" aria-hidden="true"><Icon name="game-controller" size={32} /></span>
                            {/if}
                          </button>
                          {#if selectMode}
                            <input
                              type="checkbox"
                              class="gb-card-pick"
                              aria-label={`Select ${rom.rel_path}`}
                              checked={selectedRoms.includes(rom.rel_path)}
                              on:change={() => toggleRom(rom.rel_path)}
                            />
                          {/if}
                          <button
                            type="button"
                            class="gb-card-art"
                            aria-label={`Change artwork for ${rom.name}`}
                            title="Change artwork"
                            on:click|stopPropagation={() => (gameArtTarget = { platformId: inferredPlatform, platformName: info?.core.name || '', romName: rom.name })}
                          >
                            Art
                          </button>
                        </div>
                        <button
                          type="button"
                          class="gb-rom-card-meta"
                          on:click={() => (selectMode ? toggleRom(rom.rel_path) : openRomDetails(rom))}
                        >
                          <strong title={rom.rel_path}>{displayGameTitle(rom.name)}</strong>
                          <small>{size(rom.bytes)}{g ? ` · ${g}` : ''}</small>
                        </button>
                      </article>
                    {/each}
                  </div>
                {:else}
                  <ul class="gb-rom-list">
                    {#each items as rom (rom.rel_path)}
                      {@const art = inferredPlatform ? $gameArtMap[gameArtCacheKey(inferredPlatform, rom.name)] : null}
                      {@const g = romGenre(rom, inferredPlatform, $gameMetaMap)}
                      <li
                        class="gb-rom-row"
                        class:active-game={!selectMode && activeVariantRel === rom.rel_path}
                        use:lazyGameArt={{ platformId: inferredPlatform, romName: rom.name }}
                      >
                        {#if selectMode}
                          <input
                            type="checkbox"
                            aria-label={`Select ${rom.rel_path}`}
                            checked={selectedRoms.includes(rom.rel_path)}
                            on:change={() => toggleRom(rom.rel_path)}
                          />
                        {/if}
                        <button
                          type="button"
                          class="gb-rom-main"
                          on:click={() => (selectMode ? toggleRom(rom.rel_path) : openRomDetails(rom))}
                        >
                          <span class="gb-fi" aria-hidden="true">{#if art?.data_url}<img class="gb-thumb" src={art.data_url} alt="" />{:else}<Icon name="game-controller" size={16} />{/if}</span>
                          <span class="gb-rom-name" title={rom.rel_path}>{rom.name}</span>
                        </button>
                        {#if g}<span class="chip gb-genre">{g}</span>{/if}
                        <button
                          type="button"
                          class="gb-art-btn"
                          aria-label={`Change artwork for ${rom.name}`}
                          title="Change artwork"
                          on:click|stopPropagation={() => (gameArtTarget = { platformId: inferredPlatform, platformName: info?.core.name || '', romName: rom.name })}
                        >
                          Art
                        </button>
                        <span class="gb-rom-size">{size(rom.bytes)}</span>
                        <span class="gb-rom-date">{day(rom.modified)}</span>
                      </li>
                    {/each}
                  </ul>
                {/if}
              </section>
            {/each}
          {/if}
        {:else if tab === 'saves'}
          {#if !filesView?.saves.length}
            <div class="gb-empty">
              <div class="gb-empty-ic" aria-hidden="true">
                <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><polyline points="17 21 17 13 7 13 7 21"/><polyline points="7 3 7 8 15 8"/></svg>
              </div>
              <strong>No saves for this core yet</strong>
              <p>
                {#if filesView?.save_extensions.length}
                  Saves and save states ({filesView.save_extensions.map((e) => `.${e}`).join(', ')}) placed beside a matching ROM in the same folder appear here automatically.
                {:else}
                  This core does not declare companion save extensions in <code>files.json</code>.
                {/if}
              </p>
            </div>
          {:else}
            {#if realSaves.length}
              <section class="gb-card">
                <div class="gb-folder-head">
                  <h3>Saves</h3>
                  <small>{plural(realSaves.length, 'save')} · {size(realSaves.reduce((a, b) => a + b.bytes, 0))}</small>
                </div>
                <ul class="gb-save-list">
                  {#each realSaves as s (s.rel_path)}
                    <li>
                      <span class="gb-fi" aria-hidden="true"><Icon name="memory" size={16} /></span>
                      <div class="gb-save-main">
                        <strong>{s.game_stem}</strong>
                        <small><code>/{s.rel_path}</code></small>
                      </div>
                      <span class="chip">{s.slot_label}</span>
                      <span class="gb-rom-size">{size(s.bytes)}</span>
                      <span class="gb-rom-date">{day(s.modified)}</span>
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
            {#if saveStates.length}
              <section class="gb-card">
                <div class="gb-folder-head">
                  <h3>Save states</h3>
                  <small>{plural(saveStates.length, 'save state')} · {size(saveStates.reduce((a, b) => a + b.bytes, 0))}</small>
                </div>
                <ul class="gb-save-list">
                  {#each saveStates as s (s.rel_path)}
                    <li>
                      <span class="gb-fi" aria-hidden="true"><Icon name="clock-counter-clockwise" size={16} /></span>
                      <div class="gb-save-main">
                        <strong>{s.game_stem}</strong>
                        <small><code>/{s.rel_path}</code></small>
                      </div>
                      <span class="chip">{s.slot_label}</span>
                      <span class="gb-rom-size">{size(s.bytes)}</span>
                      <span class="gb-rom-date">{day(s.modified)}</span>
                    </li>
                  {/each}
                </ul>
              </section>
            {/if}
          {/if}

          {#if unmatched.length}
            <div class="gb-unmatched-bar">
              <button class="quiet" type="button" on:click={() => (showUnmatched = !showUnmatched)}>
                {showUnmatched ? 'Hide' : 'Show'} {plural(unmatched.length, 'unmatched save file')} without a matching ROM beside {unmatched.length === 1 ? 'it' : 'them'}
              </button>
              {#if showUnmatched}
                <section class="gb-card">
                  <p class="gb-sub">
                    These files match {info.core.name || info.core.id}’s save extensions, so they could belong to this core or another core using the same folder.
                  </p>
                  <ul class="gb-save-list">
                    {#each unmatched as s (s.rel_path)}
                      <li>
                        <span class="gb-fi" aria-hidden="true"><Icon name="memory" size={16} /></span>
                        <div class="gb-save-main">
                          <strong>{s.name}</strong>
                          <small><code>/{s.rel_path}</code></small>
                        </div>
                        <span class="gb-rom-size">{size(s.bytes)}</span>
                        <span class="gb-rom-date">{day(s.modified)}</span>
                      </li>
                    {/each}
                  </ul>
                </section>
              {/if}
            </div>
          {/if}
        {:else if tab === 'settings'}
          <section class="gb-card">
            <h3>Core settings</h3>
            {#if !info.settings.length}
              <div class="gb-empty compact">
                <div class="gb-empty-ic" aria-hidden="true">
                  <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
                </div>
                <strong>No configurable settings</strong>
                <p>This core doesn’t declare a <code>settings.json</code> file, so it runs with its built-in defaults on Game Bub.</p>
              </div>
            {:else}
              <p class="gb-sub">Declared in <code>/cores/{info.folder}/settings.json</code>. Change these in the core’s menu on your Game Bub.</p>
              <ul class="gb-list">
                {#each info.settings as s}
                  <li>
                    <strong>{s.label}</strong>
                    <span class="chip">{s.kind || 'option'}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>

          <section class="gb-card">
            <h3>Declared files</h3>
            {#if !info.files.length}
              <p class="gb-sub">This core does not include a <code>files.json</code> manifest.</p>
            {:else}
              {#if fixedFiles.length}
                <h4 class="gb-subh">Fixed files in <code>/cores/{info.folder}/</code></h4>
                <ul class="gb-list">
                  {#each fixedFiles as f}
                    {@const isMissing = !!f.filename && info.missing_required_files.includes(f.filename)}
                    <li>
                      <div>
                        <strong>{f.label || f.filename}</strong>
                        <small><code>{f.filename}</code>{f.optional ? ' · optional' : ' · required'}</small>
                      </div>
                      {#if isMissing}<span class="chip warn">Missing</span>{:else}<span class="chip capable">Present</span>{/if}
                    </li>
                  {/each}
                </ul>
              {/if}
              {#if romSlots.length}
                <h4 class="gb-subh">User-selected files (loaded from SD card)</h4>
                <ul class="gb-list">
                  {#each romSlots as f}
                    <li>
                      <div>
                        <strong>{f.label || 'Game ROM'}</strong>
                        <small>{f.extensions.length ? f.extensions.map((e) => (e.startsWith('.') ? e : `.${e}`)).join('  ') : 'Any file'}{f.optional ? ' · optional' : ''}</small>
                      </div>
                      <span class="chip">Browser</span>
                    </li>
                  {/each}
                </ul>
              {/if}
              {#if dependentFiles.length}
                <h4 class="gb-subh">Companion files (matched to loaded ROM)</h4>
                <ul class="gb-list">
                  {#each dependentFiles as f}
                    <li>
                      <div>
                        <strong>{f.label}</strong>
                        <small>{f.extensions.length ? f.extensions.map((e) => (e.startsWith('.') ? e : `.${e}`)).join('  ') : 'Matched by name'}{f.read_only ? ' · read-only' : ''}</small>
                      </div>
                    </li>
                  {/each}
                </ul>
              {/if}
            {/if}
          </section>
        {:else if tab === 'core'}
          <div class="gb-core-grid">
            <section class="gb-side">
              <div class="gb-art-wrap">
                <img class="gb-banner" src={overrideBanner || platformFallbackArt({ id: inferredPlatform || info.core.id, name: info.core.name || info.core.id, category: 'Handheld', manufacturer: info.core.author || 'Game Bub' })} alt="" />
                <button type="button" class="gb-art-edit" on:click={() => (showArtPicker = true)}>Change image</button>
              </div>
              <div class="gb-side-body">
                <div class="gb-side-title">
                  <strong>{info.core.name || info.core.id}</strong>
                  <small>{info.core.author || info.core.id}{info.core.release_date ? ` · ${info.core.release_date}` : ''}</small>
                </div>
                {#if info.core.description}<p class="gb-desc">{info.core.description}</p>{/if}
                <dl class="gb-dl">
                  <div><dt>Version</dt><dd>{info.core.version || 'Not stated'}</dd></div>
                  {#if info.core.license}<div><dt>Licence</dt><dd>{info.core.license}</dd></div>{/if}
                  <div><dt>Min firmware</dt><dd>{info.core.min_firmware || 'Not stated'}</dd></div>
                </dl>
              </div>
            </section>
            <section class="gb-side">
              <div class="gb-side-body">
                <h4>Hardware targets</h4>
                {#if info.core.bitstreams.length}
                  <ul class="gb-targets">
                    {#each info.core.bitstreams as bs}
                      {@const missing = info.missing_bitstreams.includes(bs.filename)}
                      <li>
                        <span><strong>{bs.target}</strong><small><code>{bs.filename}</code></small></span>
                        {#if missing}<span class="chip warn">Missing</span>{:else}<span class="chip capable">Ready</span>{/if}
                      </li>
                    {/each}
                  </ul>
                {:else}
                  <p class="gb-sub">No bitstreams listed in <code>core.json</code>.</p>
                {/if}

                {#if info.core.hardware.cartridge_enable || info.core.hardware.cartridge_selectable}
                  <h4>Cartridge slot</h4>
                  <p class="gb-sub">
                    {info.core.hardware.cartridge_enable ? `Mode: ${info.core.hardware.cartridge_enable}` : 'Supported'}
                    {info.core.hardware.cartridge_selectable ? ' · selectable' : ''}
                  </p>
                {/if}

                <div class="gb-side-remove">
                  <button class="danger-quiet" disabled={removeBusy || !!removePlan} on:click={startRemove}>
                    {removeBusy && !removePlan ? 'Planning…' : 'Remove core…'}
                  </button>
                </div>
              </div>
            </section>
          </div>
        {/if}
      </div>
    </div>
  {#if showArtPicker}
    <ArtworkPickerSheet
      {card}
      device="game_bub"
      title={`Artwork — ${info.core.name || info.core.id}`}
      platformId={inferredPlatform || info.core.name || info.core.id}
      overrideKey={`game_bub:core:${info.core.id}`}
      hasOverride={!!overrideBanner}
      currentUrl={overrideBanner}
      onApplied={(u) => (overrideBanner = u)}
      close={() => (showArtPicker = false)}
    />
  {/if}
  {#if gameArtTarget}
    <GameArtworkPickerSheet
      platformId={gameArtTarget.platformId}
      platformName={gameArtTarget.platformName}
      romName={gameArtTarget.romName}
      current={gameArtTarget.platformId ? ($gameArtMap[gameArtCacheKey(gameArtTarget.platformId, gameArtTarget.romName)] ?? null) : null}
      close={() => (gameArtTarget = null)}
    />
  {/if}
{/if}

<style>
  .gb-head{flex:none;display:block;margin-bottom:6px}
  .gb-hero-shell{flex:none;border:1px solid var(--border-subtle);border-radius:16px;background:linear-gradient(180deg,color-mix(in srgb,var(--bg-surface) 45%,var(--bg-card)) 0%,var(--bg-card) 100%);margin-bottom:14px;overflow:hidden}
  .gb-head-card{display:flex;align-items:center;justify-content:space-between;gap:22px;padding:18px 22px 16px}
  .gb-hero-info{flex:1 1 320px;min-width:0;display:grid;gap:10px}
  .gb-hero-top{display:flex;align-items:center;gap:16px;min-width:0}
  .gb-head-art{position:relative;flex:none;width:clamp(260px,36%,400px);aspect-ratio:521/165;border-radius:12px;overflow:hidden;background:var(--bg-sidebar);border:1px solid var(--border-subtle)}
  .gb-head-art img{display:block;width:100%;height:100%;object-fit:cover}
  .gb-head-art-edit{position:absolute;right:8px;bottom:8px;padding:4px 10px;font-size:11.5px;background:color-mix(in srgb,var(--bg-surface) 92%,transparent);color:var(--text-strong);border:1px solid var(--border-strong);border-radius:7px;opacity:0;transition:opacity .15s ease}
  .gb-head-art:hover .gb-head-art-edit,.gb-head-art:focus-within .gb-head-art-edit{opacity:1}
  .gb-head-art-edit:hover{border-color:var(--accent);color:var(--accent)}
  .gb-head-logo{flex:none;width:56px;height:56px;border-radius:13px;display:grid;place-items:center;background:var(--bg-elevated);border:1px solid var(--border-subtle);color:var(--accent);font-size:18px;font-weight:700}
  .gb-head-id{flex:1;min-width:0}
  .gb-chips{display:flex;flex-wrap:wrap;align-items:center;gap:6px;margin-bottom:5px}
  .gb-plat-chip{font-size:11px;font-weight:700;letter-spacing:.04em;text-transform:uppercase;color:var(--accent-soft-text);background:var(--accent-soft-bg);border:1px solid var(--accent-soft-border);border-radius:999px;padding:2px 9px}
  .gb-head-id h1{margin:0;font-size:clamp(24px,2.7vw,34px);line-height:1.1}
  .gb-head-id .lede{margin:4px 0 0;overflow-wrap:anywhere}
  .gb-hero-desc{margin:0;font-size:13px;color:var(--text-secondary);line-height:1.45;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .gb-summary{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:10px 24px;padding:11px 16px;border:1px solid var(--border-subtle);border-radius:12px;background:var(--bg-card)}
  .gb-sum-title{margin:0;font-size:11px;letter-spacing:.08em;text-transform:uppercase;color:var(--text-secondary)}
  .gb-sum-grid{display:flex;flex-wrap:wrap;gap:10px 28px;margin:0}
  .gb-sum-grid>div{display:flex;align-items:baseline;gap:8px;font-size:13px}
  .gb-sum-grid dt{color:var(--text-muted);font-size:12px}
  .gb-sum-grid dd{margin:0;font-weight:600;color:var(--text-strong)}
  .gb-core-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:16px;align-items:start}
  .crumbs{display:flex;align-items:center;gap:2px;font-size:12px;color:var(--text-muted);margin:0 0 8px -8px}.crumbs .quiet{padding:4px 8px;font-size:12px}.crumb-cur{padding:4px 6px;color:var(--text-secondary);font-weight:600}
  .gb-game-scroll{flex:1;min-height:0;overflow:auto;padding-top:4px}
  .gb-err{margin:0 0 12px;padding:10px 14px;border-radius:10px;border:1px solid var(--danger-border);background:var(--danger-bg);color:var(--danger-text);font-size:13px}
  .gb-note{font-size:13px;color:var(--text-muted)}
  .gb-rm-plan,.gb-plan{margin:0 0 14px;padding:13px 16px;border-radius:12px;border:1px solid var(--danger-border);background:var(--danger-bg);display:grid;gap:8px}
  .gb-plan{border-color:var(--accent-soft-border);background:var(--accent-soft-bg)}
  .gb-rm-plan p,.gb-plan p{margin:0;font-size:12.5px;color:var(--text-secondary);line-height:1.5}
  .gb-plan-dest{display:flex;flex-wrap:wrap;gap:12px;align-items:flex-end}
  .gb-plan-dest label{display:grid;gap:4px;font-size:12px;color:var(--text-secondary)}
  .gb-plan-dest input[type=text]{font:inherit;font-size:12.5px;color:var(--text);background:var(--bg-input);border:1px solid var(--border-strong);border-radius:7px;padding:6px 10px;min-width:220px}
  .gb-check{display:flex !important;flex-direction:row !important;align-items:center;gap:6px;cursor:pointer}
  .gb-rm-btns{display:flex;gap:8px;margin-top:4px}
  .gb-main{flex:1;display:flex;flex-direction:column;min-height:0;min-width:0}
  .gb-hero-shell .tabs{border-top:1px solid var(--border-subtle);border-bottom:0;margin:0;padding:0 18px}
  .tabs{display:flex;gap:4px;overflow-x:auto;scrollbar-width:none;border-bottom:1px solid var(--border);margin:0 0 16px}
  .tabs [role=tab]{flex:none;position:relative;padding:11px 14px;font-size:13.5px;color:var(--text-secondary);background:transparent;border-radius:8px 8px 0 0;display:inline-flex;align-items:center;gap:7px}
  .tabs [role=tab]:hover{color:var(--text);background:var(--bg-card)}.tabs [role=tab].current{color:var(--accent);box-shadow:inset 0 -2px 0 var(--accent-solid)}
  .gb-tab-n{font-size:11px;padding:1px 6px;border-radius:999px;background:var(--bg-card);color:var(--text-secondary)}
  .tab-dot{display:inline-block;width:7px;height:7px;border-radius:50%;background:var(--warn-text)}
  .gb-scroll{display:grid;gap:14px;padding-bottom:28px}
  .gb-pin-bar{display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;padding:10px 14px;border-radius:10px;background:var(--bg-card);border:1px solid var(--border-subtle)}
  .gb-pin-info{display:grid;gap:2px}
  .gb-pin-info strong{font-size:13px;color:var(--text)}
  .gb-pin-info small{font-size:11.5px;color:var(--text-muted)}
  .gb-pin-btns{display:flex;gap:6px}
  .gb-file-bar{display:flex;gap:8px;align-items:center;flex-wrap:wrap}
  .gb-file-bar input[type=search]{flex:1;min-width:160px;font:inherit;font-size:13px;color:var(--text);background:var(--bg-input);border:1px solid var(--border-strong);border-radius:9px;padding:8px 12px}
  .gb-file-bar select{font:inherit;font-size:12.5px;color:var(--text);background:var(--bg-input);border:1px solid var(--border-strong);border-radius:9px;padding:7px 10px}
  .quiet.active-btn{background:var(--accent-soft-bg);color:var(--accent);border-color:var(--accent-soft-border)}
  .sr{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0)}
  .gb-card{background:transparent;border:0;border-radius:0;padding:0;display:grid;gap:10px}
  .gb-card + .gb-card{padding-top:18px;border-top:1px solid var(--border-subtle)}
  .gb-card.warn{padding:14px 16px;border-radius:12px;border:1px solid var(--warn-border);background:var(--warn-bg)}
  .gb-card h3{margin:0;font-size:14.5px}
  .gb-folder-head{display:flex;justify-content:space-between;align-items:baseline;gap:12px}
  .gb-folder-head small{font-size:12px;color:var(--text-muted)}
  .gb-subh{margin:6px 0 0;font-size:11.5px;letter-spacing:.05em;text-transform:uppercase;color:var(--text-secondary)}
  .gb-warn-text{margin:0;font-size:13px;color:var(--warn-text);line-height:1.5}
  .gb-sub{margin:0;font-size:12.5px;color:var(--text-muted);line-height:1.5}
  .gb-list,.gb-rom-list,.gb-save-list{list-style:none;margin:0;padding:0;display:grid;gap:6px}
  .gb-rom-list,.gb-save-list{border:1px solid var(--border-subtle);border-radius:10px;background:var(--bg-card);gap:0}
  .gb-list li{display:flex;justify-content:space-between;align-items:center;gap:12px;padding:9px 12px;border-radius:9px;background:var(--bg-app);border:1px solid var(--bg-hover);font-size:13px}
  .gb-list small{display:block;font-size:11.5px;color:var(--text-muted);margin-top:2px}
  .gb-rom-list li,.gb-save-list li{border-bottom:1px solid var(--bg-hover)}
  .gb-rom-list li:last-child,.gb-save-list li:last-child{border:0}
  .gb-rom-row{display:flex;align-items:center;gap:9px;padding:8px 12px;font-size:12.5px}
  .gb-rom-row.active-game{background:var(--accent-soft-bg)}
  .gb-rom-main{flex:1;min-width:0;display:flex;align-items:center;gap:9px;background:transparent;padding:0;text-align:left;color:inherit;font:inherit;cursor:pointer}
  .gb-rom-main:hover .gb-rom-name{color:var(--accent)}
  .gb-rom-row input[type=checkbox]{flex:none;accent-color:var(--accent);width:15px;height:15px}
  .gb-save-list li{display:flex;align-items:center;gap:9px;padding:9px 12px;font-size:12.5px;cursor:default}
  .gb-view-toggle{display:inline-flex;background:var(--bg-input);border:1px solid var(--border-strong);border-radius:8px;padding:2px;gap:2px;flex:none}
  .gb-view-toggle button{background:transparent;color:var(--text-muted);border-radius:6px;padding:5px 10px;font-size:12px}
  .gb-view-toggle button.active{background:var(--bg-hover);color:var(--accent)}
  .gb-fi{flex:none;display:inline-grid;place-items:center;width:28px;height:28px;border-radius:6px;background:var(--bg-card);color:var(--accent);overflow:hidden}
  .gb-thumb{width:100%;height:100%;object-fit:cover;display:block}
  .gb-genre{font-size:11px}
  .gb-art-btn{flex:none;padding:2px 8px;font-size:11px;background:var(--bg-card);color:var(--text-secondary);border:1px solid var(--border-strong);border-radius:6px;opacity:0;transition:opacity .12s ease}
  .gb-rom-row:hover .gb-art-btn,.gb-art-btn:focus-visible{opacity:1;color:var(--accent);border-color:var(--accent)}
  .gb-rom-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(156px,1fr));gap:14px}
  .gb-rom-card{background:var(--bg-card);border:1px solid var(--border-subtle);border-radius:10px;overflow:hidden;display:flex;flex-direction:column;transition:border-color .14s ease}
  .gb-rom-card.selected,.gb-rom-card.active-game{border-color:var(--accent);background:var(--accent-soft-bg)}
  .gb-rom-cover{position:relative;width:100%;aspect-ratio:1/1;background:var(--bg-sidebar);overflow:hidden}
  .gb-cover-hit{width:100%;height:100%;padding:0;background:transparent;display:grid;place-items:center;cursor:pointer}
  .gb-rom-cover img{width:100%;height:100%;object-fit:cover;display:block}
  .gb-cover-fallback{color:var(--text-faint)}
  .gb-card-pick{position:absolute;top:8px;left:8px;width:16px;height:16px;accent-color:var(--accent);cursor:pointer;z-index:2}
  .gb-card-art{position:absolute;top:8px;right:8px;padding:2px 8px;font-size:11px;background:color-mix(in srgb,var(--bg-surface) 92%,transparent);color:var(--text-strong);border:1px solid var(--border-strong);border-radius:6px;opacity:0;transition:opacity .12s ease;z-index:2}
  .gb-rom-card:hover .gb-card-art,.gb-rom-card:focus-within .gb-card-art{opacity:1}
  .gb-card-art:hover{border-color:var(--accent);color:var(--accent)}
  .gb-rom-card-meta{display:grid;gap:2px;min-width:0;padding:8px 10px 10px;background:transparent;text-align:left;font:inherit;cursor:pointer}
  .gb-rom-card-meta strong{font-size:12.5px;color:var(--text);display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;line-height:1.3}
  .gb-rom-card-meta small{font-size:11px;color:var(--text-muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .gb-rom-name{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:var(--text)}
  .gb-save-main{flex:1;min-width:0;display:grid;gap:2px}
  .gb-save-main strong{font-size:13px;color:var(--text);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .gb-save-main small{font-size:11px;color:var(--text-muted);overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .gb-rom-size{width:68px;text-align:right;color:var(--text-secondary);flex:none}
  .gb-rom-date{width:92px;text-align:right;color:var(--text-muted);font-size:11.5px;flex:none}
  .gb-unmatched-bar{display:grid;gap:8px;justify-items:start}
  .gb-empty{display:grid;justify-items:center;text-align:center;gap:8px;padding:28px 20px;border:1px dashed var(--border-strong);border-radius:12px;background:var(--bg-app)}
  .gb-empty.compact{padding:22px 18px}
  .gb-empty-ic{width:40px;height:40px;border-radius:12px;background:var(--bg-card);border:1px solid var(--border);color:var(--accent);display:grid;place-items:center;font-weight:700}
  .gb-empty strong{font-size:14px;color:var(--text)}
  .gb-empty p{margin:0;max-width:420px;font-size:12.5px;color:var(--text-muted);line-height:1.55}
  .gb-side{background:var(--bg-surface);border:1px solid var(--border);border-radius:12px;overflow:hidden;display:grid;align-content:start}
  .gb-side-body{padding:16px;display:grid;gap:12px}
  .gb-side-remove{padding-top:10px;border-top:1px solid var(--border-subtle)}
  .danger-quiet{background:none;border:1px solid var(--danger-border);color:var(--danger-text);border-radius:8px;padding:7px 12px;font:inherit;font-size:12.5px;cursor:pointer}
  .danger-quiet:hover{background:var(--danger-bg)}
  .gb-art-wrap{position:relative;background:var(--bg-sidebar);border-bottom:1px solid var(--border)}
  .gb-banner{display:block;width:100%;aspect-ratio:16/7;object-fit:cover;background:var(--bg-sidebar)}
  .gb-art-edit{position:absolute;right:8px;bottom:8px;padding:4px 10px;font-size:11.5px;background:color-mix(in srgb,var(--bg-surface) 92%,transparent);color:var(--text-strong);border:1px solid var(--border-strong);border-radius:7px;opacity:0;transition:opacity .15s ease}
  .gb-art-wrap:hover .gb-art-edit,.gb-art-wrap:focus-within .gb-art-edit{opacity:1}
  .gb-art-edit:hover{border-color:var(--accent);color:var(--accent)}
  .gb-side-title strong{display:block;font-size:15px}.gb-side-title small{font-size:12px;color:var(--text-muted)}
  .gb-desc{margin:0;font-size:12.5px;color:var(--text-secondary);line-height:1.55}
  .gb-dl{display:grid;gap:8px;margin:0}.gb-dl>div{display:flex;justify-content:space-between;gap:12px;font-size:12.5px}
  .gb-dl dt{color:var(--text-muted)}.gb-dl dd{margin:0;color:var(--text);text-align:right;overflow-wrap:anywhere}
  .gb-side h4{margin:4px 0 0;font-size:11px;letter-spacing:.08em;text-transform:uppercase;color:var(--text-secondary)}
  .gb-targets{list-style:none;margin:0;padding:0;display:grid;gap:6px}
  .gb-targets li{display:flex;justify-content:space-between;align-items:center;gap:8px;padding:7px 10px;border-radius:8px;background:var(--bg-app);border:1px solid var(--bg-hover);font-size:12.5px}
  .gb-targets small{display:block;font-size:11px;color:var(--text-muted)}
  @media(max-width:820px){.gb-head-card{flex-direction:column-reverse;align-items:stretch}.gb-head-art{width:100%;max-width:none}}
  @media(max-width:720px){.gb-rom-date{display:none}}
</style>

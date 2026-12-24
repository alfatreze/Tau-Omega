<script lang="ts">
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, EmptyState, Icon, Tabs } from '@ui';
  import type {
    CardBindingRecord,
    DerivationRecipe,
    EnricherConfig,
    LibraryCollectionRecord,
    LibrarySourceConfig,
    OfflineIntentRecord,
    SyncPatchRecipe,
    TrashQuarantineRecord,
    VaultItemRecord,
  } from './generated';
  import {
    cardListBindings,
    librarySourcesList,
    librarySourcesUpsert,
    offlineIntentDismiss,
    offlineIntentList,
    rommConnectAndSync,
    vaultCollectionsList,
    vaultEnricherConfigGet,
    vaultListDerivations,
    vaultListItems,
    vaultModMetaList,
    vaultSyncRecipeList,
    vaultTrashList,
    type ModMetadataRecord,
  } from './tau-api';
  import { groupGameEntries } from './gameVariants';
  import LibraryPlatformsView, { type LibraryPlatformSummary } from './LibraryPlatformsView.svelte';
  import LibraryMovedFiles from './LibraryMovedFiles.svelte';
  import LibraryPlatformDetail from './LibraryPlatformDetail.svelte';
  import LibraryCollectionsView from './LibraryCollectionsView.svelte';
  import LibraryFilesView from './LibraryFilesView.svelte';
  import ImportReview from './ImportReview.svelte';
  import {
    ALL_CATALOG_PLATFORMS,
    normalizePlatformIdForCoreMatch,
    resolvePlatformMeta,
  } from './platformCatalog';
  import { coresTreeStore } from './coresStore';
  import {
    activeVaultScan,
    cancelVaultScan,
    pauseVaultScan,
    resumeVaultScan,
    startVaultScan,
  } from './vaultScanStore';
  import {
    activeVaultEnrich,
    cancelVaultEnrich,
    startVaultEnrich,
  } from './vaultEnrichStore';
  import { enqueueBackgroundLibrarySync, enrichQueueStats } from './gameArtStore';
  import { findVaultDuplicates, type DuplicateSummary } from './vaultDuplicates';
  import { cardBindingStore, refreshOfflineReconcile } from './systemStore';
  import { errorMessage } from './backend';
  import { bytesWithTracks, comparable, discIndex, isTrack, loadDiscs } from './discSetsStore';

  export let openLibrarySettings: () => void = () => {};
  export let resetTick = 0;
  export let initialPlatformId = '';
  export let initialGroupKey = '';
  export let initialTopTab: '' | 'platforms' | 'collections' | 'files' = '';
  export let navigateTick = 0;

  let sources: LibrarySourceConfig[] = [];
  let items: VaultItemRecord[] = [];
  let modMetadataList: ModMetadataRecord[] = [];
  let derivations: DerivationRecipe[] = [];
  let syncRecipes: SyncPatchRecipe[] = [];
  let trashItems: TrashQuarantineRecord[] = [];
  let collections: LibraryCollectionRecord[] = [];
  let enricherConfig: EnricherConfig | null = null;
  let bindings: CardBindingRecord[] = [];
  let queuedIntents: OfflineIntentRecord[] = [];
  let loading = true;
  let computeHashes = false;
  let notice = '';
  let intentBusy = false;
  let initialSweepTriggered = false;
  let postScanDuplicateBanner: DuplicateSummary | null = null;
  let filesInitialScope: 'unrecognized' | 'all' | 'folders' | 'duplicates' | 'trash' | null = null;
  let filesScopeTick = 0;

  let topTab: 'platforms' | 'collections' | 'files' = 'platforms';
  let selectedPlatformId = '';
  let selectedInitialGroupKey = '';
  let lastResetTick = resetTick;
  $: if (resetTick !== lastResetTick) {
    lastResetTick = resetTick;
    selectedPlatformId = '';
    selectedInitialGroupKey = '';
    topTab = 'platforms';
  }

  let lastNavigateTick = navigateTick;
  let pendingGroupLookupKey = '';
  $: if (navigateTick !== lastNavigateTick) {
    lastNavigateTick = navigateTick;
    if (initialTopTab) {
      topTab = initialTopTab;
      if (initialTopTab !== 'platforms') {
        selectedPlatformId = '';
        selectedInitialGroupKey = '';
      }
    }
    if (initialPlatformId) {
      topTab = 'platforms';
      selectedPlatformId = normalizePlatformIdForCoreMatch(initialPlatformId);
      pendingGroupLookupKey = initialGroupKey;
      const found = initialGroupKey
        ? allGroupedTitles.find(
            (g) => g.key === initialGroupKey || g.variants.some((v) => v.relPath === initialGroupKey),
          )
        : undefined;
      selectedInitialGroupKey = found ? found.key : initialGroupKey;
    }
  }
  $: if (pendingGroupLookupKey && allGroupedTitles.length > 0) {
    const found = allGroupedTitles.find(
      (g) =>
        g.key === pendingGroupLookupKey ||
        g.variants.some((v) => v.relPath === pendingGroupLookupKey),
    );
    if (found) {
      selectedInitialGroupKey = found.key;
      pendingGroupLookupKey = '';
    }
  }

  let showRommForm = false;
  /** Open from first-time setup; kept outside it, since a first import ends the setup screen. */
  let importOpen = false;
  let rommName = 'Home RomM';
  let rommUrl = '';
  let rommUser = '';
  let rommToken = '';
  let rommBusy = false;
  let rommNotice = '';

  function fileNameOnly(p: string): string {
    return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
  }

  function formatDuration(ms: number): string {
    const secs = Math.max(0, Math.round(ms / 1000));
    if (secs < 60) return `${secs}s`;
    const mins = Math.floor(secs / 60);
    const rem = secs % 60;
    return rem ? `${mins}m ${rem}s` : `${mins}m`;
  }

  function fmtBytes(bytes: number): string {
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function scanProgressPercent(p: import('./types').VaultScanProgress | null): number | null {
    if (!p) return null;
    if (p.phase === 'done' || p.phase === 'saving') return 100;
    if (p.phase === 'hashing') {
      if (p.bytes_total > 0) return Math.min(99, Math.round((p.bytes_done / p.bytes_total) * 100));
      if (p.items_total > 0) return Math.min(99, Math.round((p.items_done / p.items_total) * 100));
    }
    if (p.top_dirs_total > 0) {
      return Math.min(95, Math.round((p.top_dirs_done / p.top_dirs_total) * 100));
    }
    return null;
  }

  function scanPhaseLabel(phase: string): string {
    if (phase === 'discovering') return 'Looking for games';
    if (phase === 'hashing') return 'Taking fingerprints';
    if (phase === 'saving') return 'Saving';
    if (phase === 'cancelled') return 'Scan cancelled';
    return 'Complete';
  }

  async function refreshIntents() {
    queuedIntents = await offlineIntentList(null, false).catch(() => queuedIntents);
  }

  async function loadAll() {
    loading = true;
    notice = '';
    try {
      const [srcs, vaultRows, drvs, cardRows, intentRows, modMetas, recipes, trashRows, colRows, eCfg] = await Promise.all([
        librarySourcesList(),
        vaultListItems(null, null),
        vaultListDerivations(null),
        cardListBindings().catch(() => [] as CardBindingRecord[]),
        offlineIntentList(null, false).catch(() => [] as OfflineIntentRecord[]),
        vaultModMetaList(null).catch(() => [] as ModMetadataRecord[]),
        vaultSyncRecipeList(null, null).catch(() => [] as SyncPatchRecipe[]),
        vaultTrashList(null).catch(() => [] as TrashQuarantineRecord[]),
        vaultCollectionsList().catch(() => [] as LibraryCollectionRecord[]),
        vaultEnricherConfigGet().catch(() => null),
      ]);
      sources = srcs ?? [];
      await loadDiscs(vaultRows ?? []);
      items = vaultRows ?? [];
      derivations = drvs ?? [];
      bindings = cardRows ?? [];
      queuedIntents = intentRows ?? [];
      modMetadataList = modMetas ?? [];
      syncRecipes = recipes ?? [];
      trashItems = trashRows ?? [];
      collections = colRows ?? [];
      enricherConfig = eCfg;
      if (!initialSweepTriggered && items.length > 0) {
        initialSweepTriggered = true;
        startPostSyncCoverSweep(items);
      }
    } catch (err) {
      notice = `Could not open the library: ${errorMessage(err)}`;
    } finally {
      loading = false;
    }
  }

  function startPostSyncCoverSweep(vaultRows: VaultItemRecord[]) {
    const topGames = vaultRows.filter((it) => !it.parent_rel_path && !isTrack($discIndex, it) && !it.system_file && it.platform_id && it.is_recognized !== false);
    if (!topGames.length) return;
    const grouped = groupGameEntries(
      topGames.map((it) => {
        const pid = normalizePlatformIdForCoreMatch(it.platform_id);
        return {
          name: fileNameOnly(it.rel_path),
          relPath: `${it.source_id}:${it.rel_path}`,
          folderRel: '',
          bytes: it.bytes,
          modified: it.updated_at_unix,
          platformId: pid,
          platformName: resolvePlatformMeta(pid).name,
        };
      }),
    );
    enqueueBackgroundLibrarySync(
      grouped.map((g) => ({
        platformId: g.platformId,
        romName: fileNameOnly(g.primary.relPath),
      })),
    );
  }

  function openDuplicatesReview() {
    selectedPlatformId = '';
    selectedInitialGroupKey = '';
    topTab = 'files';
    filesInitialScope = 'duplicates';
    filesScopeTick += 1;
    postScanDuplicateBanner = null;
  }

  onMount(() => {
    void loadAll();
  });

  $: scanProgress = $activeVaultScan.progress;
  $: scanPct = scanProgressPercent(scanProgress);
  $: primaryLocalSource = sources.find((s) => s.kind === 'local_vault') ?? null;
  $: isInitialFullScan = $activeVaultScan.running && items.length === 0;

  async function addLocalFolder() {
    notice = '';
    try {
      const picked = await open({ directory: true, multiple: false, title: 'Choose your games folder' });
      const folder = typeof picked === 'string' ? picked : null;
      if (!folder) return;
      const folderName = folder.split(/[/\\]/).filter(Boolean).pop() ?? 'My games';
      const id = `local-${folderName.toLowerCase().replace(/[^a-z0-9]+/g, '-')}-${Date.now().toString(36)}`;
      const cfg: LibrarySourceConfig = {
        id,
        kind: 'local_vault',
        name: folderName,
        location: folder,
        enabled: true,
        capabilities: {
          offline_available: true,
          supports_collections: true,
          supports_saves_sync: true,
          requires_auth: false,
        },
      };
      await librarySourcesUpsert(cfg);
      await loadAll();
      await scanSource(cfg);
    } catch (err) {
      notice = `Could not add folder: ${errorMessage(err)}`;
    }
  }

  const scanSource = (src: LibrarySourceConfig | null) => scanFolders(src ? [src] : []);

  const rescanAll = () => scanFolders(sources.filter((s) => s.kind === 'local_vault' && s.enabled));

  async function scanFolders(folders: LibrarySourceConfig[]) {
    if (!folders.length || $activeVaultScan.running) return;
    notice = '';
    let count = 0;
    const done: string[] = [];
    const failed: string[] = [];
    for (const src of folders) {
      const scanned = await startVaultScan(src, { fingerprints: computeHashes }, async () => {
        await loadAll();
      });
      if (scanned) {
        count += scanned.length;
        done.push(src.id);
      } else if ($activeVaultScan.cancelled) {
        notice = 'Scan cancelled.';
        return;
      } else if ($activeVaultScan.error) {
        failed.push(folders.length > 1 ? `${src.name}: ${$activeVaultScan.error}` : $activeVaultScan.error);
      }
    }
    const parts: string[] = [];
    if (done.length) {
      startPostSyncCoverSweep(items);
      const dups = findVaultDuplicates(comparable($discIndex, items));
      postScanDuplicateBanner = dups.groupCount > 0 ? dups : null;
      const from = folders.length > 1 ? ` from ${done.length} folder${done.length === 1 ? '' : 's'}` : '';
      const found = dups.groupCount > 0 ? ` · Found ${dups.groupCount} duplicate group${dups.groupCount === 1 ? '' : 's'}` : '';
      parts.push(`Scanned ${count} item${count === 1 ? '' : 's'}${from} into your library${found}.`);
      if (enricherConfig?.run_after_scan) {
        void runEnrichPass(done.length === 1 ? done[0] : null);
      }
    }
    if (failed.length) parts.push(`Scan failed: ${failed.join(' · ')}`);
    notice = parts.join(' ');
  }

  async function runEnrichPass(sourceId: string | null = null) {
    const rep = await startVaultEnrich({
      sourceId,
      onComplete: async () => {
        await loadAll();
      },
    });
    if (rep) {
      if (rep.cancelled) {
        notice = 'Cancelled.';
      } else {
        notice = `Done: ${rep.headers_enriched} files read, ${rep.hashes_computed} fingerprints, ${rep.mods_linked} mods linked, ${rep.artwork_fetched} covers.`;
      }
    } else if ($activeVaultEnrich.error) {
      notice = `Could not fill in the details: ${$activeVaultEnrich.error}`;
    }
  }

  async function connectRomm() {
    if (!rommUrl.trim()) {
      rommNotice = 'Enter a RomM server URL (http:// or https://).';
      return;
    }
    rommBusy = true;
    rommNotice = '';
    try {
      const cleanName = rommName.trim() || 'RomM Server';
      const id = `romm-${cleanName.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
      const res = await rommConnectAndSync({
        sourceId: id,
        name: cleanName,
        baseUrl: rommUrl.trim(),
        username: rommUser.trim() || null,
        secretToken: rommToken.trim() || null,
      });
      rommNotice = `Connected to ${res.source.name}: ${res.items_synced} items across ${res.platforms_count} platforms.`;
      rommToken = '';
      showRommForm = false;
      await loadAll();
      startPostSyncCoverSweep(items);
      const dups = findVaultDuplicates(comparable($discIndex, items));
      if (dups.groupCount > 0) postScanDuplicateBanner = dups;
    } catch (err) {
      rommNotice = `RomM sync failed: ${errorMessage(err)}`;
    } finally {
      rommBusy = false;
    }
  }

  async function dismissQueuedIntent(intent: OfflineIntentRecord) {
    intentBusy = true;
    try {
      await offlineIntentDismiss(intent.id);
      queuedIntents = await offlineIntentList(null, false);
      if ($cardBindingStore?.card_key === intent.card_key) {
        await refreshOfflineReconcile(intent.card_key);
      }
    } catch (err) {
      notice = `Could not remove this from the waiting list: ${errorMessage(err)}`;
    } finally {
      intentBusy = false;
    }
  }

  $: vaultByKey = new Map(items.map((it) => [`${it.source_id}:${it.rel_path}`, it]));
  $: modMetaByKey = new Map(modMetadataList.map((m) => [`${m.source_id}:${m.rel_path}`, m]));

  $: unrecognizedCount = items.filter((it) => !it.system_file && !isTrack($discIndex, it) && (!it.is_recognized || !it.platform_id)).length;
  $: duplicateSummary = findVaultDuplicates(comparable($discIndex, items));

  $: topLevelGameItems = items.filter((it) => !it.parent_rel_path && !isTrack($discIndex, it) && !it.system_file && it.platform_id && it.is_recognized !== false);
  $: modItems = items.filter((it) => !!it.parent_rel_path);

  $: allGroupedTitles = groupGameEntries(
    topLevelGameItems.map((it) => {
      const pid = normalizePlatformIdForCoreMatch(it.platform_id);
      return {
        name: fileNameOnly(it.rel_path),
        relPath: `${it.source_id}:${it.rel_path}`,
        folderRel: '',
        bytes: bytesWithTracks($discIndex, it),
        modified: it.updated_at_unix,
        platformId: pid,
        platformName: resolvePlatformMeta(pid).name,
      };
    }),
  );

  $: cardCoreMap = (() => {
    const map = new Map<string, string[]>();
    for (const node of $coresTreeStore) {
      const canon = normalizePlatformIdForCoreMatch(node.platform.id);
      if (!node.cores.length) continue;
      const list = map.get(canon) ?? [];
      for (const c of node.cores) {
        const label = c.shortname || c.id;
        if (!list.includes(label)) list.push(label);
      }
      map.set(canon, list);
    }
    if ($cardBindingStore?.hardware_id === 'dspico') {
      const list = map.get('nds') ?? [];
      if (!list.includes('Pico Loader')) list.push('Pico Loader');
      map.set('nds', list);
    }
    return map;
  })();

  $: platformSummaries = (() => {
    const map = new Map<string, LibraryPlatformSummary>();

    for (const meta of ALL_CATALOG_PLATFORMS) {
      const canon = normalizePlatformIdForCoreMatch(meta.id);
      const matchedCores = cardCoreMap.get(canon) ?? cardCoreMap.get(meta.id) ?? [];
      map.set(canon, {
        id: canon,
        name: meta.name,
        shortName: meta.shortName,
        manufacturer: meta.manufacturer,
        category: meta.category,
        year: meta.year,
        aliases: meta.aliases,
        folders: [],
        titleCount: 0,
        romCount: 0,
        totalBytes: 0,
        cardReady: matchedCores.length > 0,
        installedCoreCount: matchedCores.length,
        matchedCores,
      });
    }

    const foldersByPlat = new Map<string, Set<string>>();
    for (const g of allGroupedTitles) {
      const pid = g.platformId;
      let summary = map.get(pid);
      if (!summary) {
        const meta = resolvePlatformMeta(pid);
        const matchedCores = cardCoreMap.get(pid) ?? [];
        summary = {
          id: pid,
          name: meta.name,
          shortName: meta.shortName,
          manufacturer: meta.manufacturer,
          category: meta.category,
          year: meta.year,
          aliases: meta.aliases,
          folders: [],
          titleCount: 0,
          romCount: 0,
          totalBytes: 0,
          cardReady: matchedCores.length > 0,
          installedCoreCount: matchedCores.length,
          matchedCores,
        };
        map.set(pid, summary);
      }
      summary.titleCount += 1;
      summary.romCount += g.variants.length;
      summary.totalBytes += g.totalBytes;

      let fset = foldersByPlat.get(pid);
      if (!fset) {
        fset = new Set<string>();
        foldersByPlat.set(pid, fset);
      }
      for (const v of g.variants) {
        const rawRel = vaultByKey.get(v.relPath)?.rel_path ?? '';
        const firstSeg = rawRel.split(/[/\\]/).filter(Boolean)[0];
        if (firstSeg) fset.add(firstSeg);
      }
    }

    for (const [pid, fset] of foldersByPlat.entries()) {
      const summary = map.get(pid);
      if (summary) summary.folders = [...fset];
    }

    return [...map.values()];
  })();

  $: selectedPlatform = selectedPlatformId
    ? (platformSummaries.find((p) => p.id === selectedPlatformId) ?? null)
    : null;

  $: selectedPlatformGroups = selectedPlatform
    ? allGroupedTitles.filter((g) => g.platformId === selectedPlatform.id)
    : [];

  $: selectedPlatformItems = selectedPlatform
    ? items.filter((it) => normalizePlatformIdForCoreMatch(it.platform_id) === selectedPlatform.id)
    : [];
</script>

<section class="page libv" aria-labelledby="libv-title">
  {#if isInitialFullScan && scanProgress}
    <section class="libv-scan-full" data-testid="vault-scan-fullview" aria-labelledby="libv-scan-title">
      <div class="scan-full-head">
        <div>
          <p class="eyebrow">INITIAL LIBRARY SCAN</p>
          <h1 id="libv-scan-title">Scanning {scanProgress.source_name}</h1>
          <p class="mono scan-loc">{scanProgress.location}</p>
        </div>
        <Badge tone={scanProgress.paused ? 'warn' : 'accent'} size="md">
          {scanProgress.paused ? 'Paused' : scanPhaseLabel(scanProgress.phase)}
        </Badge>
      </div>

      <ol class="scan-steps" aria-label="Scan stages">
        <li class:active={scanProgress.phase === 'discovering'} class:done={scanProgress.phase === 'hashing' || scanProgress.phase === 'saving' || scanProgress.phase === 'done'}>
          1. Looking for games
        </li>
        {#if scanProgress.compute_hashes}
          <li class:active={scanProgress.phase === 'hashing'} class:done={scanProgress.phase === 'saving' || scanProgress.phase === 'done'}>
            2. Taking fingerprints
          </li>
        {/if}
        <li class:active={scanProgress.phase === 'saving'} class:done={scanProgress.phase === 'done'}>
          {scanProgress.compute_hashes ? '3. Saving' : '2. Saving'}
        </li>
      </ol>

      <div class="scan-bar-wrap">
        <div
          class="scan-progress-track"
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={scanPct ?? undefined}
        >
          <div
            class="scan-progress-fill"
            class:indeterminate={scanPct === null}
            style={`width: ${scanPct ?? 35}%`}
          ></div>
        </div>
        <div class="scan-bar-meta">
          <span>{scanPct !== null ? `${scanPct}%` : 'Estimating total…'}</span>
          <span>
            {#if scanProgress.paused}
              Paused
            {:else if scanProgress.eta_seconds === null}
              Estimated time remaining: Estimating…
            {:else if scanProgress.eta_seconds === 0}
              Estimated time remaining: Less than a second
            {:else}
              Estimated time remaining: ~{formatDuration(scanProgress.eta_seconds * 1000)}
            {/if}
          </span>
        </div>
      </div>

      <dl class="scan-metrics" aria-label="Live scan statistics">
        <div>
          <dt>Folders scanned</dt>
          <dd>{scanProgress.dirs_scanned}{#if scanProgress.top_dirs_total > 0} <small>({scanProgress.top_dirs_done}/{scanProgress.top_dirs_total} groups)</small>{/if}</dd>
        </div>
        <div>
          <dt>Files inspected</dt>
          <dd>{scanProgress.files_seen}</dd>
        </div>
        <div>
          <dt>ROMs found</dt>
          <dd>{scanProgress.roms_found}</dd>
        </div>
        <div>
          <dt>Data size</dt>
          <dd>{fmtBytes(scanProgress.bytes_total)}</dd>
        </div>
        <div>
          <dt>Elapsed</dt>
          <dd>{formatDuration(scanProgress.elapsed_ms)}</dd>
        </div>
        <div>
          <dt>{scanProgress.paused ? 'Status' : 'Estimated remaining'}</dt>
          <dd>
            {#if scanProgress.paused}
              Paused
            {:else if scanProgress.eta_seconds === null}
              Estimating…
            {:else}
              ~{formatDuration(scanProgress.eta_seconds * 1000)}
            {/if}
          </dd>
        </div>
      </dl>

      {#if scanProgress.current_path}
        <p class="scan-current mono" title={scanProgress.current_path}>Current: {scanProgress.current_path}</p>
      {/if}

      <div class="scan-full-actions">
        {#if scanProgress.paused}
          <Button variant="primary" size="md" on:click={resumeVaultScan}>Resume scan</Button>
        {:else}
          <Button variant="secondary" size="md" on:click={pauseVaultScan}>Pause scan</Button>
        {/if}
        <Button variant="ghost" size="md" on:click={cancelVaultScan}>Cancel scan</Button>
      </div>
    </section>
  {:else if sources.length === 0 && !loading}
    <section class="libv-setup" data-testid="library-first-use-setup" aria-labelledby="libv-title">
      <header class="libv-setup-head">
        <p class="eyebrow">GAME LIBRARY</p>
        <h1 id="libv-title">Set up your Library</h1>
        <p class="lede">Where are your games? You can add more folders later in <strong>Settings, Library</strong>.</p>
      </header>

      <div class="setup-cards">
        <article class="setup-card" data-testid="setup-local-card">
          <div class="setup-card-icon"><Icon name="hard-drive" size={22} /></div>
          <div class="setup-card-body">
            <h2>A folder with games</h2>
            <p>Tau Omega lists what is in the folder. Your files stay where they are.</p>
            <label class="hash-toggle">
              <input type="checkbox" bind:checked={computeHashes} />
              <span>Also take a fingerprint of every file (slower; helps find duplicates)</span>
            </label>
          </div>
          <div class="setup-card-actions">
            <Button variant="primary" size="md" on:click={addLocalFolder}>
              <Icon name="folder" size={14} />
              Choose a folder
            </Button>
          </div>
        </article>

        <article class="setup-card" data-testid="setup-import-card">
          <div class="setup-card-icon"><Icon name="download-simple" size={22} /></div>
          <div class="setup-card-body">
            <h2>A mixed folder</h2>
            <p>See what is in it and choose what comes in. Then copy, move or leave the files.</p>
          </div>
          <div class="setup-card-actions">
            <Button variant="secondary" size="md" on:click={() => (importOpen = true)}>Import files…</Button>
          </div>
        </article>

        <article class="setup-card" data-testid="setup-romm-card">
          <div class="setup-card-icon"><Icon name="desktop-tower" size={22} /></div>
          <div class="setup-card-body">
            <h2>A RomM server</h2>
            <p>Browse the games on a RomM server you run. Your password is kept in this computer’s password store.</p>
          </div>
          <div class="setup-card-actions">
            <Button variant="secondary" size="md" on:click={() => (showRommForm = !showRommForm)}>
              {showRommForm ? 'Close RomM setup' : 'Connect RomM'}
            </Button>
          </div>
          {#if showRommForm}
            <div class="romm-form setup-romm-form" role="region" aria-label="Connect RomM server">
              <div class="romm-grid">
                <label>
                  <span>Server label</span>
                  <input type="text" aria-label="RomM server label" bind:value={rommName} placeholder="Home RomM" />
                </label>
                <label>
                  <span>Server URL</span>
                  <input type="text" aria-label="RomM server URL" bind:value={rommUrl} placeholder="https://romm.local" />
                </label>
                <label>
                  <span>Username (optional)</span>
                  <input type="text" aria-label="RomM username" bind:value={rommUser} placeholder="abel" />
                </label>
                <label>
                  <span>API token / password</span>
                  <input type="password" aria-label="RomM API token" bind:value={rommToken} placeholder="Kept in this computer’s password store" />
                </label>
              </div>
              <div class="romm-actions">
                <Button variant="primary" size="sm" disabled={rommBusy} on:click={connectRomm}>
                  {rommBusy ? 'Syncing…' : 'Sync RomM library'}
                </Button>
                {#if rommNotice}<span class="libv-notice" role="status">{rommNotice}</span>{/if}
              </div>
            </div>
          {/if}
        </article>
      </div>
      {#if notice}
        <p class="libv-notice" role="status">{notice}</p>
      {/if}
    </section>
  {:else if selectedPlatform}
    {#if $activeVaultScan.running && scanProgress}
      <div class="libv-card scan-inline-banner" role="status" data-testid="vault-scan-banner">
        <div class="scan-bar-meta">
          <strong>
            Scanning {scanProgress.source_name}: {scanPhaseLabel(scanProgress.phase)}
            {#if scanProgress.paused} · Paused{/if}
          </strong>
          <span>
            {scanProgress.roms_found} ROMs · Elapsed {formatDuration(scanProgress.elapsed_ms)} ·
            {scanProgress.paused ? 'Paused' : scanProgress.eta_seconds === null ? 'Estimating…' : `~${formatDuration(scanProgress.eta_seconds * 1000)} left`}
          </span>
        </div>
        <div class="scan-progress-track">
          <div class="scan-progress-fill" class:indeterminate={scanPct === null} style={`width: ${scanPct ?? 35}%`}></div>
        </div>
        <div class="romm-actions">
          {#if scanProgress.paused}
            <Button variant="primary" size="xs" on:click={resumeVaultScan}>Resume scan</Button>
          {:else}
            <Button variant="secondary" size="xs" on:click={pauseVaultScan}>Pause scan</Button>
          {/if}
          <Button variant="ghost" size="xs" on:click={cancelVaultScan}>Cancel scan</Button>
        </div>
      </div>
    {/if}

    {#if $enrichQueueStats.active}
      {@const sweepPct = $enrichQueueStats.total ? Math.min(100, Math.round(($enrichQueueStats.completed / $enrichQueueStats.total) * 100)) : 8}
      <div class="metadata-sweep-banner" role="status" data-testid="metadata-sweep-banner">
        <div class="sweep-meta">
          <span class="sweep-dot" aria-hidden="true"></span>
          <span>
            Updating covers and details
            {#if $enrichQueueStats.activePlatform}
              · <strong>{resolvePlatformMeta($enrichQueueStats.activePlatform).shortName}</strong> prioritized
            {/if}
          </span>
          <small class="mono">{$enrichQueueStats.completed} / {$enrichQueueStats.total}</small>
        </div>
        <div class="sweep-track">
          <div class="sweep-fill" style={`width: ${sweepPct}%`}></div>
        </div>
      </div>
    {/if}

    <LibraryMovedFiles />
    {#if postScanDuplicateBanner && postScanDuplicateBanner.groupCount > 0}
      <div class="libv-card scan-dup-banner" role="status" data-testid="scan-duplicates-banner">
        <div class="scan-bar-meta">
          <strong>
            Found {postScanDuplicateBanner.groupCount} duplicate {postScanDuplicateBanner.groupCount === 1 ? 'group' : 'groups'}
          </strong>
          <span>
            {postScanDuplicateBanner.extraCopyCount} extra {postScanDuplicateBanner.extraCopyCount === 1 ? 'copy' : 'copies'} · {fmtBytes(postScanDuplicateBanner.reclaimableBytes)} reclaimable
          </span>
        </div>
        <div class="romm-actions">
          <Button variant="secondary" size="xs" on:click={openDuplicatesReview}>Review duplicates</Button>
          <Button variant="ghost" size="xs" on:click={() => (postScanDuplicateBanner = null)}>Dismiss</Button>
        </div>
      </div>
    {/if}

    {#if notice}
      <p class="libv-notice" role="status">{notice}</p>
    {/if}

    <LibraryPlatformDetail
      platform={selectedPlatform}
      groups={selectedPlatformGroups}
      platformItems={selectedPlatformItems}
      allItems={items}
      {modItems}
      {modMetaByKey}
      {vaultByKey}
      {sources}
      {derivations}
      {bindings}
      {queuedIntents}
      {syncRecipes}
      {collections}
      {trashItems}
      {enricherConfig}
      initialGroupKey={selectedInitialGroupKey}
      {primaryLocalSource}
      scanning={$activeVaultScan.running}
      onBack={() => { selectedPlatformId = ''; selectedInitialGroupKey = ''; }}
      onRescan={rescanAll}
      onOpenSettings={openLibrarySettings}
      onChanged={loadAll}
      onNotice={(msg) => (notice = msg)}
      onQueueRefresh={refreshIntents}
    />
  {:else}
    <header class="libv-head">
      <div>
        <p class="eyebrow">GAME LIBRARY</p>
        <h1 id="libv-title">Library</h1>
        <p class="lede">Your games by system, your collections, and the files behind them.</p>
      </div>
      <div class="libv-actions">
        {#if primaryLocalSource}
          <Button variant="secondary" on:click={rescanAll} disabled={$activeVaultScan.running}>
            <Icon name="hard-drive" size={14} />
            {$activeVaultScan.running ? 'Scanning…' : 'Rescan'}
          </Button>
        {/if}
        <Button variant="secondary" on:click={() => runEnrichPass(null)} disabled={$activeVaultEnrich.running || items.length === 0}>
          <Icon name="sparkle" size={14} />
          {$activeVaultEnrich.running ? 'Filling in…' : 'Fill in details'}
        </Button>
        <Button variant="ghost" on:click={() => loadAll()} disabled={loading}>
          <Icon name="arrow-clockwise" size={14} />
          Refresh
        </Button>
        <Button variant="ghost" on:click={openLibrarySettings}>
          <Icon name="gear" size={14} />
          Manage sources
        </Button>
      </div>
    </header>

    <Tabs
      idPrefix="lib-top"
      ariaLabel="Library views"
      items={[
        { id: 'platforms', label: 'Platforms' },
        { id: 'collections', label: 'Collections', count: collections.filter((c) => !c.is_builtin).length || undefined },
        { id: 'files', label: 'Files & Imports', count: (unrecognizedCount + duplicateSummary.groupCount + trashItems.length) || undefined },
      ]}
      value={topTab}
      onChange={(next) => (topTab = next === 'files' ? 'files' : next === 'collections' ? 'collections' : 'platforms')}
    />

    {#if $activeVaultEnrich.running && $activeVaultEnrich.progress}
      {@const ep = $activeVaultEnrich.progress}
      <div class="libv-card scan-inline-banner" role="status" data-testid="vault-enrich-banner">
        <div class="scan-bar-meta">
          <strong>Filling in covers and details</strong>
          <span>
            {ep.items_done}/{ep.items_total} · {ep.headers_enriched} files read · {ep.hashes_enriched} fingerprints · {ep.mods_linked} mods · {ep.artwork_fetched} covers
          </span>
        </div>
        <div class="scan-progress-track">
          <div
            class="scan-progress-fill"
            style={`width: ${ep.items_total ? Math.min(100, Math.round((ep.items_done / ep.items_total) * 100)) : 25}%`}
          ></div>
        </div>
        <div class="romm-actions">
          <Button variant="ghost" size="xs" on:click={cancelVaultEnrich}>Cancel</Button>
          {#if ep.current_item}
            <small class="mono">{ep.current_item}</small>
          {/if}
        </div>
      </div>
    {/if}

    {#if $activeVaultScan.running && scanProgress}
      <div class="libv-card scan-inline-banner" role="status" data-testid="vault-scan-banner">
        <div class="scan-bar-meta">
          <strong>
            Scanning {scanProgress.source_name}: {scanPhaseLabel(scanProgress.phase)}
            {#if scanProgress.paused} · Paused{/if}
          </strong>
          <span>
            {scanProgress.roms_found} ROMs · Elapsed {formatDuration(scanProgress.elapsed_ms)} ·
            {scanProgress.paused ? 'Paused' : scanProgress.eta_seconds === null ? 'Estimating…' : `~${formatDuration(scanProgress.eta_seconds * 1000)} left`}
          </span>
        </div>
        <div class="scan-progress-track">
          <div class="scan-progress-fill" class:indeterminate={scanPct === null} style={`width: ${scanPct ?? 35}%`}></div>
        </div>
        <div class="romm-actions">
          {#if scanProgress.paused}
            <Button variant="primary" size="xs" on:click={resumeVaultScan}>Resume scan</Button>
          {:else}
            <Button variant="secondary" size="xs" on:click={pauseVaultScan}>Pause scan</Button>
          {/if}
          <Button variant="ghost" size="xs" on:click={cancelVaultScan}>Cancel scan</Button>
          {#if scanProgress.current_path}
            <small class="mono">{scanProgress.current_path}</small>
          {/if}
        </div>
      </div>
    {/if}

    {#if $enrichQueueStats.active}
      {@const sweepPct = $enrichQueueStats.total ? Math.min(100, Math.round(($enrichQueueStats.completed / $enrichQueueStats.total) * 100)) : 8}
      <div class="metadata-sweep-banner" role="status" data-testid="metadata-sweep-banner">
        <div class="sweep-meta">
          <span class="sweep-dot" aria-hidden="true"></span>
          <span>
            Updating covers and details
            {#if $enrichQueueStats.activePlatform}
              · <strong>{resolvePlatformMeta($enrichQueueStats.activePlatform).shortName}</strong> prioritized
            {/if}
          </span>
          <small class="mono">{$enrichQueueStats.completed} / {$enrichQueueStats.total}</small>
        </div>
        <div class="sweep-track">
          <div class="sweep-fill" style={`width: ${sweepPct}%`}></div>
        </div>
      </div>
    {/if}

    <LibraryMovedFiles />
    {#if postScanDuplicateBanner && postScanDuplicateBanner.groupCount > 0}
      <div class="libv-card scan-dup-banner" role="status" data-testid="scan-duplicates-banner">
        <div class="scan-bar-meta">
          <strong>
            Found {postScanDuplicateBanner.groupCount} duplicate {postScanDuplicateBanner.groupCount === 1 ? 'group' : 'groups'}
          </strong>
          <span>
            {postScanDuplicateBanner.extraCopyCount} extra {postScanDuplicateBanner.extraCopyCount === 1 ? 'copy' : 'copies'} · {fmtBytes(postScanDuplicateBanner.reclaimableBytes)} reclaimable
          </span>
        </div>
        <div class="romm-actions">
          <Button variant="secondary" size="xs" on:click={openDuplicatesReview}>Review duplicates</Button>
          <Button variant="ghost" size="xs" on:click={() => (postScanDuplicateBanner = null)}>Dismiss</Button>
        </div>
      </div>
    {/if}

    {#if notice}
      <p class="libv-notice" role="status">{notice}</p>
    {/if}

    {#if topTab === 'collections'}
      <LibraryCollectionsView
        {collections}
        groups={allGroupedTitles}
        {vaultByKey}
        {modItems}
        {modMetaByKey}
        {syncRecipes}
        {sources}
        {bindings}
        onOpenGame={(pid, gkey) => {
          selectedPlatformId = pid;
          selectedInitialGroupKey = gkey;
        }}
        onChanged={loadAll}
        onNotice={(msg) => (notice = msg)}
      />
    {:else if topTab === 'files'}
      <LibraryFilesView
        {items}
        {trashItems}
        {enricherConfig}
        {sources}
        initialScope={filesInitialScope}
        initialScopeTick={filesScopeTick}
        onChanged={loadAll}
        onNotice={(msg) => (notice = msg)}
      />
    {:else if items.length > 0}
      <LibraryPlatformsView
        platforms={platformSummaries}
        totalTitles={allGroupedTitles.length}
        totalRoms={topLevelGameItems.length}
        onSelectPlatform={(id) => (selectedPlatformId = id)}
      />
    {:else if !loading}
      <EmptyState
        icon="hard-drive"
        title="No games found yet"
        description="Scan your folder, or add files under Files & Imports."
      >
        {#if primaryLocalSource}
          <Button variant="primary" on:click={() => scanSource(primaryLocalSource)}>Scan library</Button>
        {/if}
        <Button variant="ghost" on:click={() => (topTab = 'files')}>Open Files &amp; Imports</Button>
        <Button variant="ghost" on:click={openLibrarySettings}>Manage sources</Button>
      </EmptyState>
    {/if}

    {#if queuedIntents.length > 0}
      <section class="libv-card" data-testid="offline-intent-queue-list" aria-label="Waiting to be sent">
        <div class="libv-card-head">
          <h3>Waiting to be sent</h3>
          <Badge tone="accent">{queuedIntents.length} waiting</Badge>
        </div>
        <ul class="intent-queue-list">
          {#each queuedIntents as intent (intent.id)}
            <li class="intent-queue-item" data-testid="queued-intent-row">
              <div class="intent-queue-meta">
                <strong>
                  {intent.title}
                  {#if intent.op_kind === 'patch_and_copy_to_card'}
                    <Badge tone="info" size="sm">Patch on sync</Badge>
                  {/if}
                </strong>
                <small class="mono">{intent.op_kind} · {intent.card_label} → {intent.dest_rel_path}</small>
              </div>
              <Button variant="ghost" size="sm" disabled={intentBusy} on:click={() => dismissQueuedIntent(intent)}>
                Dismiss
              </Button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}
</section>

{#if importOpen}
  <ImportReview startNewLibrary onChanged={loadAll} onClose={() => (importOpen = false)} />
{/if}

<style>
  .libv { display: flex; flex-direction: column; gap: 18px; }
  .libv-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap: wrap; }
  .libv-head h1 { margin: 2px 0 4px; font-size: 24px; }
  .libv-actions { display: flex; gap: 8px; flex-wrap: wrap; }

  .libv-scan-full {
    border: 1px solid var(--border); border-radius: 14px; background: var(--bg-card); padding: 24px;
    display: flex; flex-direction: column; gap: 18px; max-width: 820px;
  }
  .scan-full-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 14px; flex-wrap: wrap; }
  .scan-full-head h1 { margin: 2px 0 4px; font-size: 22px; }
  .scan-loc { margin: 0; color: var(--text-muted); }
  .scan-steps { list-style: none; margin: 0; padding: 0; display: flex; gap: 8px; flex-wrap: wrap; }
  .scan-steps li {
    padding: 5px 12px; border-radius: 999px; font-size: 12px; font-weight: 600;
    border: 1px solid var(--border); background: var(--bg-elevated); color: var(--text-muted);
  }
  .scan-steps li.active { border-color: var(--accent); background: var(--accent-soft-bg); color: var(--accent-soft-text); }
  .scan-steps li.done { border-color: var(--accent-soft-border); color: var(--text); }
  .scan-bar-wrap { display: grid; gap: 8px; }
  .scan-progress-track { height: 9px; border-radius: 999px; background: var(--bg-input); overflow: hidden; }
  .scan-progress-fill { height: 100%; border-radius: 999px; background: var(--accent-solid); transition: width 0.2s ease; }
  .scan-progress-fill.indeterminate { opacity: 0.7; }
  .scan-bar-meta { display: flex; justify-content: space-between; gap: 12px; flex-wrap: wrap; font-size: 12.5px; color: var(--text-secondary); }
  .scan-metrics { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; margin: 0; }
  .scan-metrics > div {
    padding: 10px 12px; border-radius: 10px; border: 1px solid var(--border); background: var(--bg-elevated);
  }
  .scan-metrics dt { font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--text-muted); }
  .scan-metrics dd { margin: 4px 0 0; font-size: 16px; font-weight: 700; color: var(--text); }
  .scan-metrics dd small { font-size: 12px; font-weight: 500; color: var(--text-muted); }
  .scan-current { margin: 0; color: var(--text-muted); word-break: break-all; }
  .scan-full-actions { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  .scan-inline-banner { gap: 10px; }

  .libv-setup { display: flex; flex-direction: column; gap: 18px; max-width: 860px; }
  .libv-setup-head { display: block; }
  .libv-setup-head h1 { margin: 2px 0 6px; font-size: 24px; }
  .setup-cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 14px; align-items: start; }
  .setup-card {
    border: 1px solid var(--border); border-radius: 14px; background: var(--bg-card); padding: 20px;
    display: flex; flex-direction: column; gap: 14px;
  }
  .setup-card-icon {
    width: 40px; height: 40px; border-radius: 10px; display: grid; place-items: center;
    background: var(--accent-soft-bg); color: var(--accent-soft-text); border: 1px solid var(--accent-soft-border);
  }
  .setup-card-body { display: grid; gap: 8px; }
  .setup-card-body h2 { margin: 0; font-size: 17px; }
  .setup-card-body p { margin: 0; font-size: 13px; color: var(--text-secondary); line-height: 1.5; }
  .setup-card-actions { display: flex; gap: 10px; flex-wrap: wrap; }
  .setup-romm-form { padding-top: 10px; border-top: 1px solid var(--border); display: grid; gap: 10px; }
  .hash-toggle { display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; color: var(--text-secondary); cursor: pointer; }
  .libv-notice { margin: 0; font-size: 13px; color: var(--text-secondary); }

  .libv-card {
    border: 1px solid var(--border); border-radius: 11px; background: var(--bg-elevated); padding: 14px;
    display: flex; flex-direction: column; gap: 12px;
  }
  .libv-card-head { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .libv-card-head h3 { margin: 0; font-size: 14px; }
  .romm-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 10px; }
  .romm-grid label { display: grid; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .romm-grid input { padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card); color: var(--text); font-size: 13px; }
  .romm-actions { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }

  .intent-queue-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .intent-queue-item {
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card);
  }
  .intent-queue-meta { display: flex; flex-direction: column; gap: 2px; }
  .intent-queue-meta strong { font-size: 13px; color: var(--text); }
  .intent-queue-meta small { color: var(--text-muted); }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }

  .metadata-sweep-banner {
    display: grid; gap: 6px; padding: 9px 12px; border-radius: 10px;
    border: 1px solid var(--border); background: var(--bg-card);
  }
  .sweep-meta {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    font-size: 12.5px; color: var(--text-secondary);
  }
  .sweep-meta small { margin-left: auto; color: var(--text-muted); }
  .sweep-dot {
    width: 7px; height: 7px; border-radius: 999px; flex: none;
    background: var(--accent-solid); animation: sweep-pulse 1.8s ease-in-out infinite;
  }
  .sweep-track { height: 3px; border-radius: 999px; background: var(--bg-input); overflow: hidden; }
  .sweep-fill { height: 100%; border-radius: 999px; background: var(--accent-solid); transition: width 0.25s ease; }
  .scan-dup-banner {
    flex-direction: row; align-items: center; justify-content: space-between;
    flex-wrap: wrap; gap: 10px; padding: 10px 14px;
  }
  @keyframes sweep-pulse {
    0%, 100% { opacity: 0.4; transform: scale(0.9); }
    50% { opacity: 1; transform: scale(1.1); }
  }
  @media (prefers-reduced-motion: reduce) {
    .sweep-dot { animation: none; opacity: 1; }
  }
</style>

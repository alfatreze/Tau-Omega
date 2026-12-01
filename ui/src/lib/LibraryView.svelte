<script lang="ts">
  import { onMount } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, EmptyState, Icon, Select, Tabs } from '@ui';
  import type {
    CardBindingRecord,
    DerivationRecipe,
    LibrarySourceConfig,
    OfflineIntentRecord,
    PatchPreview,
    SaveFormat,
    SaveSyncDirection,
    SaveSyncPlan,
    VaultItemRecord,
  } from './generated';
  import type { VaultIdentifyResult } from './tau-api';
  import {
    cardListBindings,
    gameDetailsRead,
    librarySourcesList,
    librarySourcesUpsert,
    offlineIntentDismiss,
    offlineIntentList,
    offlineIntentQueue,
    rommConnectAndSync,
    saveSyncExecute,
    saveSyncPlan,
    vaultApplyPatch,
    vaultFilter1g1r,
    vaultIdentifyFile,
    vaultListDerivations,
    vaultListItems,
    vaultPreviewPatch,
  } from './tau-api';
  import { groupGameEntries, type GameGroup } from './gameVariants';
  import {
    gameArtCacheKey,
    gameArtMap,
    gameMetaMap,
    requestGameArt,
    requestGameGenres,
  } from './gameArtStore';
  import Lightbox from './Lightbox.svelte';
  import GameArtworkPickerSheet from './GameArtworkPickerSheet.svelte';
  import LibrarySendModal from './LibrarySendModal.svelte';
  import {
    addGameNote,
    deleteGameNote,
    gameNotesKey,
    gameNotesMap,
    updateGameNote,
  } from './gameNotesStore';
  import { day } from './coresFormat';
  import type { GameDetailsView } from './types';
  import {
    activeVaultScan,
    cancelVaultScan,
    pauseVaultScan,
    resumeVaultScan,
    startVaultScan,
  } from './vaultScanStore';
  import { cardBindingStore, refreshOfflineReconcile } from './systemStore';
  import { errorMessage } from './backend';

  export let openLibrarySettings: () => void = () => {};

  const SYSTEM_LABELS: Record<string, string> = {
    gb: 'Game Boy',
    gbc: 'Game Boy Color',
    gba: 'Game Boy Advance',
    nes: 'NES / Famicom',
    snes: 'Super Nintendo',
    nds: 'Nintendo DS',
    n64: 'Nintendo 64',
    genesis: 'Sega Genesis',
    gg: 'Game Gear',
    sms: 'Master System',
    pce: 'PC Engine',
    psp: 'PlayStation Portable',
    ps1: 'PlayStation',
    psx: 'PlayStation',
    lynx: 'Atari Lynx',
    ngp: 'Neo Geo Pocket',
    ws: 'WonderSwan',
    wsc: 'WonderSwan Color',
    pico8: 'PICO-8',
    arcade: 'Arcade',
    dos: 'DOS',
    amstrad: 'Amstrad CPC',
    creativision: 'CreatiVision',
    gamate: 'Gamate',
    intv: 'Intellivision',
    mac: 'Macintosh',
    trs80: 'TRS-80',
  };

  function systemLabel(id: string | null | undefined): string {
    const clean = (id ?? '').trim().toLowerCase();
    if (!clean) return 'Other';
    return SYSTEM_LABELS[clean] ?? clean.toUpperCase();
  }

  let sources: LibrarySourceConfig[] = [];
  let items: VaultItemRecord[] = [];
  let derivations: DerivationRecipe[] = [];
  let loading = true;
  let computeHashes = false;
  let notice = '';

  let platformFilter = 'all';
  let systemSearch = '';
  let query = '';
  let visibleLimit = 60;
  let lastFilterKey = '';
  let selectedGroupKey = '';
  let selectedVariantKey = '';

  let activeDetails: GameDetailsView | null = null;
  let detailsLoading = false;
  let lastDetailsReqKey = '';
  let lightboxIndex: number | null = null;
  const requestedArtKeys = new Set<string>();
  const requestedGenrePlatforms = new Set<string>();

  type DetailTabId = 'overview' | 'variants' | 'media' | 'notes' | 'saves' | 'patcher';
  let detailTab: DetailTabId = 'overview';
  let variantsFilter: 'all' | 'clean' | 'patched' = 'all';
  let selectedGroupKeys = new Set<string>();
  let sendModalGroups: GameGroup[] = [];
  let artPickerOpen = false;

  let noteComposerOpen = false;
  let noteDraft = '';
  let editingNoteId: string | null = null;
  let editDraft = '';

  let identifying = false;
  let identifyResult: VaultIdentifyResult | null = null;
  let patchPath = '';
  let patchOutputName = '';
  let patchPreview: PatchPreview | null = null;
  let patching = false;
  let patchNotice = '';

  let showRommForm = false;
  let rommName = 'Home RomM';
  let rommUrl = '';
  let rommUser = '';
  let rommToken = '';
  let rommBusy = false;
  let rommNotice = '';

  let use1g1r = false;
  let regionPriorityText = 'USA, World, Europe, Japan';
  let oneG1rKeptSet: Set<string> | null = null;
  let oneG1rSummary = '';

  let saveCardPath = '/Volumes/Pocket';
  let saveCardFormat: SaveFormat = 'raw_sav';
  let saveVaultFormat: SaveFormat = 'srm';
  let savePlanResult: SaveSyncPlan | null = null;
  let saveBusy = false;
  let saveNotice = '';

  let bindings: CardBindingRecord[] = [];
  let queuedIntents: OfflineIntentRecord[] = [];
  let selectedBindingKey = '';
  let intentDestRel = '';
  let lastIntentDefaultKey = '';
  let intentBusy = false;
  let intentNotice = '';

  function fileNameOnly(p: string): string {
    return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
  }

  function defaultDestForBinding(binding: CardBindingRecord | null | undefined, item: VaultItemRecord | null | undefined): string {
    if (!item) return '';
    const fname = fileNameOnly(item.rel_path);
    const plat = (item.platform_id ?? '').trim() || 'common';
    const hwId = (binding?.hardware_id ?? 'analogue_pocket').trim();
    if (hwId === 'dspico') {
      return plat === 'nds' || plat === 'common' ? `roms/nds/${fname}` : `roms/${plat}/${fname}`;
    }
    if (hwId === 'game_bub') {
      return `roms/${plat}/${fname}`;
    }
    return `Assets/${plat}/common/${fname}`;
  }

  $: activeBinding = bindings.find((b) => b.card_key === selectedBindingKey) ?? bindings[0] ?? null;

  async function queueItemToCard(item: VaultItemRecord) {
    if (!activeBinding) return;
    const dest = intentDestRel.trim();
    if (!dest) {
      intentNotice = 'Enter a destination path on the SD card.';
      return;
    }
    intentBusy = true;
    intentNotice = '';
    try {
      const sourcePath = absPathFor(item);
      const rec = await offlineIntentQueue({
        cardKey: activeBinding.card_key,
        cardLabel: activeBinding.card_label || fileNameOnly(activeBinding.card_key),
        targetId: activeBinding.hardware_id,
        opKind: 'copy_to_card',
        title: item.canonical_title ?? item.title ?? fileNameOnly(item.rel_path),
        sourcePath,
        destRelPath: dest,
      });
      queuedIntents = await offlineIntentList(null, false);
      if ($cardBindingStore?.card_key === rec.card_key) {
        await refreshOfflineReconcile(rec.card_key);
      }
      intentNotice = `Queued "${rec.title}" -> ${rec.dest_rel_path} for ${rec.card_label}.`;
    } catch (err) {
      intentNotice = `Could not queue offline intent: ${errorMessage(err)}`;
    } finally {
      intentBusy = false;
    }
  }

  async function dismissQueuedIntent(intent: OfflineIntentRecord) {
    intentBusy = true;
    intentNotice = '';
    try {
      await offlineIntentDismiss(intent.id);
      queuedIntents = await offlineIntentList(null, false);
      if ($cardBindingStore?.card_key === intent.card_key) {
        await refreshOfflineReconcile(intent.card_key);
      }
    } catch (err) {
      intentNotice = `Could not dismiss intent: ${errorMessage(err)}`;
    } finally {
      intentBusy = false;
    }
  }

  async function loadAll() {
    loading = true;
    notice = '';
    try {
      const [srcs, vaultRows, drvs, cardRows, intentRows] = await Promise.all([
        librarySourcesList(),
        vaultListItems(null, null),
        vaultListDerivations(null),
        cardListBindings().catch(() => [] as CardBindingRecord[]),
        offlineIntentList(null, false).catch(() => [] as OfflineIntentRecord[]),
      ]);
      sources = srcs ?? [];
      items = vaultRows ?? [];
      derivations = drvs ?? [];
      bindings = cardRows ?? [];
      queuedIntents = intentRows ?? [];
      if (bindings.length > 0 && !bindings.some((b) => b.card_key === selectedBindingKey)) {
        selectedBindingKey = bindings[0].card_key;
      }
    } catch (err) {
      notice = `Could not load library vault: ${errorMessage(err)}`;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void loadAll();
  });

  function formatDuration(ms: number): string {
    const secs = Math.max(0, Math.round(ms / 1000));
    if (secs < 60) return `${secs}s`;
    const mins = Math.floor(secs / 60);
    const rem = secs % 60;
    return rem ? `${mins}m ${rem}s` : `${mins}m`;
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
    if (phase === 'discovering') return 'Discovering folders & ROM files';
    if (phase === 'hashing') return 'Computing headerless CRC32 & SHA-256';
    if (phase === 'saving') return 'Saving library index';
    if (phase === 'cancelled') return 'Scan cancelled';
    return 'Complete';
  }

  $: scanProgress = $activeVaultScan.progress;
  $: scanPct = scanProgressPercent(scanProgress);
  $: primaryLocalSource = sources.find((s) => s.kind === 'local_vault') ?? null;
  $: isInitialFullScan = $activeVaultScan.running && items.length === 0;

  async function addLocalFolder() {
    notice = '';
    try {
      const picked = await open({ directory: true, multiple: false, title: 'Select Local ROM Vault Folder' });
      const folder = typeof picked === 'string' ? picked : null;
      if (!folder) return;
      const folderName = folder.split(/[/\\]/).filter(Boolean).pop() ?? 'Local Vault';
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

  async function scanSource(src: LibrarySourceConfig | null) {
    if (!src) return;
    notice = '';
    const scanned = await startVaultScan(src, computeHashes, async () => {
      await loadAll();
    });
    if (scanned) {
      notice = `Scanned ${scanned.length} item${scanned.length === 1 ? '' : 's'} into your library.`;
    } else if ($activeVaultScan.cancelled) {
      notice = 'Scan cancelled.';
    } else if ($activeVaultScan.error) {
      notice = `Scan failed: ${$activeVaultScan.error}`;
    }
  }

  $: vaultByKey = new Map(items.map((it) => [`${it.source_id}:${it.rel_path}`, it]));

  $: eligibleItems =
    use1g1r && oneG1rKeptSet
      ? items.filter((it) => oneG1rKeptSet!.has(`${it.source_id}:${it.rel_path}`))
      : items;

  $: allGroupedTitles = groupGameEntries(
    eligibleItems.map((it) => {
      const pid = (it.platform_id ?? 'other').trim().toLowerCase() || 'other';
      return {
        name: fileNameOnly(it.rel_path),
        relPath: `${it.source_id}:${it.rel_path}`,
        folderRel: '',
        bytes: it.bytes,
        modified: it.updated_at_unix,
        platformId: pid,
        platformName: systemLabel(pid),
      };
    }),
  );

  $: systemRows = (() => {
    const map = new Map<string, { id: string; name: string; groupCount: number; romCount: number }>();
    for (const g of allGroupedTitles) {
      const prev = map.get(g.platformId);
      if (prev) {
        prev.groupCount += 1;
        prev.romCount += g.variants.length;
      } else {
        map.set(g.platformId, {
          id: g.platformId,
          name: systemLabel(g.platformId),
          groupCount: 1,
          romCount: g.variants.length,
        });
      }
    }
    const qSys = systemSearch.trim().toLowerCase();
    const list = [...map.values()].sort((a, b) => a.name.localeCompare(b.name));
    if (!qSys) return list;
    return list.filter(
      (s) => s.name.toLowerCase().includes(qSys) || s.id.toLowerCase().includes(qSys),
    );
  })();

  $: {
    const filterKey = `${platformFilter}|${query}|${use1g1r}`;
    if (filterKey !== lastFilterKey) {
      lastFilterKey = filterKey;
      visibleLimit = 60;
    }
  }

  $: groupedTitles = allGroupedTitles.filter((g) => {
    if (platformFilter !== 'all' && g.platformId !== platformFilter) return false;
    const q = query.trim().toLowerCase();
    if (!q) return true;
    const primaryMeta = $gameMetaMap[gameArtCacheKey(g.platformId, fileNameOnly(g.primary.relPath))];
    if (g.title.toLowerCase().includes(q)) return true;
    if (systemLabel(g.platformId).toLowerCase().includes(q) || g.platformId.toLowerCase().includes(q)) return true;
    if (primaryMeta?.genre?.toLowerCase().includes(q) || primaryMeta?.developer?.toLowerCase().includes(q)) {
      return true;
    }
    return g.variants.some((v) => {
      const item = vaultByKey.get(v.relPath);
      return (
        v.name.toLowerCase().includes(q) ||
        v.relPath.toLowerCase().includes(q) ||
        (item?.canonical_title ?? '').toLowerCase().includes(q)
      );
    });
  });

  $: visibleGroups = groupedTitles.slice(0, visibleLimit);

  $: {
    const genresToFetch = new Map<string, string[]>();
    for (const g of visibleGroups) {
      if (g.platformId === 'tau' || g.platformId === 'gamebub' || g.platformId === 'other') continue;
      const romName = fileNameOnly(g.primary.relPath);
      const artKey = gameArtCacheKey(g.platformId, romName);
      if (!requestedArtKeys.has(artKey)) {
        requestedArtKeys.add(artKey);
        requestGameArt(g.platformId, romName);
      }
      if (!requestedGenrePlatforms.has(artKey)) {
        requestedGenrePlatforms.add(artKey);
        const list = genresToFetch.get(g.platformId) ?? [];
        list.push(romName);
        genresToFetch.set(g.platformId, list);
      }
    }
    for (const [plat, names] of genresToFetch.entries()) {
      void requestGameGenres(plat, names);
    }
  }

  $: if (groupedTitles.length && !groupedTitles.some((g) => g.key === selectedGroupKey)) {
    selectedGroupKey = groupedTitles[0].key;
  }

  $: activeGroup = groupedTitles.find((g) => g.key === selectedGroupKey) ?? groupedTitles[0] ?? null;

  $: if (activeGroup && !activeGroup.variants.some((v) => v.relPath === selectedVariantKey)) {
    selectedVariantKey = activeGroup.primary.relPath;
    identifyResult = null;
    patchPreview = null;
    patchNotice = '';
  }

  $: activeVariant = activeGroup
    ? (activeGroup.variants.find((v) => v.relPath === selectedVariantKey) ?? activeGroup.primary)
    : null;

  $: activeItem = activeVariant ? (vaultByKey.get(activeVariant.relPath) ?? null) : null;

  async function loadDetailsFor(plat: string, romName: string) {
    const key = gameArtCacheKey(plat, romName);
    lastDetailsReqKey = key;
    activeDetails = null;
    if (!plat || plat === 'tau' || plat === 'gamebub' || plat === 'other') return;
    detailsLoading = true;
    try {
      const det = await gameDetailsRead(plat, romName);
      if (lastDetailsReqKey === key) activeDetails = det;
    } catch {
      if (lastDetailsReqKey === key) activeDetails = null;
    } finally {
      if (lastDetailsReqKey === key) detailsLoading = false;
    }
  }

  $: if (activeGroup && activeItem) {
    const romName = fileNameOnly(activeItem.rel_path);
    const key = gameArtCacheKey(activeGroup.platformId, romName);
    if (key !== lastDetailsReqKey) {
      lightboxIndex = null;
      variantsFilter = 'all';
      noteComposerOpen = false;
      editingNoteId = null;
      void loadDetailsFor(activeGroup.platformId, romName);
    }
  } else {
    lastDetailsReqKey = '';
    activeDetails = null;
  }

  $: activeNotesKey = activeGroup ? gameNotesKey(activeGroup.platformId, activeGroup.key) : '';
  $: activeNotes = activeNotesKey ? ($gameNotesMap[activeNotesKey] ?? []) : [];

  $: filteredDetailVariants = activeGroup
    ? activeGroup.variants.filter((v) => {
        if (variantsFilter === 'clean') return !v.isPatched;
        if (variantsFilter === 'patched') return v.isPatched;
        return true;
      })
    : [];

  function saveNewNote() {
    if (!activeNotesKey) return;
    if (addGameNote(activeNotesKey, noteDraft)) {
      noteDraft = '';
      noteComposerOpen = false;
    }
  }

  function saveEditNote(id: string) {
    if (!activeNotesKey) return;
    updateGameNote(activeNotesKey, id, editDraft);
    editingNoteId = null;
    editDraft = '';
  }

  function toggleGroupSelection(key: string) {
    const next = new Set(selectedGroupKeys);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    selectedGroupKeys = next;
  }

  function selectAllVisibleGroups() {
    const next = new Set(selectedGroupKeys);
    for (const g of visibleGroups) next.add(g.key);
    selectedGroupKeys = next;
  }

  $: selectedGroupsList = groupedTitles.filter((g) => selectedGroupKeys.has(g.key));

  const formatNoteDate = (stamp: number) =>
    stamp
      ? new Date(stamp > 1e12 ? stamp : stamp * 1000).toLocaleDateString(undefined, {
          year: 'numeric',
          month: 'short',
          day: 'numeric',
        })
      : 'Unknown date';

  async function toggle1g1r() {
    use1g1r = !use1g1r;
    if (!use1g1r) {
      oneG1rKeptSet = null;
      oneG1rSummary = '';
      return;
    }
    const regions = regionPriorityText
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    try {
      const res = await vaultFilter1g1r(null, {
        region_priority: regions.length ? regions : ['USA', 'World', 'Europe', 'Japan'],
        prefer_latest_revision: true,
        exclude_demos: true,
        exclude_betas: true,
        exclude_protos: true,
        exclude_unlicensed: true,
      });
      oneG1rKeptSet = new Set(res.kept_items.map((x) => `${x.source_id}:${x.rel_path}`));
      oneG1rSummary = `1G1R active: keeping ${res.kept_count} of ${res.total_count} ROMs`;
    } catch (err) {
      use1g1r = false;
      notice = `Could not apply 1G1R filter: ${errorMessage(err)}`;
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
    } catch (err) {
      rommNotice = `RomM sync failed: ${errorMessage(err)}`;
    } finally {
      rommBusy = false;
    }
  }

  function saveStemFor(item: VaultItemRecord): string {
    const file = item.rel_path.split('/').pop() ?? item.title;
    return file.replace(/\.[^.]+$/, '');
  }

  async function runSaveSyncPreview(item: VaultItemRecord) {
    saveBusy = true;
    saveNotice = '';
    try {
      const stem = saveStemFor(item);
      const ext = saveCardFormat === 'srm' ? 'srm' : saveCardFormat === 'm3_fixed512_k' ? '0' : 'sav';
      const vext = saveVaultFormat === 'srm' ? 'srm' : saveVaultFormat === 'm3_fixed512_k' ? '0' : 'sav';
      savePlanResult = await saveSyncPlan({
        gameKey: `${item.platform_id ?? 'rom'}:${stem}`,
        targetId: 'active_card',
        cardPath: saveCardPath,
        cardSavePath: `${saveCardPath.replace(/\/+$/, '')}/saves/${stem}.${ext}`,
        vaultSavePath: `~/ROMs/saves/${stem}.${vext}`,
        cardFormat: saveCardFormat,
        vaultFormat: saveVaultFormat,
      });
    } catch (err) {
      saveNotice = `Could not inspect saves: ${errorMessage(err)}`;
    } finally {
      saveBusy = false;
    }
  }

  async function runSaveSync(item: VaultItemRecord, direction: SaveSyncDirection) {
    saveBusy = true;
    saveNotice = '';
    try {
      const stem = saveStemFor(item);
      const ext = saveCardFormat === 'srm' ? 'srm' : saveCardFormat === 'm3_fixed512_k' ? '0' : 'sav';
      const vext = saveVaultFormat === 'srm' ? 'srm' : saveVaultFormat === 'm3_fixed512_k' ? '0' : 'sav';
      savePlanResult = await saveSyncExecute({
        gameKey: `${item.platform_id ?? 'rom'}:${stem}`,
        targetId: 'active_card',
        cardPath: saveCardPath,
        cardSavePath: `${saveCardPath.replace(/\/+$/, '')}/saves/${stem}.${ext}`,
        vaultSavePath: `~/ROMs/saves/${stem}.${vext}`,
        cardFormat: saveCardFormat,
        vaultFormat: saveVaultFormat,
        direction,
      });
      saveNotice = savePlanResult.note;
    } catch (err) {
      saveNotice = `Save sync failed: ${errorMessage(err)}`;
    } finally {
      saveBusy = false;
    }
  }

  $: {
    const itemKey = activeItem ? `${activeItem.source_id}:${activeItem.rel_path}` : '';
    const nextDefaultKey = `${itemKey}|${activeBinding?.card_key ?? ''}`;
    if (nextDefaultKey !== lastIntentDefaultKey) {
      lastIntentDefaultKey = nextDefaultKey;
      intentDestRel = defaultDestForBinding(activeBinding, activeItem);
      intentNotice = '';
    }
  }

  function absPathFor(item: VaultItemRecord): string {
    const src = sources.find((s) => s.id === item.source_id);
    if (!src) return item.rel_path;
    return `${src.location.replace(/\/+$/, '')}/${item.rel_path.replace(/^\/+/, '')}`;
  }

  async function verifyIdentity(item: VaultItemRecord) {
    identifying = true;
    identifyResult = null;
    try {
      identifyResult = await vaultIdentifyFile(absPathFor(item), item.platform_id, null);
    } catch (err) {
      notice = `Hash check failed: ${errorMessage(err)}`;
    } finally {
      identifying = false;
    }
  }

  async function choosePatchFile() {
    try {
      const picked = await open({
        directory: false,
        multiple: false,
        title: 'Choose IPS, BPS, or UPS patch file',
      });
      if (typeof picked === 'string') {
        patchPath = picked;
        patchPreview = null;
        patchNotice = '';
      }
    } catch (err) {
      patchNotice = `Could not pick patch: ${errorMessage(err)}`;
    }
  }

  async function runPatchPreview(item: VaultItemRecord) {
    if (!patchPath.trim()) {
      patchNotice = 'Select or enter an IPS, BPS, or UPS patch path first.';
      return;
    }
    patching = true;
    patchNotice = '';
    try {
      const prev = await vaultPreviewPatch(absPathFor(item), patchPath.trim());
      patchPreview = prev;
      patchOutputName = prev.suggested_output_name;
      if (prev.warning) patchNotice = prev.warning;
    } catch (err) {
      patchPreview = null;
      patchNotice = `Preview failed: ${errorMessage(err)}`;
    } finally {
      patching = false;
    }
  }

  async function runApplyPatch(item: VaultItemRecord) {
    if (!patchPath.trim()) return;
    patching = true;
    patchNotice = '';
    try {
      const full = absPathFor(item);
      const outDir = full.includes('/') ? full.slice(0, full.lastIndexOf('/')) : null;
      const recipe = await vaultApplyPatch({
        baseRomPath: full,
        patchPath: patchPath.trim(),
        outputDir: outDir,
        outputName: patchOutputName.trim() || null,
      });
      patchNotice = `Created patched ROM (${recipe.output_crc32}). Original ROM untouched.`;
      await loadAll();
    } catch (err) {
      patchNotice = `Patch failed: ${errorMessage(err)}`;
    } finally {
      patching = false;
    }
  }

  function fmtBytes(bytes: number): string {
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }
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
          1. Discovering
        </li>
        {#if scanProgress.compute_hashes}
          <li class:active={scanProgress.phase === 'hashing'} class:done={scanProgress.phase === 'saving' || scanProgress.phase === 'done'}>
            2. Hashing
          </li>
        {/if}
        <li class:active={scanProgress.phase === 'saving'} class:done={scanProgress.phase === 'done'}>
          {scanProgress.compute_hashes ? '3. Saving index' : '2. Saving index'}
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
        <p class="eyebrow">FIRST-TIME LIBRARY SETUP</p>
        <h1 id="libv-title">Set up your Library</h1>
        <p class="lede">Choose where your games live. You can add additional folders, connect RomM, or configure future providers anytime in <strong>Settings → Library</strong>.</p>
      </header>

      <div class="setup-cards">
        <article class="setup-card" data-testid="setup-local-card">
          <div class="setup-card-icon"><Icon name="hard-drive" size={22} /></div>
          <div class="setup-card-body">
            <h2>Local ROM folder</h2>
            <p>Scan a folder on this Mac or external drive to browse offline, verify headerless hashes, and patch ROMs safely.</p>
            <label class="hash-toggle">
              <input type="checkbox" bind:checked={computeHashes} />
              <span>Compute headerless hashes during initial scan</span>
            </label>
          </div>
          <div class="setup-card-actions">
            <Button variant="primary" size="md" on:click={addLocalFolder}>
              <Icon name="folder" size={14} />
              Choose local folder
            </Button>
          </div>
        </article>

        <article class="setup-card" data-testid="setup-romm-card">
          <div class="setup-card-icon"><Icon name="desktop-tower" size={22} /></div>
          <div class="setup-card-body">
            <h2>Remote RomM server</h2>
            <p>Connect your self-hosted RomM library so your server games sync into Tau Omega with credentials kept in OS Keychain.</p>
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
                  <input type="password" aria-label="RomM API token" bind:value={rommToken} placeholder="Stored in Keychain only" />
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
  {:else}
  <header class="libv-head">
    <div>
      <p class="eyebrow">GAME LIBRARY</p>
      <h1 id="libv-title">Library</h1>
      <p class="lede">Browse your host ROM vault offline, inspect headerless hashes &amp; No-Intro matches, and create non-destructive patched ROMs.</p>
    </div>
    <div class="libv-actions">
      {#if primaryLocalSource}
        <Button variant="secondary" on:click={() => scanSource(primaryLocalSource)} disabled={$activeVaultScan.running}>
          <Icon name="hard-drive" size={14} />
          {$activeVaultScan.running ? 'Scanning…' : 'Rescan'}
        </Button>
      {/if}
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
        <div
          class="scan-progress-fill"
          class:indeterminate={scanPct === null}
          style={`width: ${scanPct ?? 35}%`}
        ></div>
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

  {#if notice}
    <p class="libv-notice" role="status">{notice}</p>
  {/if}

  {#if items.length}
    <div class="libv-toolbar">
      <div class="libv-summary">
        <strong>{groupedTitles.length} {groupedTitles.length === 1 ? 'title' : 'titles'}</strong>
        <span>{eligibleItems.length} {eligibleItems.length === 1 ? 'ROM' : 'ROMs'} across {systemRows.length} {systemRows.length === 1 ? 'system' : 'systems'}</span>
      </div>
      <div class="libv-toolbar-right">
        <Button variant={use1g1r ? 'primary' : 'secondary'} size="sm" ariaPressed={use1g1r} on:click={toggle1g1r}>
          {use1g1r ? '1G1R On' : '1G1R Filter'}
        </Button>
        <div class="libv-search">
          <Icon name="magnifying-glass" size={14} />
          <input
            type="search"
            aria-label="Search library"
            placeholder="Search titles, variants, or genres…"
            bind:value={query}
          />
        </div>
      </div>
    </div>
    {#if oneG1rSummary}
      <p class="libv-notice" data-testid="one-g1r-summary">{oneG1rSummary} · Priorities: <code>{regionPriorityText}</code></p>
    {/if}

    <div class="libv-workspace">
      <aside class="libv-sys-nav" data-testid="lib-systems-nav" aria-label="Library systems">
        <div class="sys-nav-head">
          <span class="eyebrow">SYSTEMS</span>
          <Badge tone="neutral" size="sm">{systemRows.length}</Badge>
        </div>
        <div class="sys-search-box">
          <Icon name="magnifying-glass" size={13} />
          <input
            type="search"
            aria-label="Search systems"
            placeholder="Filter systems…"
            bind:value={systemSearch}
          />
        </div>
        <ul class="sys-nav-list">
          <li>
            <button
              type="button"
              class="sys-row"
              class:on={platformFilter === 'all'}
              aria-pressed={platformFilter === 'all'}
              on:click={() => (platformFilter = 'all')}
            >
              <span class="sys-row-name">All systems</span>
              <span class="sys-row-count">{allGroupedTitles.length}</span>
            </button>
          </li>
          {#each systemRows as sys (sys.id)}
            <li>
              <button
                type="button"
                class="sys-row"
                class:on={platformFilter === sys.id}
                aria-pressed={platformFilter === sys.id}
                data-system-id={sys.id}
                on:click={() => (platformFilter = sys.id)}
              >
                <span class="sys-row-main">
                  <span class="sys-row-name">{sys.name}</span>
                  {#if sys.name.toUpperCase() !== sys.id.toUpperCase()}
                    <small>{sys.id.toUpperCase()}</small>
                  {/if}
                </span>
                <span class="sys-row-count">{sys.groupCount}</span>
              </button>
            </li>
          {:else}
            <li class="libv-empty-filter">No matching systems.</li>
          {/each}
        </ul>
      </aside>

      <div class="libv-titles-col">
        <div class="libv-list-ctrls">
          <div class="libv-list-btns">
            <Button variant="ghost" size="xs" on:click={selectAllVisibleGroups} disabled={visibleGroups.length === 0}>
              Select visible ({visibleGroups.length})
            </Button>
            {#if selectedGroupKeys.size > 0}
              <Button variant="ghost" size="xs" on:click={() => (selectedGroupKeys = new Set())}>
                Clear ({selectedGroupKeys.size})
              </Button>
            {/if}
          </div>
          {#if selectedGroupKeys.size > 0}
            <div class="libv-batch-bar" data-testid="libv-batch-bar">
              <span><strong>{selectedGroupKeys.size}</strong> selected</span>
              <Button variant="primary" size="xs" on:click={() => (sendModalGroups = selectedGroupsList)}>
                Send to card / core…
              </Button>
            </div>
          {/if}
        </div>
        <ul class="libv-list" aria-label="Vault games">
          {#each visibleGroups as g (g.key)}
            {@const primaryRom = fileNameOnly(g.primary.relPath)}
            {@const art = $gameArtMap[gameArtCacheKey(g.platformId, primaryRom)]}
            {@const meta = $gameMetaMap[gameArtCacheKey(g.platformId, primaryRom)]}
            <li class="libv-title-li">
              <label class="libv-pick-wrap" title={`Select ${g.title}`}>
                <input
                  type="checkbox"
                  data-testid="libv-select-title"
                  checked={selectedGroupKeys.has(g.key)}
                  aria-label={`Select ${g.title}`}
                  on:change={() => toggleGroupSelection(g.key)}
                />
              </label>
              <button
                class="libv-row"
                data-testid="libv-title-row"
                class:cur={activeGroup?.key === g.key}
                on:click={() => {
                  selectedGroupKey = g.key;
                  selectedVariantKey = g.primary.relPath;
                  identifyResult = null;
                  patchPreview = null;
                  patchNotice = '';
                }}
              >
                <span class="libv-thumb" aria-hidden="true">
                  {#if art?.data_url}
                    <img src={art.data_url} alt="" loading="lazy" />
                  {:else}
                    <span>{g.platformId.toUpperCase()}</span>
                  {/if}
                </span>
                <span class="libv-row-body">
                  <span class="libv-row-top">
                    <strong>{g.title}</strong>
                    <span class="libv-row-badges">
                      {#if g.variants.length > 1}
                        <Badge tone="accent" size="sm">{g.variants.length} variants</Badge>
                      {/if}
                      <Badge tone="neutral" size="sm">{g.platformId.toUpperCase()}</Badge>
                    </span>
                  </span>
                  <small>
                    {fmtBytes(g.primary.bytes)}
                    {g.regions.length ? ` · ${g.regions.slice(0, 3).join(', ')}` : ''}
                    {meta?.genre ? ` · ${meta.genre}` : ''}
                  </small>
                </span>
              </button>
            </li>
          {:else}
            <li class="libv-empty-filter">No games match your current search or filter.</li>
          {/each}
        </ul>
        {#if groupedTitles.length > visibleLimit}
          <Button variant="secondary" size="sm" on:click={() => (visibleLimit += 60)}>
            Show more titles ({groupedTitles.length - visibleLimit} remaining)
          </Button>
        {/if}
      </div>

      {#if activeGroup && activeItem && activeVariant}
        {@const heroRom = fileNameOnly(activeItem.rel_path)}
        {@const heroArt = activeDetails?.images[0]?.data_url ?? $gameArtMap[gameArtCacheKey(activeGroup.platformId, heroRom)]?.data_url ?? $gameArtMap[gameArtCacheKey(activeGroup.platformId, fileNameOnly(activeGroup.primary.relPath))]?.data_url ?? null}
        {@const heroMeta = activeDetails?.meta ?? $gameMetaMap[gameArtCacheKey(activeGroup.platformId, heroRom)] ?? null}
        <article class="libv-detail" aria-labelledby="libv-detail-title">
          <div class="libv-detail-hero">
            <div class="hero-cover" aria-hidden={!heroArt}>
              {#if heroArt}
                <img src={heroArt} alt={`${activeGroup.title} cover art`} />
              {:else}
                <span class="hero-cover-empty">
                  <Icon name="image" size={22} />
                  <small>{activeGroup.platformId.toUpperCase()}</small>
                </span>
              {/if}
            </div>
            <div class="hero-meta">
              <div class="libv-detail-head">
                <div>
                  <p class="eyebrow">{systemLabel(activeGroup.platformId).toUpperCase()} · {activeItem.source_id.startsWith('romm-') ? 'ROMM SERVER' : 'LOCAL VAULT'}</p>
                  <h2 id="libv-detail-title">{activeGroup.title}</h2>
                  <p class="mono sub-path">{activeItem.rel_path}</p>
                </div>
                <div class="hero-actions">
                  <Button variant="primary" size="sm" on:click={() => (sendModalGroups = [activeGroup])}>
                    Send to card / core…
                  </Button>
                  <Button variant="secondary" size="sm" on:click={() => (artPickerOpen = true)}>
                    {activeDetails?.has_override ? 'Change custom artwork…' : 'Change artwork…'}
                  </Button>
                </div>
              </div>
              <div class="hero-pills">
                <Badge tone={activeItem.dat_verified || identifyResult?.dat_match?.verified ? 'accent' : 'neutral'} size="sm">
                  {activeItem.dat_verified || identifyResult?.dat_match?.verified ? 'Hash verified' : 'Filename grouped'}
                </Badge>
                {#if heroMeta?.genre}<Badge tone="info" size="sm">{heroMeta.genre}</Badge>{/if}
                {#if heroMeta?.developer}<Badge tone="neutral" size="sm">{heroMeta.developer}</Badge>{/if}
                {#if heroMeta?.publisher && heroMeta.publisher !== heroMeta.developer}<Badge tone="neutral" size="sm">{heroMeta.publisher}</Badge>{/if}
                {#if heroMeta?.release_year}<Badge tone="neutral" size="sm">{heroMeta.release_year}</Badge>{/if}
                {#each activeGroup.regions as r}
                  <Badge tone="neutral" size="sm">{r}</Badge>
                {/each}
                {#if activeGroup.variants.length > 1}<Badge tone="accent" size="sm">{activeGroup.variants.length} variants detected</Badge>{/if}
              </div>
            </div>
          </div>

          <Tabs
            className="libv-detail-tabs"
            idPrefix="libv-detail"
            ariaLabel="Library game sections"
            items={[
              { id: 'overview', label: 'Overview' },
              { id: 'variants', label: 'Variants', count: activeGroup.variants.length },
              { id: 'media', label: 'Media', count: activeDetails?.images.length || undefined },
              { id: 'notes', label: 'Notes', count: activeNotes.length || undefined },
              { id: 'saves', label: 'Save data' },
              { id: 'patcher', label: 'Patcher' },
            ]}
            value={detailTab}
            onChange={(next) => (detailTab = next as DetailTabId)}
          />

          <div
            class="libv-tabpanel"
            id={`libv-detail-panel-${detailTab}`}
            role="tabpanel"
            aria-labelledby={`libv-detail-tab-${detailTab}`}
            tabindex="-1"
          >
          {#if detailTab === 'overview'}
          <div class="libv-tab-stack">
            <div class="libv-overview-grid">
              <div class="libv-ov-col">
                <div class="libv-card">
                  <div class="libv-card-head">
                    <h3>Screenshots &amp; Artwork</h3>
                    {#if activeDetails?.images.length}
                      <Button variant="ghost" size="xs" on:click={() => (detailTab = 'media')}>
                        Open Media ({activeDetails.images.length})
                      </Button>
                    {/if}
                  </div>
                  {#if detailsLoading}
                    <p class="libv-notice">Loading provider artwork &amp; metadata…</p>
                  {:else if activeDetails && activeDetails.images.length > 0}
                    <div class="hero-gallery" aria-label="Provider artwork">
                      {#each activeDetails.images.slice(0, 6) as pic, i (pic.kind + pic.name + i)}
                        <button type="button" class="hero-gal-btn" title={pic.name} on:click={() => (lightboxIndex = i)}>
                          <img src={pic.data_url} alt={pic.name} loading="lazy" />
                          <span>{pic.kind}</span>
                        </button>
                      {/each}
                    </div>
                  {:else}
                    <p class="libv-notice">No provider artwork found yet. Use <strong>Change artwork…</strong> to pick or upload art.</p>
                  {/if}
                </div>

                <div class="libv-card">
                  <div class="libv-card-head">
                    <h3>Notes</h3>
                    <Button variant="ghost" size="xs" on:click={() => { detailTab = 'notes'; if (!activeNotes.length) noteComposerOpen = true; }}>
                      {activeNotes.length ? `View all (${activeNotes.length})` : 'Add a note'}
                    </Button>
                  </div>
                  {#if activeNotes.length}
                    <p class="libv-notice">{activeNotes[0].text}</p>
                  {:else}
                    <p class="libv-notice">Keep local progress notes, patch versions, or reminders synced with your Core Game view.</p>
                  {/if}
                </div>
              </div>

              <div class="libv-card">
                <h3>About &amp; Metadata</h3>
                <dl class="libv-facts">
                  <div><dt>System</dt><dd>{systemLabel(activeGroup.platformId)}</dd></div>
                  <div><dt>Genre</dt><dd>{heroMeta?.genre || '—'}</dd></div>
                  <div><dt>Released</dt><dd>{heroMeta?.release_year || '—'}</dd></div>
                  <div><dt>Developer</dt><dd>{heroMeta?.developer || '—'}</dd></div>
                  <div><dt>Publisher</dt><dd>{heroMeta?.publisher || '—'}</dd></div>
                  <div><dt>Variations</dt><dd>{activeGroup.variants.length} {activeGroup.variants.length === 1 ? 'file' : 'files'} · {fmtBytes(activeGroup.totalBytes)}</dd></div>
                  <div>
                    <dt>Active variant</dt>
                    <dd>
                      <code>{activeVariant.name}</code>
                      <small class="mono"> · {fmtBytes(activeVariant.bytes)} · {day(activeVariant.modified)}</small>
                    </dd>
                  </div>
                  <div>
                    <dt>Provider match</dt>
                    <dd>{activeDetails?.meta.matched_name || 'Libretro / local'}</dd>
                  </div>
                </dl>
              </div>
            </div>

          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Layer-2 content identity</h3>
              <Button variant="secondary" size="sm" on:click={() => verifyIdentity(activeItem)} disabled={identifying}>
                {identifying ? 'Hashing…' : 'Verify hash'}
              </Button>
            </div>
            <dl class="libv-facts">
              <div>
                <dt>Hash method</dt>
                <dd>{identifyResult?.identity.hash_method ?? activeItem.hash_method ?? 'Not scanned yet'}</dd>
              </div>
              <div>
                <dt>Normalized CRC32</dt>
                <dd class="mono">{identifyResult?.identity.normalized_crc32 ?? activeItem.normalized_crc32 ?? '—'}</dd>
              </div>
              <div>
                <dt>Normalized SHA-256</dt>
                <dd class="mono">{(identifyResult?.identity.normalized_sha256 ?? activeItem.normalized_sha256 ?? '—').slice(0, 16)}{activeItem.normalized_sha256 || identifyResult ? '…' : ''}</dd>
              </div>
              <div>
                <dt>Canonical DAT title</dt>
                <dd>{identifyResult?.dat_match?.canonical_title ?? activeItem.canonical_title ?? 'Unverified locally'}</dd>
              </div>
            </dl>
          </div>

          <div class="libv-card" data-testid="offline-intent-queue-card">
            <div class="libv-card-head">
              <h3>Queue for bound SD card (Offline Intent)</h3>
              {#if activeBinding}
                <Badge tone="neutral">{activeBinding.hardware_id}</Badge>
              {/if}
            </div>
            {#if bindings.length === 0}
              <p class="libv-notice">
                No bound SD cards yet. Bind a card from the Cards workspace first so you can queue transfers while it is unplugged.
              </p>
            {:else}
              <div class="save-sync-row">
                <label>
                  <span>Target SD card</span>
                  <Select bind:value={selectedBindingKey} aria-label="Target bound SD card">
                    {#each bindings as b (b.card_key)}
                      <option value={b.card_key}>{b.card_label || fileNameOnly(b.card_key)} ({b.hardware_id})</option>
                    {/each}
                  </Select>
                </label>
                <label class="intent-dest-label">
                  <span>Destination path on card</span>
                  <input
                    type="text"
                    bind:value={intentDestRel}
                    aria-label="Destination path on card"
                    placeholder="Assets/gba/common/game.gba"
                  />
                </label>
                <Button variant="primary" size="sm" disabled={intentBusy || !intentDestRel.trim()} on:click={() => queueItemToCard(activeItem)}>
                  {intentBusy ? 'Queueing…' : 'Queue to card'}
                </Button>
              </div>
              {#if intentNotice}<p class="libv-notice" role="status">{intentNotice}</p>{/if}
            {/if}
          </div>
          </div>

          {:else if detailTab === 'variants'}
          <div class="libv-card" data-testid="libv-variants">
            <div class="libv-card-head">
              <h3>Detected variants ({activeGroup.variants.length})</h3>
              <div class="variants-filters">
                {#if activeGroup.hasPatched}
                  <button type="button" class="chip toggle" aria-pressed={variantsFilter === 'all'} on:click={() => (variantsFilter = 'all')}>All ({activeGroup.variants.length})</button>
                  <button type="button" class="chip toggle" aria-pressed={variantsFilter === 'clean'} on:click={() => (variantsFilter = 'clean')}>Original ({activeGroup.variants.filter((v) => !v.isPatched).length})</button>
                  <button type="button" class="chip toggle" aria-pressed={variantsFilter === 'patched'} on:click={() => (variantsFilter = 'patched')}>Patched ({activeGroup.variants.filter((v) => v.isPatched).length})</button>
                {/if}
                <Badge tone="neutral" size="sm">{fmtBytes(activeGroup.totalBytes)} total</Badge>
              </div>
            </div>
            <ul class="variants-list" aria-label="Detected game variants">
              {#each filteredDetailVariants as v (v.relPath)}
                <li>
                  <button
                    type="button"
                    class="variant-row"
                    class:cur={activeVariant?.relPath === v.relPath}
                    aria-pressed={activeVariant?.relPath === v.relPath}
                    on:click={() => {
                      selectedVariantKey = v.relPath;
                      identifyResult = null;
                      patchPreview = null;
                      patchNotice = '';
                    }}
                  >
                    <span class="variant-main">
                      <strong>{v.name}</strong>
                      <span class="variant-tags">
                        {#each v.regions as r}<Badge tone="neutral" size="sm">{r}</Badge>{/each}
                        {#if v.verified}<Badge tone="accent" size="sm">Verified [!]</Badge>{/if}
                        {#if v.version}<Badge tone="info" size="sm">{v.version}</Badge>{/if}
                        {#each v.patchTags as pt}<Badge tone="warn" size="sm">{pt}</Badge>{/each}
                      </span>
                    </span>
                    <small class="mono">{fmtBytes(v.bytes)}</small>
                  </button>
                </li>
              {/each}
            </ul>
          </div>

          {:else if detailTab === 'media'}
          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Artwork &amp; Screenshots ({activeDetails?.images.length ?? 0})</h3>
              <Button variant="secondary" size="sm" on:click={() => (artPickerOpen = true)}>
                Change artwork…
              </Button>
            </div>
            {#if activeDetails && activeDetails.images.length > 0}
              <div class="media-grid">
                {#each activeDetails.images as pic, i (pic.kind + pic.name + i)}
                  <button type="button" class="media-tile" on:click={() => (lightboxIndex = i)}>
                    <img src={pic.data_url} alt={pic.name} loading="lazy" />
                    <div>
                      <strong>{pic.kind}</strong>
                      <small>{pic.system}</small>
                    </div>
                  </button>
                {/each}
              </div>
            {:else}
              <p class="libv-notice">No provider artwork cached yet. Click <strong>Change artwork…</strong> to search Libretro or pick an image from your computer.</p>
            {/if}
          </div>

          {:else if detailTab === 'notes'}
          <div class="libv-card" data-testid="libv-notes-card">
            <div class="libv-card-head">
              <h3>Local game notes ({activeNotes.length})</h3>
              <Button variant="primary" size="sm" on:click={() => (noteComposerOpen = !noteComposerOpen)}>
                {noteComposerOpen ? 'Close' : 'Add note'}
              </Button>
            </div>
            {#if noteComposerOpen}
              <div class="note-form">
                <textarea rows="3" bind:value={noteDraft} placeholder="Write a reminder, patch version, or save note…" aria-label="New game note"></textarea>
                <div class="romm-actions">
                  <Button variant="primary" size="sm" disabled={!noteDraft.trim()} on:click={saveNewNote}>Save note</Button>
                  <Button variant="ghost" size="sm" on:click={() => { noteComposerOpen = false; noteDraft = ''; }}>Cancel</Button>
                </div>
              </div>
            {/if}
            {#if activeNotes.length === 0}
              <p class="libv-notice">No notes yet for {activeGroup.title}. Notes here share the same local store as the Core Game view.</p>
            {:else}
              <ul class="notes-list">
                {#each activeNotes as n (n.id)}
                  <li class="note-row">
                    {#if editingNoteId === n.id}
                      <textarea rows="3" bind:value={editDraft} aria-label="Edit game note"></textarea>
                      <div class="romm-actions">
                        <Button variant="primary" size="xs" on:click={() => saveEditNote(n.id)}>Save</Button>
                        <Button variant="ghost" size="xs" on:click={() => (editingNoteId = null)}>Cancel</Button>
                      </div>
                    {:else}
                      <p>{n.text}</p>
                      <div class="note-foot">
                        <small>{formatNoteDate(n.updatedAt)}</small>
                        <div>
                          <Button variant="ghost" size="xs" on:click={() => { editingNoteId = n.id; editDraft = n.text; }}>Edit</Button>
                          <Button variant="ghost" size="xs" on:click={() => deleteGameNote(activeNotesKey, n.id)}>Delete</Button>
                        </div>
                      </div>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </div>

          {:else if detailTab === 'saves'}
          <div class="libv-card" data-testid="save-sync-card">
            <div class="libv-card-head">
              <h3>3-Way Cross-Device Save Sync</h3>
              {#if savePlanResult}
                <Badge tone={savePlanResult.state === 'in_sync' ? 'accent' : savePlanResult.state === 'conflict' ? 'warn' : 'info'} size="sm">
                  {savePlanResult.state}
                </Badge>
              {/if}
            </div>
            <div class="save-sync-row">
              <label>
                <span>Card save format</span>
                <Select bind:value={saveCardFormat} aria-label="Card save format">
                  <option value="raw_sav">Raw .sav</option>
                  <option value="srm">EverDrive / RetroArch .srm</option>
                  <option value="m3_fixed512_k">M3 Sakura 512 KiB (.0)</option>
                </Select>
              </label>
              <label>
                <span>Vault save format</span>
                <Select bind:value={saveVaultFormat} aria-label="Vault save format">
                  <option value="srm">.srm</option>
                  <option value="raw_sav">.sav</option>
                </Select>
              </label>
              <Button variant="secondary" size="sm" disabled={saveBusy} on:click={() => runSaveSyncPreview(activeItem)}>
                Preview save sync
              </Button>
            </div>
            {#if savePlanResult}
              <p class="patch-preview">{savePlanResult.note}</p>
              <div class="romm-actions">
                <Button variant="secondary" size="sm" disabled={saveBusy} on:click={() => runSaveSync(activeItem, 'card_to_vault')}>
                  Copy Card → Vault
                </Button>
                <Button variant="primary" size="sm" disabled={saveBusy} on:click={() => runSaveSync(activeItem, 'vault_to_card')}>
                  Deploy Vault → Card
                </Button>
              </div>
            {/if}
            {#if saveNotice}<p class="libv-notice" role="status">{saveNotice}</p>{/if}
          </div>

          {:else if detailTab === 'patcher'}
          <div class="libv-tab-stack">
          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Non-destructive ROM patcher (IPS / BPS / UPS)</h3>
              <Badge tone="info" size="sm">Base ROM never modified</Badge>
            </div>
            <div class="patch-form">
              <div class="patch-row">
                <input
                  type="text"
                  aria-label="Patch file path"
                  placeholder="Path to .ips, .bps, or .ups patch…"
                  bind:value={patchPath}
                />
                <Button variant="secondary" size="sm" on:click={choosePatchFile}>Browse…</Button>
                <Button variant="secondary" size="sm" on:click={() => runPatchPreview(activeItem)} disabled={patching}>
                  Preview
                </Button>
              </div>
              {#if patchPreview}
                <div class="patch-preview">
                  <p>
                    Format: <strong>{patchPreview.format.toUpperCase()}</strong> ·
                    Base CRC32: <code>{patchPreview.base_crc32}</code> ·
                    Expected output: <strong>{patchPreview.expected_output_bytes ? fmtBytes(patchPreview.expected_output_bytes) : 'Unknown'}</strong>
                  </p>
                  <div class="patch-row">
                    <input
                      type="text"
                      aria-label="Patched output filename"
                      bind:value={patchOutputName}
                    />
                    <Button variant="primary" size="sm" disabled={patching || !patchPreview.supported} on:click={() => runApplyPatch(activeItem)}>
                      {patching ? 'Creating…' : 'Create patched ROM'}
                    </Button>
                  </div>
                </div>
              {/if}
              {#if patchNotice}
                <p class="libv-notice" role="status">{patchNotice}</p>
              {/if}
            </div>
          </div>

          {#if derivations.length}
            <div class="libv-card">
              <h3>Recent patched derivations</h3>
              <ul class="drv-list">
                {#each derivations.slice(0, 5) as d (d.id)}
                  <li>
                    <strong>{d.output_rel.split('/').pop()}</strong>
                    <small class="mono">{d.patch_format.toUpperCase()} · {d.patch_name} · CRC32 {d.output_crc32}</small>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
          </div>
          {/if}
          </div>
        </article>
      {/if}
    </div>
  {:else if !loading}
    <EmptyState
      icon="hard-drive"
      title="No games indexed from your configured source yet"
      description="Run a scan to index ROMs from your folder, or manage library sources and remote providers in Settings → Library."
    >
      {#if primaryLocalSource}
        <Button variant="primary" on:click={() => scanSource(primaryLocalSource)}>Scan library</Button>
      {/if}
      <Button variant="ghost" on:click={openLibrarySettings}>Manage sources</Button>
    </EmptyState>
  {/if}

  {#if queuedIntents.length > 0}
    <section class="libv-card" data-testid="offline-intent-queue-list" aria-label="Queued offline intents">
      <div class="libv-card-head">
        <h3>Queued Offline Intents</h3>
        <Badge tone="accent">{queuedIntents.length} queued</Badge>
      </div>
      <ul class="intent-queue-list">
        {#each queuedIntents as intent (intent.id)}
          <li class="intent-queue-item" data-testid="queued-intent-row">
            <div class="intent-queue-meta">
              <strong>{intent.title}</strong>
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

{#if lightboxIndex !== null && activeDetails?.images.length}
  <Lightbox
    items={activeDetails.images.map((pic) => ({ src: pic.data_url, alt: pic.name }))}
    index={lightboxIndex}
    label={activeGroup?.title ?? 'Artwork'}
    on:close={() => (lightboxIndex = null)}
  />
{/if}

{#if artPickerOpen && activeGroup && activeItem}
  <GameArtworkPickerSheet
    platformId={activeGroup.platformId}
    platformName={systemLabel(activeGroup.platformId)}
    romName={fileNameOnly(activeItem.rel_path)}
    current={$gameArtMap[gameArtCacheKey(activeGroup.platformId, fileNameOnly(activeItem.rel_path))] ?? null}
    close={() => (artPickerOpen = false)}
    onChanged={() => {
      void loadDetailsFor(activeGroup.platformId, fileNameOnly(activeItem.rel_path));
    }}
  />
{/if}

{#if sendModalGroups.length > 0}
  <LibrarySendModal
    groups={sendModalGroups}
    {vaultByKey}
    {sources}
    {bindings}
    onClose={() => (sendModalGroups = [])}
    onSent={async (msg) => {
      notice = msg;
      selectedGroupKeys = new Set();
      queuedIntents = await offlineIntentList(null, false).catch(() => queuedIntents);
    }}
  />
{/if}

<style>
  .libv { display: flex; flex-direction: column; gap: 18px; }
  .libv-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; }
  .libv-head h1 { margin: 2px 0 4px; font-size: 24px; }
  .libv-actions { display: flex; gap: 8px; flex-wrap: wrap; }
  .libv-scan-full {
    border: 1px solid var(--border); border-radius: 14px; background: var(--bg-card); padding: 24px;
    display: flex; flex-direction: column; gap: 18px; max-width: 820px;
  }
  .scan-full-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 14px; flex-wrap: wrap; }
  .scan-full-head h1 { margin: 2px 0 4px; font-size: 22px; }
  .scan-loc { margin: 0; color: var(--text-muted); }
  .scan-steps {
    list-style: none; margin: 0; padding: 0; display: flex; gap: 8px; flex-wrap: wrap;
  }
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
  .scan-metrics {
    display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; margin: 0;
  }
  .scan-metrics > div {
    padding: 10px 12px; border-radius: 10px; border: 1px solid var(--border); background: var(--bg-elevated);
  }
  .scan-metrics dt { font-size: 11px; text-transform: uppercase; letter-spacing: .04em; color: var(--text-muted); }
  .scan-metrics dd { margin: 4px 0 0; font-size: 16px; font-weight: 700; color: var(--text); }
  .scan-metrics dd small { font-size: 12px; font-weight: 500; color: var(--text-muted); }
  .scan-current { margin: 0; color: var(--text-muted); word-break: break-all; }
  .scan-full-actions { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  .scan-inline-banner { gap: 10px; }
  .libv-setup { display: flex; flex-direction: column; gap: 18px; max-width: 860px; }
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
  .libv-toolbar { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  .libv-summary { display: flex; align-items: baseline; gap: 10px; font-size: 13px; color: var(--text-secondary); }
  .libv-summary strong { color: var(--text); font-size: 14px; }
  .libv-search {
    display: flex; align-items: center; gap: 6px; padding: 6px 10px;
    border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card); min-width: 240px;
  }
  .libv-search input { border: none; background: transparent; color: var(--text); outline: none; width: 100%; font-size: 13px; }
  .libv-workspace { display: grid; grid-template-columns: 210px minmax(260px, 340px) minmax(0, 1fr); gap: 16px; align-items: start; }
  @media (max-width: 1060px) { .libv-workspace { grid-template-columns: 190px 1fr; } .libv-detail { grid-column: 1 / -1; } }
  @media (max-width: 720px) { .libv-workspace { grid-template-columns: 1fr; } }
  .libv-sys-nav {
    border: 1px solid var(--border); border-radius: 12px; background: var(--bg-card); padding: 12px;
    display: flex; flex-direction: column; gap: 10px; position: sticky; top: 16px; max-height: calc(100vh - 32px);
  }
  .sys-nav-head { display: flex; justify-content: space-between; align-items: center; gap: 8px; }
  .sys-search-box {
    display: flex; align-items: center; gap: 6px; padding: 5px 9px; border-radius: 8px;
    border: 1px solid var(--border); background: var(--bg-elevated);
  }
  .sys-search-box input { border: none; background: transparent; color: var(--text); outline: none; width: 100%; font-size: 12.5px; }
  .sys-nav-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; overflow: auto; max-height: 60vh; }
  .sys-row {
    width: 100%; padding: 7px 9px; border-radius: 8px; border: 1px solid transparent; background: transparent;
    color: var(--text-secondary); text-align: left; cursor: pointer; display: flex; justify-content: space-between; align-items: center; gap: 8px; font-size: 13px;
  }
  .sys-row:hover { background: var(--bg-elevated); color: var(--text); }
  .sys-row.on { background: var(--accent-soft-bg); border-color: var(--accent-soft-border); color: var(--accent-soft-text); font-weight: 600; }
  .sys-row-main { display: flex; flex-direction: column; min-width: 0; }
  .sys-row-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sys-row-main small { font-size: 10.5px; color: var(--text-muted); }
  .sys-row-count { font-size: 11.5px; color: var(--text-muted); flex-shrink: 0; }
  .libv-titles-col { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
  .libv-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .libv-row {
    width: 100%; padding: 9px 10px; border-radius: 10px; border: 1px solid var(--border);
    background: var(--bg-card); text-align: left; cursor: pointer; display: flex; align-items: center; gap: 10px;
  }
  .libv-row.cur { border-color: var(--accent); background: var(--accent-soft-bg); }
  .libv-thumb {
    width: 40px; height: 52px; flex-shrink: 0; border-radius: 6px; overflow: hidden;
    background: var(--bg-elevated); border: 1px solid var(--border); display: grid; place-items: center;
    font-size: 10px; font-weight: 700; color: var(--text-muted);
  }
  .libv-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .libv-row-body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .libv-row-top { display: flex; justify-content: space-between; align-items: flex-start; gap: 6px; }
  .libv-row-top strong { font-size: 13.5px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .libv-row-badges { display: inline-flex; gap: 4px; flex-shrink: 0; }
  .libv-row small { font-size: 12px; color: var(--text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .libv-empty-filter { padding: 12px; font-size: 13px; color: var(--text-muted); }
  .libv-detail {
    border: 1px solid var(--border); border-radius: 14px; background: var(--bg-card); padding: 20px;
    display: flex; flex-direction: column; gap: 16px; min-width: 0;
  }
  .libv-detail-hero { display: flex; gap: 16px; align-items: flex-start; flex-wrap: wrap; }
  .hero-cover {
    width: 112px; height: 144px; flex-shrink: 0; border-radius: 10px; overflow: hidden;
    border: 1px solid var(--border); background: var(--bg-elevated); display: grid; place-items: center;
  }
  .hero-cover img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .hero-cover-empty { display: grid; place-items: center; gap: 4px; color: var(--text-muted); }
  .hero-meta { flex: 1; min-width: 220px; display: flex; flex-direction: column; gap: 10px; }
  .hero-pills { display: flex; gap: 6px; flex-wrap: wrap; }
  .hero-gallery { display: flex; gap: 8px; flex-wrap: wrap; }
  .hero-gal-btn {
    padding: 0; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-elevated);
    overflow: hidden; cursor: pointer; display: flex; flex-direction: column; width: 64px;
  }
  .hero-gal-btn img { width: 64px; height: 48px; object-fit: cover; display: block; }
  .hero-gal-btn span { font-size: 10px; padding: 2px 4px; color: var(--text-muted); text-transform: uppercase; }
  .variants-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .variant-row {
    width: 100%; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card);
    text-align: left; cursor: pointer; display: flex; justify-content: space-between; align-items: center; gap: 10px;
  }
  .variant-row.cur { border-color: var(--accent); background: var(--accent-soft-bg); }
  .variant-main { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .variant-main strong { font-size: 13px; color: var(--text); overflow-wrap: anywhere; }
  .variant-tags { display: flex; gap: 4px; flex-wrap: wrap; }
  .libv-detail-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  .libv-detail-head h2 { margin: 2px 0 4px; font-size: 19px; }
  .sub-path { margin: 0; color: var(--text-muted); }
  .libv-card {
    border: 1px solid var(--border); border-radius: 11px; background: var(--bg-elevated); padding: 14px;
    display: flex; flex-direction: column; gap: 12px;
  }
  .libv-card-head { display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .libv-card-head h3 { margin: 0; font-size: 14px; }
  .libv-facts { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 10px; margin: 0; }
  .libv-facts dt { font-size: 11px; text-transform: uppercase; letter-spacing: .04em; color: var(--text-muted); }
  .libv-facts dd { margin: 2px 0 0; font-size: 13px; color: var(--text); word-break: break-word; }
  .patch-form { display: flex; flex-direction: column; gap: 10px; }
  .patch-row { display: flex; gap: 8px; align-items: center; }
  .patch-row input[type='text'] {
    flex: 1; padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-card); color: var(--text); font-size: 13px;
  }
  .patch-preview p { margin: 0 0 8px; font-size: 13px; color: var(--text-secondary); }
  .drv-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .drv-list li { display: flex; justify-content: space-between; gap: 10px; font-size: 12.5px; }
  .libv-toolbar-right { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .romm-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 10px; }
  .romm-grid label, .save-sync-row label { display: grid; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .romm-grid input { padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card); color: var(--text); font-size: 13px; }
  .romm-actions, .save-sync-row { display: flex; align-items: flex-end; gap: 10px; flex-wrap: wrap; }
  .intent-dest-label { flex: 1; min-width: 220px; }
  .intent-dest-label input {
    width: 100%; padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-card); color: var(--text); font-size: 13px;
  }
  .intent-queue-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .intent-queue-item {
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-card);
  }
  .intent-queue-meta { display: flex; flex-direction: column; gap: 2px; }
  .intent-queue-meta strong { font-size: 13px; color: var(--text); }
  .intent-queue-meta small { color: var(--text-muted); }
  .libv-list-ctrls { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; }
  .libv-list-btns { display: flex; gap: 6px; align-items: center; }
  .libv-batch-bar {
    display: flex; align-items: center; gap: 8px; padding: 5px 9px; border-radius: 9px;
    border: 1px solid var(--accent-soft-border); background: var(--accent-soft-bg); font-size: 12px;
  }
  .libv-title-li { display: flex; align-items: stretch; gap: 6px; }
  .libv-pick-wrap { display: flex; align-items: center; padding: 0 2px; cursor: pointer; }
  .hero-actions { display: flex; gap: 8px; flex-wrap: wrap; }
  .libv-tab-stack { display: flex; flex-direction: column; gap: 14px; }
  .libv-overview-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 14px; align-items: start; }
  .libv-ov-col { display: flex; flex-direction: column; gap: 14px; }
  .variants-filters { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .media-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 10px; }
  .media-tile {
    padding: 0; border-radius: 10px; border: 1px solid var(--border); background: var(--bg-card);
    overflow: hidden; cursor: pointer; text-align: left; display: flex; flex-direction: column;
  }
  .media-tile img { width: 100%; height: 110px; object-fit: cover; display: block; }
  .media-tile div { padding: 7px 9px; display: grid; gap: 2px; }
  .media-tile strong { font-size: 12px; text-transform: uppercase; color: var(--text); }
  .media-tile small { font-size: 11px; color: var(--text-muted); }
  .note-form { display: grid; gap: 8px; }
  .note-form textarea, .note-row textarea {
    width: 100%; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-card); color: var(--text); font: inherit; font-size: 13px; resize: vertical;
  }
  .notes-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .note-row {
    padding: 10px 12px; border-radius: 9px; border: 1px solid var(--border); background: var(--bg-card);
    display: grid; gap: 6px;
  }
  .note-row p { margin: 0; font-size: 13px; color: var(--text); white-space: pre-wrap; }
  .note-foot { display: flex; justify-content: space-between; align-items: center; gap: 8px; color: var(--text-muted); font-size: 11.5px; }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { Badge, Button, EmptyState, Icon, Input, Select, Tabs, ViewToggle } from '@ui';
  import { onFileDrop, zoneAt } from './dropTarget';
  import type {
    CardBindingRecord,
    DerivationRecipe,
    EnricherConfig,
    HeaderMode,
    LibraryCollectionRecord,
    LibrarySourceConfig,
    OfflineIntentRecord,
    PatchChainPreview,
    PatchPreview,
    SaveFormat,
    SaveSyncDirection,
    SaveSyncPlan,
    SyncPatchRecipe,
    TrashQuarantineRecord,
    VaultItemRecord,
  } from './generated';
  import type { VaultIdentifyResult } from './tau-api';
  import {
    gameDetailsRead,
    offlineIntentDismiss,
    offlineIntentQueue,
    saveSyncExecute,
    saveSyncPlan,
    vaultApplyPatch,
    vaultApplyPatchChain,
    vaultCollectionSetMembers,
    vaultCollectionUpsert,
    vaultFilter1g1r,
    vaultIdentifyFile,
    vaultIdentifyInternal,
    vaultImportFiles,
    vaultLinkMod,
    vaultPreviewPatch,
    vaultPreviewPatchChain,
    vaultRenameFile,
    vaultSyncRecipeCreate,
    vaultSyncRecipeDelete,
    vaultTrashMove,
    vaultUnlinkMod,
    type ModMetadataRecord,
    type VaultModPatchUpdateResult,
  } from './tau-api';
  import { collectionItemKeyForGroup } from './collectionsEval';
  import { groupGameEntries, type GameGroup } from './gameVariants';
  import {
    deprioritizePlatform,
    gameArtCacheKey,
    gameArtMap,
    gameEnrichStatusMap,
    gameMetaMap,
    lazyGameArt,
    prioritizePlatformItems,
    requestGameArt,
  } from './gameArtStore';
  import {
    platformCoverSpec,
    platformCoverStyle,
    platformDefaultCoverUrl,
  } from './platformCoverArt';
  import {
    GAME_STATUS_OPTIONS,
    gameStatusKey,
    gameStatusMap,
    type GameStatusId,
  } from './gameStatusStore';
  import {
    addGameNote,
    deleteGameNote,
    gameNotesKey,
    gameNotesMap,
    retargetGameNotes,
    updateGameNote,
  } from './gameNotesStore';
  import type { LibraryPlatformSummary } from './LibraryPlatformsView.svelte';
  import LibraryFilesView from './LibraryFilesView.svelte';
  import ModDetectModal from './ModDetectModal.svelte';
  import ModInspectorModal from './ModInspectorModal.svelte';
  import GameStatusMenu from './GameStatusMenu.svelte';
  import GameArtworkPickerSheet from './GameArtworkPickerSheet.svelte';
  import LibrarySendModal from './LibrarySendModal.svelte';
  import Lightbox from './Lightbox.svelte';
  import { platformFallbackArt } from './platformArt';
  import { platformHardwareIcon } from './platformCatalog';
  import { day } from './coresFormat';
  import { errorMessage } from './backend';
  import { cardBindingStore, refreshOfflineReconcile } from './systemStore';
  import type { GameDetailsView } from './types';

  export let platform: LibraryPlatformSummary;
  export let groups: GameGroup[] = [];
  export let platformItems: VaultItemRecord[] = [];
  export let allItems: VaultItemRecord[] = [];
  export let modItems: VaultItemRecord[] = [];
  export let modMetaByKey: Map<string, ModMetadataRecord> = new Map();
  export let vaultByKey: Map<string, VaultItemRecord>;
  export let sources: LibrarySourceConfig[] = [];
  export let derivations: DerivationRecipe[] = [];
  export let bindings: CardBindingRecord[] = [];
  export let queuedIntents: OfflineIntentRecord[] = [];
  export let syncRecipes: SyncPatchRecipe[] = [];
  export let collections: LibraryCollectionRecord[] = [];
  export let trashItems: TrashQuarantineRecord[] = [];
  export let enricherConfig: EnricherConfig | null = null;
  export let initialGroupKey = '';
  export let primaryLocalSource: LibrarySourceConfig | null = null;
  export let scanning = false;
  export let onBack: () => void = () => {};
  export let onRescan: () => void = () => {};
  export let onOpenSettings: () => void = () => {};
  export let onChanged: () => Promise<void> | void = async () => {};
  export let onNotice: (msg: string) => void = () => {};
  export let onQueueRefresh: () => Promise<void> | void = async () => {};

  const GAMES_VIEW_MODE_KEY = 'tau.library.gamesViewMode';

  type PlatTabId = 'games' | 'files' | 'saves' | 'patcher' | 'details';
  type GameDetailTabId = 'overview' | 'variants' | 'mods' | 'media' | 'notes' | 'saves' | 'patcher';

  let platTab: PlatTabId = 'games';
  let lastPlatformId = '';
  let gamesQuery = '';
  let genreFilter = '';
  let statusFilter = '';
  let showHidden = false;
  let gamesSort: 'name' | 'size' | 'variants' = 'name';
  let gamesViewMode: 'grid' | 'list' = (() => {
    try {
      return localStorage.getItem(GAMES_VIEW_MODE_KEY) === 'list' ? 'list' : 'grid';
    } catch {
      return 'grid';
    }
  })();

  let use1g1r = false;
  let regionPriorityText = 'USA, World, Europe, Japan';
  let oneG1rKeptSet: Set<string> | null = null;
  let oneG1rSummary = '';

  let visibleLimit = 60;
  let lastFilterKey = '';
  let selectMode = false;
  let selectedGroupKeys = new Set<string>();
  let sendModalGroups: GameGroup[] = [];
  let sendInitialRecipeIds: string[] = [];
  let modDetectOpen = false;
  let lastInitGroupKey = '';
  let collectionMenuOpen = false;
  let newColName = '';
  let colBusy = false;
  let trashConfirmActive = false;
  let trashBusy = false;

  let activeGroupKey = '';
  let selectedVariantKey = '';
  let gameDetailTab: GameDetailTabId = 'overview';
  let variantsFilter: 'all' | 'clean' | 'patched' = 'all';

  let activeDetails: GameDetailsView | null = null;
  let detailsLoading = false;
  let lastDetailsReqKey = '';
  let lightboxIndex: number | null = null;
  let artPickerTarget: { romName: string } | null = null;

  let noteComposerOpen = false;
  let noteDraft = '';
  let noteTargetFilter = 'all';
  let noteTargetModRel = '';
  let editingNoteId: string | null = null;
  let editDraft = '';
  let editTargetModRel = '';

  let identifying = false;
  let identifyResult: VaultIdentifyResult | null = null;
  let internalBusy = false;
  let attachModRel = '';
  let attachModLabel = '';
  let modBusy = false;
  let modRenameRel = '';
  let modRenameDraft = '';
  let inspectorModItem: VaultItemRecord | null = null;
  let inspectorTab: 'metadata' | 'patch' = 'metadata';

  let patchRomKey = '';
  let patchPath = '';
  let patchHeaderMode: HeaderMode = 'auto';
  let patchExtraSteps: Array<{ path: string; headerMode: HeaderMode }> = [];
  let patchOutputName = '';
  let patchModLabel = 'Patch';
  let patchVersion = '';
  let patchPreview: PatchPreview | null = null;
  let chainPreview: PatchChainPreview | null = null;
  let patching = false;
  let patchNotice = '';
  let dropHoverZone = '';

  let saveRomKey = '';
  let saveCardPath = '/Volumes/Pocket';
  let saveCardFormat: SaveFormat = 'raw_sav';
  let saveVaultFormat: SaveFormat = 'srm';
  let savePlanResult: SaveSyncPlan | null = null;
  let saveBusy = false;
  let saveNotice = '';

  let selectedBindingKey = '';
  let intentDestRel = '';
  let lastIntentDefaultKey = '';
  let intentBusy = false;
  let intentNotice = '';

  let lastPrioritizedPlatformId = '';
  let lastPrioritizedKey = '';
  onDestroy(() => {
    if (lastPrioritizedPlatformId) deprioritizePlatform(lastPrioritizedPlatformId);
  });

  function setGamesViewMode(next: 'grid' | 'list') {
    gamesViewMode = next;
    try {
      localStorage.setItem(GAMES_VIEW_MODE_KEY, next);
    } catch {
      // ignore storage errors
    }
  }

  function fileNameOnly(p: string): string {
    return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
  }

  function fmtBytes(bytes: number): string {
    if (!bytes) return '0 KB';
    if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
    if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  const formatNoteDate = (stamp: number) =>
    stamp
      ? new Date(stamp > 1e12 ? stamp : stamp * 1000).toLocaleDateString(undefined, {
          year: 'numeric',
          month: 'short',
          day: 'numeric',
        })
      : 'Unknown date';

  function absPathFor(item: VaultItemRecord): string {
    const src = sources.find((s) => s.id === item.source_id);
    if (!src) return item.rel_path;
    return `${src.location.replace(/\/+$/, '')}/${item.rel_path.replace(/^\/+/, '')}`;
  }

  $: if (platform.id !== lastPlatformId) {
    lastPlatformId = platform.id;
    platTab = 'games';
    gamesQuery = '';
    genreFilter = '';
    statusFilter = '';
    activeGroupKey = '';
    selectedVariantKey = '';
    selectMode = false;
    selectedGroupKeys = new Set();
    visibleLimit = 60;
    identifyResult = null;
    patchPreview = null;
    chainPreview = null;
    patchNotice = '';
    savePlanResult = null;
    saveNotice = '';
  }

  $: if (initialGroupKey && initialGroupKey !== lastInitGroupKey) {
    lastInitGroupKey = initialGroupKey;
    const target = groups.find((g) => g.key === initialGroupKey);
    if (target) openGame(target);
  }

  $: if (bindings.length > 0 && !bindings.some((b) => b.card_key === selectedBindingKey)) {
    selectedBindingKey = bindings[0].card_key;
  }
  $: activeBinding = bindings.find((b) => b.card_key === selectedBindingKey) ?? bindings[0] ?? null;

  /** With 1G1R on, each game keeps only its chosen versions; games with none are left out. Nothing is changed on disk. */
  function narrowGroups(list: GameGroup[], kept: Set<string>): GameGroup[] {
    return list.flatMap((g) => {
      const variants = g.variants.filter((v) => kept.has(v.relPath));
      if (!variants.length) return [];
      const primary = variants.find((v) => v.relPath === g.primary.relPath) ?? variants[0];
      return [{ ...g, variants, primary, totalBytes: variants.reduce((n, v) => n + v.bytes, 0) }];
    });
  }
  $: eligibleGroups = use1g1r && oneG1rKeptSet ? narrowGroups(groups, oneG1rKeptSet) : groups;

  $: genreCounts = (() => {
    const counts = new Map<string, number>();
    let missing = 0;
    for (const g of eligibleGroups) {
      const meta = $gameMetaMap[gameArtCacheKey(g.platformId, fileNameOnly(g.primary.relPath))];
      if (meta?.genre) counts.set(meta.genre, (counts.get(meta.genre) ?? 0) + 1);
      else missing++;
    }
    if (!counts.size) return [];
    const list = [...counts.entries()]
      .sort((a, b) => a[0].localeCompare(b[0]))
      .map(([name, count]) => ({ name, count }));
    if (missing > 0) list.push({ name: '__other__', count: missing });
    return list;
  })();

  $: filteredGroups = (() => {
    const q = gamesQuery.trim().toLowerCase();
    const list = eligibleGroups.filter((g) => {
      const romName = fileNameOnly(g.primary.relPath);
      const meta = $gameMetaMap[gameArtCacheKey(g.platformId, romName)];
      const st = ($gameStatusMap[gameStatusKey(g.platformId, g.key)] ?? null) as GameStatusId | null;
      if (statusFilter === 'unset') {
        if (st !== null) return false;
      } else if (statusFilter) {
        if (st !== statusFilter) return false;
      } else if (!showHidden && st === 'hidden') {
        return false;
      }
      if (genreFilter) {
        if (genreFilter === '__other__' ? !!meta?.genre : meta?.genre !== genreFilter) return false;
      }
      if (!q) return true;
      if (g.title.toLowerCase().includes(q)) return true;
      if (meta?.genre?.toLowerCase().includes(q) || meta?.developer?.toLowerCase().includes(q)) return true;
      return g.variants.some((v) => {
        const item = vaultByKey.get(v.relPath);
        return (
          v.name.toLowerCase().includes(q) ||
          v.relPath.toLowerCase().includes(q) ||
          (item?.internal_id ?? '').toLowerCase().includes(q) ||
          (item?.internal_title ?? '').toLowerCase().includes(q) ||
          (item?.canonical_title ?? '').toLowerCase().includes(q)
        );
      });
    });

    if (gamesSort === 'size') {
      return [...list].sort((a, b) => b.primary.bytes - a.primary.bytes || a.title.localeCompare(b.title));
    }
    if (gamesSort === 'variants') {
      return [...list].sort((a, b) => b.variants.length - a.variants.length || a.title.localeCompare(b.title));
    }
    return [...list].sort((a, b) => a.title.localeCompare(b.title));
  })();

  $: {
    const fk = `${platform.id}|${gamesQuery}|${genreFilter}|${statusFilter}|${showHidden}|${gamesSort}|${use1g1r}`;
    if (fk !== lastFilterKey) {
      lastFilterKey = fk;
      visibleLimit = 60;
    }
  }

  $: modsByGroupKey = (() => {
    const map = new Map<string, VaultItemRecord[]>();
    for (const g of groups) {
      const parentRels = new Set(
        g.variants
          .map((v) => vaultByKey.get(v.relPath)?.rel_path)
          .filter((x): x is string => !!x),
      );
      const matched = modItems.filter((m) => !!m.parent_rel_path && parentRels.has(m.parent_rel_path));
      if (matched.length) map.set(g.key, matched);
    }
    return map;
  })();

  $: activeMods = activeGroup ? (modsByGroupKey.get(activeGroup.key) ?? []) : [];

  $: activeSyncRecipes = (() => {
    if (!activeGroup) return [] as SyncPatchRecipe[];
    const parentKeys = new Set<string>();
    for (const v of activeGroup.variants) {
      const it = vaultByKey.get(v.relPath);
      if (it) parentKeys.add(`${it.source_id}:${it.rel_path}`);
    }
    return syncRecipes.filter((r) => parentKeys.has(`${r.source_id}:${r.base_rel_path}`));
  })();

  $: attachableModCandidates = activeGroup && activeItem
    ? platformItems.filter(
        (it) =>
          !it.parent_rel_path &&
          it.rel_path !== activeItem.rel_path &&
          !activeGroup.variants.some((v) => vaultByKey.get(v.relPath)?.rel_path === it.rel_path),
      )
    : [];

  $: if (attachableModCandidates.length && !attachableModCandidates.some((c) => c.rel_path === attachModRel)) {
    attachModRel = attachableModCandidates[0].rel_path;
  }

  $: visibleGroups = filteredGroups.slice(0, visibleLimit);
  $: coverSpec = platformCoverSpec(platform.id);
  $: defaultCover = platformDefaultCoverUrl(platform.id);

  $: {
    const pid = platform.id;
    const pKey = `${pid}:${groups.length}:${groups[0]?.key ?? ''}`;
    if (pid && pid !== 'tau' && pid !== 'gamebub' && pid !== 'other') {
      if (lastPrioritizedPlatformId && lastPrioritizedPlatformId !== pid) {
        deprioritizePlatform(lastPrioritizedPlatformId);
      }
      if (pKey !== lastPrioritizedKey) {
        lastPrioritizedKey = pKey;
        lastPrioritizedPlatformId = pid;
        prioritizePlatformItems(
          pid,
          groups.map((g) => fileNameOnly(g.primary.relPath)),
        );
      }
    }
  }

  $: activeGroup = activeGroupKey
    ? (eligibleGroups.find((g) => g.key === activeGroupKey) ?? groups.find((g) => g.key === activeGroupKey) ?? null)
    : null;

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

  $: filteredNotes = activeNotes.filter((n) => {
    if (noteTargetFilter === 'all') return true;
    if (noteTargetFilter === 'base') return !n.targetModRel;
    return n.targetModRel === noteTargetFilter;
  });

  function modMetaFor(item: VaultItemRecord): ModMetadataRecord | null {
    return modMetaByKey.get(`${item.source_id}:${item.rel_path}`) ?? null;
  }

  function modDisplayTitle(item: VaultItemRecord): string {
    return modMetaFor(item)?.display_name?.trim() || fileNameOnly(item.rel_path);
  }

  function noteCountForMod(modRel: string | null): number {
    if (modRel === null) return activeNotes.filter((n) => !n.targetModRel).length;
    return activeNotes.filter((n) => n.targetModRel === modRel).length;
  }

  function guessPatchVersion(pathOrName: string): string {
    const stem = fileNameOnly(pathOrName).replace(/\.[^./\\]{1,7}$/, '');
    const m = stem.match(/\b(?:v|ver\.?\s*)(\d+(?:\.\d+)*[a-z]?)\b/i);
    return m ? `v${m[1]}` : '';
  }

  function openModNotes(modRel: string, startComposer = false) {
    gameDetailTab = 'notes';
    noteTargetFilter = modRel;
    if (startComposer) {
      noteTargetModRel = modRel;
      noteComposerOpen = true;
    }
  }

  $: filteredDetailVariants = activeGroup
    ? activeGroup.variants.filter((v) => {
        if (variantsFilter === 'clean') return !v.isPatched;
        if (variantsFilter === 'patched') return v.isPatched;
        return true;
      })
    : [];

  $: platformRomItems = groups.flatMap((g) =>
    g.variants
      .map((v) => vaultByKey.get(v.relPath))
      .filter((x): x is VaultItemRecord => !!x),
  );

  $: if (platformRomItems.length && !platformRomItems.some((it) => `${it.source_id}:${it.rel_path}` === saveRomKey)) {
    saveRomKey = `${platformRomItems[0].source_id}:${platformRomItems[0].rel_path}`;
  }
  $: if (platformRomItems.length && !platformRomItems.some((it) => `${it.source_id}:${it.rel_path}` === patchRomKey)) {
    patchRomKey = `${platformRomItems[0].source_id}:${platformRomItems[0].rel_path}`;
  }
  $: activePlatSaveItem = vaultByKey.get(saveRomKey) ?? platformRomItems[0] ?? null;
  $: activePlatPatchItem = vaultByKey.get(patchRomKey) ?? platformRomItems[0] ?? null;

  $: platformDerivations = derivations.filter((d) => {
    const p = platform.id.toLowerCase();
    return d.output_rel.toLowerCase().includes(`/${p}/`) || platformRomItems.some((it) => it.normalized_sha256 === d.base_sha256);
  });

  $: platformQueuedIntents = queuedIntents.filter((intent) => {
    const p = platform.id.toLowerCase();
    return (
      intent.dest_rel_path.toLowerCase().includes(`/${p}/`) ||
      platformRomItems.some((it) => absPathFor(it) === intent.source_path)
    );
  });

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

  $: {
    const itemKey = activeItem ? `${activeItem.source_id}:${activeItem.rel_path}` : '';
    const nextDefaultKey = `${itemKey}|${activeBinding?.card_key ?? ''}`;
    if (nextDefaultKey !== lastIntentDefaultKey) {
      lastIntentDefaultKey = nextDefaultKey;
      intentDestRel = defaultDestForBinding(activeBinding, activeItem);
      intentNotice = '';
    }
  }

  function openGame(g: GameGroup) {
    activeGroupKey = g.key;
    selectedVariantKey = g.primary.relPath;
    gameDetailTab = 'overview';
    noteTargetFilter = 'all';
    noteTargetModRel = '';
    editTargetModRel = '';
    inspectorModItem = null;
    identifyResult = null;
    patchPreview = null;
    chainPreview = null;
    patchNotice = '';
    savePlanResult = null;
    saveNotice = '';
  }

  $: if (initialGroupKey && initialGroupKey !== lastInitGroupKey) {
    lastInitGroupKey = initialGroupKey;
    const target = groups.find((g) => g.key === initialGroupKey);
    if (target) openGame(target);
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

  $: selectedGroupsList = filteredGroups.filter((g) => selectedGroupKeys.has(g.key));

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
      oneG1rSummary = `1G1R active (${res.kept_count} of ${res.total_count} ROMs)`;
    } catch (err) {
      use1g1r = false;
      onNotice(`Could not apply 1G1R filter: ${errorMessage(err)}`);
    }
  }

  function saveNewNote() {
    if (!activeNotesKey) return;
    const modItem = noteTargetModRel
      ? (activeMods.find((m) => m.rel_path === noteTargetModRel) ?? null)
      : null;
    const target = modItem
      ? { modRel: modItem.rel_path, modName: modDisplayTitle(modItem) }
      : { modRel: null, modName: null };
    if (addGameNote(activeNotesKey, noteDraft, target)) {
      noteDraft = '';
      noteComposerOpen = false;
    }
  }

  function saveEditNote(id: string) {
    if (!activeNotesKey) return;
    const modItem = editTargetModRel
      ? (activeMods.find((m) => m.rel_path === editTargetModRel) ?? null)
      : null;
    const target = modItem
      ? { modRel: modItem.rel_path, modName: modDisplayTitle(modItem) }
      : { modRel: null, modName: null };
    updateGameNote(activeNotesKey, id, editDraft, target);
    editingNoteId = null;
    editDraft = '';
    editTargetModRel = '';
  }

  async function verifyIdentity(item: VaultItemRecord) {
    identifying = true;
    identifyResult = null;
    try {
      identifyResult = await vaultIdentifyFile(absPathFor(item), item.platform_id, null);
    } catch (err) {
      onNotice(`Hash check failed: ${errorMessage(err)}`);
    } finally {
      identifying = false;
    }
  }

  async function identifyInternalForItem(item: VaultItemRecord) {
    internalBusy = true;
    try {
      const res = await vaultIdentifyInternal(item.source_id, item.rel_path, true);
      await onChanged();
      requestGameArt(platform.id, fileNameOnly(item.rel_path), true);
      void loadDetailsFor(platform.id, fileNameOnly(item.rel_path));
      const bits: string[] = [];
      if (res.item.internal_id) bits.push(`ID ${res.item.internal_id}`);
      if (res.item.internal_title) bits.push(`"${res.item.internal_title}"`);
      if (res.hasheous_title) bits.push(`Matched: ${res.hasheous_title}`);
      onNotice(bits.length ? `Identified ${fileNameOnly(item.rel_path)}: ${bits.join(' · ')}` : 'Inspected ROM header (no embedded serial found).');
    } catch (err) {
      onNotice(`Internal identify failed: ${errorMessage(err)}`);
    } finally {
      internalBusy = false;
    }
  }

  async function linkExistingAsMod(parentItem: VaultItemRecord) {
    if (!attachModRel) return;
    modBusy = true;
    try {
      await vaultLinkMod(parentItem.source_id, attachModRel, parentItem.rel_path, attachModLabel.trim() || null);
      attachModLabel = '';
      await onChanged();
      onNotice(`Added "${fileNameOnly(attachModRel)}" to ${fileNameOnly(parentItem.rel_path)} mods.`);
    } catch (err) {
      onNotice(`Could not link mod: ${errorMessage(err)}`);
    } finally {
      modBusy = false;
    }
  }

  async function importRomAsMod(parentItem: VaultItemRecord) {
    const targetSrc = primaryLocalSource?.id ?? parentItem.source_id;
    try {
      const picked = await open({
        multiple: true,
        directory: false,
        title: `Import ROM mod(s) for ${fileNameOnly(parentItem.rel_path)}`,
      });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      if (!paths.length) return;
      modBusy = true;
      const imported = await vaultImportFiles(targetSrc, paths, platform.id);
      for (const rec of imported) {
        await vaultLinkMod(rec.source_id, rec.rel_path, parentItem.rel_path, attachModLabel.trim() || null);
      }
      attachModLabel = '';
      await onChanged();
      onNotice(`Imported and linked ${imported.length} mod${imported.length === 1 ? '' : 's'}.`);
    } catch (err) {
      onNotice(`Import mod failed: ${errorMessage(err)}`);
    } finally {
      modBusy = false;
    }
  }

  async function unlinkModItem(modItem: VaultItemRecord) {
    modBusy = true;
    try {
      await vaultUnlinkMod(modItem.source_id, modItem.rel_path);
      await onChanged();
      onNotice(`Unlinked "${fileNameOnly(modItem.rel_path)}".`);
    } catch (err) {
      onNotice(`Could not unlink mod: ${errorMessage(err)}`);
    } finally {
      modBusy = false;
    }
  }

  async function commitModRename(modItem: VaultItemRecord) {
    const clean = modRenameDraft.trim();
    if (!clean || clean === fileNameOnly(modItem.rel_path)) {
      modRenameRel = '';
      return;
    }
    modBusy = true;
    try {
      const updated = await vaultRenameFile(modItem.source_id, modItem.rel_path, clean);
      if (activeNotesKey) {
        retargetGameNotes(activeNotesKey, modItem.rel_path, updated.rel_path, modMetaFor(modItem)?.display_name ?? updated.title);
      }
      if (noteTargetFilter === modItem.rel_path) noteTargetFilter = updated.rel_path;
      modRenameRel = '';
      await onChanged();
      onNotice(`Renamed mod to ${clean}.`);
    } catch (err) {
      onNotice(`Rename mod failed: ${errorMessage(err)}`);
    } finally {
      modBusy = false;
    }
  }

  function sendMods(mods: VaultItemRecord[]) {
    if (!mods.length) return;
    const modGroups = groupGameEntries(
      mods.map((it) => ({
        name: fileNameOnly(it.rel_path),
        relPath: `${it.source_id}:${it.rel_path}`,
        folderRel: '',
        bytes: it.bytes,
        modified: it.updated_at_unix,
        platformId: platform.id,
        platformName: platform.name,
      })),
    );
    if (modGroups.length) sendModalGroups = modGroups;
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

  function allPatchSteps(): Array<{ path: string; headerMode: HeaderMode }> {
    return [{ path: patchPath, headerMode: patchHeaderMode }, ...patchExtraSteps];
  }

  function setAllPatchSteps(next: Array<{ path: string; headerMode: HeaderMode }>) {
    if (next.length === 0) {
      patchPath = '';
      patchHeaderMode = 'auto';
      patchExtraSteps = [];
    } else {
      patchPath = next[0].path;
      patchHeaderMode = next[0].headerMode;
      patchExtraSteps = next.slice(1);
    }
    patchPreview = null;
    chainPreview = null;
  }

  function isPatchFilePath(p: string): boolean {
    return /\.(ips32?|bps|ups|xdelta3?|vcdiff|delta|ppf|aps|rup|ebp)$/i.test(p.trim());
  }

  async function choosePatchFile(stepIdx = 0) {
    try {
      const picked = await open({
        directory: false,
        multiple: false,
        title: 'Choose IPS, IPS32, BPS, UPS, xdelta3, PPF, APS, or RUP patch file',
      });
      if (typeof picked === 'string') {
        const steps = allPatchSteps();
        if (stepIdx < steps.length) {
          steps[stepIdx] = { ...steps[stepIdx], path: picked };
        } else {
          steps.push({ path: picked, headerMode: 'auto' });
        }
        setAllPatchSteps(steps);
        patchNotice = '';
        const gv = guessPatchVersion(picked);
        if (gv) patchVersion = gv;
      }
    } catch (err) {
      patchNotice = `Could not pick patch: ${errorMessage(err)}`;
    }
  }

  async function addPatchStep() {
    try {
      const picked = await open({
        directory: false,
        multiple: false,
        title: 'Add follow-up patch to stack',
      });
      if (typeof picked === 'string') {
        const steps = allPatchSteps();
        if (!steps[0].path.trim()) {
          steps[0] = { ...steps[0], path: picked };
        } else {
          steps.push({ path: picked, headerMode: 'auto' });
        }
        setAllPatchSteps(steps);
        patchNotice = '';
        const gv = guessPatchVersion(picked);
        if (gv) patchVersion = gv;
      }
    } catch (err) {
      patchNotice = `Could not pick patch: ${errorMessage(err)}`;
    }
  }

  function movePatchStep(idx: number, dir: -1 | 1) {
    const steps = allPatchSteps();
    const target = idx + dir;
    if (idx < 0 || idx >= steps.length || target < 0 || target >= steps.length) return;
    [steps[idx], steps[target]] = [steps[target], steps[idx]];
    setAllPatchSteps(steps);
  }

  function removePatchStep(idx: number) {
    const steps = allPatchSteps();
    if (steps.length <= 1) {
      setAllPatchSteps([]);
      return;
    }
    steps.splice(idx, 1);
    setAllPatchSteps(steps);
  }

  async function runPatchPreview(item: VaultItemRecord) {
    const steps = allPatchSteps().filter((s) => s.path.trim().length > 0);
    if (steps.length === 0) {
      patchNotice = 'Select or drop an IPS, IPS32, BPS, UPS, xdelta3, PPF, APS, or RUP patch first.';
      return;
    }
    patching = true;
    patchNotice = '';
    try {
      if (steps.length === 1) {
        chainPreview = null;
        const prev = await vaultPreviewPatch(absPathFor(item), steps[0].path.trim(), steps[0].headerMode);
        patchPreview = prev;
        patchOutputName = prev.suggested_output_name;
        if (!patchVersion.trim()) patchVersion = guessPatchVersion(steps[0].path.trim());
        if (prev.warning) patchNotice = prev.warning;
      } else {
        patchPreview = null;
        const prev = await vaultPreviewPatchChain(
          absPathFor(item),
          steps.map((s) => s.path.trim()),
          steps.map((s) => s.headerMode),
        );
        chainPreview = prev;
        patchOutputName = prev.suggested_output_name;
        if (!patchVersion.trim()) {
          patchVersion = guessPatchVersion(steps[steps.length - 1].path.trim());
        }
        if (prev.warning) patchNotice = prev.warning;
      }
    } catch (err) {
      patchPreview = null;
      chainPreview = null;
      patchNotice = `Preview failed: ${errorMessage(err)}`;
    } finally {
      patching = false;
    }
  }

  async function runApplyPatch(item: VaultItemRecord) {
    const steps = allPatchSteps().filter((s) => s.path.trim().length > 0);
    if (steps.length === 0) return;
    patching = true;
    patchNotice = '';
    try {
      const full = absPathFor(item);
      const outDir = full.includes('/') ? full.slice(0, full.lastIndexOf('/')) : null;
      const recipe =
        steps.length === 1
          ? await vaultApplyPatch({
              baseRomPath: full,
              patchPath: steps[0].path.trim(),
              outputDir: outDir,
              outputName: patchOutputName.trim() || null,
              sourceId: item.source_id,
              parentRelPath: item.rel_path,
              modLabel: patchModLabel.trim() || 'Patch',
              patchVersion: patchVersion.trim() || null,
              headerMode: steps[0].headerMode,
            })
          : await vaultApplyPatchChain({
              baseRomPath: full,
              patchPaths: steps.map((s) => s.path.trim()),
              headerModes: steps.map((s) => s.headerMode),
              outputDir: outDir,
              outputName: patchOutputName.trim() || null,
              sourceId: item.source_id,
              parentRelPath: item.rel_path,
              modLabel: patchModLabel.trim() || 'Patch',
              patchVersion: patchVersion.trim() || null,
            });
      patchNotice = `Created & stacked ${steps.length > 1 ? `${steps.length}-step ` : ''}mod ROM (${recipe.output_crc32}). Original ROM untouched.`;
      await onChanged();
    } catch (err) {
      patchNotice = `Patch failed: ${errorMessage(err)}`;
    } finally {
      patching = false;
    }
  }

  async function saveSyncRecipe(item: VaultItemRecord, queueNow = false) {
    const steps = allPatchSteps().filter((s) => s.path.trim().length > 0);
    if (steps.length === 0) return;
    patching = true;
    patchNotice = '';
    try {
      const recipe = await vaultSyncRecipeCreate({
        sourceId: item.source_id,
        baseRelPath: item.rel_path,
        steps: steps.map((s) => ({
          patch_path: s.path.trim(),
          header_mode: s.headerMode,
        })),
        outputFilename: patchOutputName.trim() || null,
        title: null,
        modLabel: patchModLabel.trim() || null,
        version: patchVersion.trim() || null,
      });
      if (queueNow && activeBinding) {
        const destDir = defaultDestForBinding(activeBinding, item).replace(/\/[^/]+$/, '');
        await offlineIntentQueue({
          cardKey: activeBinding.card_key,
          cardLabel: activeBinding.card_label || fileNameOnly(activeBinding.card_key),
          targetId: activeBinding.hardware_id,
          opKind: 'patch_and_copy_to_card',
          title: `${recipe.title} [Patch on sync]`,
          sourcePath: absPathFor(item),
          destRelPath: `${destDir}/${recipe.output_filename}`,
          patchSpec: {
            steps: recipe.steps,
            expected_output_crc32: recipe.expected_output_crc32,
            expected_output_sha256: recipe.expected_output_sha256,
            expected_output_bytes: recipe.expected_output_bytes,
            mod_label: recipe.mod_label,
            version: recipe.version,
            recipe_id: recipe.id,
          },
        });
        await onQueueRefresh();
        if ($cardBindingStore?.card_key === activeBinding.card_key) {
          await refreshOfflineReconcile(activeBinding.card_key);
        }
        patchNotice = `Saved virtual recipe & queued non-destructive patch-on-sync for ${activeBinding.card_label}.`;
      } else {
        patchNotice = `Saved virtual patch-on-sync recipe "${recipe.output_filename}" (0 B extra stored in vault).`;
      }
      await onChanged();
    } catch (err) {
      patchNotice = `Patch-on-sync failed: ${errorMessage(err)}`;
    } finally {
      patching = false;
    }
  }

  async function removeSyncRecipe(id: string) {
    modBusy = true;
    try {
      await vaultSyncRecipeDelete(id);
      await onChanged();
      onNotice('Removed virtual patch-on-sync recipe.');
    } catch (err) {
      onNotice(`Could not remove recipe: ${errorMessage(err)}`);
    } finally {
      modBusy = false;
    }
  }

  async function moveVariantOrModToTrash(item: VaultItemRecord, reason: string, closeAfter = false) {
    trashBusy = true;
    try {
      await vaultTrashMove(item.source_id, [item.rel_path], reason);
      trashConfirmActive = false;
      if (closeAfter) activeGroupKey = '';
      await onChanged();
      onNotice(`Moved "${fileNameOnly(item.rel_path)}" to Trash quarantine.`);
    } catch (err) {
      onNotice(`Could not move to Trash: ${errorMessage(err)}`);
    } finally {
      trashBusy = false;
    }
  }

  $: manualCollections = collections.filter((c) => c.kind === 'manual');

  async function toggleManualCollection(col: LibraryCollectionRecord, g: GameGroup) {
    const key = collectionItemKeyForGroup(g);
    const has = col.item_keys.includes(key);
    const next = has ? col.item_keys.filter((k) => k !== key) : [...col.item_keys, key];
    colBusy = true;
    try {
      await vaultCollectionSetMembers(col.id, next);
      await onChanged();
      onNotice(has ? `Removed from "${col.name}".` : `Added "${g.title}" to "${col.name}".`);
    } catch (err) {
      onNotice(`Collection update failed: ${errorMessage(err)}`);
    } finally {
      colBusy = false;
    }
  }

  async function quickCreateCollection(g: GameGroup) {
    const name = newColName.trim();
    if (!name) return;
    colBusy = true;
    try {
      await vaultCollectionUpsert({
        id: '',
        name,
        description: null,
        icon: 'star',
        kind: 'manual',
        is_builtin: false,
        match_mode: 'all',
        rules: [],
        item_keys: [collectionItemKeyForGroup(g)],
        created_at_unix: 0,
        updated_at_unix: 0,
      });
      newColName = '';
      await onChanged();
      onNotice(`Created collection "${name}" with "${g.title}".`);
    } catch (err) {
      onNotice(`Could not create collection: ${errorMessage(err)}`);
    } finally {
      colBusy = false;
    }
  }

  const offPatchDrop = onFileDrop((e) => {
    if (inspectorModItem || modDetectOpen) {
      dropHoverZone = '';
      return;
    }
    if (e.type === 'leave') {
      dropHoverZone = '';
      return;
    }
    const z = zoneAt(e.x, e.y);
    const isValidZone = z === 'patch-active-game' || z.startsWith('patch-game:');
    if (e.type === 'over') {
      dropHoverZone = isValidZone ? z : '';
      return;
    }
    if (e.type === 'drop') {
      dropHoverZone = '';
      if (!isValidZone) return;
      const droppedPatches = e.paths.filter(isPatchFilePath);
      if (droppedPatches.length === 0) return;

      let targetItem: VaultItemRecord | null = null;
      if (z === 'patch-active-game' && activeGroup && activeItem) {
        targetItem = activeItem;
      } else if (z.startsWith('patch-game:')) {
        const gKey = z.slice('patch-game:'.length);
        const targetGroup = groups.find((g) => g.key === gKey);
        if (targetGroup) {
          openGame(targetGroup);
          targetItem = vaultByKey.get(targetGroup.primary.relPath) ?? null;
        }
      }
      if (!targetItem) return;

      gameDetailTab = 'patcher';
      setAllPatchSteps(droppedPatches.map((p) => ({ path: p, headerMode: 'auto' as HeaderMode })));
      patchNotice = '';
      patchVersion = guessPatchVersion(droppedPatches[droppedPatches.length - 1]);
      void runPatchPreview(targetItem);
    }
  });
  onDestroy(offPatchDrop);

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
      const rec = await offlineIntentQueue({
        cardKey: activeBinding.card_key,
        cardLabel: activeBinding.card_label || fileNameOnly(activeBinding.card_key),
        targetId: activeBinding.hardware_id,
        opKind: 'copy_to_card',
        title: item.canonical_title ?? item.title ?? fileNameOnly(item.rel_path),
        sourcePath: absPathFor(item),
        destRelPath: dest,
      });
      await onQueueRefresh();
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

  async function dismissIntent(intent: OfflineIntentRecord) {
    intentBusy = true;
    try {
      await offlineIntentDismiss(intent.id);
      await onQueueRefresh();
      if ($cardBindingStore?.card_key === intent.card_key) {
        await refreshOfflineReconcile(intent.card_key);
      }
    } catch (err) {
      onNotice(`Could not dismiss intent: ${errorMessage(err)}`);
    } finally {
      intentBusy = false;
    }
  }
</script>

<div class="lpd-root" data-testid="lib-platform-detail" data-platform-id={platform.id}>
  <header class="lpd-crumb-head">
    <nav class="crumbs" aria-label="Where you are">
      <Button variant="ghost" size="xs" data-testid="lib-back-to-platforms" on:click={onBack}>Library</Button>
      <span aria-hidden="true">›</span>
      {#if activeGroup}
        <Button variant="ghost" size="xs" on:click={() => { activeGroupKey = ''; }}>{platform.name}</Button>
        <span aria-hidden="true">›</span>
        <span class="crumb-cur">{activeGroup.title}</span>
      {:else}
        <span class="crumb-cur">{platform.name}</span>
      {/if}
    </nav>
    {#if !activeGroup}
      <div class="lpd-head-actions">
        {#if primaryLocalSource}
          <Button variant="secondary" size="sm" on:click={onRescan} disabled={scanning}>
            <Icon name="hard-drive" size={14} />
            {scanning ? 'Scanning…' : 'Rescan'}
          </Button>
        {/if}
        <Button variant="ghost" size="sm" on:click={onOpenSettings}>
          <Icon name="gear" size={14} />
          Manage sources
        </Button>
      </div>
    {/if}
  </header>

  {#if activeGroup && activeItem && activeVariant}
    {@const heroRom = fileNameOnly(activeItem.rel_path)}
    {@const heroArt = activeDetails?.images[0]?.data_url ?? $gameArtMap[gameArtCacheKey(activeGroup.platformId, heroRom)]?.data_url ?? $gameArtMap[gameArtCacheKey(activeGroup.platformId, fileNameOnly(activeGroup.primary.relPath))]?.data_url ?? null}
    {@const heroMeta = activeDetails?.meta ?? $gameMetaMap[gameArtCacheKey(activeGroup.platformId, heroRom)] ?? null}
    <article
      class="lpd-game"
      class:drop-hot={dropHoverZone === 'patch-active-game'}
      data-drop-zone="patch-active-game"
      aria-labelledby="libv-detail-title"
    >
      <div class="lpd-game-top">
        <Button variant="ghost" size="sm" on:click={() => { activeGroupKey = ''; }}>
          <Icon name="arrow-left" size={14} />
          Back to {platform.name}
        </Button>
      </div>

      <div class="libv-detail-hero">
        <div class="hero-cover" style={`--cover-aspect:${coverSpec.aspectRatio};`}>
          <img
            src={heroArt ?? defaultCover}
            alt={`${activeGroup.title} cover art`}
            class:is-default-cover={!heroArt}
          />
          {#if $gameEnrichStatusMap[gameArtCacheKey(activeGroup.platformId, heroRom)] === 'queued' || $gameEnrichStatusMap[gameArtCacheKey(activeGroup.platformId, heroRom)] === 'fetching'}
            {@const heroEnrich = $gameEnrichStatusMap[gameArtCacheKey(activeGroup.platformId, heroRom)]}
            <span
              class="cf-sync-badge"
              class:is-fetching={heroEnrich === 'fetching'}
              title={heroEnrich === 'fetching' ? 'Updating cover & metadata…' : 'Waiting for cover & metadata update'}
              aria-label={heroEnrich === 'fetching' ? 'Updating cover and metadata' : 'Waiting for cover and metadata'}
            >
              <span class="cf-sync-glyph" aria-hidden="true"></span>
            </span>
          {/if}
        </div>
        <div class="hero-meta">
          <div class="libv-detail-head">
            <div>
              <p class="eyebrow">{platform.name.toUpperCase()} · {activeItem.source_id.startsWith('romm-') ? 'ROMM SERVER' : 'LOCAL VAULT'}</p>
              <h2 id="libv-detail-title">{activeGroup.title}</h2>
              <p class="mono sub-path">{activeItem.rel_path}</p>
            </div>
            <div class="hero-actions">
              <Button variant="primary" size="sm" on:click={() => { sendInitialRecipeIds = []; sendModalGroups = [activeGroup]; }}>
                Send to card / core…
              </Button>
              <Button variant="secondary" size="sm" on:click={() => (collectionMenuOpen = !collectionMenuOpen)}>
                <Icon name="star" size={14} />
                Collections
              </Button>
              <Button variant="secondary" size="sm" on:click={() => (artPickerTarget = { romName: heroRom })}>
                {activeDetails?.has_override ? 'Change custom artwork…' : 'Change artwork…'}
              </Button>
              {#if !trashConfirmActive}
                <Button variant="ghost" size="sm" on:click={() => (trashConfirmActive = true)} title="Move active ROM file to Trash quarantine">
                  <Icon name="trash" size={14} />
                </Button>
              {:else}
                <Button variant="danger" size="sm" disabled={trashBusy} on:click={() => moveVariantOrModToTrash(activeItem, 'Moved to Trash from game detail', activeGroup.variants.length <= 1)}>
                  {trashBusy ? 'Trashing…' : 'Confirm Trash'}
                </Button>
                <Button variant="ghost" size="xs" on:click={() => (trashConfirmActive = false)}>Cancel</Button>
              {/if}
            </div>
          </div>
          {#if collectionMenuOpen}
            {@const colItemKey = collectionItemKeyForGroup(activeGroup)}
            <div class="lpd-col-popover" role="region" aria-label="Manage collections for this game">
              <div class="lpd-col-list">
                {#if manualCollections.length === 0}
                  <small class="lpd-col-empty">No manual collections yet. Create one below:</small>
                {:else}
                  {#each manualCollections as col (col.id)}
                    {@const member = col.item_keys.includes(colItemKey)}
                    <button
                      type="button"
                      class="chip toggle"
                      aria-pressed={member}
                      disabled={colBusy}
                      on:click={() => toggleManualCollection(col, activeGroup)}
                    >
                      <Icon name={member ? 'check' : 'plus'} size={12} />
                      {col.name}
                    </button>
                  {/each}
                {/if}
              </div>
              <div class="lpd-col-new">
                <input
                  type="text"
                  placeholder="New manual collection name…"
                  aria-label="New collection name"
                  bind:value={newColName}
                  on:keydown={(e) => {
                    if (e.key === 'Enter') void quickCreateCollection(activeGroup);
                  }}
                />
                <Button variant="secondary" size="xs" disabled={colBusy || !newColName.trim()} on:click={() => quickCreateCollection(activeGroup)}>
                  Add &amp; create
                </Button>
              </div>
            </div>
          {/if}
          <div class="hero-pills">
            <GameStatusMenu statusKey={gameStatusKey(activeGroup.platformId, activeGroup.key)} />
            <Badge tone={activeItem.dat_verified || identifyResult?.dat_match?.verified ? 'accent' : 'neutral'} size="sm">
              {activeItem.dat_verified || identifyResult?.dat_match?.verified ? 'Hash verified' : 'Filename grouped'}
            </Badge>
            {#if activeItem.internal_id}<Badge tone="info" size="sm">{activeItem.internal_id}</Badge>{/if}
            {#if heroMeta?.genre}<Badge tone="info" size="sm">{heroMeta.genre}</Badge>{/if}
            {#if heroMeta?.developer}<Badge tone="neutral" size="sm">{heroMeta.developer}</Badge>{/if}
            {#if heroMeta?.publisher && heroMeta.publisher !== heroMeta.developer}<Badge tone="neutral" size="sm">{heroMeta.publisher}</Badge>{/if}
            {#if heroMeta?.release_year}<Badge tone="neutral" size="sm">{heroMeta.release_year}</Badge>{/if}
            {#each activeGroup.regions as r}
              <Badge tone="neutral" size="sm">{r}</Badge>
            {/each}
            {#if activeGroup.variants.length > 1}<Badge tone="accent" size="sm">{activeGroup.variants.length} variants</Badge>{/if}
            {#if activeMods.length > 0}<Badge tone="info" size="sm">{activeMods.length} {activeMods.length === 1 ? 'mod' : 'mods'}</Badge>{/if}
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
          { id: 'mods', label: 'Mods', count: (activeMods.length + activeSyncRecipes.length) || undefined },
          { id: 'media', label: 'Media', count: activeDetails?.images.length || undefined },
          { id: 'notes', label: 'Notes', count: activeNotes.length || undefined },
          { id: 'saves', label: 'Save data' },
          { id: 'patcher', label: 'Patcher' },
        ]}
        value={gameDetailTab}
        onChange={(next) => (gameDetailTab = next as GameDetailTabId)}
      />

      <div
        class="libv-tabpanel"
        id={`libv-detail-panel-${gameDetailTab}`}
        role="tabpanel"
        aria-labelledby={`libv-detail-tab-${gameDetailTab}`}
        tabindex="-1"
      >
        {#if gameDetailTab === 'overview'}
          <div class="libv-tab-stack">
            <div class="libv-overview-grid">
              <div class="libv-ov-col">
                <div class="libv-card">
                  <div class="libv-card-head">
                    <h3>Screenshots &amp; Artwork</h3>
                    {#if activeDetails?.images.length}
                      <Button variant="ghost" size="xs" on:click={() => (gameDetailTab = 'media')}>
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
                    <Button variant="ghost" size="xs" on:click={() => { gameDetailTab = 'notes'; if (!activeNotes.length) noteComposerOpen = true; }}>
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
                  <div><dt>System</dt><dd>{platform.name}</dd></div>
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
                  <div><dt>Provider match</dt><dd>{activeDetails?.meta.matched_name || 'Libretro / local'}</dd></div>
                </dl>
              </div>
            </div>

            <div class="libv-card">
              <div class="libv-card-head">
                <h3>Layer-2 content identity &amp; ROM header</h3>
                <div class="romm-actions">
                  <Button variant="secondary" size="sm" on:click={() => identifyInternalForItem(activeItem)} disabled={internalBusy}>
                    <Icon name="sparkle" size={13} />
                    {internalBusy ? 'Identifying…' : 'Identify by internal ID'}
                  </Button>
                  <Button variant="ghost" size="sm" on:click={() => verifyIdentity(activeItem)} disabled={identifying}>
                    {identifying ? 'Hashing…' : 'Verify hash'}
                  </Button>
                </div>
              </div>
              <dl class="libv-facts">
                <div><dt>Internal ID / Code</dt><dd class="mono">{activeItem.internal_id ?? '—'}</dd></div>
                <div><dt>Internal header title</dt><dd>{activeItem.internal_title ?? '—'}</dd></div>
                <div><dt>Hash method</dt><dd>{identifyResult?.identity.hash_method ?? activeItem.hash_method ?? 'Not scanned yet'}</dd></div>
                <div><dt>Normalized CRC32</dt><dd class="mono">{identifyResult?.identity.normalized_crc32 ?? activeItem.normalized_crc32 ?? '—'}</dd></div>
                <div><dt>Normalized SHA-256</dt><dd class="mono">{(identifyResult?.identity.normalized_sha256 ?? activeItem.normalized_sha256 ?? '—').slice(0, 16)}{activeItem.normalized_sha256 || identifyResult ? '…' : ''}</dd></div>
                <div><dt>Canonical DAT title</dt><dd>{identifyResult?.dat_match?.canonical_title ?? activeItem.canonical_title ?? 'Unverified locally'}</dd></div>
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
                <p class="libv-notice">No bound SD cards yet. Bind a card from the Card view first so you can queue transfers while it is unplugged.</p>
              {:else}
                <div class="save-sync-row">
                  <label>
                    <span>Target SD card</span>
                    <Select bind:value={selectedBindingKey} ariaLabel="Target bound SD card">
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
        {:else if gameDetailTab === 'variants'}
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
        {:else if gameDetailTab === 'mods'}
          <div class="libv-tab-stack" data-testid="libv-mods-tab">
            <div class="libv-card">
              <div class="libv-card-head">
                <h3>Mods &amp; hacks linked to {activeGroup.title} ({activeMods.length})</h3>
                <div class="romm-actions">
                  {#if activeMods.length}
                    <Button variant="secondary" size="sm" on:click={() => sendMods(activeMods)}>
                      Send mods to card / core…
                    </Button>
                  {/if}
                  <Button variant="primary" size="sm" disabled={modBusy} on:click={() => importRomAsMod(activeItem)}>
                    <Icon name="plus" size={13} />
                    Import ROM as mod…
                  </Button>
                </div>
              </div>

              {#if attachableModCandidates.length}
                <div class="save-sync-row">
                  <label class="intent-dest-label">
                    <span>Attach an existing {platform.shortName} ROM as mod</span>
                    <Select ariaLabel="Existing ROM to attach as mod" bind:value={attachModRel}>
                      {#each attachableModCandidates as cand (`${cand.source_id}:${cand.rel_path}`)}
                        <option value={cand.rel_path}>{fileNameOnly(cand.rel_path)}</option>
                      {/each}
                    </Select>
                  </label>
                  <label>
                    <span>Mod label (optional)</span>
                    <input type="text" class="mod-label-input" placeholder="e.g. Randomizer, Redux, Translation" bind:value={attachModLabel} />
                  </label>
                  <Button variant="secondary" size="sm" disabled={modBusy || !attachModRel} on:click={() => linkExistingAsMod(activeItem)}>
                    Attach as mod
                  </Button>
                </div>
              {/if}

              {#if activeMods.length === 0}
                <p class="libv-notice">No mods or ROM hacks linked yet. Import a patched ROM above or link one from your existing library files.</p>
              {:else}
                <ul class="variants-list" aria-label="Linked mods">
                  {#each activeMods as m (`${m.source_id}:${m.rel_path}`)}
                    {@const mMeta = modMetaFor(m)}
                    {@const mNotes = noteCountForMod(m.rel_path)}
                    <li class="mod-row">
                      <div class="variant-main">
                        {#if modRenameRel === m.rel_path}
                          <div class="mod-rename-row">
                            <input
                              type="text"
                              aria-label="New mod filename"
                              bind:value={modRenameDraft}
                              on:keydown={(e) => {
                                if (e.key === 'Enter') void commitModRename(m);
                                else if (e.key === 'Escape') modRenameRel = '';
                              }}
                            />
                            <Button variant="primary" size="xs" disabled={modBusy} on:click={() => commitModRename(m)}>Save</Button>
                            <Button variant="ghost" size="xs" on:click={() => (modRenameRel = '')}>Cancel</Button>
                          </div>
                        {:else}
                          <strong>{modDisplayTitle(m)}</strong>
                          {#if mMeta?.display_name && mMeta.display_name !== fileNameOnly(m.rel_path)}
                            <small class="mono mod-subpath">{fileNameOnly(m.rel_path)}</small>
                          {/if}
                          <span class="variant-tags">
                            {#if mMeta?.category || m.mod_label}<Badge tone="accent" size="sm">{mMeta?.category || m.mod_label}</Badge>{/if}
                            {#if mMeta?.version}<Badge tone="info" size="sm">{mMeta.version}</Badge>{/if}
                            {#if mMeta?.author}<Badge tone="neutral" size="sm">by {mMeta.author}</Badge>{/if}
                            {#if mMeta?.patch_name}<Badge tone="neutral" size="sm">{(mMeta.patch_format || 'patch').toUpperCase()} · {mMeta.patch_name}</Badge>{/if}
                            {#if mMeta?.hardware_compatibility === 'original_hardware'}<Badge tone="accent" size="sm">FPGA / HW</Badge>{/if}
                            {#if mMeta?.save_compatibility === 'new_save_required'}<Badge tone="warn" size="sm">New save req.</Badge>{/if}
                            {#if mMeta?.retroachievements === 'supported'}<Badge tone="info" size="sm">RA</Badge>{/if}
                            {#if m.internal_id}<Badge tone="info" size="sm">{m.internal_id}</Badge>{/if}
                            <Badge tone="neutral" size="sm">{fmtBytes(m.bytes)}</Badge>
                            {#if mNotes > 0}
                              <button type="button" class="mod-notes-pill" on:click={() => openModNotes(m.rel_path, false)}>
                                {mNotes} {mNotes === 1 ? 'note' : 'notes'}
                              </button>
                            {/if}
                          </span>
                        {/if}
                      </div>
                      <div class="romm-actions">
                        <Button variant="ghost" size="xs" on:click={() => { inspectorModItem = m; inspectorTab = 'metadata'; }}>
                          <Icon name="pencil-simple" size={12} />
                          Metadata
                        </Button>
                        <Button variant="secondary" size="xs" on:click={() => { inspectorModItem = m; inspectorTab = 'patch'; }}>
                          <Icon name="arrow-clockwise" size={12} />
                          Update patch…
                        </Button>
                        <Button variant="ghost" size="xs" on:click={() => openModNotes(m.rel_path, true)}>+ Note</Button>
                        <Button variant="ghost" size="xs" on:click={() => { modRenameRel = m.rel_path; modRenameDraft = fileNameOnly(m.rel_path); }}>Rename</Button>
                        <Button variant="ghost" size="xs" on:click={() => sendMods([m])}>Send…</Button>
                        <Button variant="ghost" size="xs" disabled={modBusy} on:click={() => unlinkModItem(m)}>Unlink</Button>
                        <Button variant="ghost" size="xs" disabled={trashBusy} title="Move mod to Trash quarantine" on:click={() => moveVariantOrModToTrash(m, 'Removed mod from game detail')}>
                          <Icon name="trash" size={12} />
                        </Button>
                      </div>
                    </li>
                  {/each}
                </ul>
              {/if}
            </div>

            <div class="libv-card">
              <div class="libv-card-head">
                <h3>Virtual patch-on-sync recipes ({activeSyncRecipes.length})</h3>
                <Badge tone="info" size="sm">0 B duplicate storage</Badge>
              </div>
              {#if activeSyncRecipes.length === 0}
                <p class="libv-notice">
                  No virtual patch-on-sync recipes attached yet. Use the <strong>Patcher</strong> tab to save a non-destructive patch stack that applies on card sync without storing duplicate ROMs.
                </p>
              {:else}
                <ul class="variants-list" aria-label="Virtual patch-on-sync recipes">
                  {#each activeSyncRecipes as r (r.id)}
                    <li class="mod-row">
                      <div class="variant-main">
                        <strong>{r.title}</strong>
                        <small class="mono mod-subpath">
                          Output: {r.output_filename} · Base: {fileNameOnly(r.base_rel_path)}
                        </small>
                        <span class="variant-tags">
                          <Badge tone="info" size="sm">Patch on sync · 0 B</Badge>
                          {#if r.mod_label}<Badge tone="accent" size="sm">{r.mod_label}</Badge>{/if}
                          {#if r.version}<Badge tone="info" size="sm">{r.version}</Badge>{/if}
                          <Badge tone="neutral" size="sm">{r.steps.map((s) => s.patch_name).join(' -> ')}</Badge>
                          {#if r.expected_output_crc32}<Badge tone="neutral" size="sm">CRC32 {r.expected_output_crc32}</Badge>{/if}
                        </span>
                      </div>
                      <div class="romm-actions">
                        <Button
                          variant="secondary"
                          size="xs"
                          on:click={() => {
                            if (activeGroup) {
                              sendInitialRecipeIds = [r.id];
                              sendModalGroups = [activeGroup];
                            }
                          }}
                        >
                          <Icon name="sd-card" size={12} />
                          Sync to card…
                        </Button>
                        <Button variant="ghost" size="xs" disabled={modBusy} on:click={() => removeSyncRecipe(r.id)}>
                          <Icon name="trash" size={12} />
                        </Button>
                      </div>
                    </li>
                  {/each}
                </ul>
              {/if}
            </div>
          </div>
        {:else if gameDetailTab === 'media'}
          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Artwork &amp; Screenshots ({activeDetails?.images.length ?? 0})</h3>
              <Button variant="secondary" size="sm" on:click={() => (artPickerTarget = { romName: heroRom })}>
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
        {:else if gameDetailTab === 'notes'}
          <div class="libv-card" data-testid="libv-notes-card">
            <div class="libv-card-head">
              <h3>Local game &amp; mod notes ({activeNotes.length})</h3>
              <Button
                variant="primary"
                size="sm"
                on:click={() => {
                  noteComposerOpen = !noteComposerOpen;
                  if (noteComposerOpen) {
                    noteTargetModRel = noteTargetFilter !== 'all' && noteTargetFilter !== 'base' ? noteTargetFilter : '';
                  }
                }}
              >
                {noteComposerOpen ? 'Close' : 'Add note'}
              </Button>
            </div>
            {#if activeMods.length > 0 || activeNotes.some((n) => n.targetModRel)}
              <div class="variants-filters" role="group" aria-label="Filter notes by target">
                <button
                  type="button"
                  class="chip toggle"
                  aria-pressed={noteTargetFilter === 'all'}
                  on:click={() => (noteTargetFilter = 'all')}
                >
                  All ({activeNotes.length})
                </button>
                <button
                  type="button"
                  class="chip toggle"
                  aria-pressed={noteTargetFilter === 'base'}
                  on:click={() => (noteTargetFilter = 'base')}
                >
                  Base game ({noteCountForMod(null)})
                </button>
                {#each activeMods as m (`note-flt-${m.source_id}:${m.rel_path}`)}
                  <button
                    type="button"
                    class="chip toggle"
                    aria-pressed={noteTargetFilter === m.rel_path}
                    on:click={() => (noteTargetFilter = m.rel_path)}
                  >
                    {modDisplayTitle(m)} ({noteCountForMod(m.rel_path)})
                  </button>
                {/each}
              </div>
            {/if}
            {#if noteComposerOpen}
              <div class="note-form">
                {#if activeMods.length > 0}
                  <label class="lpd-field">
                    <span>Applies to</span>
                    <Select ariaLabel="Note target" bind:value={noteTargetModRel}>
                      <option value="">Base game (General)</option>
                      {#each activeMods as m (`note-opt-${m.source_id}:${m.rel_path}`)}
                        <option value={m.rel_path}>
                          {modDisplayTitle(m)}{modMetaFor(m)?.version ? ` (${modMetaFor(m)?.version})` : ''}
                        </option>
                      {/each}
                    </Select>
                  </label>
                {/if}
                <textarea rows="3" bind:value={noteDraft} placeholder="Write a reminder, patch changelog, save compatibility note, or core setting…" aria-label="New game note"></textarea>
                <div class="romm-actions">
                  <Button variant="primary" size="sm" disabled={!noteDraft.trim()} on:click={saveNewNote}>Save note</Button>
                  <Button variant="ghost" size="sm" on:click={() => { noteComposerOpen = false; noteDraft = ''; }}>Cancel</Button>
                </div>
              </div>
            {/if}
            {#if filteredNotes.length === 0}
              <p class="libv-notice">
                {activeNotes.length === 0
                  ? `No notes yet for ${activeGroup.title}. Notes here share the same local store as the Core Game view.`
                  : 'No notes match the selected mod filter.'}
              </p>
            {:else}
              <ul class="notes-list">
                {#each filteredNotes as n (n.id)}
                  {@const targetItem = n.targetModRel ? activeMods.find((m) => m.rel_path === n.targetModRel) ?? null : null}
                  <li class="note-row">
                    {#if editingNoteId === n.id}
                      {#if activeMods.length > 0}
                        <label class="lpd-field">
                          <span>Applies to</span>
                          <Select ariaLabel="Edit note target" bind:value={editTargetModRel}>
                            <option value="">Base game (General)</option>
                            {#each activeMods as m (`edit-opt-${m.source_id}:${m.rel_path}`)}
                              <option value={m.rel_path}>{modDisplayTitle(m)}</option>
                            {/each}
                          </Select>
                        </label>
                      {/if}
                      <textarea rows="3" bind:value={editDraft} aria-label="Edit game note"></textarea>
                      <div class="romm-actions">
                        <Button variant="primary" size="xs" on:click={() => saveEditNote(n.id)}>Save</Button>
                        <Button variant="ghost" size="xs" on:click={() => (editingNoteId = null)}>Cancel</Button>
                      </div>
                    {:else}
                      <div class="note-target-row">
                        <Badge tone={n.targetModRel ? 'info' : 'neutral'} size="sm">
                          {n.targetModRel ? (targetItem ? modDisplayTitle(targetItem) : (n.targetModName || fileNameOnly(n.targetModRel))) : 'Base game'}
                        </Badge>
                      </div>
                      <p>{n.text}</p>
                      <div class="note-foot">
                        <small>{formatNoteDate(n.updatedAt)}</small>
                        <div>
                          <Button variant="ghost" size="xs" on:click={() => { editingNoteId = n.id; editDraft = n.text; editTargetModRel = n.targetModRel ?? ''; }}>Edit</Button>
                          <Button variant="ghost" size="xs" on:click={() => deleteGameNote(activeNotesKey, n.id)}>Delete</Button>
                        </div>
                      </div>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {:else if gameDetailTab === 'saves'}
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
                <Select bind:value={saveCardFormat} ariaLabel="Card save format">
                  <option value="raw_sav">Raw .sav</option>
                  <option value="srm">EverDrive / RetroArch .srm</option>
                  <option value="m3_fixed512_k">M3 Sakura 512 KiB (.0)</option>
                </Select>
              </label>
              <label>
                <span>Vault save format</span>
                <Select bind:value={saveVaultFormat} ariaLabel="Vault save format">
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
        {:else if gameDetailTab === 'patcher'}
          {@const showSmcControl = platform.id === 'snes' || patchPreview?.base_has_smc_header || chainPreview?.base_has_smc_header || (patchPreview && patchPreview.applied_header_mode !== 'none') || patchHeaderMode !== 'auto'}
          <div class="libv-tab-stack">
            <div class="libv-card">
              <div class="libv-card-head">
                <h3>Non-destructive ROM patcher (IPS / BPS / UPS / xdelta3 / PPF / APS / RUP)</h3>
                <Badge tone="info" size="sm">Drop patch files anywhere on a game</Badge>
              </div>
              <div class="patch-form">
                <div class="patch-row">
                  <input type="text" aria-label="Patch file path" placeholder="Path to .ips, .bps, .ups, .xdelta, .ppf, .aps, or .rup patch…" bind:value={patchPath} />
                  <Button variant="secondary" size="sm" on:click={() => choosePatchFile(0)}>Browse…</Button>
                  <Button variant="ghost" size="sm" on:click={() => addPatchStep()} title="Stack an additional patch on top">
                    <Icon name="plus" size={13} />
                    Add step
                  </Button>
                  <Button variant="secondary" size="sm" on:click={() => runPatchPreview(activeItem)} disabled={patching}>Preview</Button>
                </div>

                {#if showSmcControl}
                  <div class="patch-row">
                    <label class="lpd-field">
                      <span>{patchExtraSteps.length ? 'Step 1 SMC header mode' : 'SNES 512B SMC header handling'}</span>
                      <Select ariaLabel="SNES SMC header handling" bind:value={patchHeaderMode} on:change={() => { if (patchPath.trim()) void runPatchPreview(activeItem); }}>
                        <option value="auto">Auto-detect (recommended)</option>
                        <option value="none">Use ROM bytes as-is</option>
                        <option value="strip_smc512">Strip 512B SMC header</option>
                        <option value="add_smc512">Add temp 512B SMC header</option>
                      </Select>
                    </label>
                  </div>
                {/if}

                {#if patchExtraSteps.length > 0}
                  <ol class="patch-stack" aria-label="Queued follow-up patches">
                    {#each patchExtraSteps as step, exIdx (`${exIdx}:${step.path}`)}
                      {@const stepNum = exIdx + 2}
                      <li class="patch-step-row">
                        <Badge tone="accent" size="sm">Step {stepNum}</Badge>
                        <input
                          type="text"
                          aria-label={`Step ${stepNum} patch path`}
                          placeholder="Path to follow-up patch…"
                          bind:value={step.path}
                        />
                        <Button variant="ghost" size="xs" on:click={() => choosePatchFile(exIdx + 1)}>Browse…</Button>
                        {#if showSmcControl}
                          <Select ariaLabel={`Step ${stepNum} SMC header mode`} bind:value={step.headerMode}>
                            <option value="auto">Auto</option>
                            <option value="none">As-is</option>
                            <option value="strip_smc512">Strip 512B</option>
                            <option value="add_smc512">Add 512B</option>
                          </Select>
                        {/if}
                        <Button variant="ghost" size="xs" on:click={() => movePatchStep(exIdx + 1, -1)}>Up</Button>
                        {#if exIdx + 1 < patchExtraSteps.length}
                          <Button variant="ghost" size="xs" on:click={() => movePatchStep(exIdx + 1, 1)}>Down</Button>
                        {/if}
                        <Button variant="ghost" size="xs" on:click={() => removePatchStep(exIdx + 1)}>Remove</Button>
                      </li>
                    {/each}
                  </ol>
                {/if}

                {#if patchPreview}
                  <div class="patch-preview">
                    <p>
                      Format: <strong>{patchPreview.format.toUpperCase()}</strong> ·
                      Base CRC32: <code>{patchPreview.base_crc32}</code> ·
                      Expected output: <strong>{patchPreview.expected_output_bytes ? fmtBytes(patchPreview.expected_output_bytes) : 'Unknown'}</strong>
                      {#if patchPreview.applied_header_mode !== 'none'}
                        · <Badge tone="accent" size="sm">{patchPreview.applied_header_mode === 'strip_smc512' ? 'Stripped 512B SMC' : 'Temp +512B SMC'}</Badge>
                      {/if}
                    </p>
                    {#if patchPreview.header_note}
                      <p class="patch-header-notice">{patchPreview.header_note}</p>
                    {/if}
                    <div class="patch-row">
                      <input type="text" aria-label="Patched output filename" bind:value={patchOutputName} />
                      <input type="text" class="patch-ver-input" aria-label="Patch version" placeholder="Version (e.g. v1.2)" bind:value={patchVersion} />
                      <input type="text" class="patch-cat-input" aria-label="Mod category" placeholder="Category (e.g. Translation)" bind:value={patchModLabel} />
                      <Button variant="primary" size="sm" disabled={patching || !patchPreview.supported} on:click={() => runApplyPatch(activeItem)}>
                        {patching ? 'Creating…' : 'Create & link mod'}
                      </Button>
                      <Button variant="secondary" size="sm" disabled={patching || !patchPreview.supported} on:click={() => saveSyncRecipe(activeItem, false)}>
                        Save patch-on-sync recipe
                      </Button>
                      {#if activeBinding}
                        <Button variant="secondary" size="sm" disabled={patching || !patchPreview.supported} on:click={() => saveSyncRecipe(activeItem, true)}>
                          <Icon name="sd-card" size={13} />
                          Patch on sync to card
                        </Button>
                      {/if}
                    </div>
                  </div>
                {:else if chainPreview}
                  <div class="patch-preview">
                    <p>
                      Patch stack: <strong>{chainPreview.steps.length} steps</strong> ·
                      Base CRC32: <code>{chainPreview.base_crc32}</code> ·
                      Expected output: <strong>{chainPreview.expected_output_bytes ? fmtBytes(chainPreview.expected_output_bytes) : 'Unknown'}</strong>
                    </p>
                    <ul class="patch-chain-steps">
                      {#each chainPreview.steps as st, idx (idx + st.patch_name)}
                        <li>
                          <Badge tone={st.supported ? 'accent' : 'warn'} size="sm">Step {idx + 1}</Badge>
                          <strong>{st.patch_name}</strong>
                          <small class="mono">
                            {st.format.toUpperCase()}
                            {st.expected_output_bytes ? ` · ${fmtBytes(st.expected_output_bytes)}` : ''}
                            {st.warning ? ` · ${st.warning}` : ''}
                          </small>
                        </li>
                      {/each}
                    </ul>
                    <div class="patch-row">
                      <input type="text" aria-label="Patched output filename" bind:value={patchOutputName} />
                      <input type="text" class="patch-ver-input" aria-label="Patch version" placeholder="Version (e.g. v1.2)" bind:value={patchVersion} />
                      <input type="text" class="patch-cat-input" aria-label="Mod category" placeholder="Category (e.g. Translation)" bind:value={patchModLabel} />
                      <Button variant="primary" size="sm" disabled={patching || !chainPreview.all_supported} on:click={() => runApplyPatch(activeItem)}>
                        {patching ? 'Applying stack…' : 'Apply stack & link mod'}
                      </Button>
                      <Button variant="secondary" size="sm" disabled={patching || !chainPreview.all_supported} on:click={() => saveSyncRecipe(activeItem, false)}>
                        Save patch-on-sync recipe
                      </Button>
                      {#if activeBinding}
                        <Button variant="secondary" size="sm" disabled={patching || !chainPreview.all_supported} on:click={() => saveSyncRecipe(activeItem, true)}>
                          <Icon name="sd-card" size={13} />
                          Patch on sync to card
                        </Button>
                      {/if}
                    </div>
                  </div>
                {/if}
                {#if patchNotice}<p class="libv-notice" role="status">{patchNotice}</p>{/if}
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
  {:else}
    <!-- Core-detail-aligned Platform Hero -->
    <div class="cp-head-card">
      <div class="cp-art" aria-hidden="true">
        <img
          src={platformFallbackArt({
            id: platform.id,
            name: platform.name,
            category: platform.category,
            manufacturer: platform.manufacturer,
          })}
          alt=""
        />
      </div>

      <div class="cp-hero-info">
        <h1 id="libv-plat-title">{platform.name}</h1>
        <div class="cp-creator-row">
          <span class="cp-plat-icon" aria-hidden="true">
            <img src={platformHardwareIcon(platform.id, platform.category)} alt="" width="24" height="20" />
          </span>
          <span class="cp-creator-name">
            {platform.manufacturer}{platform.year ? ` · ${platform.year}` : ''}
          </span>
        </div>
        <div class="cp-tags">
          <Badge tone="neutral" className="cp-tag">{platform.category}</Badge>
          <Badge tone="neutral" className="cp-tag">{platform.shortName}</Badge>
          <Badge tone={groups.length > 0 ? 'accent' : 'neutral'} size="sm">
            {groups.length} {groups.length === 1 ? 'game' : 'games'} · {platform.romCount} {platform.romCount === 1 ? 'ROM' : 'ROMs'}
          </Badge>
          {#if platform.matchedCores.length > 0}
            <Badge tone="info" size="sm">
              {platform.matchedCores.length} {platform.matchedCores.length === 1 ? 'core' : 'cores'} on card
            </Badge>
          {/if}
        </div>
      </div>
    </div>

    <Tabs
      idPrefix="lib-plat"
      ariaLabel="Platform sections"
      items={[
        { id: 'games', label: 'Games', count: groups.length },
        { id: 'files', label: 'Files', count: platformItems.length },
        { id: 'saves', label: 'Saves' },
        { id: 'patcher', label: 'Patcher', count: platformDerivations.length || undefined },
        { id: 'details', label: 'Details' },
      ]}
      value={platTab}
      onChange={(next) => (platTab = next as PlatTabId)}
    />

    <div
      class="lpd-tab-panel"
      id={`lib-plat-panel-${platTab}`}
      role="tabpanel"
      aria-labelledby={`lib-plat-tab-${platTab}`}
      tabindex="-1"
    >
      {#if platTab === 'games'}
        {#if groups.length === 0}
          <EmptyState
            icon="game-controller"
            title={`No ${platform.name} games indexed yet`}
            description="Add ROMs for this platform to your Library folder or connect a remote source, then rescan."
          >
            {#if primaryLocalSource}
              <Button variant="primary" on:click={onRescan} disabled={scanning}>
                {scanning ? 'Scanning…' : 'Rescan library'}
              </Button>
            {/if}
            <Button variant="ghost" on:click={onOpenSettings}>Manage sources</Button>
          </EmptyState>
        {:else}
          <div class="cf-tools">
            <label class="cf-search">
              <span class="sr">Search {platform.name} games</span>
              <Input type="search" placeholder={`Search ${platform.name} games…`} bind:value={gamesQuery} />
            </label>
            <label class="cf-select">
              <span class="sr">Filter by status</span>
              <Select ariaLabel="Filter by status" bind:value={statusFilter}>
                <option value="">All active statuses</option>
                <option value="unset">Unset</option>
                {#each GAME_STATUS_OPTIONS as opt (opt.id)}
                  <option value={opt.id}>{opt.label}</option>
                {/each}
              </Select>
            </label>
            {#if genreCounts.length}
              <label class="cf-select">
                <span class="sr">Filter by genre</span>
                <Select ariaLabel="Filter by genre" bind:value={genreFilter}>
                  <option value="">All genres</option>
                  {#each genreCounts as gc (gc.name)}
                    <option value={gc.name}>
                      {gc.name === '__other__' ? 'Other' : gc.name} ({gc.count})
                    </option>
                  {/each}
                </Select>
              </label>
            {/if}
            <label class="cf-select">
              <span class="sr">Sort games</span>
              <Select ariaLabel="Sort games" bind:value={gamesSort}>
                <option value="name">Name</option>
                <option value="size">Largest</option>
                <option value="variants">Most variants</option>
              </Select>
            </label>
            <Button variant={showHidden ? 'secondary' : 'ghost'} size="sm" ariaPressed={showHidden} title="Show games marked Hidden" on:click={() => (showHidden = !showHidden)}>
              <Icon name="eye-slash" size={13} />
              Hidden
            </Button>
            <Button variant={use1g1r ? 'primary' : 'secondary'} size="sm" ariaPressed={use1g1r} on:click={toggle1g1r}>
              {use1g1r ? '1G1R On' : '1G1R'}
            </Button>
            <ViewToggle value={gamesViewMode} onChange={setGamesViewMode} label="Games view mode" />
            <span class="cf-actions">
              {#if (primaryLocalSource?.id || sources[0]?.id)}
                <Button
                  variant="ghost"
                  size="sm"
                  on:click={() => (modDetectOpen = true)}
                  title={`Detect hacks, translations, and mods for ${platform.name}`}
                >
                  <Icon name="stack" size={13} />
                  Detect mods
                </Button>
              {/if}
              <Button
                variant={selectMode ? 'secondary' : 'ghost'}
                size="sm"
                on:click={() => {
                  selectMode = !selectMode;
                  if (!selectMode) selectedGroupKeys = new Set();
                }}
              >
                {selectMode ? 'Done selecting' : 'Select games'}
              </Button>
            </span>
          </div>

          {#if oneG1rSummary}
            <p class="libv-notice" data-testid="one-g1r-summary">{oneG1rSummary} · Priorities: <code>{regionPriorityText}</code></p>
          {/if}

          {#if selectMode}
            <div class="cf-selbar" role="region" aria-label="Selection actions">
              <span>{selectedGroupKeys.size} selected</span>
              <div class="cf-sel-btns">
                {#if visibleGroups.length}
                  <Button variant="ghost" size="sm" on:click={selectAllVisibleGroups}>
                    Select visible ({visibleGroups.length})
                  </Button>
                {/if}
                {#if selectedGroupKeys.size > 0}
                  <Button variant="ghost" size="sm" on:click={() => (selectedGroupKeys = new Set())}>
                    Clear
                  </Button>
                  <Button variant="primary" size="sm" on:click={() => (sendModalGroups = selectedGroupsList)}>
                    Send {selectedGroupKeys.size} to card / core…
                  </Button>
                {/if}
              </div>
            </div>
          {/if}

          {#if visibleGroups.length === 0}
            <EmptyState title="No games match your filters" description="Try clearing your search, status, or genre filter.">
              <Button variant="secondary" size="sm" on:click={() => { gamesQuery = ''; genreFilter = ''; statusFilter = ''; }}>Clear filters</Button>
            </EmptyState>
          {:else if gamesViewMode === 'grid'}
            <div class="cf-grid" style={platformCoverStyle(platform.id)} role="list" aria-label={`${platform.name} games`}>
              {#each visibleGroups as g (g.key)}
                {@const primaryRom = fileNameOnly(g.primary.relPath)}
                {@const artKey = gameArtCacheKey(g.platformId, primaryRom)}
                {@const art = $gameArtMap[artKey]}
                {@const meta = $gameMetaMap[artKey]}
                {@const enrichStatus = $gameEnrichStatusMap[artKey]}
                {@const mods = modsByGroupKey.get(g.key) ?? []}
                {@const isSelected = selectMode && selectedGroupKeys.has(g.key)}
                <article
                  class="cf-card"
                  class:selected={isSelected}
                  class:drop-hot={dropHoverZone === `patch-game:${g.key}`}
                  data-drop-zone={`patch-game:${g.key}`}
                  role="listitem"
                  use:lazyGameArt={{ platformId: g.platformId, romName: primaryRom }}
                >
                  <div class="cf-cover">
                    <button
                      type="button"
                      class="cf-cover-hit"
                      aria-label={selectMode ? `Select ${g.title}` : `Open details for ${g.title}`}
                      aria-pressed={selectMode ? isSelected : undefined}
                      on:click={() => (selectMode ? toggleGroupSelection(g.key) : openGame(g))}
                    >
                      <img
                        src={art?.data_url ?? defaultCover}
                        alt={g.title}
                        loading="lazy"
                        class:is-default-cover={!art?.data_url}
                      />
                    </button>
                    {#if enrichStatus === 'queued' || enrichStatus === 'fetching'}
                      <span
                        class="cf-sync-badge"
                        class:is-fetching={enrichStatus === 'fetching'}
                        title={enrichStatus === 'fetching' ? 'Updating cover & metadata…' : 'Waiting for cover & metadata update'}
                        aria-label={enrichStatus === 'fetching' ? 'Updating cover and metadata' : 'Waiting for cover and metadata'}
                      >
                        <span class="cf-sync-glyph" aria-hidden="true"></span>
                      </span>
                    {/if}
                    {#if dropHoverZone === `patch-game:${g.key}`}
                      <span class="drop-badge">Drop patch</span>
                    {/if}
                    {#if mods.length > 0}
                      <span class="cf-mods-stack" title={`${mods.length} linked mod${mods.length === 1 ? '' : 's'}`}>
                        <Icon name="stack" size={12} />
                        <span>{mods.length}</span>
                      </span>
                    {/if}
                    <button
                      type="button"
                      class="cf-card-art"
                      aria-label={`Change artwork for ${g.title}`}
                      title="Change artwork"
                      on:click|stopPropagation={() => (artPickerTarget = { romName: primaryRom })}
                    >
                      Art
                    </button>
                  </div>
                  <div class="cf-card-foot">
                    <button
                      type="button"
                      class="cf-card-meta"
                      on:click={() => (selectMode ? toggleGroupSelection(g.key) : openGame(g))}
                    >
                      <strong title={g.title}>{g.title}</strong>
                      <small>
                        {fmtBytes(g.primary.bytes)}
                        {g.variants.length > 1 ? ` · ${g.variants.length} variants` : ''}
                        {meta?.genre ? ` · ${meta.genre}` : ''}
                      </small>
                    </button>
                    <GameStatusMenu statusKey={gameStatusKey(g.platformId, g.key)} compact={true} />
                  </div>
                </article>
              {/each}
            </div>
          {:else}
            <ul class="lpd-game-list" aria-label={`${platform.name} games`}>
              {#each visibleGroups as g (g.key)}
                {@const primaryRom = fileNameOnly(g.primary.relPath)}
                {@const artKey = gameArtCacheKey(g.platformId, primaryRom)}
                {@const art = $gameArtMap[artKey]}
                {@const meta = $gameMetaMap[artKey]}
                {@const enrichStatus = $gameEnrichStatusMap[artKey]}
                {@const mods = modsByGroupKey.get(g.key) ?? []}
                {@const isSelected = selectMode && selectedGroupKeys.has(g.key)}
                <li
                  class="cf-row"
                  class:selected={isSelected}
                  class:drop-hot={dropHoverZone === `patch-game:${g.key}`}
                  data-drop-zone={`patch-game:${g.key}`}
                  use:lazyGameArt={{ platformId: g.platformId, romName: primaryRom }}
                >
                  {#if selectMode}
                    <input
                      type="checkbox"
                      class="cf-pick"
                      aria-label={`Select ${g.title}`}
                      checked={isSelected}
                      on:change={() => toggleGroupSelection(g.key)}
                    />
                  {/if}
                  <button
                    type="button"
                    class="cf-row-main"
                    on:click={() => (selectMode ? toggleGroupSelection(g.key) : openGame(g))}
                  >
                    <span class="cf-fi" aria-hidden="true">
                      <img
                        class="cf-thumb"
                        src={art?.data_url ?? defaultCover}
                        alt=""
                        loading="lazy"
                      />
                      {#if enrichStatus === 'queued' || enrichStatus === 'fetching'}
                        <span class="cf-thumb-sync" class:is-fetching={enrichStatus === 'fetching'}></span>
                      {/if}
                    </span>
                    <span class="cf-name">{g.title}</span>
                  </button>
                  <GameStatusMenu statusKey={gameStatusKey(g.platformId, g.key)} compact={true} />
                  {#if mods.length > 0}
                    <Badge tone="info" size="sm">
                      <Icon name="stack" size={11} />
                      {mods.length} {mods.length === 1 ? 'mod' : 'mods'}
                    </Badge>
                  {/if}
                  <button
                    type="button"
                    class="cf-art-btn"
                    aria-label={`Change artwork for ${g.title}`}
                    title="Change artwork"
                    on:click|stopPropagation={() => (artPickerTarget = { romName: primaryRom })}
                  >
                    Art
                  </button>
                  {#if g.variants.length > 1}
                    <Badge tone="accent" size="sm">{g.variants.length} variants</Badge>
                  {/if}
                  {#if meta?.genre}<Badge tone="neutral" size="sm">{meta.genre}</Badge>{/if}
                  {#if g.regions.length}<Badge tone="neutral" size="sm">{g.regions[0]}</Badge>{/if}
                  <span class="cf-size">{fmtBytes(g.primary.bytes)}</span>
                  <span class="cf-date">{day(g.primary.modified)}</span>
                </li>
              {/each}
            </ul>
          {/if}

          {#if filteredGroups.length > visibleLimit}
            <div class="lpd-more-wrap">
              <Button variant="secondary" size="sm" on:click={() => (visibleLimit += 60)}>
                Show more games ({filteredGroups.length - visibleLimit} remaining)
              </Button>
            </div>
          {/if}
        {/if}
      {:else if platTab === 'files'}
        <LibraryFilesView
          items={allItems}
          {trashItems}
          {enricherConfig}
          {sources}
          platformScope={platform.id}
          {onChanged}
          {onNotice}
        />
      {:else if platTab === 'saves'}
        <div class="libv-card" data-testid="plat-save-sync-card">
          <div class="libv-card-head">
            <h3>{platform.name} Save Sync</h3>
            {#if savePlanResult}
              <Badge tone={savePlanResult.state === 'in_sync' ? 'accent' : savePlanResult.state === 'conflict' ? 'warn' : 'info'} size="sm">
                {savePlanResult.state}
              </Badge>
            {/if}
          </div>
          {#if !activePlatSaveItem}
            <p class="libv-notice">No {platform.name} ROMs indexed yet to match save files against.</p>
          {:else}
            <div class="save-sync-row">
              <label>
                <span>Game ROM</span>
                <Select bind:value={saveRomKey} ariaLabel="Platform save game">
                  {#each platformRomItems as it (`${it.source_id}:${it.rel_path}`)}
                    <option value={`${it.source_id}:${it.rel_path}`}>{fileNameOnly(it.rel_path)}</option>
                  {/each}
                </Select>
              </label>
              <label>
                <span>Card save format</span>
                <Select bind:value={saveCardFormat} ariaLabel="Card save format">
                  <option value="raw_sav">Raw .sav</option>
                  <option value="srm">EverDrive / RetroArch .srm</option>
                  <option value="m3_fixed512_k">M3 Sakura 512 KiB (.0)</option>
                </Select>
              </label>
              <label>
                <span>Vault save format</span>
                <Select bind:value={saveVaultFormat} ariaLabel="Vault save format">
                  <option value="srm">.srm</option>
                  <option value="raw_sav">.sav</option>
                </Select>
              </label>
              <Button variant="secondary" size="sm" disabled={saveBusy} on:click={() => runSaveSyncPreview(activePlatSaveItem)}>
                Preview save sync
              </Button>
            </div>
            {#if savePlanResult}
              <p class="patch-preview">{savePlanResult.note}</p>
              <div class="romm-actions">
                <Button variant="secondary" size="sm" disabled={saveBusy} on:click={() => runSaveSync(activePlatSaveItem, 'card_to_vault')}>
                  Copy Card → Vault
                </Button>
                <Button variant="primary" size="sm" disabled={saveBusy} on:click={() => runSaveSync(activePlatSaveItem, 'vault_to_card')}>
                  Deploy Vault → Card
                </Button>
              </div>
            {/if}
            {#if saveNotice}<p class="libv-notice" role="status">{saveNotice}</p>{/if}
          {/if}
        </div>
      {:else if platTab === 'patcher'}
        {@const showPlatSmc = platform.id === 'snes' || patchPreview?.base_has_smc_header || chainPreview?.base_has_smc_header || (patchPreview && patchPreview.applied_header_mode !== 'none') || patchHeaderMode !== 'auto'}
        <div class="libv-tab-stack">
          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Non-destructive ROM patcher (IPS / BPS / UPS / xdelta3 / PPF / APS / RUP)</h3>
              <Badge tone="info" size="sm">Base ROM never modified</Badge>
            </div>
            {#if !activePlatPatchItem}
              <p class="libv-notice">No {platform.name} ROMs indexed yet to patch.</p>
            {:else}
              <div class="patch-form">
                <label class="lpd-field">
                  <span>Target base ROM</span>
                  <Select bind:value={patchRomKey} ariaLabel="Base ROM to patch">
                    {#each platformRomItems as it (`${it.source_id}:${it.rel_path}`)}
                      <option value={`${it.source_id}:${it.rel_path}`}>{fileNameOnly(it.rel_path)}</option>
                    {/each}
                  </Select>
                </label>
                <div class="patch-row">
                  <input type="text" aria-label="Patch file path" placeholder="Path to .ips, .bps, .ups, .xdelta, .ppf, .aps, or .rup patch…" bind:value={patchPath} />
                  <Button variant="secondary" size="sm" on:click={() => choosePatchFile(0)}>Browse…</Button>
                  <Button variant="ghost" size="sm" on:click={() => addPatchStep()}>
                    <Icon name="plus" size={13} />
                    Add step
                  </Button>
                  <Button variant="secondary" size="sm" on:click={() => runPatchPreview(activePlatPatchItem)} disabled={patching}>Preview</Button>
                </div>
                {#if showPlatSmc}
                  <div class="patch-row">
                    <label class="lpd-field">
                      <span>{patchExtraSteps.length ? 'Step 1 SMC header mode' : 'SNES 512B SMC header handling'}</span>
                      <Select ariaLabel="SNES SMC header handling" bind:value={patchHeaderMode} on:change={() => { if (patchPath.trim()) void runPatchPreview(activePlatPatchItem); }}>
                        <option value="auto">Auto-detect (recommended)</option>
                        <option value="none">Use ROM bytes as-is</option>
                        <option value="strip_smc512">Strip 512B SMC header</option>
                        <option value="add_smc512">Add temp 512B SMC header</option>
                      </Select>
                    </label>
                  </div>
                {/if}
                {#if patchExtraSteps.length > 0}
                  <ol class="patch-stack" aria-label="Queued follow-up patches">
                    {#each patchExtraSteps as step, exIdx (`${exIdx}:${step.path}`)}
                      {@const stepNum = exIdx + 2}
                      <li class="patch-step-row">
                        <Badge tone="accent" size="sm">Step {stepNum}</Badge>
                        <input
                          type="text"
                          aria-label={`Step ${stepNum} patch path`}
                          placeholder="Path to follow-up patch…"
                          bind:value={step.path}
                        />
                        <Button variant="ghost" size="xs" on:click={() => choosePatchFile(exIdx + 1)}>Browse…</Button>
                        <Button variant="ghost" size="xs" on:click={() => movePatchStep(exIdx + 1, -1)}>Up</Button>
                        {#if exIdx + 1 < patchExtraSteps.length}
                          <Button variant="ghost" size="xs" on:click={() => movePatchStep(exIdx + 1, 1)}>Down</Button>
                        {/if}
                        <Button variant="ghost" size="xs" on:click={() => removePatchStep(exIdx + 1)}>Remove</Button>
                      </li>
                    {/each}
                  </ol>
                {/if}
                {#if patchPreview}
                  <div class="patch-preview">
                    <p>
                      Format: <strong>{patchPreview.format.toUpperCase()}</strong> ·
                      Base CRC32: <code>{patchPreview.base_crc32}</code> ·
                      Expected output: <strong>{patchPreview.expected_output_bytes ? fmtBytes(patchPreview.expected_output_bytes) : 'Unknown'}</strong>
                    </p>
                    {#if patchPreview.header_note}
                      <p class="patch-header-notice">{patchPreview.header_note}</p>
                    {/if}
                    <div class="patch-row">
                      <input type="text" aria-label="Patched output filename" bind:value={patchOutputName} />
                      <Button variant="primary" size="sm" disabled={patching || !patchPreview.supported} on:click={() => runApplyPatch(activePlatPatchItem)}>
                        {patching ? 'Creating…' : 'Create patched ROM'}
                      </Button>
                    </div>
                  </div>
                {:else if chainPreview}
                  <div class="patch-preview">
                    <p>
                      Patch stack: <strong>{chainPreview.steps.length} steps</strong> ·
                      Base CRC32: <code>{chainPreview.base_crc32}</code> ·
                      Expected output: <strong>{chainPreview.expected_output_bytes ? fmtBytes(chainPreview.expected_output_bytes) : 'Unknown'}</strong>
                    </p>
                    <ul class="patch-chain-steps">
                      {#each chainPreview.steps as st, idx (idx + st.patch_name)}
                        <li>
                          <Badge tone={st.supported ? 'accent' : 'warn'} size="sm">Step {idx + 1}</Badge>
                          <strong>{st.patch_name}</strong>
                          <small class="mono">{st.format.toUpperCase()}{st.warning ? ` · ${st.warning}` : ''}</small>
                        </li>
                      {/each}
                    </ul>
                    <div class="patch-row">
                      <input type="text" aria-label="Patched output filename" bind:value={patchOutputName} />
                      <Button variant="primary" size="sm" disabled={patching || !chainPreview.all_supported} on:click={() => runApplyPatch(activePlatPatchItem)}>
                        {patching ? 'Applying stack…' : 'Apply stack'}
                      </Button>
                    </div>
                  </div>
                {/if}
                {#if patchNotice}<p class="libv-notice" role="status">{patchNotice}</p>{/if}
              </div>
            {/if}
          </div>

          {#if platformDerivations.length}
            <div class="libv-card">
              <h3>Recent {platform.shortName} patched derivations</h3>
              <ul class="drv-list">
                {#each platformDerivations.slice(0, 8) as d (d.id)}
                  <li>
                    <strong>{d.output_rel.split('/').pop()}</strong>
                    <small class="mono">{d.patch_format.toUpperCase()} · {d.patch_name} · CRC32 {d.output_crc32}</small>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
        </div>
      {:else if platTab === 'details'}
        <div class="libv-tab-stack">
          <div class="libv-card">
            <h3>Platform specification</h3>
            <dl class="libv-facts">
              <div><dt>Name</dt><dd>{platform.name}</dd></div>
              <div><dt>Manufacturer</dt><dd>{platform.manufacturer}</dd></div>
              <div><dt>Category</dt><dd>{platform.category}</dd></div>
              <div><dt>Release year</dt><dd>{platform.year ?? '—'}</dd></div>
              <div><dt>Slug &amp; aliases</dt><dd class="mono">{[platform.id, ...platform.aliases].join(', ')}</dd></div>
              <div><dt>Vault folders</dt><dd class="mono">{platform.folders.length ? platform.folders.join(', ') : '—'}</dd></div>
              <div><dt>Indexed titles</dt><dd>{groups.length}</dd></div>
              <div><dt>Total ROM files</dt><dd>{platform.romCount} ({fmtBytes(platform.totalBytes)})</dd></div>
            </dl>
          </div>

          <div class="libv-card">
            <div class="libv-card-head">
              <h3>Compatible cores on active card</h3>
              <Badge tone={platform.matchedCores.length ? 'accent' : 'neutral'} size="sm">
                {platform.matchedCores.length ? `${platform.matchedCores.length} ready` : 'None detected'}
              </Badge>
            </div>
            {#if platform.matchedCores.length}
              <div class="cp-tags">
                {#each platform.matchedCores as cName (cName)}
                  <Badge tone="neutral">{cName}</Badge>
                {/each}
              </div>
            {:else}
              <p class="libv-notice">No matching core found on the currently active SD card. You can still send or queue ROMs for later reconnect.</p>
            {/if}
          </div>

          {#if platformQueuedIntents.length}
            <div class="libv-card" data-testid="plat-queued-intents">
              <div class="libv-card-head">
                <h3>Queued offline intents for {platform.shortName}</h3>
                <Badge tone="accent">{platformQueuedIntents.length} queued</Badge>
              </div>
              <ul class="intent-queue-list">
                {#each platformQueuedIntents as intent (intent.id)}
                  <li class="intent-queue-item">
                    <div class="intent-queue-meta">
                      <strong>{intent.title}</strong>
                      <small class="mono">{intent.op_kind} · {intent.card_label} → {intent.dest_rel_path}</small>
                    </div>
                    <Button variant="ghost" size="sm" disabled={intentBusy} on:click={() => dismissIntent(intent)}>
                      Dismiss
                    </Button>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

{#if lightboxIndex !== null && activeDetails?.images.length}
  <Lightbox
    items={activeDetails.images.map((pic) => ({ src: pic.data_url, alt: pic.name }))}
    index={lightboxIndex}
    label={activeGroup?.title ?? platform.name}
    on:close={() => (lightboxIndex = null)}
  />
{/if}

{#if artPickerTarget}
  <GameArtworkPickerSheet
    platformId={platform.id}
    platformName={platform.name}
    romName={artPickerTarget.romName}
    current={$gameArtMap[gameArtCacheKey(platform.id, artPickerTarget.romName)] ?? null}
    close={() => (artPickerTarget = null)}
    onChanged={() => {
      if (activeGroup && activeItem) {
        void loadDetailsFor(activeGroup.platformId, fileNameOnly(activeItem.rel_path));
      }
      if (artPickerTarget) {
        requestGameArt(platform.id, artPickerTarget.romName);
      }
    }}
  />
{/if}

{#if inspectorModItem}
  {@const insParent = inspectorModItem.parent_rel_path
    ? (vaultByKey.get(`${inspectorModItem.source_id}:${inspectorModItem.parent_rel_path}`) ?? activeItem)
    : activeItem}
  <ModInspectorModal
    openModal={!!inspectorModItem}
    modItem={inspectorModItem}
    parentItem={insParent}
    parentAbsPath={insParent ? absPathFor(insParent) : ''}
    metadata={modMetaFor(inspectorModItem)}
    initialTab={inspectorTab}
    onClose={() => (inspectorModItem = null)}
    onSaved={async () => {
      await onChanged();
      onNotice('Saved mod metadata.');
    }}
    onTrashed={async (msg) => {
      await onChanged();
      onNotice(msg);
    }}
    onPatched={async (res: VaultModPatchUpdateResult, alsoAddNote: string | null) => {
      if (activeNotesKey) {
        if (res.previous_rel_path !== res.updated_item.rel_path) {
          retargetGameNotes(
            activeNotesKey,
            res.previous_rel_path,
            res.updated_item.rel_path,
            res.metadata.display_name ?? res.updated_item.title,
          );
          if (noteTargetFilter === res.previous_rel_path) {
            noteTargetFilter = res.updated_item.rel_path;
          }
        }
        if (alsoAddNote) {
          addGameNote(activeNotesKey, alsoAddNote, {
            modRel: res.updated_item.rel_path,
            modName: res.metadata.display_name ?? res.updated_item.title,
          });
        }
      }
      await onChanged();
      onNotice(`Updated mod from clean base ROM (${res.recipe.output_crc32}).`);
    }}
  />
{/if}

{#if modDetectOpen}
  <ModDetectModal
    open={modDetectOpen}
    sourceId={primaryLocalSource?.id || sources[0]?.id || ''}
    platformId={platform.id}
    platformName={platform.name}
    onClose={() => (modDetectOpen = false)}
    onApplied={async (count) => {
      await onChanged();
      onNotice(`Stacked ${count} detected ${count === 1 ? 'mod' : 'mods'} in ${platform.name}.`);
    }}
  />
{/if}

{#if sendModalGroups.length > 0}
  <LibrarySendModal
    groups={sendModalGroups}
    {vaultByKey}
    {sources}
    {bindings}
    {syncRecipes}
    initialRecipeIds={sendInitialRecipeIds}
    onClose={() => { sendModalGroups = []; sendInitialRecipeIds = []; }}
    onSent={async (msg) => {
      onNotice(msg);
      selectedGroupKeys = new Set();
      await onQueueRefresh();
    }}
  />
{/if}

<style>
  .lpd-root { display: flex; flex-direction: column; gap: 14px; }
  .lpd-crumb-head { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  .crumbs { display: flex; align-items: center; gap: 2px; font-size: 12px; color: var(--text-muted); margin-left: -8px; }
  .crumb-cur { padding: 4px 6px; color: var(--text-secondary); font-weight: 600; }
  .lpd-head-actions { display: flex; gap: 8px; flex-wrap: wrap; }

  .cp-head-card { position: relative; display: flex; align-items: center; min-height: 112px; padding: 14px 0 18px; }
  .cp-art {
    position: absolute; top: 0; right: 0; bottom: 0; width: clamp(280px, 54%, 600px);
    border-radius: 12px; overflow: hidden; pointer-events: none; display: flex; align-items: center; justify-content: flex-end;
  }
  .cp-art img {
    display: block; width: 100%; height: 100%; object-fit: cover; object-position: right center; opacity: 0.34;
    border-radius: 12px;
    -webkit-mask-image: linear-gradient(to left, rgba(0, 0, 0, 0.92) 0%, rgba(0, 0, 0, 0.72) 55%, rgba(0, 0, 0, 0.18) 82%, transparent 100%);
    mask-image: linear-gradient(to left, rgba(0, 0, 0, 0.92) 0%, rgba(0, 0, 0, 0.72) 55%, rgba(0, 0, 0, 0.18) 82%, transparent 100%);
  }
  .cp-hero-info { position: relative; max-width: min(560px, 75%); display: grid; gap: 6px; }
  .cp-hero-info h1 { margin: 0; font-size: clamp(26px, 2.8vw, 36px); line-height: 1.06; letter-spacing: -0.02em; }
  .cp-creator-row { display: flex; align-items: center; gap: 8px; margin-top: 2px; }
  .cp-plat-icon { display: inline-grid; place-items: center; }
  .cp-plat-icon img { display: block; object-fit: contain; }
  .cp-creator-name { font-size: 13.5px; font-weight: 500; color: var(--text-secondary); }
  .cp-tags { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 4px; }
  :global(.cp-tag) { background: var(--bg-elevated) !important; color: var(--text-secondary) !important; font-weight: 500 !important; }

  .lpd-tab-panel { display: flex; flex-direction: column; gap: 14px; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }

  .cf-tools { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .cf-search { flex: 1 1 220px; min-width: 180px; }
  .cf-select { flex: 0 0 auto; }
  .cf-actions { margin-left: auto; display: inline-flex; gap: 8px; align-items: center; }

  .cf-selbar {
    display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap;
    padding: 8px 12px; border-radius: 10px; border: 1px solid var(--accent-soft-border); background: var(--accent-soft-bg); font-size: 13px;
  }
  .cf-sel-btns { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }

  .cf-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(var(--card-min-w, 148px), 1fr)); gap: 14px; }
  .cf-card {
    display: flex; flex-direction: column; gap: 7px; border-radius: 10px; padding: 6px;
    border: 1px solid transparent; transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .cf-card:hover { background: var(--bg-card); border-color: var(--border); }
  .cf-card.selected { border-color: var(--accent); background: var(--accent-soft-bg); }
  .cf-cover {
    position: relative; aspect-ratio: var(--cover-aspect, 3 / 4); border-radius: 8px; overflow: hidden;
    background: var(--bg-card); border: 1px solid var(--border);
  }
  .cf-cover-hit {
    width: 100%; height: 100%; padding: 0; border: 0; background: transparent; cursor: pointer;
    display: grid; place-items: center;
  }
  .cf-cover-hit img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .cf-cover-hit img.is-default-cover { opacity: 0.94; }
  .cf-sync-badge {
    position: absolute; top: 6px; right: 6px; width: 18px; height: 18px; border-radius: 999px;
    background: rgba(15, 17, 22, 0.72); border: 1px solid rgba(255, 255, 255, 0.14);
    display: inline-grid; place-items: center; pointer-events: none; z-index: 2;
    backdrop-filter: blur(4px);
  }
  .cf-sync-glyph {
    width: 6px; height: 6px; border-radius: 999px;
    background: rgba(255, 255, 255, 0.56);
    animation: sync-dot-pulse 2.2s ease-in-out infinite;
  }
  .cf-sync-badge.is-fetching .cf-sync-glyph {
    width: 10px; height: 10px; background: transparent;
    border: 1.5px solid rgba(255, 255, 255, 0.22);
    border-top-color: var(--accent-solid);
    animation: sync-ring-spin 0.85s linear infinite;
  }
  .cf-fi { position: relative; }
  .cf-thumb-sync {
    position: absolute; top: 2px; right: 2px; width: 6px; height: 6px; border-radius: 999px;
    background: rgba(255, 255, 255, 0.6); box-shadow: 0 0 0 1.5px rgba(15, 17, 22, 0.85);
    animation: sync-dot-pulse 2.2s ease-in-out infinite;
  }
  .cf-thumb-sync.is-fetching { background: var(--accent-solid); }
  @keyframes sync-dot-pulse {
    0%, 100% { opacity: 0.45; }
    50% { opacity: 0.95; }
  }
  @keyframes sync-ring-spin {
    to { transform: rotate(360deg); }
  }
  @media (prefers-reduced-motion: reduce) {
    .cf-sync-glyph, .cf-sync-badge.is-fetching .cf-sync-glyph, .cf-thumb-sync {
      animation: none;
    }
  }
  .cf-card-art {
    position: absolute; right: 6px; bottom: 6px; padding: 3px 7px; border-radius: 6px;
    border: 1px solid var(--border-strong); background: var(--bg-elevated); color: var(--text);
    font-size: 11px; font-weight: 600; cursor: pointer; opacity: 0; transition: opacity 0.14s ease;
  }
  .cf-card:hover .cf-card-art, .cf-card:focus-within .cf-card-art { opacity: 1; }
  .cf-mods-stack {
    position: absolute; top: 6px; left: 6px; padding: 2px 7px; border-radius: 999px;
    border: 1px solid var(--border-strong); background: var(--bg-elevated); color: var(--accent);
    display: inline-flex; align-items: center; gap: 4px; font-size: 11px; font-weight: 600;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.3);
  }
  .cf-card-foot { display: flex; flex-direction: column; gap: 6px; }
  .cf-card-meta {
    padding: 0 2px; border: 0; background: transparent; text-align: left; cursor: pointer;
    display: flex; flex-direction: column; gap: 2px; color: inherit;
  }
  .cf-card-meta strong {
    font-size: 13px; color: var(--text); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2;
    -webkit-box-orient: vertical; overflow: hidden;
  }
  .cf-card-meta small { font-size: 11.5px; color: var(--text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .lpd-game-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; border: 1px solid var(--border); border-radius: 12px; background: var(--bg-card); overflow: hidden; }
  .cf-row {
    display: flex; align-items: center; gap: 10px; padding: 8px 12px; border-bottom: 1px solid var(--border);
  }
  .cf-row:last-child { border-bottom: 0; }
  .cf-row.selected { background: var(--accent-soft-bg); }
  .cf-pick { flex: none; cursor: pointer; }
  .cf-row-main {
    flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; padding: 0; border: 0;
    background: transparent; text-align: left; cursor: pointer; color: inherit;
  }
  .cf-fi {
    width: 28px; height: 28px; flex: none; border-radius: 5px; overflow: hidden;
    display: grid; place-items: center; background: var(--bg-elevated); color: var(--text-muted);
  }
  .cf-thumb { width: 100%; height: 100%; object-fit: cover; display: block; }
  .cf-name { font-size: 13.5px; font-weight: 500; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .cf-art-btn {
    padding: 3px 7px; border-radius: 6px; border: 1px solid var(--border); background: var(--bg-elevated);
    color: var(--text-secondary); font-size: 11px; cursor: pointer; flex: none;
  }
  .cf-size, .cf-date { font-size: 12px; color: var(--text-muted); flex: none; }
  .lpd-more-wrap { display: flex; justify-content: center; padding-top: 4px; }

  .lpd-game { display: flex; flex-direction: column; gap: 16px; }
  .lpd-game-top { display: flex; align-items: center; }
  .libv-detail-hero { display: flex; gap: 16px; align-items: flex-start; flex-wrap: wrap; }
  .hero-cover {
    position: relative; height: 136px; width: auto; aspect-ratio: var(--cover-aspect, 3 / 4);
    min-width: 82px; max-width: 210px; flex-shrink: 0; border-radius: 10px; overflow: hidden;
    border: 1px solid var(--border); background: var(--bg-elevated); display: grid; place-items: center;
  }
  .hero-cover img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .hero-cover img.is-default-cover { opacity: 0.94; }
  .hero-meta { flex: 1; min-width: 220px; display: flex; flex-direction: column; gap: 10px; }
  .libv-detail-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; flex-wrap: wrap; }
  .libv-detail-head h2 { margin: 2px 0 4px; font-size: 20px; }
  .sub-path { margin: 0; color: var(--text-muted); }
  .hero-actions { display: flex; gap: 8px; flex-wrap: wrap; }
  .hero-pills { display: flex; gap: 6px; flex-wrap: wrap; }
  .hero-gallery { display: flex; gap: 8px; flex-wrap: wrap; }
  .hero-gal-btn {
    padding: 0; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-elevated);
    overflow: hidden; cursor: pointer; display: flex; flex-direction: column; width: 64px;
  }
  .hero-gal-btn img { width: 64px; height: 48px; object-fit: cover; display: block; }
  .hero-gal-btn span { font-size: 10px; padding: 2px 4px; color: var(--text-muted); text-transform: uppercase; }

  .libv-tab-stack { display: flex; flex-direction: column; gap: 14px; }
  .libv-overview-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 14px; align-items: start; }
  .libv-ov-col { display: flex; flex-direction: column; gap: 14px; }
  .libv-card {
    border: 1px solid var(--border); border-radius: 11px; background: var(--bg-card); padding: 16px;
    display: flex; flex-direction: column; gap: 12px;
  }
  .libv-card-head { display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap; }
  .libv-card-head h3, .libv-card h3 { margin: 0; font-size: 14.5px; }
  .libv-facts { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 10px; margin: 0; }
  .libv-facts dt { font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--text-muted); }
  .libv-facts dd { margin: 2px 0 0; font-size: 13px; color: var(--text); word-break: break-word; }
  .libv-notice { margin: 0; font-size: 13px; color: var(--text-secondary); }

  .variants-filters { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .variants-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .variant-row {
    width: 100%; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-elevated);
    text-align: left; cursor: pointer; display: flex; justify-content: space-between; align-items: center; gap: 10px;
  }
  .variant-row.cur { border-color: var(--accent); background: var(--accent-soft-bg); }
  .variant-main { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .variant-main strong { font-size: 13px; color: var(--text); overflow-wrap: anywhere; }
  .variant-tags { display: flex; gap: 4px; flex-wrap: wrap; }

  .media-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 10px; }
  .media-tile {
    padding: 0; border-radius: 10px; border: 1px solid var(--border); background: var(--bg-elevated);
    overflow: hidden; cursor: pointer; text-align: left; display: flex; flex-direction: column;
  }
  .media-tile img { width: 100%; height: 110px; object-fit: cover; display: block; }
  .media-tile div { padding: 7px 9px; display: grid; gap: 2px; }
  .media-tile strong { font-size: 12px; text-transform: uppercase; color: var(--text); }
  .media-tile small { font-size: 11px; color: var(--text-muted); }

  .note-form { display: grid; gap: 8px; }
  .note-form textarea, .note-row textarea {
    width: 100%; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-elevated); color: var(--text); font: inherit; font-size: 13px; resize: vertical;
  }
  .notes-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  .note-row {
    padding: 10px 12px; border-radius: 9px; border: 1px solid var(--border); background: var(--bg-elevated);
    display: grid; gap: 6px;
  }
  .note-row p { margin: 0; font-size: 13px; color: var(--text); white-space: pre-wrap; }
  .note-foot { display: flex; justify-content: space-between; align-items: center; gap: 8px; color: var(--text-muted); font-size: 11.5px; }

  .romm-actions, .save-sync-row { display: flex; align-items: flex-end; gap: 10px; flex-wrap: wrap; }
  .save-sync-row label, .lpd-field { display: grid; gap: 4px; font-size: 12px; color: var(--text-secondary); }
  .intent-dest-label { flex: 1; min-width: 220px; }
  .intent-dest-label input, .patch-row input[type='text'] {
    padding: 7px 10px; border-radius: 8px; border: 1px solid var(--border);
    background: var(--bg-elevated); color: var(--text); font-size: 13px;
  }
  .patch-form { display: flex; flex-direction: column; gap: 10px; }
  .patch-row { display: flex; gap: 8px; align-items: center; }
  .patch-row input[type='text'] { flex: 1; }
  .patch-preview p { margin: 0 0 8px; font-size: 13px; color: var(--text-secondary); }
  .drv-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .drv-list li { display: flex; justify-content: space-between; gap: 10px; font-size: 12.5px; }

  .intent-queue-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .intent-queue-item {
    display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-elevated);
  }
  .intent-queue-meta { display: flex; flex-direction: column; gap: 2px; }
  .intent-queue-meta strong { font-size: 13px; color: var(--text); }
  .intent-queue-meta small { color: var(--text-muted); }
  .mod-row {
    display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap;
    padding: 9px 11px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-elevated);
  }
  .mod-label-input, .mod-rename-row input {
    padding: 6px 9px; border-radius: 7px; border: 1px solid var(--border);
    background: var(--bg-input); color: var(--text); font: inherit; font-size: 13px;
  }
  .mod-rename-row { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .mod-subpath { color: var(--text-muted); font-size: 11.5px; overflow-wrap: anywhere; }
  .mod-notes-pill {
    padding: 2px 7px; border-radius: 999px; border: 1px solid var(--border-strong);
    background: var(--bg-card); color: var(--accent); font: inherit; font-size: 11px; font-weight: 600; cursor: pointer;
  }
  .mod-notes-pill:hover { border-color: var(--accent-soft-border); background: var(--accent-soft-bg); }
  .note-target-row { display: flex; align-items: center; gap: 6px; }
  .patch-ver-input { max-width: 135px; }
  .patch-cat-input { max-width: 155px; }
  .patch-stack, .patch-chain-steps {
    list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px;
  }
  .patch-step-row, .patch-chain-steps li {
    display: flex; align-items: center; gap: 8px; flex-wrap: wrap;
    padding: 7px 9px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg-elevated);
    font-size: 12.5px;
  }
  .patch-step-row input[type='text'] {
    flex: 1 1 200px; padding: 6px 9px; border-radius: 7px; border: 1px solid var(--border);
    background: var(--bg-input); color: var(--text); font-size: 12.5px;
  }
  .patch-header-notice {
    margin: 0 0 8px; padding: 7px 10px; border-radius: 8px; font-size: 12.5px;
    border: 1px solid var(--border-strong); background: var(--bg-elevated); color: var(--text);
  }
  .cf-card.drop-hot, .cf-row.drop-hot, .lpd-game.drop-hot {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    background: var(--accent-soft-bg);
  }
  .drop-badge {
    position: absolute; top: 8px; left: 8px; padding: 3px 8px; border-radius: 999px;
    background: var(--accent); color: var(--on-accent, #fff); font-size: 11px; font-weight: 700;
    pointer-events: none;
  }
  .lpd-col-popover {
    margin-top: 8px; padding: 10px 12px; border-radius: 10px;
    border: 1px solid var(--border-strong); background: var(--bg-elevated);
    display: flex; flex-direction: column; gap: 8px;
  }
  .lpd-col-list { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .lpd-col-empty { font-size: 12px; color: var(--text-muted); }
  .lpd-col-new { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .lpd-col-new input {
    flex: 1 1 180px; padding: 5px 9px; border-radius: 7px; border: 1px solid var(--border);
    background: var(--bg-input); color: var(--text); font-size: 12.5px;
  }
  .mono { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }
</style>

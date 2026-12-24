<script lang="ts">
  // The Cores page. Three views, chosen by the side-menu tree: all platforms (overview), one platform (its cores), one core (tabs + details).
  // A core opens on Files; the right-hand details panel can be hidden and the choice is remembered.
  import { onDestroy, tick } from 'svelte';
  import { get } from 'svelte/store';
  import { open as pickFiles } from '@tauri-apps/plugin-dialog';
  import CoreDetailsTab from './CoreDetailsTab.svelte';
  import CoreFilesTab from './CoreFilesTab.svelte';
  import CoreInstall from './CoreInstall.svelte';
  import CoreSavesTab from './CoreSavesTab.svelte';
  import CoreScreenshotsTab from './CoreScreenshotsTab.svelte';
  import CoreSettingsTab from './CoreSettingsTab.svelte';
  import AddFilesSheet from './AddFilesSheet.svelte';
  import GameArtworkPickerSheet from './GameArtworkPickerSheet.svelte';
  import GameView from './GameView.svelte';
  import JotegoRenameModal from './JotegoRenameModal.svelte';
  import ArtworkPickerSheet from './ArtworkPickerSheet.svelte';
  import RemoveFilesSheet from './RemoveFilesSheet.svelte';
  import UserDirTransferSheet from './UserDirTransferSheet.svelte';
  import {
    enrichUnifiedCore,
    invalidateBannerCache,
    joinFolderRel,
    loadUnifiedCore,
    primeBannerCache,
    refreshUnifiedFiles,
    type UnifiedCoreData,
  } from './coreAdapter';
  import { gameGroupKeyFor, groupGameEntries, type GameSaveItem, type GameVariantFile, type GameVariantInput } from './gameVariants';
  import {
    extensionsForCore,
    extensionsForPlatform,
    type CoreExtensionRenderContext,
    type CorePluginHost,
  } from './coreExtensions';
  import { errorMessage } from './backend';
  import { artworkReadOverride, coreKeep, gamebubSetRomFolder, jotegoRenameDrift, readPlatformImage } from './tau-api';
  import { gameArtCacheKey, gameArtMap } from './gameArtStore';
  import { disabledList, refreshDisabled, setCoresEnabled } from './coreStateStore';
  import {
    coreFavorites,
    dragCoreToFavorites,
    isFavoriteCore,
    toggleFavoriteCore,
    toggleFavoritePlatform,
  } from './coreFavoritesStore';
  import CoreUpdates from './CoreUpdates.svelte';
  import { onFileDrop } from './dropTarget';
  import { openManualAdd } from './manualAddStore';
  import { Badge, Button, EmptyState, Icon, Input, Modal, Select, Tabs } from '@ui';
  import { categoryIcon } from './iconFor';
  import { coreUpdateCount } from './marketStore';
  import { isMusicCoreAllowed, musicFeatures } from './musicFlagsStore';
  import { pluginSettings } from './pluginSettingsStore';
  import { coresGroups, coresSelection, coresTab, coresTreeStore, findCore, refreshCores } from './coresStore';
  import { plural } from './coresFormat';
  import { platformFallbackArt } from './platformArt';
  import { showToast } from './toastStore';
  import type { Core, DeviceKind, FileEntry, FolderListing, JotegoDriftReport, PlatformNode } from './types';
  export let card = '';
  /** The card-level core records (library facts) and what to do with them. */
  export let cores: Core[] = [];
  export let openLibrary: (c: Core) => void = () => {};
  export let reloadCard: () => void = () => {};
  export let pluginHost: CorePluginHost | null = null;

  let tab = 'files';
  let platTab = 'cores';
  let platTabFor = '';
  let unified: UnifiedCoreData | null = null;
  let error = '';
  let loadedFor = '';
  let filesTab: CoreFilesTab | undefined;
  let banner: string | null = null;
  let bannerFor = '';
  let showPlatArtPicker = false;
  let showCoreArtPicker = false;
  let showHeaderUpdateSheet = false;
  let activeGameKey = '';
  let activeVariantRel = '';
  let gameArtTarget: { platformId: string; platformName: string; romName: string } | null = null;
  let addVariationTarget: { sources: string[]; destination: 'Shared' | 'CoreOnly'; platform: string; platformName: string } | null = null;
  let removeSingleGame: string[] | null = null;
  let userGameTransfer:
    | { mode: 'add'; sources: string[]; destFolder: string }
    | { mode: 'remove'; relPaths: string[] }
    | null = null;

  // Jotego raw-slug drift: a quiet background check when a card is open (errors are ignored: not every card has Jotego cores).
  let jtDrift: JotegoDriftReport | null = null;
  let jtCheckedFor = '';
  let jtDismissed = '';
  let showJotegoRename = false;
  async function checkJotegoDrift() {
    const c = card;
    if (!c) { jtDrift = null; return; }
    try {
      const d = await jotegoRenameDrift(c);
      if (c === card) jtDrift = d;
    } catch { if (c === card) jtDrift = null; }
  }
  $: if (card !== jtCheckedFor) { jtCheckedFor = card; jtDrift = null; if (card) void checkJotegoDrift(); }
  const JT_EXAMPLES: Record<string, string> = { jtbiocom: 'Bionic Commando', jtkicker: 'Kicker', jtcps1: 'Capcom CPS1' };
  $: jtSampleSlug = jtDrift?.sample_slugs?.[0] ?? '';
  $: jtShowBanner = !!card && !!jtDrift && jtDrift.stock_count > 0 && !jtDrift.external_manager_detected && jtDismissed !== card && !$coresSelection.core;

  $: detail = unified?.detail ?? null;
  $: files = unified?.files ?? null;
  $: capabilities = unified?.capabilities ?? null;
  $: coreIcon = unified?.icon ?? null;
  $: coreBanner = unified?.banner ?? null;
  $: catalogMatch = unified?.catalogMatch ?? null;

  function openGameDetails(item: FileEntry, folder: FolderListing) {
    if (item.support) return;
    if (item.kind !== 'Rom' && item.kind !== 'Disk' && item.kind !== 'Tape') return;
    activeGameKey = gameGroupKeyFor(folder.folder.platform, item.name);
    activeVariantRel = joinFolderRel(folder.folder.rel_path, item.rel_path);
  }

  async function addVariationFor(variant: GameVariantFile) {
    if (!detail) return;
    const picked = await pickFiles({
      multiple: true,
      filters:
        capabilities?.rom_transfer_mode === 'user_chosen_dir' && unified?.romExtensions.length
          ? [{ name: 'Compatible ROMs', extensions: unified.romExtensions }]
          : undefined,
    });
    if (!picked) return;
    const sources = Array.isArray(picked) ? picked : [picked];
    if (!sources.length) return;
    if (capabilities?.rom_transfer_mode === 'user_chosen_dir') {
      userGameTransfer = {
        mode: 'add',
        sources,
        destFolder: variant.folderRel || unified?.pinnedFolder || detail.shortname || 'ROMs',
      };
      return;
    }
    addVariationTarget = {
      sources,
      destination: variant.folderRole === 'AssetsCore' ? 'CoreOnly' : 'Shared',
      platform: variant.platformId,
      platformName: variant.platformName,
    };
  }

  $: gameGroups = (() => {
    if (!files) return [];
    const inputs: GameVariantInput[] = [];
    for (const f of files.folders) {
      if (f.folder.role !== 'AssetsShared' && f.folder.role !== 'AssetsCore') continue;
      const platName = detail?.platforms.find((p) => p.id === f.folder.platform)?.name ?? f.folder.platform;
      for (const e of f.entries) {
        if (e.support) continue;
        if (e.kind !== 'Rom' && e.kind !== 'Disk' && e.kind !== 'Tape') continue;
        inputs.push({
          name: e.name,
          relPath: joinFolderRel(f.folder.rel_path, e.rel_path),
          folderRel: f.folder.rel_path,
          folderRole: f.folder.role,
          bytes: e.bytes,
          modified: e.modified,
          platformId: f.folder.platform,
          platformName: platName,
        });
      }
    }
    return groupGameEntries(inputs);
  })();

  $: activeGameGroup = activeGameKey ? (gameGroups.find((g) => g.key === activeGameKey) ?? null) : null;

  $: coreAllSaves = (() => {
    if (!files) return [] as GameSaveItem[];
    const out: GameSaveItem[] = [];
    for (const f of files.folders) {
      if (f.folder.role !== 'SavesShared' && f.folder.role !== 'SavesCore' && f.folder.role !== 'SaveStates') continue;
      for (const e of f.entries) {
        out.push({
          name: e.name,
          label: f.folder.role === 'SaveStates' ? (e.taken ? `Save state · ${e.taken}` : 'Save state') : (e.slot || 'Save RAM'),
          kind: f.folder.role === 'SaveStates' ? 'state' : 'save',
          bytes: e.bytes,
          modified: e.modified,
          gameHint: e.game || e.name,
        });
      }
    }
    return out;
  })();

  $: node = $coresTreeStore.find((n) => n.platform.id === $coresSelection.platform);
  $: activeDevice = ($coresSelection.platform === 'gamebub' ? 'game_bub' : 'analogue_pocket') as DeviceKind;
  $: matchedLib = detail ? (cores.find((c) => c.id === detail.id) ?? null) : null;
  $: platExts = node ? extensionsForPlatform(activeDevice, node.platform.id, $pluginSettings) : [];
  $: coreExts = detail
    ? extensionsForCore({
        device: activeDevice,
        coreId: detail.id,
        platformIds: detail.platforms.map((p) => p.id),
        core: matchedLib,
        pluginSettings: $pluginSettings,
      })
    : [];
  $: visibleTabs = [
    ...coreExts.map((ext): [string, string] => [ext.id, ext.label]),
    ['files', 'Files'],
    ['saves', 'Saves'],
    ...(capabilities?.has_screenshots ? [['screens', 'Screenshots']] : []),
    ...(capabilities && (capabilities.has_settings_files || capabilities.has_declared_settings || capabilities.can_toggle_visibility)
      ? [['settings', 'Settings']]
      : []),
    ['core', 'Core'],
  ] as [string, string][];
  $: defaultTabId = coreExts.find((e) => e.defaultTab)?.id ?? 'files';
  $: if (detail && !visibleTabs.some(([id]) => id === tab)) tab = defaultTabId;
  $: if (detail && $coresSelection.core === detail.id && $coresSelection.tab) {
    const req = $coresSelection.tab;
    if (visibleTabs.some(([id]) => id === req)) {
      tab = req;
      coresSelection.update((s) => (s.tab === req ? { ...s, tab: undefined } : s));
    }
  }
  $: coreMediaPlatform = matchedLib?.media_platform || matchedLib?.platform || detail?.platforms[0]?.id || '';
  $: coreMediaRoot = card && coreMediaPlatform ? `${card.replace(/\/+$/, '')}/Assets/${coreMediaPlatform}/common` : '';
  $: pluginRenderCtx = {
    card,
    cardLabel: pluginHost?.cardLabel || card.split('/').filter(Boolean).pop() || '',
    coreId: detail?.id ?? '',
    coreLabel: row?.shortname ?? detail?.shortname ?? matchedLib?.shortname ?? detail?.id ?? '',
    mediaRoot: coreMediaRoot,
    core: matchedLib,
    host: pluginHost,
  } as CoreExtensionRenderContext;
  $: activeExt = coreExts.find((e) => e.id === tab) ?? null;
  $: if (node && platTabFor !== node.platform.id) { platTabFor = node.platform.id; platTab = 'cores'; }
  $: row = $coresSelection.core ? findCore($coresTreeStore, $coresSelection.core)?.core : undefined;
  $: if (card && $coresSelection.core && `${card}|${activeDevice}|${$coresSelection.core}` !== loadedFor) void load(activeDevice, $coresSelection.core);
  $: if (!$coresSelection.core) { unified = null; loadedFor = ''; error = ''; }
  $: if (card && node && node.platform.id !== 'gamebub' && bannerFor !== `${card}|${node.platform.id}`) {
    bannerFor = `${card}|${node.platform.id}`;
    banner = null;
    readPlatformImage(card, node.platform.id).then((u) => (banner = u)).catch(() => (banner = null));
  } else if ((!node || node.platform.id === 'gamebub') && bannerFor) { bannerFor = ''; banner = null; }
  $: corePrimaryPlatform = detail?.platforms[0] ?? null;

  function cmpSemver(a: string, b: string): number {
    const pa = a.replace(/^v/i, '').split('.').map((x) => parseInt(x, 10) || 0);
    const pb = b.replace(/^v/i, '').split('.').map((x) => parseInt(x, 10) || 0);
    for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
      const diff = (pa[i] ?? 0) - (pb[i] ?? 0);
      if (diff !== 0) return diff;
    }
    return 0;
  }

  $: newestCoreVersion = catalogMatch?.version || '';
  $: hasCoreUpdate = !!newestCoreVersion && !!detail?.version && cmpSemver(newestCoreVersion, detail.version) > 0;
  $: savesCount = files
    ? files.folders
        .filter((f) => f.folder.role === 'SavesShared' || f.folder.role === 'SavesCore' || f.folder.role === 'SaveStates')
        .reduce((n, f) => n + f.total_files, 0)
    : 0;

  function onArtworkChanged(e: Event) {
    const payload = (e as CustomEvent<{ platformId?: string; overrideKey?: string }>).detail;
    const pid = payload?.platformId;
    const ok = payload?.overrideKey;
    if (pid) invalidateBannerCache(pid);
    if (ok) invalidateBannerCache(`override:${ok}`);
    if (!pid && !ok) invalidateBannerCache();
    if (card && node && node.platform.id !== 'gamebub' && (!pid || pid === node.platform.id)) {
      const nodePlat = node.platform.id;
      readPlatformImage(card, nodePlat)
        .then((u) => {
          banner = u;
          primeBannerCache(card, nodePlat, u);
        })
        .catch(() => (banner = null));
    }
    if (card && unified && unified.device === 'analogue_pocket' && unified.artworkTarget.platformId && (!pid || pid === unified.artworkTarget.platformId)) {
      const targetPlat = unified.artworkTarget.platformId;
      readPlatformImage(card, targetPlat)
        .then((u) => {
          primeBannerCache(card, targetPlat, u);
          if (unified) unified = { ...unified, banner: u, isPocketBanner: !!u };
        })
        .catch(() => {});
    } else if (unified && unified.device === 'game_bub' && unified.artworkTarget.overrideKey) {
      const key = unified.artworkTarget.overrideKey;
      artworkReadOverride(key)
        .then((u) => {
          primeBannerCache('', key, u);
          if (unified) {
            unified = {
              ...unified,
              banner: u,
              isPocketBanner: false,
              artworkTarget: { ...unified.artworkTarget, hasOverride: !!u },
            };
          }
        })
        .catch(() => {});
    }
    if (pid) {
      if (ovBannerRequested.has(pid)) loadOvBanner(pid, true);
    } else {
      for (const id of ovBannerRequested) loadOvBanner(id, true);
    }
  }
  if (typeof window !== 'undefined') window.addEventListener('tau-artwork-changed', onArtworkChanged);

  async function load(device: DeviceKind, id: string) {
    const key = `${card}|${device}|${id}`;
    loadedFor = key; error = ''; unified = null; tab = 'files'; activeGameKey = ''; activeVariantRel = ''; addVariationTarget = null; userGameTransfer = null; showHeaderUpdateSheet = false; showCoreArtPicker = false;
    try {
      const res = await loadUnifiedCore(card, device, id);
      if (loadedFor !== key) return;
      unified = res;
      const loadedExts = extensionsForCore({
        device: res.device,
        coreId: res.detail.id,
        platformIds: res.detail.platforms.map((p) => p.id),
        core: cores.find((c) => c.id === res.detail.id) ?? null,
        pluginSettings: get(pluginSettings),
      });
      const sel = get(coresSelection);
      const reqTab = sel.core === id ? sel.tab : undefined;
      if (reqTab && (loadedExts.some((e) => e.id === reqTab) || ['files', 'saves', 'screens', 'settings', 'core'].includes(reqTab))) {
        tab = reqTab;
        coresSelection.update((s) => (s.tab === reqTab ? { ...s, tab: undefined } : s));
      } else {
        tab = loadedExts.find((e) => e.defaultTab)?.id ?? 'files';
      }
      void enrichUnifiedCore(card, res, (patch) => {
        if (loadedFor === key && unified) {
          unified = { ...unified, ...patch };
        }
      });
    } catch (e) {
      if (loadedFor === key) error = errorMessage(e);
    }
  }
  // Hiding from the Pocket: the switch in Settings, and the Disabled section on the overview.
  $: if (card) void refreshDisabled(card);
  let stateBusy = false;
  /** The open core is in Disabled Cores: still here, still fixable, just not listed by the Pocket. */
  $: isDisabled = !!row?.disabled;
  let confirmEnable = false;
  async function setVisible(id: string, on: boolean) {
    if (on && files?.missing.length && !confirmEnable) { confirmEnable = true; return; }
    confirmEnable = false; stateBusy = true;
    try {
      const why: [string, string[]][] = on ? [] : [[id, (files?.missing ?? []).map((m) => `It needs ${m.filename} (${m.slot}).`)]];
      await setCoresEnabled(card, [id], on, why);
      if (on) await coreKeep(card, [id], true);
      await reload(); reloadCard();
      showToast(on ? 'This core is visible on the Pocket again.' : 'This core is now hidden from the Pocket. It stays here so you can fix what it needs.', on ? 'success' : 'info');
    } catch (e) { showToast(`Nothing was changed. ${errorMessage(e)}`, 'error'); }
    finally { stateBusy = false; }
  }
  async function showCores(ids: string[]) {
    stateBusy = true;
    try { await setCoresEnabled(card, ids, true); await coreKeep(card, ids, true); reloadCard(); showToast(`${plural(ids.length, 'core')} enabled again. ${ids.length === 1 ? 'It' : 'They'} will not be suggested for hiding again.`); }
    catch (e) { showToast(`Nothing was changed. ${errorMessage(e)}`, 'error'); }
    finally { stateBusy = false; }
  }
  const when = (t: number) => (t ? new Date(t * 1000).toLocaleDateString() : 'unknown date');
  async function reload() {
    if (!$coresSelection.core || !unified) return;
    try {
      unified = await refreshUnifiedFiles(card, unified.device, $coresSelection.core, unified);
      void refreshCores(card);
    } catch (e) { error = errorMessage(e); }
  }
  async function pinCoreFolder() {
    if (!card || !detail) return;
    const picked = await pickFiles({ directory: true, defaultPath: card });
    if (!picked || Array.isArray(picked)) return;
    const normCard = card.replace(/\/+$/, '');
    const normPicked = picked.replace(/\/+$/, '');
    if (normPicked !== normCard && !normPicked.startsWith(`${normCard}/`)) {
      showToast('Choose a folder inside the open card.', 'error');
      return;
    }
    const rel = normPicked === normCard ? null : normPicked.slice(normCard.length + 1);
    try {
      await gamebubSetRomFolder(card, detail.id, rel);
      await reload();
      showToast(rel ? `Pinned ROM scan to /${rel}.` : 'Scanning entire card.', 'info');
    } catch (e) {
      showToast(errorMessage(e), 'error');
    }
  }
  async function clearCoreFolderPin() {
    if (!card || !detail) return;
    try {
      await gamebubSetRomFolder(card, detail.id, null);
      await reload();
      showToast('Scanning entire card by file extension.', 'info');
    } catch (e) {
      showToast(errorMessage(e), 'error');
    }
  }
  async function addMissing(folderRel: string) { tab = 'files'; await tick(); await filesTab?.chooseFor(folderRel); }

  // A category page (`c:Console`) or a manufacturer page (`m:Console/Nintendo`), chosen in the menu.
  $: grp = (() => {
    const key = $coresSelection.group ?? ''; if (!key || $coresSelection.platform || $coresSelection.core) return null;
    const [kind, rest] = [key.slice(0, 1), key.slice(2)]; const cat = kind === 'c' ? rest : rest.split('/')[0]; const maker = kind === 'm' ? rest.slice(cat.length + 1) : '';
    const g = $coresGroups.find((x) => x.name === cat); if (!g) return null;
    const makers = maker ? g.makers.filter((m) => m.name === maker) : g.makers;
    return makers.length ? { cat: g.name, maker, makers, cores: makers.reduce((n, m) => n + m.cores, 0), platforms: makers.reduce((n, m) => n + m.platforms.length, 0) } : null;
  })();
  // A zip or folder dropped on the overview, a platform or a category page opens the manual-add sheet (the Files tab keeps its own drop target).
  const offDrop = onFileDrop((e) => { if (e.type === 'drop' && !$coresSelection.core && e.paths.length === 1) openManualAdd(e.paths[0]); });
  onDestroy(() => {
    offDrop();
    if (typeof window !== 'undefined') window.removeEventListener('tau-artwork-changed', onArtworkChanged);
  });
  // Search and overview filters live here, on the Cores page: cores, platforms, manufacturers and categories.
  let query = '';
  let catFilter = '';
  let makerFilter = '';
  let statusFilter: 'all' | 'favorites' | 'enabled' | 'disabled' | 'needs' = 'all';
  let filtersForCard = '';
  $: if (card !== filtersForCard) {
    filtersForCard = card;
    catFilter = '';
    makerFilter = '';
    statusFilter = 'all';
  }
  function clearFilters() {
    catFilter = '';
    makerFilter = '';
    statusFilter = 'all';
    query = '';
  }

  function handleFavDrop(added: number, label: string) {
    if (added > 0) showToast(`Added ${label} to Favorites.`, 'success');
    else showToast(`${label} is already in Favorites.`, 'info');
  }

  $: allCoresCount = $coresGroups.reduce((n, g) => n + g.cores, 0);
  $: totalDisabled = $coresTreeStore.reduce((n, p) => n + p.cores.filter((c) => c.disabled).length, 0);
  $: totalNeeds = $coresTreeStore.reduce((n, p) => n + p.cores.filter((c) => c.missing > 0).length, 0);
  $: totalFavorites = $coresTreeStore.reduce(
    (n, p) => n + p.cores.filter((c) => !c.disabled && isFavoriteCore($coreFavorites, c.id)).length,
    0,
  );
  $: availableMakers = [...new Set($coresGroups.flatMap((g) => g.makers.map((m) => m.name).filter(Boolean)))].sort((a, b) => a.localeCompare(b));
  $: hasActiveFilters = !!(catFilter || makerFilter || statusFilter !== 'all');

  function matchesStatus(n: PlatformNode, favs: string[] = $coreFavorites): boolean {
    if (statusFilter === 'favorites') return n.cores.some((c) => !c.disabled && isFavoriteCore(favs, c.id));
    if (statusFilter === 'enabled') return n.cores.some((c) => !c.disabled);
    if (statusFilter === 'disabled') return n.cores.some((c) => c.disabled);
    if (statusFilter === 'needs') return n.cores.some((c) => c.missing > 0);
    return true;
  }
  function coreMatchesStatus(c: { id?: string; disabled?: boolean; missing: number }, favs: string[] = $coreFavorites): boolean {
    if (statusFilter === 'favorites') return !c.disabled && !!c.id && isFavoriteCore(favs, c.id);
    if (statusFilter === 'enabled') return !c.disabled;
    if (statusFilter === 'disabled') return !!c.disabled;
    if (statusFilter === 'needs') return c.missing > 0;
    return true;
  }
  function cardMeta(n: PlatformNode) {
    const disabled = n.cores.filter((c) => c.disabled).length;
    const missing = n.cores.filter((c) => c.missing > 0).length;
    const allDisabled = n.cores.length > 0 && disabled === n.cores.length;
    return { disabled, missing, allDisabled };
  }

  $: filteredGroups = !hasActiveFilters
    ? $coresGroups
    : $coresGroups
        .filter((g) => !catFilter || g.name === catFilter)
        .map((g) => {
          const makers = g.makers
            .filter((m) => !makerFilter || m.name === makerFilter)
            .map((m) => {
              const platforms = m.platforms.filter((p) => matchesStatus(p, $coreFavorites));
              return { ...m, platforms, cores: platforms.reduce((n, p) => n + p.cores.length, 0) };
            })
            .filter((m) => m.platforms.length > 0);
          return {
            ...g,
            makers,
            platforms: makers.reduce((n, m) => n + m.platforms.length, 0),
            cores: makers.reduce((n, m) => n + m.cores, 0),
          };
        })
        .filter((g) => g.makers.length > 0);

  $: filteredTotals = {
    platforms: filteredGroups.reduce((n, g) => n + g.platforms, 0),
    cores: filteredGroups.reduce((n, g) => n + g.cores, 0),
  };

  let ovBanners: Record<string, string | null> = {};
  let ovBannersCard = '';
  const ovBannerRequested = new Set<string>();
  $: if (card !== ovBannersCard) {
    ovBannersCard = card;
    ovBanners = {};
    ovBannerRequested.clear();
  }
  function loadOvBanner(platformId: string, force = false) {
    if (!card || !platformId || platformId === '_none') return;
    if (!force && ovBannerRequested.has(platformId)) return;
    ovBannerRequested.add(platformId);
    const forCard = card;
    readPlatformImage(forCard, platformId)
      .then((u) => { if (card === forCard) ovBanners = { ...ovBanners, [platformId]: u }; })
      .catch(() => { if (card === forCard) ovBanners = { ...ovBanners, [platformId]: null }; });
  }
  function observeBanner(el: HTMLElement, platformId: string) {
    let pid = platformId;
    let observer: IntersectionObserver | null = null;
    const attach = () => {
      observer?.disconnect();
      observer = null;
      if (!pid || pid === '_none') return;
      if (typeof IntersectionObserver === 'undefined') {
        loadOvBanner(pid);
        return;
      }
      observer = new IntersectionObserver(
        (entries) => {
          if (entries.some((entry) => entry.isIntersecting)) {
            loadOvBanner(pid);
            observer?.disconnect();
            observer = null;
          }
        },
        { rootMargin: '200px' },
      );
      observer.observe(el);
    };
    attach();
    return {
      update(nextPid: string) {
        if (nextPid !== pid) {
          pid = nextPid;
          attach();
        }
      },
      destroy() {
        observer?.disconnect();
        observer = null;
      },
    };
  }

  $: q = query.trim().toLowerCase();
  $: hits = q ? $coresGroups
    .filter((g) => !catFilter || g.name === catFilter)
    .flatMap((g) => g.makers
      .filter((m) => !makerFilter || m.name === makerFilter)
      .flatMap((m) => m.platforms.flatMap((n) => n.cores
        .filter((c) => coreMatchesStatus(c) && (`${c.id} ${c.shortname} ${c.author} ${n.platform.name} ${m.name} ${g.name}`.toLowerCase().includes(q) || n.platform.name.toLowerCase().includes(q)))
        .map((c) => ({ core: c, platform: n.platform, category: g.name, maker: m.name }))))) : [];
  const pickPlatform = (id: string) => {
    const n = $coresTreeStore.find((x) => x.platform.id === id);
    if (n && n.cores.length === 1) coresSelection.set({ platform: id, core: n.cores[0].id });
    else coresSelection.set({ platform: id, core: '' });
  };
  const pickCore = (platform: string, core: string) => coresSelection.set({ platform, core });
  onDestroy(() => {});
</script>
<section class="page cores" class:has-core={!!$coresSelection.core && !!card} aria-labelledby="cores-title">
  {#if jtShowBanner && jtDrift}
    <div class="jt-banner" role="status" data-testid="jt-banner">
      <Icon name="info" size={16} />
      <span>
        <strong>{plural(jtDrift.stock_count, 'Jotego core')} {jtDrift.stock_count === 1 ? 'is' : 'are'} showing code names</strong>{#if jtSampleSlug}{' '}(such as <code>{jtSampleSlug}</code>{#if JT_EXAMPLES[jtSampleSlug]} <Icon name="arrow-right" size={12} /> {JT_EXAMPLES[jtSampleSlug]}{/if}){/if}. Give them their game’s name in the Pocket menu.
      </span>
      <Button variant="primary" size="xs" on:click={() => (showJotegoRename = true)}>Review &amp; rename</Button>
      <Button variant="ghost" size="xs" on:click={() => (jtDismissed = card)}>Dismiss</Button>
    </div>
  {/if}
  {#if !card}
    <header><div><p class="eyebrow">CORES</p><h1 id="cores-title">Cores</h1><p class="lede">Open a card to see the cores on it, organised by platform.</p></div></header>
  {:else if $coresSelection.core}
    <header class="cp-head">
      <nav class="crumbs" aria-label="Where you are">
        <Button variant="ghost" size="xs" on:click={() => { activeGameKey = ''; coresSelection.set({ platform: '', core: '' }); }}>Cores</Button>
        {#if node && node.cores.length > 1 && node.platform.id !== 'gamebub'}<span aria-hidden="true">›</span><Button variant="ghost" size="xs" on:click={() => { activeGameKey = ''; pickPlatform($coresSelection.platform); }}>{node.platform.name}</Button>{/if}
        {#if activeGameGroup}
          <span aria-hidden="true">›</span>
          <Button variant="ghost" size="xs" on:click={() => { activeGameKey = ''; activeVariantRel = ''; }}>{row?.shortname ?? detail?.shortname ?? $coresSelection.core}</Button>
          <span aria-hidden="true">›</span>
          <span class="crumb-cur">{activeGameGroup.title}</span>
        {/if}
      </nav>
    </header>
    {#if capabilities?.can_toggle_visibility && isDisabled && detail}<p class="dis-banner" role="status"><Button variant="primary" size="sm" className="dis-on" disabled={stateBusy} on:click={() => setVisible(detail?.id ?? '', true)}>Enable on the Pocket</Button><span><strong>Disabled on the Pocket.</strong> The Pocket does not list this core. {files && files.missing.length ? `It still needs ${files.missing.map((m) => m.filename).join(', ')}: add ${files.missing.length === 1 ? 'it' : 'them'} in Files, then open Settings and switch “Visible on the Pocket” on.` : 'Open Settings and switch “Visible on the Pocket” on to bring it back.'}</span></p>{/if}
    {#if capabilities?.can_toggle_visibility && confirmEnable && files && tab !== 'settings'}<p class="dis-warn" role="alert">It still lacks {files.missing.map((m) => m.filename).join(', ')}, so it may not start. Enable it anyway? <Button variant="ghost" size="xs" on:click={() => setVisible(detail?.id ?? '', true)}>Enable anyway</Button><Button variant="ghost" size="xs" on:click={() => (confirmEnable = false)}>Cancel</Button></p>{/if}
    {#if error}<EmptyState title="This core could not be read" description={error}><svelte:fragment slot="actions"><Button variant="primary" size="sm" on:click={() => load(activeDevice, $coresSelection.core)}>Try again</Button></svelte:fragment></EmptyState>
    {:else if !unified || !detail || !files || !capabilities}<p class="cores-note" role="status">Reading the card…</p>
    {:else if activeGameGroup}
      <div class="cores-game-scroll">
        <GameView
          {card}
          coreId={detail.id}
          games={gameGroups}
          activeKey={activeGameGroup.key}
          initialVariantRel={activeVariantRel}
          allSaves={coreAllSaves}
          supportsCardScreenshots={capabilities.has_screenshots}
          canAddVariation={true}
          canRemove={true}
          onSelectGame={(k) => { activeGameKey = k; activeVariantRel = ''; }}
          onBack={() => { activeGameKey = ''; activeVariantRel = ''; }}
          onOpenArtwork={(platformId, platformName, romName) => { gameArtTarget = { platformId, platformName, romName }; }}
          onAddVariation={(variant) => { void addVariationFor(variant); }}
          onPulledFromLibrary={() => { void reload(); }}
          onRemoveFiles={(relPaths) => {
            if (capabilities?.rom_transfer_mode === 'user_chosen_dir') {
              userGameTransfer = { mode: 'remove', relPaths };
            } else {
              removeSingleGame = relPaths;
            }
          }}
        />
      </div>
    {:else}
      <div class="cores-main">
        <div class="cp-head-card">
          <div class="cp-art" class:is-pocket-art={!!unified?.isPocketBanner} aria-hidden="true">
            <img
              src={coreBanner ||
                platformFallbackArt({
                  id: corePrimaryPlatform?.id ?? detail?.id ?? $coresSelection.core,
                  name: corePrimaryPlatform?.name ?? row?.shortname ?? detail?.shortname ?? $coresSelection.core,
                  category: corePrimaryPlatform?.category,
                  manufacturer: corePrimaryPlatform?.manufacturer,
                })}
              alt=""
            />
          </div>

          <div class="cp-hero-info">
            <h1 id="cores-title">{row?.shortname ?? detail?.shortname ?? $coresSelection.core}</h1>
            {#if coreIcon || detail?.author || row?.author}
              <div class="cp-creator-row">
                {#if coreIcon}
                  <span class="cp-logo has-img" aria-hidden="true">
                    <img src={coreIcon} alt="" width="20" height="20" />
                  </span>
                {:else}
                  <span class="cp-logo" aria-hidden="true">
                    {(row?.shortname ?? detail?.shortname ?? $coresSelection.core).slice(0, 2).toUpperCase()}
                  </span>
                {/if}
                {#if detail?.author || row?.author}
                  <span class="cp-creator-name">{detail?.author || row?.author}</span>
                {/if}
              </div>
            {/if}
            {#if detail?.platforms.length || (hasCoreUpdate && catalogMatch) || (!isDisabled && detail)}
              <div class="cp-tags">
                {#each detail?.platforms ?? [] as p (p.id)}
                  <Badge tone="neutral" className="cp-tag">{p.name}</Badge>
                {/each}
                {#if !isDisabled && detail}
                  {@const isCoreFav = isFavoriteCore($coreFavorites, detail.id)}
                  <Button
                    variant={isCoreFav ? 'secondary' : 'ghost'}
                    size="xs"
                    className={isCoreFav ? 'cp-fav-btn active' : 'cp-fav-btn'}
                    ariaLabel={isCoreFav ? `Remove ${detail.shortname || detail.id} from favorites` : `Add ${detail.shortname || detail.id} to favorites`}
                    on:click={() => {
                      if (!detail) return;
                      const nowFav = toggleFavoriteCore(detail.id);
                      showToast(nowFav ? `Added ${detail.shortname || detail.id} to Favorites.` : `Removed ${detail.shortname || detail.id} from Favorites.`, 'info');
                    }}
                  >
                    <Icon name={isCoreFav ? 'star-fill' : 'star'} size={13} />
                    {isCoreFav ? 'Favorited' : 'Favorite'}
                  </Button>
                {/if}
                {#if hasCoreUpdate && catalogMatch}
                  <Button variant="primary" pill={true} on:click={() => (showHeaderUpdateSheet = true)}>
                    Update to {newestCoreVersion}…
                  </Button>
                {/if}
              </div>
            {/if}
          </div>

          {#if unified?.artworkTarget.platformId}
            <span class="cp-art-edit">
              <Button variant="secondary" size="sm" on:click={() => (showCoreArtPicker = true)}>
                Change image
              </Button>
            </span>
          {/if}
        </div>

        <Tabs
          idPrefix="cores"
          ariaLabel="Core sections"
          items={visibleTabs.map(([id, label]) => ({
            id,
            label,
            count: id === 'saves' && savesCount ? savesCount : null,
            dot: id === 'files' && !!(files?.missing.length || unified?.missingBitstreams.length),
          }))}
          bind:value={tab}
        />
        <div class="cores-scroll" class:is-plugin-fill={!!activeExt?.fillHeight} id={`cores-panel-${tab}`} role="tabpanel" aria-labelledby={`cores-tab-${tab}`} tabindex="-1">
          {#if tab === 'files'}
            <CoreFilesTab
              bind:this={filesTab}
              {card}
              device={unified.device}
              {capabilities}
              {detail}
              {files}
              pinnedFolder={unified.pinnedFolder}
              romExtensions={unified.romExtensions}
              missingBitstreams={unified.missingBitstreams}
              onPinFolder={pinCoreFolder}
              onClearPin={clearCoreFolderPin}
              selectedGameRel={activeVariantRel}
              onSelectGame={openGameDetails}
              changed={reload}
            />
          {:else if tab === 'saves'}
            <CoreSavesTab {card} coreId={detail.id} {files} unmatchedSaves={unified.unmatchedSaves} emptyHint={unified.savesEmptyHint} changed={reload} />
          {:else if tab === 'screens' && capabilities.has_screenshots}
            {#key detail.id}<CoreScreenshotsTab {card} coreId={detail.id} />{/key}
          {:else if tab === 'settings'}
            {#key detail.id}
              <CoreSettingsTab
                {card}
                {capabilities}
                {detail}
                {files}
                declaredSettings={unified.declaredSettings}
                missingBitstreams={unified.missingBitstreams}
                {isDisabled}
                {stateBusy}
                {confirmEnable}
                setVisible={(on) => setVisible(detail?.id ?? '', on)}
                cancelEnable={() => (confirmEnable = false)}
                {addMissing}
                changed={reload}
              />
            {/key}
          {:else if tab === 'core'}
            <CoreDetailsTab
              {card}
              device={unified.device}
              {capabilities}
              {detail}
              lib={matchedLib && isMusicCoreAllowed(matchedLib, $musicFeatures) ? matchedLib : null}
              icon={coreIcon}
              banner={coreBanner}
              isPocketBanner={unified.isPocketBanner}
              {catalogMatch}
              hardwareTargets={unified.hardwareTargets}
              extraFacts={unified.extraFacts}
              license={unified.license}
              openLibrary={(c) => {
                if (detail && c.id === detail.id && coreExts.some((e) => e.id === 'music')) {
                  tab = 'music';
                } else {
                  openLibrary(c);
                }
              }}
              libraryChanged={reloadCard}
              onOpenArtwork={() => (showCoreArtPicker = true)}
              onCoreRemoved={() => {
                reloadCard();
                coresSelection.set({ platform: '', core: '' });
              }}
              onCoreUpdated={() => {
                reloadCard();
                if (unified) void load(unified.device, detail?.id ?? $coresSelection.core);
              }}
            />
          {:else}
            {#each coreExts as ext (ext.id)}
              {#if tab === ext.id}
                {#key `${detail.id}|${ext.id}`}
                  <svelte:component this={ext.component} {...ext.props(pluginRenderCtx)} />
                {/key}
              {/if}
            {/each}
          {/if}
        </div>
      </div>
    {/if}
  {:else if grp}
    <header><div>
      <nav class="crumbs" aria-label="Where you are"><Button variant="ghost" size="xs" on:click={() => coresSelection.set({ platform: '', core: '' })}>Cores</Button>{#if grp.maker}<span aria-hidden="true">›</span><Button variant="ghost" size="xs" on:click={() => coresSelection.set({ platform: '', core: '', group: `c:${grp.cat}` })}>{grp.cat}</Button>{/if}</nav>
      <p class="eyebrow">{grp.maker ? 'MANUFACTURER' : 'CATEGORY'}</p><h1 id="cores-title"><span class="ov-ic"><Icon name={categoryIcon(grp.cat)} size={22} /></span>{grp.maker || grp.cat}</h1>
      <p class="lede">{grp.maker ? `${grp.cat} · ` : ''}{plural(grp.platforms, 'platform')}, {plural(grp.cores, 'core')} on this card</p></div></header>
    {#each grp.makers as m (m.name)}
      {#if !grp.maker && m.name}<h3 class="ov-maker"><Button variant="ghost" size="xs" on:click={() => coresSelection.set({ platform: '', core: '', group: `m:${grp.cat}/${m.name}` })}>{m.name}</Button></h3>{/if}
      <ul class="ov-grid" aria-label={`${grp.cat}${m.name ? ', ' + m.name : ''}`}>
        {#each m.platforms as n (n.platform.id)}
          {@const st = cardMeta(n)}
          {@const enabledIds = n.cores.filter((c) => !c.disabled).map((c) => c.id)}
          {@const isFav = enabledIds.some((id) => isFavoriteCore($coreFavorites, id))}
          <li
            class="ov-card-wrap"
            use:observeBanner={n.platform.id}
            use:dragCoreToFavorites={{ coreIds: enabledIds, label: n.platform.name, onDropAdded: handleFavDrop }}
          >
            <button class="ov-card" class:has-disabled={st.disabled > 0} class:all-disabled={st.allDisabled} on:click={() => pickPlatform(n.platform.id)} aria-label={`${n.platform.name}, ${plural(n.cores.length, 'core')}${st.disabled ? `, ${st.disabled} disabled` : ''}. Open`}>
              <span class="ov-art" class:is-pocket-art={!!ovBanners[n.platform.id]} aria-hidden="true">
                <img draggable="false" src={ovBanners[n.platform.id] || platformFallbackArt({ id: n.platform.id, name: n.platform.name, category: grp.cat, manufacturer: n.platform.manufacturer })} alt="" />
                {#if st.disabled > 0}
                  <Badge tone="warn" className={`ov-badge ${st.allDisabled ? 'ov-badge-all' : ''}`.trim()}>
                    <Icon name="prohibit" size={12} />
                    {st.allDisabled ? 'Disabled' : `${st.disabled}/${n.cores.length} disabled`}
                  </Badge>
                {/if}
              </span>
              <span class="ov-body">
                <span class="ov-title-row"><strong>{n.platform.name}</strong>{#if n.platform.year}<small class="ov-year">{n.platform.year}</small>{/if}</span>
                <span class="ov-n">{plural(n.cores.length, 'core')}{#if st.disabled}{' '}· <span class="ov-dis-txt">{st.disabled} disabled</span>{/if}{#if st.missing}<span class="tab-dot" role="img" aria-label="Needs attention"></span>{/if}</span>
              </span>
            </button>
            {#if enabledIds.length}
              <button
                type="button"
                class="ov-fav-btn"
                class:is-fav={isFav}
                data-no-drag="true"
                aria-pressed={isFav}
                aria-label={isFav ? `Remove ${n.platform.name} from favorites` : `Add ${n.platform.name} to favorites`}
                title={isFav ? 'Remove from favorites' : 'Add to favorites'}
                on:click={() => {
                  const nowFav = toggleFavoritePlatform(enabledIds);
                  showToast(nowFav ? `Added ${n.platform.name} to Favorites.` : `Removed ${n.platform.name} from Favorites.`, 'info');
                }}
              >
                <Icon name={isFav ? 'star-fill' : 'star'} size={14} />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/each}
  {:else if node}
    <header><div>
      <nav class="crumbs" aria-label="Where you are"><Button variant="ghost" size="xs" on:click={() => coresSelection.set({ platform: '', core: '' })}>Cores</Button></nav>
      <p class="eyebrow">{node.platform.category ? node.platform.category.toUpperCase() : 'PLATFORM'}</p><h1 id="cores-title">{node.platform.name}</h1>
      <p class="lede">{[node.platform.manufacturer, node.platform.year || ''].filter(Boolean).join(' · ')}{node.platform.manufacturer || node.platform.year ? ' · ' : ''}{plural(node.cores.length, 'core')} on this card</p></div></header>
    <div class="plat-art-wrap">
      <img class="plat-banner" class:is-pocket-art={!!banner} src={banner || platformFallbackArt({ id: node.platform.id, name: node.platform.name, category: node.platform.category, manufacturer: node.platform.manufacturer })} alt="" />
      <span class="plat-art-edit">
        <Button variant="secondary" size="xs" on:click={() => (showPlatArtPicker = true)}>Change image</Button>
      </span>
    </div>
    {#if platExts.length}
      <Tabs
        idPrefix="plat"
        ariaLabel="Platform sections"
        items={[{ id: 'cores', label: 'Cores' }, ...platExts.map((e) => ({ id: e.id, label: e.label }))]}
        bind:value={platTab}
      />
    {/if}
    {#if platTab !== 'cores' && platExts.some((e) => e.id === platTab)}
      <div id={`plat-panel-${platTab}`} role="tabpanel" aria-labelledby={`plat-tab-${platTab}`} tabindex="-1">
        {#each platExts as ext (ext.id)}
          {#if platTab === ext.id}
            <svelte:component
              this={ext.component}
              {...ext.props({
                card,
                cardLabel: pluginHost?.cardLabel ?? '',
                coreId: '',
                coreLabel: '',
                mediaRoot: '',
                core: null,
                host: pluginHost,
              })}
            />
          {/if}
        {/each}
      </div>
    {:else}
    <div id="plat-panel-cores" role="tabpanel" aria-labelledby={platExts.length ? 'plat-tab-cores' : undefined} tabindex="-1">
    <ul class="core-list pv-list" aria-label={`Cores for ${node.platform.name}`}>
      {#each node.cores as c (c.id)}
        {@const isFav = !c.disabled && isFavoriteCore($coreFavorites, c.id)}
        <li
          class="pv-row"
          class:has-en={c.disabled}
          class:pv-disabled={c.disabled}
          use:dragCoreToFavorites={{ coreIds: c.disabled ? [] : [c.id], label: c.shortname, onDropAdded: handleFavDrop }}
        >
          <button class="pv-open" aria-label={`${c.shortname}, version ${c.version}. Open`} on:click={() => pickCore(node.platform.id, c.id)}>
            <span class="core-icon" aria-hidden="true">{c.shortname.slice(0, 2).toUpperCase()}</span>
            <span class="pv-main"><strong>{c.shortname}</strong><small>{c.id}</small></span>
            <span class="pv-ver">{c.version}</span>
            {#if c.disabled}<Badge tone="warn">Disabled on the Pocket</Badge>{/if}
            {#if c.missing}<Badge tone="warn">Needs {plural(c.missing, 'file')}</Badge>{/if}
          </button>
          {#if !c.disabled}
            <span class="pv-fav-wrap" data-no-drag="true">
              <Button
                variant="ghost"
                size="xs"
                iconOnly={true}
                className={isFav ? 'pv-fav is-fav' : 'pv-fav'}
                ariaLabel={isFav ? `Remove ${c.shortname} from favorites` : `Add ${c.shortname} to favorites`}
                title={isFav ? 'Remove from favorites' : 'Add to favorites'}
                on:click={() => {
                  const nowFav = toggleFavoriteCore(c.id);
                  showToast(nowFav ? `Added ${c.shortname} to Favorites.` : `Removed ${c.shortname} from Favorites.`, 'info');
                }}
              >
                <Icon name={isFav ? 'star-fill' : 'star'} size={14} />
              </Button>
            </span>
          {/if}
          {#if c.disabled}{#if c.missing}<Button variant="ghost" size="sm" className="pv-en" ariaLabel={`Open ${c.shortname} to add what it needs, then enable it`} on:click={() => pickCore(node.platform.id, c.id)}>Fix, then enable…</Button>{:else}<Button variant="primary" size="sm" className="pv-en" disabled={stateBusy} ariaLabel={`Enable ${c.shortname} on the Pocket`} on:click={() => showCores([c.id])}>Enable</Button>{/if}{/if}
        </li>
      {/each}
    </ul>
    </div>
    {/if}
  {:else}
    <header><div><p class="eyebrow">YOUR CARD</p><h1 id="cores-title">Cores</h1><p class="lede">Every core on this card, grouped like the openFPGA Library: category, manufacturer, platform. Pick a platform to see its cores, or a core to see its files, saves, screenshots and settings.</p></div></header>
    <div class="ov-bar">
      <label class="ov-search"><span class="sr">Search cores, platforms and manufacturers</span>
        <Input type="search" placeholder="Search cores, platforms, manufacturers" bind:value={query} /></label>
      <label class="ov-select"><span class="sr">Status</span>
        <Select ariaLabel="Status" bind:value={statusFilter} on:change={() => coresTab.set('browse')}>
          <option value="all">All statuses</option>
          <option value="favorites">{totalFavorites ? `Favorites only (${totalFavorites})` : 'Favorites only'}</option>
          <option value="enabled">Enabled only</option>
          <option value="disabled">{totalDisabled ? `Disabled only (${totalDisabled})` : 'Disabled only'}</option>
          <option value="needs">{totalNeeds ? `Needs files (${totalNeeds})` : 'Needs files'}</option>
        </Select>
      </label>
      {#if availableMakers.length > 1}
        <label class="ov-select"><span class="sr">Manufacturer</span>
          <Select ariaLabel="Manufacturer" bind:value={makerFilter} on:change={() => coresTab.set('browse')}>
            <option value="">All manufacturers</option>
            {#each availableMakers as mk}<option value={mk}>{mk}</option>{/each}
          </Select>
        </label>
      {/if}
      <Button variant="secondary" size="sm" on:click={() => openManualAdd()}>Add a core…</Button>
    </div>
    {#if $disabledList.length && !q}
      <div class="dis-bar" role="status"><span><strong>{plural($disabledList.length, 'core')} {$disabledList.length === 1 ? 'is' : 'are'} disabled on the Pocket.</strong> {$disabledList.length === 1 ? 'It is' : 'They are'} hidden from its menu but still listed here, tagged “disabled”.</span>
        <span class="dis-bar-btns"><Button variant="ghost" size="sm" on:click={() => { coresTab.set('browse'); tick().then(() => document.getElementById('ov-disabled')?.scrollIntoView({ behavior: 'smooth', block: 'start' })); }}>Show them</Button><Button variant="primary" size="sm" disabled={stateBusy} on:click={() => showCores($disabledList.map((d) => d.id))}>Enable all</Button></span></div>
    {/if}
    {#if q}
      {#if hits.length}
        <ul class="core-list pv-list" aria-label="Search results">{#each hits as h (h.core.id)}
          {@const isFav = !h.core.disabled && isFavoriteCore($coreFavorites, h.core.id)}
          <li
            class="pv-row"
            class:pv-disabled={h.core.disabled}
            use:dragCoreToFavorites={{ coreIds: h.core.disabled ? [] : [h.core.id], label: h.core.shortname, onDropAdded: handleFavDrop }}
          >
            <button class="pv-open" aria-label={`${h.core.shortname}, ${h.platform.name}. Open`} on:click={() => { query = ''; pickCore(h.platform.id, h.core.id); }}>
              <span class="core-icon" aria-hidden="true"><Icon name={categoryIcon(h.category)} size={20} /></span>
              <span class="pv-main"><strong>{h.core.shortname}</strong><small>{h.category} › {h.maker} › {h.platform.name} · {h.core.id}</small></span>
              <span class="pv-ver">{h.core.version}</span>{#if h.core.disabled}<Badge tone="warn">Disabled on the Pocket</Badge>{/if}{#if h.core.missing}<Badge tone="warn">Needs {plural(h.core.missing, 'file')}</Badge>{/if}
            </button>
            {#if !h.core.disabled}
              <span class="pv-fav-wrap" data-no-drag="true">
                <Button
                  variant="ghost"
                  size="xs"
                  iconOnly={true}
                  className={isFav ? 'pv-fav is-fav' : 'pv-fav'}
                  ariaLabel={isFav ? `Remove ${h.core.shortname} from favorites` : `Add ${h.core.shortname} to favorites`}
                  title={isFav ? 'Remove from favorites' : 'Add to favorites'}
                  on:click={() => {
                    const nowFav = toggleFavoriteCore(h.core.id);
                    showToast(nowFav ? `Added ${h.core.shortname} to Favorites.` : `Removed ${h.core.shortname} from Favorites.`, 'info');
                  }}
                >
                  <Icon name={isFav ? 'star-fill' : 'star'} size={14} />
                </Button>
              </span>
            {/if}
          </li>{/each}</ul>
      {:else}<EmptyState title={`Nothing matches “${query}”`} description="Try a core name, a platform or a manufacturer."><svelte:fragment slot="actions">{#if hasActiveFilters}<Button variant="secondary" size="sm" on:click={clearFilters}>Clear filters</Button>{/if}</svelte:fragment></EmptyState>{/if}
    {:else}
    <Tabs
      className="ov-tabs"
      idPrefix="cores-ov"
      ariaLabel="Cores sections"
      items={[
        { id: 'browse', label: 'Platforms' },
        { id: 'updates', label: 'Updates', count: $coreUpdateCount || null },
      ]}
      value={$coresTab}
      onChange={(next) => coresTab.set(next === 'updates' ? 'updates' : 'browse')}
    />
    <div id={`cores-ov-panel-${$coresTab}`} role="tabpanel" aria-labelledby={`cores-ov-tab-${$coresTab}`} tabindex="-1">
    {#if $coresTab === 'updates'}<CoreUpdates {card} />
    {:else}
    {#if !$coresTreeStore.length}<EmptyState icon="package" title="No cores on this card" description="Install some from the Marketplace." />
    {:else}
      {#if $coresGroups.length}
        <div class="ov-tags" role="group" aria-label="Category">
          <button class="chip toggle" aria-pressed={!catFilter} on:click={() => (catFilter = '')}>All <span class="ov-count">{allCoresCount}</span></button>
          {#each $coresGroups as g (g.name)}
            <button class="chip toggle" aria-pressed={catFilter === g.name} on:click={() => (catFilter = catFilter === g.name ? '' : g.name)}>{g.name} <span class="ov-count">{g.cores}</span></button>
          {/each}
        </div>
      {/if}
      {#if hasActiveFilters}
        <div class="ov-filter-note" role="status" aria-live="polite">
          <span>Showing {plural(filteredTotals.platforms, 'platform')}, {plural(filteredTotals.cores, 'core')}</span>
          <Button variant="ghost" size="xs" on:click={clearFilters}>Clear filters</Button>
        </div>
      {/if}
      {#if !filteredGroups.length}
        <EmptyState title="No platforms match" description="Nothing matches the current filters."><svelte:fragment slot="actions"><Button variant="secondary" size="sm" on:click={clearFilters}>Clear filters</Button></svelte:fragment></EmptyState>
      {:else}
        {#each filteredGroups as g (g.name)}
          <section class="ov-cat" aria-labelledby={`ov-cat-${g.name.replace(/\W+/g, '-')}`}>
            <h2 id={`ov-cat-${g.name.replace(/\W+/g, '-')}`}><span class="ov-ic"><Icon name={categoryIcon(g.name)} size={20} /></span>{g.name} <small>{plural(g.cores, 'core')}</small></h2>
            {#each g.makers as m (m.name)}
              {#if m.name}<h3 class="ov-maker">{m.name}</h3>{/if}
              <ul class="ov-grid" aria-label={`${g.name}${m.name ? ', ' + m.name : ''}`}>
                {#each m.platforms as n (n.platform.id)}
                  {@const st = cardMeta(n)}
                  {@const enabledIds = n.cores.filter((c) => !c.disabled).map((c) => c.id)}
                  {@const isFav = enabledIds.some((id) => isFavoriteCore($coreFavorites, id))}
                  <li
                    class="ov-card-wrap"
                    use:observeBanner={n.platform.id}
                    use:dragCoreToFavorites={{ coreIds: enabledIds, label: n.platform.name, onDropAdded: handleFavDrop }}
                  >
                    <button class="ov-card" class:has-disabled={st.disabled > 0} class:all-disabled={st.allDisabled} on:click={() => pickPlatform(n.platform.id)} aria-label={`${n.platform.name}, ${plural(n.cores.length, 'core')}${st.disabled ? `, ${st.disabled} disabled` : ''}. Open`}>
                      <span class="ov-art" class:is-pocket-art={!!ovBanners[n.platform.id]} aria-hidden="true">
                        <img draggable="false" src={ovBanners[n.platform.id] || platformFallbackArt({ id: n.platform.id, name: n.platform.name, category: g.name, manufacturer: n.platform.manufacturer })} alt="" />
                        {#if st.disabled > 0}
                          <Badge tone="warn" className={`ov-badge ${st.allDisabled ? 'ov-badge-all' : ''}`.trim()}>
                            <Icon name="prohibit" size={12} />
                            {st.allDisabled ? 'Disabled' : `${st.disabled}/${n.cores.length} disabled`}
                          </Badge>
                        {/if}
                      </span>
                      <span class="ov-body">
                        <span class="ov-title-row"><strong>{n.platform.name}</strong>{#if n.platform.year}<small class="ov-year">{n.platform.year}</small>{/if}</span>
                        <span class="ov-n">{plural(n.cores.length, 'core')}{#if st.disabled}{' '}· <span class="ov-dis-txt">{st.disabled} disabled</span>{/if}{#if st.missing}<span class="tab-dot" role="img" aria-label="Needs attention"></span>{/if}</span>
                      </span>
                    </button>
                    {#if enabledIds.length}
                      <button
                        type="button"
                        class="ov-fav-btn"
                        class:is-fav={isFav}
                        data-no-drag="true"
                        aria-pressed={isFav}
                        aria-label={isFav ? `Remove ${n.platform.name} from favorites` : `Add ${n.platform.name} to favorites`}
                        title={isFav ? 'Remove from favorites' : 'Add to favorites'}
                        on:click={() => {
                          const nowFav = toggleFavoritePlatform(enabledIds);
                          showToast(nowFav ? `Added ${n.platform.name} to Favorites.` : `Removed ${n.platform.name} from Favorites.`, 'info');
                        }}
                      >
                        <Icon name={isFav ? 'star-fill' : 'star'} size={14} />
                      </button>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/each}
          </section>
        {/each}
      {/if}
    {/if}
    {#if $disabledList.length && (!hasActiveFilters || statusFilter === 'disabled')}
      <section class="ov-cat dis" aria-labelledby="ov-disabled"><h2 id="ov-disabled"><span class="ov-ic"><Icon name="folder" size={20} /></span>Disabled <small>{plural($disabledList.length, 'core')} hidden from the Pocket</small></h2>
        <p class="dis-lede">Hidden from the Pocket, but still listed with their platform above, tagged “disabled”: open one to add what it needs. Nothing was deleted; saves and settings are where they were.</p>
        <ul class="core-list pv-list" aria-label="Disabled cores">
          {#each $disabledList as d (d.id)}
            <li class="dis-row pv-disabled"><span class="core-icon" aria-hidden="true">{(d.shortname || d.id).slice(0, 2).toUpperCase()}</span>
              <span class="pv-main"><strong>{d.shortname || d.id}</strong><small>{d.id}{d.version ? ` · ${d.version}` : ''} · {d.disabled_at ? `disabled ${when(d.disabled_at)}` : 'disabled by hand'}{d.reasons.length ? ` · ${d.reasons.join(' ')}` : ''}</small></span>
              <Button variant="ghost" size="sm" ariaLabel={`Open ${d.shortname || d.id}`} on:click={() => { const h = findCore($coresTreeStore, d.id); if (h) pickCore(h.node.platform.id, d.id); }}>Open</Button><Button variant="ghost" size="sm" disabled={stateBusy} ariaLabel={`Enable ${d.shortname || d.id}`} on:click={() => showCores([d.id])}>Enable</Button></li>
          {/each}
        </ul>
      </section>
    {/if}
    {/if}
    </div>
    {/if}
  {/if}
</section>
{#if removeSingleGame && detail}
  <RemoveFilesSheet
    {card}
    coreId={detail.id}
    coreName={detail.shortname}
    files={removeSingleGame}
    on:close={() => (removeSingleGame = null)}
    on:done={() => {
      removeSingleGame = null;
      void reload();
    }}
  />
{/if}
{#if addVariationTarget && detail}
  <AddFilesSheet
    {card}
    coreId={detail.id}
    coreName={detail.shortname}
    platform={addVariationTarget.platform}
    platformName={addVariationTarget.platformName}
    destination={addVariationTarget.destination}
    sources={addVariationTarget.sources}
    on:close={() => (addVariationTarget = null)}
    on:done={() => {
      addVariationTarget = null;
      void reload();
    }}
  />
{/if}
{#if userGameTransfer && detail}
  <UserDirTransferSheet
    {card}
    coreId={detail.id}
    coreName={detail.shortname}
    mode={userGameTransfer.mode}
    sources={userGameTransfer.mode === 'add' ? userGameTransfer.sources : []}
    destFolder={userGameTransfer.mode === 'add' ? userGameTransfer.destFolder : 'ROMs'}
    relPaths={userGameTransfer.mode === 'remove' ? userGameTransfer.relPaths : []}
    on:close={() => (userGameTransfer = null)}
    on:done={() => {
      userGameTransfer = null;
      void reload();
    }}
  />
{/if}
{#if gameArtTarget}
  <GameArtworkPickerSheet
    platformId={gameArtTarget.platformId}
    platformName={gameArtTarget.platformName}
    romName={gameArtTarget.romName}
    current={$gameArtMap[gameArtCacheKey(gameArtTarget.platformId, gameArtTarget.romName)] ?? null}
    close={() => (gameArtTarget = null)}
  />
{/if}
{#if showPlatArtPicker && node}
  <ArtworkPickerSheet
    {card}
    device="analogue_pocket"
    title={`Artwork — ${node.platform.name}`}
    platformId={node.platform.id}
    targetId={node.platform.id}
    currentUrl={banner}
    onPreview={(u) => { banner = u; }}
    onApplied={(u) => {
      banner = u;
      if (node) primeBannerCache(card, node.platform.id, u);
    }}
    close={() => (showPlatArtPicker = false)}
  />
{/if}
{#if showCoreArtPicker && unified && detail}
  <ArtworkPickerSheet
    {card}
    device={unified.artworkTarget.device}
    title={`Artwork — ${corePrimaryPlatform?.name || detail.shortname}`}
    platformId={unified.artworkTarget.platformId}
    targetId={unified.artworkTarget.targetId}
    overrideKey={unified.artworkTarget.overrideKey}
    hasOverride={unified.artworkTarget.hasOverride}
    currentUrl={coreBanner}
    onPreview={(u) => {
      if (unified) {
        unified = {
          ...unified,
          banner: u,
          isPocketBanner: unified.device === 'analogue_pocket' && !!u,
        };
      }
    }}
    onApplied={(u) => {
      if (unified) {
        if (unified.device === 'analogue_pocket' && unified.artworkTarget.platformId) {
          primeBannerCache(card, unified.artworkTarget.platformId, u);
        } else if (unified.artworkTarget.overrideKey) {
          primeBannerCache('', unified.artworkTarget.overrideKey, u);
        }
        unified = {
          ...unified,
          banner: u,
          isPocketBanner: unified.device === 'analogue_pocket' && !!u,
          artworkTarget: { ...unified.artworkTarget, hasOverride: !!u },
        };
      }
    }}
    close={() => (showCoreArtPicker = false)}
  />
{/if}
{#if showHeaderUpdateSheet && catalogMatch && detail && unified}
  <Modal
    eyebrow="CORE UPDATE"
    title={`Update to ${newestCoreVersion}`}
    ariaLabel={`Update ${detail.shortname || detail.id}`}
    size="md"
    on:close={() => (showHeaderUpdateSheet = false)}
  >
    {#key `${catalogMatch.id}|${newestCoreVersion}`}
      <CoreInstall
        coreId={catalogMatch.id}
        {card}
        version=""
        label={`Review update to ${newestCoreVersion}`}
        on:installed={() => {
          showHeaderUpdateSheet = false;
          showToast(`Updated ${detail?.shortname || detail?.id} to ${newestCoreVersion}.`);
          reloadCard();
          void load(unified?.device ?? activeDevice, detail?.id ?? $coresSelection.core);
        }}
      />
    {/key}
  </Modal>
{/if}
{#if showJotegoRename && card}
  <JotegoRenameModal
    {card}
    onClose={() => (showJotegoRename = false)}
    onApplied={() => { void checkJotegoDrift(); window.dispatchEvent(new CustomEvent('tau-cores-changed')); }}
  />
{/if}
<style>
  .cores-note{font-size:13px;color:var(--text-muted)}
  .cp-head{flex:none;display:block;margin-bottom:2px}
  .cp-head-card{position:relative;flex:none;display:flex;align-items:center;min-height:112px;padding:14px 0 18px}
  .cp-art{position:absolute;top:0;right:0;bottom:0;width:clamp(300px,56%,620px);border-radius:12px;overflow:hidden;pointer-events:none;display:flex;align-items:center;justify-content:flex-end}
  .cp-art img{display:block;max-width:100%;max-height:100%;border-radius:12px;-webkit-mask-image:linear-gradient(to left,rgba(0,0,0,.92) 0%,rgba(0,0,0,.72) 55%,rgba(0,0,0,.18) 82%,transparent 100%);mask-image:linear-gradient(to left,rgba(0,0,0,.92) 0%,rgba(0,0,0,.72) 55%,rgba(0,0,0,.18) 82%,transparent 100%)}
  .cp-art.is-pocket-art img{width:auto;height:100%;aspect-ratio:521/165;object-fit:contain;object-position:right center;background:var(--pocket-art-bg);opacity:.94}
  .cp-art:not(.is-pocket-art) img{width:100%;height:100%;object-fit:cover;object-position:right center;opacity:.34}
  .cp-art-edit{position:absolute;right:10px;bottom:10px;pointer-events:auto;opacity:0;transition:opacity .15s ease}
  .cp-head-card:hover .cp-art-edit,.cp-head-card:focus-within .cp-art-edit{opacity:1}
  .cp-hero-info{position:relative;max-width:min(560px,75%);display:grid;gap:6px}
  .cp-hero-info h1{margin:0;font-size:clamp(28px,3vw,38px);line-height:1.05;letter-spacing:-.02em}
  .cp-creator-row{display:flex;align-items:center;gap:7px;margin-top:1px}
  .cp-logo{flex:none;display:grid;place-items:center;color:var(--text-muted);font-size:11px;font-weight:700;letter-spacing:.04em}
  .cp-logo.has-img{width:20px;height:20px;background:var(--pocket-art-bg);border:0;border-radius:4px;overflow:hidden}
  .cp-logo img{width:20px;height:20px;image-rendering:pixelated}
  .cp-creator-name{font-size:13.5px;font-weight:500;color:var(--text-secondary)}
  .cp-tags{display:flex;flex-wrap:wrap;align-items:center;gap:6px;margin-top:4px}
  :global(.cp-tag){background:var(--bg-elevated)!important;color:var(--text-secondary)!important;font-weight:500!important}
  :global(.cp-fav-btn.active){color:var(--accent)!important;border-color:var(--accent-soft-border)!important;background:var(--accent-soft-bg)!important}
  .dis-bar{display:flex;justify-content:space-between;align-items:center;gap:14px;flex-wrap:wrap;margin:0 0 16px;padding:12px 16px;border:1px solid var(--warn-border);background:var(--warn-bg);color:var(--warn-text);border-radius:10px;font-size:13px;line-height:1.5}.dis-bar-btns{display:flex;gap:8px}
  .dis-banner{display:flex;gap:14px;align-items:center}
  .jt-banner{display:flex;gap:10px;align-items:center;margin:0 0 12px;padding:9px 14px;border:1px solid var(--border);background:var(--bg-card);border-radius:10px;font-size:12.5px;line-height:1.5;color:var(--text)}
  .jt-banner span{flex:1;min-width:0}
  .jt-banner code{font-size:12px}
  .pv-list li.has-en{display:flex;align-items:center;gap:10px;padding-right:14px}.pv-list li.has-en .pv-open{flex:1;min-width:0}
  .dis-banner,.dis-warn{margin:0 0 12px;padding:10px 14px;border:1px solid var(--warn-border);background:var(--warn-bg);color:var(--warn-text);border-radius:10px;font-size:12.5px;line-height:1.55}.dis-warn :global(button){margin-left:6px}
  .dis .dis-lede{font-size:12.5px;color:var(--text-muted);margin:0 0 10px}.dis-row{display:flex;align-items:center;gap:13px;padding:11px 16px}.dis-row .core-icon{opacity:.6}
  .dis :global(code){font-size:11.5px}
  /* A core's page is one screen tall: the header and tabs stay put, the content and the details column each scroll on their own. */
  .cores.has-core{flex:1;min-height:0;display:flex;flex-direction:column;overflow:hidden;max-width:none;padding:20px 28px 0}
  .cores-main{flex:1;display:flex;flex-direction:column;min-height:0;min-width:0}
  .cores-scroll{flex:1;min-height:0;overflow:auto;padding:2px 8px 36px 0}
  .cores-scroll.is-plugin-fill{display:flex;flex-direction:column}
  .cores-game-scroll{flex:1;min-height:0;overflow:auto;padding:4px 4px 0 0}
  .crumbs{display:flex;align-items:center;gap:2px;font-size:12px;color:var(--text-muted);margin:0 0 4px -8px}.crumb-cur{padding:4px 6px;color:var(--text-secondary);font-weight:600}
  .cores-main :global(.ui-tabs),:global(.ov-tabs){flex:none;margin:0 0 16px}
  .plat-art-wrap{position:relative;width:min(521px,100%);margin:0 0 18px}
  .plat-banner{display:block;width:100%;border-radius:10px;background:#000}
  .plat-banner.is-pocket-art{background:var(--pocket-art-bg)}
  .plat-art-edit{position:absolute;right:10px;bottom:10px;opacity:0;transition:opacity .15s ease}
  .plat-art-wrap:hover .plat-art-edit,.plat-art-wrap:focus-within .plat-art-edit{opacity:1}
  .pv-list{list-style:none;margin:0;padding:0}.pv-list li{display:block;padding:0;border-bottom:1px solid var(--border)}.pv-list li:last-child{border:0}
  .pv-list li.pv-row{display:flex;align-items:center;gap:6px;padding-right:10px}
  .pv-list li.pv-row .pv-open{flex:1;min-width:0}
  .pv-fav-wrap{flex:none;display:inline-flex}
  :global(.pv-fav.is-fav){color:var(--accent)!important}
  .pv-open{width:100%;display:flex;align-items:center;gap:13px;padding:13px 16px;background:transparent;color:inherit;text-align:left}.pv-open:hover{background:var(--bg-card)}.pv-open:focus-visible{outline:2px solid var(--accent);outline-offset:-2px}
  .pv-main{flex:1;min-width:0;display:grid;gap:3px}.pv-main strong{font-size:14px}.pv-main small{font-size:12px;color:var(--text-muted);overflow:hidden;text-overflow:ellipsis}.pv-ver{font-size:12.5px;color:var(--text-secondary)}
  .pv-list li.pv-disabled{background:color-mix(in srgb,var(--warn-bg) 40%,transparent);box-shadow:inset 3px 0 0 var(--warn-border)}
  .pv-list li.pv-disabled .core-icon{opacity:.55;filter:grayscale(.6)}
  .pv-list li.pv-disabled .pv-main strong{color:var(--text-secondary)}
  .ov-bar{display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin:0 0 12px}.ov-search{display:flex;flex:1 1 260px;min-width:0}
  .ov-select{display:block;flex:0 1 auto;max-width:100%}
  .sr{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}
  .ov-tags{display:flex;flex-wrap:wrap;gap:8px;margin:0 0 14px}
  .chip.toggle{cursor:pointer;border:1px solid transparent;padding:7px 12px;font-size:12px}
  .chip.toggle[aria-pressed="true"]{border-color:var(--accent);color:var(--accent-soft-text);background:var(--info-bg)}
  .ov-count{opacity:.65;font-weight:500;margin-left:4px}
  .ov-filter-note{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;font-size:12px;color:var(--text-muted);margin:-4px 0 14px}
  .ov-ic{display:inline-grid;place-items:center;width:30px;height:30px;border-radius:9px;background:var(--bg-card);color:var(--accent);margin-right:10px;vertical-align:middle}
  .ov-cat{margin:0 0 26px}.ov-cat h2{font-size:15px;margin:0 0 10px}.ov-cat h2 small{font-size:12px;font-weight:400;color:var(--text-muted);margin-left:6px}.ov-maker{font-size:12px;letter-spacing:.06em;text-transform:uppercase;color:var(--text-secondary);margin:14px 0 8px}
  .ov-grid{list-style:none;margin:0;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(min(236px,100%),1fr));gap:14px}
  .ov-card-wrap{position:relative;user-select:none;-webkit-user-select:none}
  .ov-card{width:100%;display:flex;flex-direction:column;padding:0;overflow:hidden;background:var(--bg-card);border:1px solid var(--border-subtle);border-radius:12px;color:inherit;text-align:left;transition:border-color .14s ease}.ov-card:hover{border-color:var(--border-strong)}.ov-card:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
  .ov-fav-btn{position:absolute;top:8px;left:8px;z-index:2;width:28px;height:28px;padding:0;display:grid;place-items:center;border-radius:999px;border:1px solid var(--border-strong);background:color-mix(in srgb,var(--bg-card) 88%,transparent);color:var(--text-secondary);cursor:pointer;opacity:0;transition:opacity .14s ease,border-color .14s ease,color .14s ease,background .14s ease;backdrop-filter:blur(4px)}
  .ov-card-wrap:hover .ov-fav-btn,.ov-card-wrap:focus-within .ov-fav-btn,.ov-fav-btn.is-fav{opacity:1}
  .ov-fav-btn:hover{border-color:var(--accent);color:var(--accent)}
  .ov-fav-btn.is-fav{border-color:var(--accent);color:var(--accent);background:var(--accent-soft-bg)}
  .ov-fav-btn:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
  .ov-art{position:relative;display:block;width:100%;aspect-ratio:521/165;background:#000;overflow:hidden;border-bottom:1px solid var(--border-subtle)}
  .ov-art.is-pocket-art{background:var(--pocket-art-bg)}
  .ov-art img{display:block;width:100%;height:100%;object-fit:cover;-webkit-user-drag:none;user-select:none;transition:opacity .15s ease,filter .15s ease}
  .ov-body{display:grid;gap:4px;padding:12px 14px 13px}
  .ov-title-row{display:flex;align-items:baseline;justify-content:space-between;gap:8px;min-width:0}
  .ov-title-row strong{font-size:14.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .ov-year{font-size:12px;color:var(--text-muted);flex:none}
  .ov-n{font-size:12px;color:var(--text-secondary);margin-top:2px}
  :global(.ov-badge){position:absolute;top:8px;right:8px;background:color-mix(in srgb,var(--warn-bg) 94%,#000)!important;color:var(--warn-text)!important;border:1px solid var(--warn-border);box-shadow:0 2px 6px rgba(0,0,0,.35)}
  .ov-card.has-disabled{border-color:color-mix(in srgb,var(--warn-border) 75%,var(--border))}
  .ov-card.all-disabled{border-style:dashed;border-color:var(--warn-border);background:color-mix(in srgb,var(--bg-card) 88%,var(--warn-bg))}
  .ov-card.all-disabled .ov-art.is-pocket-art img{opacity:.45;filter:grayscale(.8)}
  .ov-card.all-disabled .ov-art:not(.is-pocket-art) img{opacity:.45;filter:grayscale(.8)}
  .ov-card.all-disabled .ov-title-row strong{color:var(--text-secondary)}
  .ov-dis-txt{color:var(--warn-text);font-weight:600}
  @media(max-width:1100px){.cores.has-core{overflow:visible}.cores-scroll{overflow:visible}}
  @media(max-width:820px){.cp-art{width:68%}.cp-art.is-pocket-art img,.cp-art:not(.is-pocket-art) img{opacity:.25}.cp-hero-info{max-width:100%}}
</style>

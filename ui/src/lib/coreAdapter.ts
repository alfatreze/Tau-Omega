import {
  artworkReadOverride,
  coreDetail,
  coreFiles,
  gamebubCoreFiles,
  gamebubInspectCard,
  marketplaceCatalog,
  readCoreIcon,
  readPlatformImage,
  systemCoreProfile,
} from './tau-api';
import type {
  CatalogCore,
  CatalogResult,
  CoreCapabilities,
  CoreDetail,
  CoreFact,
  CoreFiles,
  CoreTarget,
  DeviceKind,
  FileEntry,
  FolderListing,
  GameBubCardView,
  GameBubCoreFilesView,
  GameBubInstalledCore,
  SlotInfo,
} from './types';

export type DeclaredSettingItem = { id: number; label: string; kind: string };
export type UnmatchedSaveItem = { name: string; rel_path: string; bytes: number; modified: number };
export type UnifiedArtworkTarget = {
  device: DeviceKind;
  platformId: string;
  targetId?: string;
  overrideKey?: string;
  hasOverride?: boolean;
};

export type UnifiedCoreData = {
  device: DeviceKind;
  capabilities: CoreCapabilities;
  detail: CoreDetail;
  files: CoreFiles;
  banner: string | null;
  icon: string | null;
  isPocketBanner: boolean;
  artworkTarget: UnifiedArtworkTarget;
  catalogMatch: CatalogCore | null;
  pinnedFolder: string | null;
  romExtensions: string[];
  saveExtensions: string[];
  unmatchedSaves: UnmatchedSaveItem[];
  declaredSettings: DeclaredSettingItem[];
  hardwareTargets: CoreTarget[];
  extraFacts: CoreFact[];
  license: string;
  missingBitstreams: string[];
  savesEmptyHint: string;
};

export function joinFolderRel(folderRel: string, entryRel: string): string {
  const cleanFolder = folderRel.replace(/^\/+|\/+$/g, '');
  const cleanEntry = entryRel.replace(/^\/+/, '');
  return cleanFolder ? `${cleanFolder}/${cleanEntry}` : cleanEntry;
}

export function defaultCapabilitiesFor(device: DeviceKind): CoreCapabilities {
  if (device === 'game_bub') {
    return {
      can_toggle_visibility: false,
      has_managed_saves: false,
      has_screenshots: false,
      has_settings_files: false,
      has_declared_settings: true,
      can_remove: true,
      rom_transfer_mode: 'user_chosen_dir',
      artwork_mode: 'app_override_only',
    };
  }
  return {
    can_toggle_visibility: true,
    has_managed_saves: true,
    has_screenshots: true,
    has_settings_files: true,
    has_declared_settings: false,
    can_remove: true,
    rom_transfer_mode: 'fixed_platform_dir',
    artwork_mode: 'pocket_platform_bin',
  };
}

function buildGameBubModel(
  info: GameBubInstalledCore,
  filesView: GameBubCoreFilesView | null,
  inferredPlatform: string,
  capabilities: CoreCapabilities,
  banner: string | null,
  catalogMatch: CatalogCore | null,
  profileTargets: CoreTarget[],
  profileFacts: CoreFact[],
): UnifiedCoreData {
  const platId = inferredPlatform || info.core.id;
  const platName = 'Game Bub';

  const slots: SlotInfo[] = info.files.map((f) => ({
    id: String(f.id),
    name: f.label || f.filename || 'Data slot',
    required: !f.optional,
    filename: f.filename || '',
    extensions: f.extensions,
    nonvolatile: false,
    core_specific: !f.user_selected,
    platform: platId,
    size_exact: null,
    size_maximum: null,
  }));

  const detail: CoreDetail = {
    id: info.core.id,
    shortname: info.core.name || info.core.id,
    author: info.core.author || '',
    description: info.core.description || '',
    url: info.core.url || '',
    version: info.core.version || '',
    date_release: info.core.release_date || '',
    firmware_required: info.core.min_firmware || '',
    dock_supported: null,
    link_port: null,
    sleep_supported: null,
    platforms: [
      {
        id: platId,
        name: platName,
        category: 'Handheld',
        manufacturer: info.core.author || 'Game Bub',
        year: 0,
        has_image: false,
      },
    ],
    slots,
    loads: [...new Set(slots.filter((s) => !s.filename).flatMap((s) => s.extensions.map((e) => e.toLowerCase())))].sort(),
    has_icon: false,
    has_interact: info.settings.length > 0,
  };

  const romFolders = new Map<string, FileEntry[]>();
  for (const r of filesView?.roms ?? []) {
    const fRel = (r.folder_rel || '').replace(/^\/+|\/+$/g, '');
    const relWithin = fRel && r.rel_path.startsWith(`${fRel}/`) ? r.rel_path.slice(fRel.length + 1) : r.rel_path;
    const arr = romFolders.get(fRel) ?? [];
    arr.push({
      rel_path: relWithin,
      name: r.name,
      bytes: r.bytes,
      modified: r.modified,
      kind: 'Rom',
      slot: null,
      game: r.stem,
      taken: null,
      group: 'Game data',
      purpose: '',
      purpose_source: '',
      support: false,
    });
    romFolders.set(fRel, arr);
  }

  const folders: FolderListing[] = [];
  if (romFolders.size > 0) {
    for (const [fRel, list] of romFolders.entries()) {
      folders.push({
        folder: {
          role: 'AssetsShared',
          platform: platId,
          label: filesView?.pinned_folder
            ? `Pinned to /${filesView.pinned_folder}`
            : fRel
              ? `/${fRel}`
              : 'All folders',
          rel_path: fRel,
        },
        exists: true,
        entries: list,
        total_files: list.length,
        total_bytes: list.reduce((n, item) => n + item.bytes, 0),
        truncated: false,
      });
    }
  } else {
    folders.push({
      folder: {
        role: 'AssetsShared',
        platform: platId,
        label: filesView?.pinned_folder ? `Pinned to /${filesView.pinned_folder}` : 'All folders',
        rel_path: filesView?.pinned_folder ?? '',
      },
      exists: true,
      entries: [],
      total_files: 0,
      total_bytes: 0,
      truncated: false,
    });
  }

  const companionSaves = (filesView?.saves ?? []).filter((s) => s.kind === 'save');
  const companionStates = (filesView?.saves ?? []).filter((s) => s.kind !== 'save');
  if (companionSaves.length) {
    folders.push({
      folder: {
        role: 'SavesShared',
        platform: platId,
        label: 'Companion saves',
        rel_path: filesView?.pinned_folder ?? 'ROM folders',
      },
      exists: true,
      entries: companionSaves.map((s) => ({
        rel_path: s.rel_path,
        name: s.name,
        bytes: s.bytes,
        modified: s.modified,
        kind: 'Save',
        slot: s.slot_label || 'Save',
        game: s.game_stem || s.name,
        taken: null,
        group: '',
        purpose: '',
        purpose_source: '',
        support: false,
      })),
      total_files: companionSaves.length,
      total_bytes: companionSaves.reduce((n, s) => n + s.bytes, 0),
      truncated: false,
    });
  }
  if (companionStates.length) {
    folders.push({
      folder: {
        role: 'SaveStates',
        platform: platId,
        label: 'Save states',
        rel_path: filesView?.pinned_folder ?? 'ROM folders',
      },
      exists: true,
      entries: companionStates.map((s) => ({
        rel_path: s.rel_path,
        name: s.name,
        bytes: s.bytes,
        modified: s.modified,
        kind: 'State',
        slot: s.slot_label || 'Save state',
        game: s.game_stem || s.name,
        taken: null,
        group: '',
        purpose: '',
        purpose_source: '',
        support: false,
      })),
      total_files: companionStates.length,
      total_bytes: companionStates.reduce((n, s) => n + s.bytes, 0),
      truncated: false,
    });
  }

  const files: CoreFiles = {
    folders,
    missing: info.missing_required_files.map((filename) => ({
      slot: 'Required file',
      filename,
      folder_rel: `cores/${info.folder}`,
      size_exact: null,
    })),
    save_backups: [],
  };

  const hardwareTargets: CoreTarget[] = info.core.bitstreams.length
    ? info.core.bitstreams.map((bs) => ({
        label: bs.target,
        filename: bs.filename,
        present: !info.missing_bitstreams.includes(bs.filename),
      }))
    : profileTargets;

  const extraFacts: CoreFact[] = [...profileFacts];
  if (
    !extraFacts.some((f) => f.label.toLowerCase().includes('cartridge')) &&
    (info.core.hardware.cartridge_enable || info.core.hardware.cartridge_selectable)
  ) {
    const val = [
      info.core.hardware.cartridge_enable ? `Mode: ${info.core.hardware.cartridge_enable}` : 'Supported',
      info.core.hardware.cartridge_selectable ? 'selectable' : '',
    ]
      .filter(Boolean)
      .join(' · ');
    extraFacts.push({ label: 'Cartridge slot', value: val });
  }

  const saveExts = filesView?.save_extensions ?? [];
  const savesEmptyHint = saveExts.length
    ? `Saves and save states (${saveExts.map((e) => `.${e}`).join(', ')}) placed beside a matching ROM in the same folder appear here automatically.`
    : 'This core does not declare companion save extensions.';

  return {
    device: 'game_bub',
    capabilities,
    detail,
    files,
    banner,
    icon: null,
    isPocketBanner: false,
    artworkTarget: {
      device: 'game_bub',
      platformId: inferredPlatform || info.core.name || info.core.id,
      overrideKey: `game_bub:core:${info.core.id}`,
      hasOverride: !!banner,
    },
    catalogMatch,
    pinnedFolder: filesView?.pinned_folder ?? null,
    romExtensions: filesView?.rom_extensions ?? [],
    saveExtensions: saveExts,
    unmatchedSaves: (filesView?.unmatched_saves ?? []).map((u) => ({
      name: u.name,
      rel_path: u.rel_path,
      bytes: u.bytes,
      modified: u.modified,
    })),
    declaredSettings: info.settings,
    hardwareTargets,
    extraFacts,
    license: info.core.license || '',
    missingBitstreams: info.missing_bitstreams,
    savesEmptyHint,
  };
}

const CATALOG_MEM_TTL_MS = 5 * 60 * 1000;
let catalogCache: { value: CatalogResult; at: number } | null = null;
let catalogInFlight: Promise<CatalogResult | null> | null = null;
const iconCache = new Map<string, string | null>();
const bannerCache = new Map<string, string | null>();

function freshCachedCatalog(): CatalogResult | null {
  if (!catalogCache) return null;
  if (Date.now() - catalogCache.at >= CATALOG_MEM_TTL_MS) return null;
  return catalogCache.value;
}

async function getCachedMarketplaceCatalog(): Promise<CatalogResult | null> {
  const fresh = freshCachedCatalog();
  if (fresh) return fresh;
  if (catalogInFlight) return catalogInFlight;
  catalogInFlight = marketplaceCatalog(false)
    .then((res) => {
      if (res) catalogCache = { value: res, at: Date.now() };
      return res;
    })
    .catch(() => null)
    .finally(() => {
      catalogInFlight = null;
    });
  return catalogInFlight;
}

export function invalidateBannerCache(keyOrPlatform?: string) {
  if (!keyOrPlatform) {
    bannerCache.clear();
    return;
  }
  const suffix = `|${keyOrPlatform}`;
  const overrideKey = keyOrPlatform.startsWith('override:') ? keyOrPlatform : `override:${keyOrPlatform}`;
  for (const key of bannerCache.keys()) {
    if (key.endsWith(suffix) || key === overrideKey) {
      bannerCache.delete(key);
    }
  }
}

export function primeBannerCache(card: string, keyOrPlatform: string, url: string | null) {
  if (!keyOrPlatform) return;
  const cacheKey = card ? `${card}|${keyOrPlatform}` : `override:${keyOrPlatform}`;
  bannerCache.set(cacheKey, url);
}

export async function loadUnifiedCore(
  card: string,
  device: DeviceKind,
  coreId: string,
): Promise<UnifiedCoreData> {
  const cachedCatalog = freshCachedCatalog();
  if (device === 'game_bub') {
    const [view, filesView, profile] = await Promise.all([
      gamebubInspectCard(card),
      gamebubCoreFiles(card, coreId).catch(() => null),
      systemCoreProfile(card, 'game_bub', coreId).catch(() => null),
    ]);
    const info = (view as GameBubCardView).cores.find(
      (x) => x.core.id.toLowerCase() === coreId.toLowerCase(),
    );
    if (!info) {
      throw new Error(`Core “${coreId}” was not found on this card.`);
    }
    const inferredPlatform = profile?.platform_ids?.[0] ?? '';
    const capabilities = profile?.capabilities ?? defaultCapabilitiesFor('game_bub');
    const catalogMatch =
      cachedCatalog?.catalog.cores.find((x) => x.id.toLowerCase() === info.core.id.toLowerCase()) ?? null;
    const overrideBanner = bannerCache.get(`override:game_bub:core:${info.core.id}`) ?? null;
    return buildGameBubModel(
      info,
      filesView,
      inferredPlatform,
      capabilities,
      overrideBanner,
      catalogMatch,
      profile?.targets ?? [],
      profile?.facts ?? [],
    );
  }

  const [detail, files] = await Promise.all([
    coreDetail(card, coreId),
    coreFiles(card, coreId),
  ]);

  const bannerPlatId = detail.platforms.find((p) => p.has_image)?.id ?? detail.platforms[0]?.id ?? '';
  const icon = iconCache.get(`${card}|${detail.id}`) ?? null;
  const banner = bannerPlatId ? (bannerCache.get(`${card}|${bannerPlatId}`) ?? null) : null;
  const catalogMatch =
    cachedCatalog?.catalog.cores.find((x) => x.id.toLowerCase() === detail.id.toLowerCase()) ?? null;

  return {
    device: 'analogue_pocket',
    capabilities: defaultCapabilitiesFor('analogue_pocket'),
    detail,
    files,
    banner,
    icon,
    isPocketBanner: !!banner,
    artworkTarget: {
      device: 'analogue_pocket',
      platformId: bannerPlatId,
      targetId: bannerPlatId,
    },
    catalogMatch,
    pinnedFolder: null,
    romExtensions: [],
    saveExtensions: [],
    unmatchedSaves: [],
    declaredSettings: [],
    hardwareTargets: [],
    extraFacts: [],
    license: catalogMatch?.license ?? '',
    missingBitstreams: [],
    savesEmptyHint: '',
  };
}

export async function enrichUnifiedCore(
  card: string,
  current: UnifiedCoreData,
  onPatch: (patch: Partial<UnifiedCoreData>) => void,
): Promise<void> {
  const tasks: Promise<void>[] = [];

  if (current.device === 'analogue_pocket') {
    const iconKey = `${card}|${current.detail.id}`;
    if (!iconCache.has(iconKey)) {
      tasks.push(
        readCoreIcon(card, current.detail.id)
          .catch(() => null)
          .then((icon) => {
            iconCache.set(iconKey, icon);
            if (icon !== null) onPatch({ icon });
          }),
      );
    }

    const platId = current.artworkTarget.platformId;
    if (platId) {
      const banKey = `${card}|${platId}`;
      if (!bannerCache.has(banKey)) {
        tasks.push(
          readPlatformImage(card, platId)
            .catch(() => null)
            .then((banner) => {
              bannerCache.set(banKey, banner);
              if (banner !== null) onPatch({ banner, isPocketBanner: true });
            }),
        );
      }
    }
  } else if (current.artworkTarget.overrideKey) {
    const overrideKey = current.artworkTarget.overrideKey;
    const banKey = `override:${overrideKey}`;
    if (!bannerCache.has(banKey)) {
      tasks.push(
        artworkReadOverride(overrideKey)
          .catch(() => null)
          .then((banner) => {
            bannerCache.set(banKey, banner);
            if (banner !== null) {
              onPatch({
                banner,
                isPocketBanner: false,
                artworkTarget: { ...current.artworkTarget, hasOverride: true },
              });
            }
          }),
      );
    }
  }

  if (!current.catalogMatch) {
    tasks.push(
      getCachedMarketplaceCatalog().then((cat) => {
        const match =
          cat?.catalog.cores.find((x) => x.id.toLowerCase() === current.detail.id.toLowerCase()) ?? null;
        if (match) {
          onPatch({
            catalogMatch: match,
            license: current.license || match.license || '',
          });
        }
      }),
    );
  }

  await Promise.all(tasks);
}

export async function refreshUnifiedFiles(
  card: string,
  device: DeviceKind,
  coreId: string,
  current: UnifiedCoreData,
): Promise<UnifiedCoreData> {
  if (device === 'game_bub') {
    const [view, filesView, profile] = await Promise.all([
      gamebubInspectCard(card),
      gamebubCoreFiles(card, coreId).catch(() => null),
      systemCoreProfile(card, 'game_bub', coreId).catch(() => null),
    ]);
    const info = view.cores.find((x) => x.core.id.toLowerCase() === coreId.toLowerCase());
    if (!info) return current;
    const inferredPlatform = profile?.platform_ids?.[0] ?? current.detail.platforms[0]?.id ?? '';
    return buildGameBubModel(
      info,
      filesView,
      inferredPlatform,
      current.capabilities,
      current.banner,
      current.catalogMatch,
      profile?.targets ?? current.hardwareTargets,
      profile?.facts ?? current.extraFacts,
    );
  }

  const nextFiles = await coreFiles(card, coreId);
  return { ...current, files: nextFiles };
}

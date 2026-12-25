import { invoke } from './backend';
import type { FavoritesCore, FavoritesEdit, FavoritesImport, FavoritesState, MeterPresetsView, PresetSet, PresetInstallPlan, PresetInstallReport, ManualClass, ManualInspect, ManualInspectArgs, MediaScope, MediaDeletePlan, MediaDeleteReport, MediaRenamePlan, MediaRenameReport, MediaExportReport, RemoveFilesPlan, RemoveFilesReport, MigrationPlan, MigrationReport, MarkerStatus, IndexState, CoverFilePlan, LameStatus, RefreshPlan, RefreshReport, InstallPlan, InstallReport, RollbackReport, UpdateCheck, Downloaded, BackupPlan, ChangePlanView, ChangeResult, ChangeRequest, HistoryContext, HistoryEntry, Thumbnail, ConnectionInfo, EjectResult, ReadbackStatus, CardBreakdown, CoreRef, LibraryListing, Prefs, PrefsView, CapacityCheck, CheckSummary, Comparison, Core, JournalSummary, LibraryScan, MediaScan, PackageManifest, PackagePlan, PackageReport, Plan, PlaylistPlan, Problem, RemovePlan, RemoveReport, ScreenshotEntry, Setting, SyncReport, TaudReport, ThemeInput, ThemeReport, AssetsInstallPlan, AssetsInstallReport, DiagView, HalcyonPreset, ApoImport, OmegaUpdate, CatalogResult, PopularityResult, CompareResponse, CompareSummary, ArtKind, MetersOnCard, SettingsFile, SettingsDeletePlan, SettingsDeleteReport, FeedbackInfo, FeedbackSent, FeedbackSend, GalleryItem, RepoDetails, CoreUpdates, MarketplaceDownload, PlatformNode, CoreDetail, CoreFiles, CoreSettings, ScreenshotView, AddPlan, AddReport, AddDestination , CoreSuggestions, DisabledCore, StatePlan, StateReport, BuildsConfig, BuildScheme, SchemeField, SchemeTry, BuildList, ResultsView, RunNote, LintReport, CheckResult, CardCheckRow, CarryCandidate, CarryPlan, CarryReport, TemplateSource, BuildSpec, TemplateInfo, BuildPlan, BuildResult, NextName, TemplateViewData, Fit, LayoutView } from './types';

export const inspectCard = (path: string) => invoke<Core[]>('inspect_card', { path });
export const planSync = (sources: string[], destination: string, embedCovers: boolean, artSidecarPal256: boolean) => invoke<Plan>('plan_sync', { sources, destination, embedCovers, artSidecarPal256 });
export const previewArtSidecar = (coverSource: string) => invoke<string>('preview_art_sidecar', { coverSource });
export const executeSync = (sources: string[], destination: string, confirmation: string, manifestPath: string, embedCovers: boolean, artSidecarPal256: boolean, jobId: string) => invoke<SyncReport>('execute_sync', { sources, destination, confirmation, manifestPath, embedCovers, artSidecarPal256, jobId });
export const compareMedia = (left: string, right: string) => invoke<Comparison>('compare_media', { left, right });
export const planCoreCopy = (source: string, destination: string) => invoke<Plan>('plan_core_copy', { source, destination });
export const executeCoreCopy = (source: string, destination: string, confirmation: string, manifestPath: string, jobId: string) => invoke<SyncReport>('execute_core_copy', { source, destination, confirmation, manifestPath, jobId });
export const executeCoreMove = (source: string, destination: string, confirmation: string, backupPath: string, manifestPath: string, jobId: string) => invoke<SyncReport>('execute_core_move', { source, destination, confirmation, deleteConfirmation: confirmation, backupPath, manifestPath, jobId });
export const scanMedia = (path: string, jobId: string) => invoke<MediaScan>('scan_media', { path, jobId });
export const exportPlaylist = (mediaRoot: string, playlistName: string, output: string) => invoke<void>('export_playlist', { mediaRoot, playlistName, output });
export const planPlaylistWrite = (path: string, file: string, tracks: string[]) => invoke<PlaylistPlan>('plan_playlist_write', { path, file, tracks });
export const executePlaylistWrite = (path: string, file: string, tracks: string[], confirmation: string) => invoke<void>('execute_playlist_write', { path, file, tracks, confirmation });
export const planPlaylistRename = (path: string, oldFile: string, newFile: string) => invoke<PlaylistPlan>('plan_playlist_rename', { path, oldFile, newFile });
export const executePlaylistRename = (path: string, oldFile: string, newFile: string, confirmation: string) => invoke<void>('execute_playlist_rename', { path, oldFile, newFile, confirmation });
export const planPlaylistImport = (path: string, source: string, destFile: string) => invoke<PlaylistPlan>('plan_playlist_import', { path, source, destFile });
export const executePlaylistImport = (path: string, source: string, destFile: string, confirmation: string) => invoke<void>('execute_playlist_import', { path, source, destFile, confirmation });
export const findProblems = (path: string) => invoke<Problem[]>('find_problems', { path });
export const readJournal = (path: string) => invoke<unknown>('read_journal', { path });
export const listJournals = (dir: string) => invoke<JournalSummary[]>('list_journals', { dir });
export const getReportsDir = () => invoke<string | null>('get_reports_dir');
export const setReportsDir = (path: string) => invoke<void>('set_reports_dir', { path });
export const getRecentCards = () => invoke<string[]>('get_recent_cards');
export const recordRecentCard = (path: string) => invoke<void>('record_recent_card', { path });
export const listMountedCards = () => invoke<string[]>('list_mounted_cards');
export const getManualPlayers = () => invoke<string[]>('get_manual_players');
export const setManualPlayer = (coreId: string, enabled: boolean) => invoke<void>('set_manual_player', { coreId, enabled });
export const scanLibrary = (path: string, jobId: string) => invoke<LibraryScan>('scan_library', { path, jobId });
export const checkStorageCapacity = (path: string, bytesNeeded: number) => invoke<CapacityCheck>('check_storage_capacity', { path, bytesNeeded });
export const planBackup = (source: string, destination: string) => invoke<BackupPlan>('plan_backup', { source, destination });
export const inspectPackage = (path: string) => invoke<PackageManifest>('inspect_package', { path });
export const planPackageInstall = (path: string, card: string) => invoke<PackagePlan>('plan_package_install', { path, card });
export const executePackageInstall = (path: string, card: string, confirmation: string) => invoke<PackageReport>('execute_package_install', { path, card, confirmation });
export const planRemoveCore = (card: string, coreId: string, keepMedia = true) => invoke<RemovePlan>('plan_remove_core', { card, coreId, keepMedia });
export const executeRemoveCore = (card: string, coreId: string, confirmation: string, keepMedia = true) => invoke<RemoveReport>('execute_remove_core', { card, coreId, keepMedia, confirmation });
export const listScreenshots = (card: string) => invoke<ScreenshotEntry[]>('list_screenshots', { card });
export const readCoreIcon = (card: string, coreId: string) => invoke<string | null>('read_core_icon', { card, coreId });
export const readPlatformImage = (card: string, platform: string) => invoke<string | null>('read_platform_image', { card, platform });
export { cancelJob, newJobId, onProgress, errorMessage, explainError } from './backend';
export const listLibrarySaved = (path: string) => invoke<{ listing: LibraryListing; saved_at: number } | null>('list_library_saved', { path });
export const listLibrary = (path: string, jobId: string, includeConvertible = false) => invoke<LibraryListing>('list_library', { path, jobId, includeConvertible });
export const planChanges = (request: ChangeRequest, destination: string, jobId?: string) => invoke<ChangePlanView>('plan_changes', { request, destination, jobId });
export const executeChanges = (request: ChangeRequest, destination: string, confirmation: string, backup: string | null, context: HistoryContext | null, jobId: string) => invoke<ChangeResult>('execute_changes', { request, destination, confirmation, backup, context, jobId });
export const listHistory = () => invoke<HistoryEntry[]>('list_history');
export const pruneHistory = () => invoke<number>('prune_history');
export const clearHistory = () => invoke<number>('clear_history');
export const detectConnection = (path: string) => invoke<ConnectionInfo>('detect_connection', { path });
export const cardBreakdown = (card: string, cores: CoreRef[], jobId: string) => invoke<CardBreakdown>('card_breakdown', { card, cores, jobId });
export const ledgerForget = (mediaRoot: string) => invoke<boolean>('ledger_forget', { mediaRoot });
export const ejectCard = (path: string) => invoke<EjectResult>('eject_card', { path });
export const readbackStatus = () => invoke<ReadbackStatus>('readback_status');
export const getPrefs = () => invoke<PrefsView>('get_prefs');
export const skipTracks = (mediaRoot: string) => invoke<import('./types').SkipTrack[]>('skip_tracks', { mediaRoot });
export const skipDetail = (mediaRoot: string, rel: string) => invoke<import('./types').SkipDetail>('skip_detail', { mediaRoot, rel });
export const skipSetEdit = (card: string, mediaRoot: string, rel: string, edit: import('./types').SkipEdit | null) => invoke<void>('skip_set_edit', { card, mediaRoot, rel, edit });
export const updateCheck = (card: string | null) => invoke<UpdateCheck | null>('update_check', { card });
export const updateDownload = (tag: string, names: string[]) => invoke<Downloaded[]>('update_download', { tag, names });
export const planCoreUpdate = (zip: string, card: string, allowDowngrade: boolean) => invoke<InstallPlan>('plan_core_update', { zip, card, allowDowngrade });
export const executeCoreUpdate = (zip: string, card: string, allowDowngrade: boolean, confirmation: string) => invoke<InstallReport>('execute_core_update', { zip, card, allowDowngrade, confirmation });
export const rollbackCoreUpdate = (card: string, backupDir: string) => invoke<RollbackReport>('rollback_core_update', { card, backupDir });
export const libraryHealth = (mediaRoot: string) => invoke<IndexState>('library_health', { mediaRoot });
export const planCoverFiles = (mediaRoot: string) => invoke<CoverFilePlan>('plan_cover_files', { mediaRoot });
export const executeCoverFiles = (mediaRoot: string, confirmation: string) => invoke<number>('execute_cover_files', { mediaRoot, confirmation });
export const planLibraryRefresh = (mediaRoot: string) => invoke<RefreshPlan>('plan_library_refresh', { mediaRoot });
export const executeLibraryRefresh = (mediaRoot: string, confirmation: string) => invoke<RefreshReport>('execute_library_refresh', { mediaRoot, confirmation });
export const rollbackLibraryRefresh = (mediaRoot: string, backupDir: string) => invoke<void>('rollback_library_refresh', { mediaRoot, backupDir });
export const cardMarkerStatus = (path: string) => invoke<MarkerStatus>('card_marker_status', { path });
export const setCardMarker = (setting: 'on' | 'off', path: string | null) => invoke<MarkerStatus>('set_card_marker', { setting, path });
export const removeCardMarker = (path: string) => invoke<MarkerStatus>('remove_card_marker', { path });
export const setPrefs = (prefs: Prefs) => invoke<PrefsView>('set_prefs', { prefs });
export const albumThumbnails = (path: string, ids: string[]) => invoke<Thumbnail[]>('album_thumbnails', { path, ids });
export const imageThumbnail = (path: string, longSide: number) => invoke<string>('image_thumbnail', { path, longSide });
export const appearanceCheck = (theme: ThemeInput) => invoke<ThemeReport>('appearance_check', { theme });
export const appearanceOpen = (path: string) => invoke<ThemeInput[]>('appearance_open', { path });
export const appearanceExport = (themes: ThemeInput[], path: string, keepFrom: string | null = null) => invoke<number>('appearance_export', { themes, path, keepFrom });
export const appearancePlanInstall = (themes: ThemeInput[], mediaRoot: string) => invoke<AssetsInstallPlan>('appearance_plan_install', { themes, mediaRoot });
export const appearanceInstall = (themes: ThemeInput[], mediaRoot: string, confirmation: string, backup: string | null) => invoke<AssetsInstallReport>('appearance_install', { themes, mediaRoot, confirmation, backup });
export const planSettingsMigration = (card: string, fromCore: string, toCore: string) => invoke<MigrationPlan>('plan_settings_migration', { card, fromCore, toCore });
export const executeSettingsMigration = (card: string, fromCore: string, toCore: string, confirmation: string) => invoke<MigrationReport>('execute_settings_migration', { card, fromCore, toCore, confirmation });
export const rollbackSettingsMigration = (card: string, report: MigrationReport) => invoke<void>('rollback_settings_migration', { card, report });

export const halcyonOpen = (path: string) => invoke<HalcyonPreset[]>('halcyon_open', { path });
export const halcyonImportApo = (name: string, text: string) => invoke<ApoImport>('halcyon_import_apo', { name, text });
export const halcyonCurve = (preset: HalcyonPreset) => invoke<[number, number][] | null>('halcyon_curve', { preset });
export const halcyonValidate = (presets: HalcyonPreset[]) => invoke<number>('halcyon_validate', { presets });
export const halcyonExport = (presets: HalcyonPreset[], path: string, keepFrom: string | null = null) => invoke<number>('halcyon_export', { presets, path, keepFrom });
export const halcyonPlanInstall = (presets: HalcyonPreset[], mediaRoot: string) => invoke<AssetsInstallPlan>('halcyon_plan_install', { presets, mediaRoot });
export const halcyonInstall = (presets: HalcyonPreset[], mediaRoot: string, confirmation: string, backup: string | null) => invoke<AssetsInstallReport>('halcyon_install', { presets, mediaRoot, confirmation, backup });
export const meterPresetsRead = (registryJson: string, mediaRoot: string) => invoke<MeterPresetsView[]>('meter_presets_read', { registryJson, mediaRoot });
export const meterPresetsPlan = (registryJson: string, mediaRoot: string, sets: PresetSet[]) => invoke<PresetInstallPlan>('meter_presets_plan', { registryJson, mediaRoot, sets });
export const meterPresetsInstall = (registryJson: string, mediaRoot: string, sets: PresetSet[], confirmation: string, backup: string | null) => invoke<PresetInstallReport>('meter_presets_install', { registryJson, mediaRoot, sets, confirmation, backup });
/** `notice`: for the message at start-up, which never offers Stable to an Experimental or Dev build. */
export const omegaUpdateCheck = (notice = false) => invoke<OmegaUpdate | null>('omega_update_check', { notice });
export const omegaUpdateInstall = (notice = false) => invoke<void>('omega_update_install', { notice });
export const omegaBuildInfo = () => invoke<import('./types').OmegaBuildInfo>('omega_build_info');
export const omegaChangelog = () => invoke<import('./types').OmegaChangelog>('omega_changelog');

export const lameStatus = () => invoke<LameStatus>('lame_status');
export const checkLame = (path: string) => invoke<string>('check_lame', { path });
export const installLame = (method: string) => invoke<LameStatus>('install_lame', { method });

export const marketplaceCatalog = (force = false) => invoke<CatalogResult>('marketplace_catalog', { force });
export const marketplacePopularity = (force = false) => invoke<PopularityResult>('marketplace_popularity', { force });
export const cardDetectDevice = (card: string) => invoke<import('./types').CardDeviceInfo>('card_detect_device', { card });
export const gamebubInspectCard = (card: string) => invoke<import('./types').GameBubCardView>('gamebub_inspect_card', { card });
export const gamebubDownloadCore = (coreId: string) => invoke<import('./types').GameBubDownloaded>('gamebub_download_core', { coreId });
export const gamebubPlanInstall = (card: string, zipPath: string, onlyCore: string | null = null, expectedSha256: string | null = null) => invoke<import('./types').GameBubInstallPlan>('gamebub_plan_install', { card, zipPath, onlyCore, expectedSha256 });
export const gamebubExecuteInstall = (card: string, zipPath: string, onlyCore: string | null, expectedSha256: string | null, confirmation: string) => invoke<import('./types').GameBubInstallReport>('gamebub_execute_install', { card, zipPath, onlyCore, expectedSha256, confirmation });
export const gamebubPlanRemove = (card: string, coreId: string) => invoke<import('./types').GameBubRemovePlan>('gamebub_plan_remove', { card, coreId });
export const gamebubExecuteRemove = (card: string, coreId: string, confirmation: string) => invoke<import('./types').GameBubRemoveReport>('gamebub_execute_remove', { card, coreId, confirmation });
export const gbPalettesList = (card: string) => invoke<string[]>('gb_palettes_list', { card });
export const gbPalettesPlanInstall = (card: string, items: import('./types').PaletteItem[]) => invoke<import('./types').PaletteInstallPlan>('gb_palettes_plan_install', { card, items });
export const gbPalettesExecuteInstall = (card: string, items: import('./types').PaletteItem[], confirmation: string) => invoke<import('./types').PaletteInstallReport>('gb_palettes_execute_install', { card, items, confirmation });
export const gbPalettesPlanRemove = (card: string, relPath: string) => invoke<import('./types').PaletteRemovePlan>('gb_palettes_plan_remove', { card, relPath });
export const gbPalettesExecuteRemove = (card: string, relPath: string, confirmation: string) => invoke<import('./types').PaletteRemoveReport>('gb_palettes_execute_remove', { card, relPath, confirmation });
export const systemsList = () => invoke<import('./types').SystemProfile[]>('systems_list');
export const firmwareStatus = (card: string | null, device: import('./types').DeviceKind) => invoke<import('./types').FirmwareCardStatus>('firmware_status', { card, device });
export const firmwareLatest = (device: import('./types').DeviceKind, force = false) => invoke<import('./types').FirmwareRelease>('firmware_latest', { device, force });
export const firmwareDownload = (device: import('./types').DeviceKind, release: import('./types').FirmwareRelease) => invoke<import('./types').FirmwareDownload>('firmware_download', { device, release });
export const firmwarePlanInstall = (targetRoot: string, device: import('./types').DeviceKind, downloadedPath: string, fileName: string, expectedMd5: string | null = null) => invoke<import('./types').FirmwareInstallPlan>('firmware_plan_install', { targetRoot, device, downloadedPath, fileName, expectedMd5 });
export const firmwareExecuteInstall = (targetRoot: string, device: import('./types').DeviceKind, downloadedPath: string, fileName: string, expectedMd5: string | null, confirmation: string) => invoke<import('./types').FirmwareInstallReport>('firmware_execute_install', { targetRoot, device, downloadedPath, fileName, expectedMd5, confirmation });
export const firmwareSaveCopy = (downloadedPath: string, destPath: string) => invoke<string>('firmware_save_copy', { downloadedPath, destPath });
export const platformsCatalog = () => invoke<import('./types').PlatformSpec[]>('platforms_catalog');
export const systemListCores = (card: string, device: import('./types').DeviceKind) => invoke<import('./types').CoreSummary[]>('system_list_cores', { card, device });
export const systemCoreProfile = (card: string, device: import('./types').DeviceKind, coreId: string) => invoke<import('./types').CoreProfile>('system_core_profile', { card, device, coreId });
export const marketplaceCompareCores = (coreIds: string[], force = false) => invoke<CompareResponse>('marketplace_compare_cores', { coreIds, force });
export const marketplaceCompareSummarize = (coreIds: string[]) => invoke<CompareSummary>('marketplace_compare_summarize', { coreIds });
export const marketplaceArt = (coreId: string, kind: ArtKind) => invoke<string | null>('marketplace_art', { coreId, kind });
export const marketplaceRepoDetails = (coreId: string, force = false) => invoke<RepoDetails>('marketplace_repo_details', { coreId, force });
/** Whether feedback can be sent from this build, and the few facts a sender may add (version, system). */
/** The meters on the card: which list each Tau core's Pocket uses and the meters in it (reads only). */
export const metersOnCard = (card: string) => invoke<MetersOnCard>('meters_on_card', { card });
export const meterPackageInspect = (path: string) => invoke<import('./types').MeterPackageSummary>('meter_package_inspect', { path });
export const meterBinPlanEdit = (card: string, rows: import('./types').MeterRowEdit[]) => invoke<import('./types').MeterBinPlan>('meter_bin_plan_edit', { card, rows });
export const meterBinExecuteEdit = (card: string, rows: import('./types').MeterRowEdit[], confirmation: string) => invoke<import('./types').MeterBinReport>('meter_bin_execute_edit', { card, rows, confirmation });
export const meterBinPlanInstall = (card: string, packagePath: string, allowSourceChange = false, overwritePresets = false) => invoke<import('./types').MeterBinPlan>('meter_bin_plan_install', { card, packagePath, allowSourceChange, overwritePresets });
export const meterBinExecuteInstall = (card: string, packagePath: string, allowSourceChange: boolean, overwritePresets: boolean, confirmation: string) => invoke<import('./types').MeterBinReport>('meter_bin_execute_install', { card, packagePath, allowSourceChange, overwritePresets, confirmation });
export const meterBinPlanReset = (card: string) => invoke<import('./types').MeterBinPlan>('meter_bin_plan_reset', { card });
export const meterBinExecuteReset = (card: string, confirmation: string) => invoke<import('./types').MeterBinReport>('meter_bin_execute_reset', { card, confirmation });
/** The Tau cores' per-meter settings files on the card and what the Pocket will do with each (reads only). */
export const meterSettingsScan = (card: string) => invoke<SettingsFile[]>('meter_settings_scan', { card });
export const meterSettingsPlanDelete = (card: string, relPath: string) => invoke<SettingsDeletePlan>('meter_settings_plan_delete', { card, relPath });
export const meterSettingsDelete = (card: string, relPath: string, confirmation: string) => invoke<SettingsDeleteReport>('meter_settings_delete', { card, relPath, confirmation });
export const feedbackInfo = () => invoke<FeedbackInfo>('feedback_info');
export const feedbackSend = (message: FeedbackSend) => invoke<FeedbackSent>('feedback_send', { message });
export const feedbackOpenIssue = (number: number) => invoke<void>('feedback_open_issue', { number });
export const marketplaceGallery = (coreId: string, force = false) => invoke<GalleryItem[]>('marketplace_gallery', { coreId, force });
export const marketplaceOpenRepo = (coreId: string) => invoke<void>('marketplace_open_repo', { coreId });
export const marketplaceCoreUpdates = (card: string, force = false) => invoke<CoreUpdates>('marketplace_core_updates', { card, force });
export const marketplaceDownload = (coreId: string, version: string | null = null) => invoke<MarketplaceDownload>('marketplace_download', { coreId, version });

export const coresTree = (card: string) => invoke<PlatformNode[]>('cores_tree', { card });
export const coreDetail = (card: string, coreId: string) => invoke<CoreDetail>('core_detail', { card, coreId });
export const coreFiles = (card: string, coreId: string) => invoke<CoreFiles>('core_files', { card, coreId });
export const coreSettings = (card: string, coreId: string) => invoke<CoreSettings>('core_settings', { card, coreId });
export const coreScreenshots = (card: string, coreId: string) => invoke<ScreenshotView>('core_screenshots', { card, coreId });
export const screenshotThumbnail = (card: string, file: string, longSide = 240) => invoke<string>('screenshot_thumbnail', { card, file, longSide });
export const planCoreAdd = (card: string, coreId: string, platform: string, destination: AddDestination, sources: string[], replace: boolean) => invoke<AddPlan>('plan_core_add', { card, coreId, platform, destination, sources, replace });
export const planCoreRemove = (card: string, coreId: string, files: string[]) => invoke<RemoveFilesPlan>('plan_core_remove', { card, coreId, files });
export const executeCoreRemove = (card: string, coreId: string, files: string[], confirmation: string) => invoke<RemoveFilesReport>('execute_core_remove', { card, coreId, files, confirmation });
export const exportCoreMedia = (card: string, coreId: string, scope: MediaScope, files: string[], destDir: string) => invoke<MediaExportReport>('export_core_media', { card, coreId, scope, files, destDir });
export const saveCopiesList = (coreId: string) => invoke<import('./types').SaveCopy[]>('save_copies_list', { coreId });
export const saveCopiesBackUp = (card: string, coreId: string) => invoke<import('./types').SaveBackUpReport>('save_copies_back_up', { card, coreId });
export const saveCopiesPlanRestore = (card: string, coreId: string, copyId: string) => invoke<import('./types').SaveRestorePlan>('save_copies_plan_restore', { card, coreId, copyId });
export const saveCopiesRestore = (card: string, coreId: string, copyId: string, files: string[], confirmation: string) => invoke<import('./types').SaveRestoreReport>('save_copies_restore', { card, coreId, copyId, files, confirmation });
export const planDeleteCoreMedia = (card: string, coreId: string, scope: MediaScope, files: string[]) => invoke<MediaDeletePlan>('plan_delete_core_media', { card, coreId, scope, files });
export const executeDeleteCoreMedia = (card: string, coreId: string, scope: MediaScope, files: string[], confirmation: string) => invoke<MediaDeleteReport>('execute_delete_core_media', { card, coreId, scope, files, confirmation });
export const planRenameCoreMedia = (card: string, coreId: string, scope: MediaScope, relPath: string, newName: string) => invoke<MediaRenamePlan>('plan_rename_core_media', { card, coreId, scope, relPath, newName });
export const executeRenameCoreMedia = (card: string, coreId: string, scope: MediaScope, relPath: string, newName: string, confirmation: string) => invoke<MediaRenameReport>('execute_rename_core_media', { card, coreId, scope, relPath, newName, confirmation });
export const manualClassify = (input: string) => invoke<ManualClass>('manual_classify', { input });
export const manualInspect = (args: ManualInspectArgs) => invoke<ManualInspect>('manual_inspect', { args });
export const manualRegister = (args: { core_id: string; kind: string; owner: string; repo: string; tag: string; asset: string; sha256: string; card: string }) => invoke<void>('manual_register', { args });
export const executeCoreAdd = (card: string, coreId: string, platform: string, destination: AddDestination, sources: string[], replace: boolean, confirmation: string) => invoke<AddReport>('execute_core_add', { card, coreId, platform, destination, sources, replace, confirmation });

export const coreSuggestions = (card: string) => invoke<CoreSuggestions>('core_suggestions', { card });
export const disabledCores = (card: string) => invoke<DisabledCore[]>('disabled_cores', { card });
export const planCoreState = (card: string, ids: string[], enable: boolean) => invoke<StatePlan>('plan_core_state', { card, ids, enable });
export const executeCoreState = (card: string, ids: string[], enable: boolean, confirmation: string, reasons: [string, string[]][]) => invoke<StateReport>('execute_core_state', { card, ids, enable, confirmation, reasons });
export const coreKeep = (card: string, ids: string[], keep: boolean) => invoke<void>('core_keep', { card, ids, keep });

export const artworkListPacks = (force = false) => invoke<import('./types').ArtworkPacksState>('artwork_list_packs', { force });
export const artworkSetEnabledPacks = (enabledIds: string[]) => invoke<string[]>('artwork_set_enabled_packs', { enabledIds });
export const artworkDownloadPack = (packId: string, force = false) => invoke<import('./types').ImagePackEntry>('artwork_download_pack', { packId, force });
export const artworkPackSamples = (packId: string, limit = 500, card: string | null = null) => invoke<import('./types').ArtworkSample[]>('artwork_pack_samples', { packId, limit, card });
export const artworkAlternatives = (
  platformId: string,
  options?: { packIds?: string[] | null; includeAll?: boolean },
) => invoke<import('./types').ArtworkAlternative[]>('artwork_alternatives', {
  platformId,
  packIds: options?.packIds ?? null,
  includeAll: options?.includeAll ?? true,
});
export const artworkPreviewLocal = (sourcePath: string, slot: import('./types').ArtworkSlot, fit: Fit, pocketMonochrome: boolean) => invoke<string>('artwork_preview_local', { sourcePath, slot, fit, pocketMonochrome });
export const artworkPlanApply = (args: {
  card: string;
  slot: import('./types').ArtworkSlot;
  targetId: string;
  packId?: string | null;
  packPlatformId?: string | null;
  sourcePath?: string | null;
  fit?: Fit | null;
}) => invoke<import('./types').ArtworkApplyPlan>('artwork_plan_apply', {
  card: args.card,
  slot: args.slot,
  targetId: args.targetId,
  packId: args.packId ?? null,
  packPlatformId: args.packPlatformId ?? null,
  sourcePath: args.sourcePath ?? null,
  fit: args.fit ?? null,
});
export const artworkExecuteApply = (args: {
  card: string;
  slot: import('./types').ArtworkSlot;
  targetId: string;
  packId?: string | null;
  packPlatformId?: string | null;
  sourcePath?: string | null;
  fit?: Fit | null;
  confirmation: string;
}) => invoke<import('./types').ArtworkApplyReport>('artwork_execute_apply', {
  card: args.card,
  slot: args.slot,
  targetId: args.targetId,
  packId: args.packId ?? null,
  packPlatformId: args.packPlatformId ?? null,
  sourcePath: args.sourcePath ?? null,
  fit: args.fit ?? null,
  confirmation: args.confirmation,
});
export const artworkPlanPackApply = (card: string, packId: string, onlyPlatforms: string[] | null = null) => invoke<import('./types').PackApplyPlan>('artwork_plan_pack_apply', { card, packId, onlyPlatforms });
export const artworkExecutePackApply = (card: string, packId: string, confirmation: string, onlyPlatforms: string[] | null = null) => invoke<import('./types').PackApplyReport>('artwork_execute_pack_apply', { card, packId, confirmation, onlyPlatforms });
export const artworkReadOverride = (overrideKey: string) => invoke<string | null>('artwork_read_override', { overrideKey });
export const artworkSetOverride = (args: {
  overrideKey: string;
  packId?: string | null;
  platformId?: string | null;
  sourcePath?: string | null;
}) => invoke<string>('artwork_set_override', {
  overrideKey: args.overrideKey,
  packId: args.packId ?? null,
  platformId: args.platformId ?? null,
  sourcePath: args.sourcePath ?? null,
});
export const artworkClearOverride = (overrideKey: string) => invoke<boolean>('artwork_clear_override', { overrideKey });
export const artworkReadOriginal = (slot: import('./types').ArtworkSlot, targetId: string) => invoke<string | null>('artwork_read_original', { slot, targetId });
export const artworkRestoreOriginal = (card: string, slot: import('./types').ArtworkSlot, targetId: string) => invoke<string>('artwork_restore_original', { card, slot, targetId });

export const gamebubCoreFiles = (card: string, coreId: string) => invoke<import('./types').GameBubCoreFilesView>('gamebub_core_files', { card, coreId });
export const gamebubSetRomFolder = (card: string, coreId: string, folder: string | null) => invoke<string | null>('gamebub_set_rom_folder', { card, coreId, folder });
export const gamebubPlanAddFiles = (card: string, coreId: string, destFolder: string, sources: string[], replace: boolean) => invoke<import('./types').GameBubAddPlan>('gamebub_plan_add_files', { card, coreId, destFolder, sources, replace });
export const gamebubExecuteAddFiles = (card: string, coreId: string, destFolder: string, sources: string[], replace: boolean, confirmation: string) => invoke<import('./types').GameBubAddReport>('gamebub_execute_add_files', { card, coreId, destFolder, sources, replace, confirmation });
export const gamebubPlanDeleteFiles = (card: string, coreId: string, relPaths: string[]) => invoke<import('./types').GameBubDeletePlan>('gamebub_plan_delete_files', { card, coreId, relPaths });
export const gamebubExecuteDeleteFiles = (card: string, coreId: string, relPaths: string[], confirmation: string) => invoke<import('./types').GameBubDeleteReport>('gamebub_execute_delete_files', { card, coreId, relPaths, confirmation });

export const gameArtResolveBatch = (
  platformId: string,
  romNames: string[],
  kind: import('./types').GameArtKind = 'boxart',
  force = false,
) => invoke<import('./types').GameArtResult[]>('game_art_resolve_batch', { platformId, romNames, kind, force });

export const gameArtSearch = (
  platformId: string,
  query: string,
  kind: import('./types').GameArtKind = 'boxart',
  limit = 18,
) => invoke<import('./types').GameArtCandidate[]>('game_art_search', { platformId, query, kind, limit });

export const gameArtPreviewLocal = (sourcePath: string) =>
  invoke<string>('game_art_preview_local', { sourcePath });

export const gameArtEnhanceConfigGet = () =>
  invoke<import('./types').CoverEnhanceConfig>('game_art_enhance_config_get');

export const gameArtEnhanceConfigSet = (config: import('./types').CoverEnhanceConfig) =>
  invoke<import('./types').CoverEnhanceConfig>('game_art_enhance_config_set', { config });

export const gameArtPreviewEnhanced = (args: {
  platformId: string;
  romName: string;
  libretroSystem?: string | null;
  libretroKind?: import('./types').GameArtKind | null;
  libretroName?: string | null;
  sourcePath?: string | null;
  sourceUrl?: string | null;
  useCurrent?: boolean | null;
  autoFrame: boolean;
  autoOptimize: boolean;
  cropRect?: [number, number, number, number] | null;
}) => invoke<import('./types').GameArtEnhancePreview>('game_art_preview_enhanced', {
  platformId: args.platformId,
  romName: args.romName,
  libretroSystem: args.libretroSystem ?? null,
  libretroKind: args.libretroKind ?? null,
  libretroName: args.libretroName ?? null,
  sourcePath: args.sourcePath ?? null,
  sourceUrl: args.sourceUrl ?? null,
  useCurrent: args.useCurrent ?? null,
  autoFrame: args.autoFrame,
  autoOptimize: args.autoOptimize,
  cropRect: args.cropRect ?? null,
});

export const gameArtSetOverride = (args: {
  platformId: string;
  romName: string;
  libretroSystem?: string | null;
  libretroKind?: import('./types').GameArtKind | null;
  libretroName?: string | null;
  sourcePath?: string | null;
  sourceUrl?: string | null;
  useCurrent?: boolean | null;
  autoFrame?: boolean | null;
  autoOptimize?: boolean | null;
  cropRect?: [number, number, number, number] | null;
  saveNextToRom?: boolean | null;
}) => invoke<import('./types').GameArtResult>('game_art_set_override', {
  platformId: args.platformId,
  romName: args.romName,
  libretroSystem: args.libretroSystem ?? null,
  libretroKind: args.libretroKind ?? null,
  libretroName: args.libretroName ?? null,
  sourcePath: args.sourcePath ?? null,
  sourceUrl: args.sourceUrl ?? null,
  useCurrent: args.useCurrent ?? null,
  autoFrame: args.autoFrame ?? null,
  autoOptimize: args.autoOptimize ?? null,
  cropRect: args.cropRect ?? null,
  saveNextToRom: args.saveNextToRom ?? null,
});

export const gameArtClearOverride = (platformId: string, romName: string) =>
  invoke<boolean>('game_art_clear_override', { platformId, romName });

export const gameMetaResolveBatch = (platformId: string, romNames: string[]) =>
  invoke<import('./types').GameMeta[]>('game_meta_resolve_batch', { platformId, romNames });

export const gameDetailsRead = (platformId: string, romName: string) =>
  invoke<import('./types').GameDetailsView>('game_details_read', { platformId, romName });

export const hostKvGet = (namespace: string, key: string) =>
  invoke<string | null>('host_kv_get', { namespace, key });
export const hostKvSet = (namespace: string, key: string, valueJson: string) =>
  invoke<void>('host_kv_set', { namespace, key, valueJson });
export const hostKvList = (namespace: string) =>
  invoke<Record<string, string>>('host_kv_list', { namespace });
export const hostKvImportBatch = (namespace: string, entries: Record<string, string>) =>
  invoke<number>('host_kv_import_batch', { namespace, entries });
export const hostSecretHas = (account: string) =>
  invoke<boolean>('host_secret_has', { account });
export const hostSecretSet = (account: string, secret: string) =>
  invoke<void>('host_secret_set', { account, secret });
export const hostSecretDelete = (account: string) =>
  invoke<void>('host_secret_delete', { account });
export const activityList = (limit = 100, problemsOnly = false) =>
  invoke<import('./generated').ActivityRecord[]>('activity_list', { limit, problemsOnly });
export const activityRecord = (record: import('./generated').ActivityRecord) =>
  invoke<void>('activity_record', { record });
export const corePluginsList = () =>
  invoke<import('./generated').PluginManifest[]>('core_plugins_list');
export const pluginLibraryRefresh = (pluginId: string, card: string | null, conversions: import('./generated').ConversionSettings, providers: string[]) =>
  invoke<import('./generated').LibraryView>('plugin_library_refresh', { pluginId, card, conversions, providers });
export const pluginGameCovers = (pluginId: string, card: string | null, gameIds: string[]) =>
  invoke<import('./generated').GameCover[]>('plugin_game_covers', { pluginId, card, gameIds });
export const pluginMetadataLookup = (pluginId: string, providerId: string) =>
  invoke<import('./generated').LookupReport>('plugin_metadata_lookup', { pluginId, providerId });
export const pluginSetPreferred = (pluginId: string, gameId: string, sha256: string | null) =>
  invoke<void>('plugin_set_preferred', { pluginId, gameId, sha256 });
/** The controls the plugin itself has for a game of this title, or null. */
export const pluginKnownControls = (pluginId: string, title: string) => invoke<string | null>('plugin_known_controls', { pluginId, title });
export const pluginSetControls = (pluginId: string, gameId: string, controlsJson: string | null) =>
  invoke<void>('plugin_set_controls', { pluginId, gameId, controlsJson });
export const pluginPublishPlan = (pluginId: string, card: string, options: import('./generated').PublishOptions) =>
  invoke<import('./generated').PublishPlan>('plugin_publish_plan', { pluginId, card, options });
export const pluginPublishExecute = (pluginId: string, card: string, options: import('./generated').PublishOptions, confirmation: string) =>
  invoke<import('./generated').PublishReport>('plugin_publish_execute', { pluginId, card, options, confirmation });
export const pluginCardOnlyGames = (pluginId: string, card: string) =>
  invoke<import('./generated').CardOnlyGame[]>('plugin_card_only_games', { pluginId, card });
export const pluginPullFromCardPlan = (
  pluginId: string,
  card: string,
  sourceId: string,
  releaseSha256s: string[],
) =>
  invoke<import('./generated').PullFromCardPlan>('plugin_pull_from_card_plan', {
    pluginId,
    card,
    sourceId,
    releaseSha256s,
  });
export const pluginPullFromCardExecute = (
  pluginId: string,
  card: string,
  sourceId: string,
  releaseSha256s: string[],
  confirmation: string,
) =>
  invoke<import('./generated').PullFromCardReport>('plugin_pull_from_card_execute', {
    pluginId,
    card,
    sourceId,
    releaseSha256s,
    confirmation,
  });
export const librarySourcesList = () =>
  invoke<import('./generated').LibrarySourceConfig[]>('library_sources_list');
export const librarySourcesUpsert = (source: import('./generated').LibrarySourceConfig) =>
  invoke<void>('library_sources_upsert', { source });
export const librarySourcesDelete = (id: string) =>
  invoke<void>('library_sources_delete', { id });

export type VaultIdentifyResult = {
  identity: import('./generated').ContentIdentity;
  dat_match: import('./generated').DatMatch | null;
};

export type VaultScanOptions = {
  /** Take the fingerprints that are missing. */
  fingerprints?: boolean;
  /** Read every file again, also those that look unchanged. */
  fresh?: boolean;
  /** The user has said that a much shorter list is right. */
  acceptFewer?: boolean;
};
export const vaultScanSource = (sourceId: string, options: VaultScanOptions = {}, scanId?: string) =>
  invoke<{ items: import('./generated').VaultItemRecord[]; moved: import('./generated').MovedFile[] }>('vault_scan_source', {
    sourceId,
    computeHashes: !!options.fingerprints,
    scanId: scanId ?? null,
    fresh: !!options.fresh,
    acceptFewer: !!options.acceptFewer,
  });
export const vaultScanPause = (scanId: string) =>
  invoke<boolean>('vault_scan_pause', { scanId });
export const vaultScanResume = (scanId: string) =>
  invoke<boolean>('vault_scan_resume', { scanId });
export const vaultScanCancel = (scanId: string) =>
  invoke<boolean>('vault_scan_cancel', { scanId });
export const vaultListItems = (platformId: string | null = null, query: string | null = null) =>
  invoke<import('./generated').VaultItemRecord[]>('vault_list_items', { platformId, query });
export const vaultIdentifyFile = (path: string, platformId: string | null = null, datPath: string | null = null) =>
  invoke<VaultIdentifyResult>('vault_identify_file', { path, platformId, datPath });
export const vaultPreviewPatch = (
  baseRomPath: string,
  patchPath: string,
  headerMode: import('./generated').HeaderMode | null = null,
) =>
  invoke<import('./generated').PatchPreview>('vault_preview_patch', {
    baseRomPath,
    patchPath,
    headerMode,
  });
export const vaultApplyPatch = (args: {
  baseRomPath: string;
  patchPath: string;
  outputDir?: string | null;
  outputName?: string | null;
  sourceId?: string | null;
  parentRelPath?: string | null;
  modLabel?: string | null;
  patchVersion?: string | null;
  modAuthor?: string | null;
  headerMode?: import('./generated').HeaderMode | null;
}) => invoke<import('./generated').DerivationRecipe>('vault_apply_patch', {
  baseRomPath: args.baseRomPath,
  patchPath: args.patchPath,
  outputDir: args.outputDir ?? null,
  outputName: args.outputName ?? null,
  sourceId: args.sourceId ?? null,
  parentRelPath: args.parentRelPath ?? null,
  modLabel: args.modLabel ?? null,
  patchVersion: args.patchVersion ?? null,
  modAuthor: args.modAuthor ?? null,
  headerMode: args.headerMode ?? null,
});
export const vaultPreviewPatchChain = (
  baseRomPath: string,
  patchPaths: string[],
  headerModes: import('./generated').HeaderMode[] | null = null,
) =>
  invoke<import('./generated').PatchChainPreview>('vault_preview_patch_chain', {
    baseRomPath,
    patchPaths,
    headerModes,
  });
export const vaultApplyPatchChain = (args: {
  baseRomPath: string;
  patchPaths: string[];
  headerModes?: import('./generated').HeaderMode[] | null;
  outputDir?: string | null;
  outputName?: string | null;
  sourceId?: string | null;
  parentRelPath?: string | null;
  modLabel?: string | null;
  patchVersion?: string | null;
  modAuthor?: string | null;
}) => invoke<import('./generated').DerivationRecipe>('vault_apply_patch_chain', {
  baseRomPath: args.baseRomPath,
  patchPaths: args.patchPaths,
  headerModes: args.headerModes ?? null,
  outputDir: args.outputDir ?? null,
  outputName: args.outputName ?? null,
  sourceId: args.sourceId ?? null,
  parentRelPath: args.parentRelPath ?? null,
  modLabel: args.modLabel ?? null,
  patchVersion: args.patchVersion ?? null,
  modAuthor: args.modAuthor ?? null,
});
export const vaultListDerivations = (baseSha256: string | null = null) =>
  invoke<import('./generated').DerivationRecipe[]>('vault_list_derivations', { baseSha256 });
export const vaultPlanBoundMove = (rootDir: string, fromRel: string, toRel: string) =>
  invoke<import('./generated').BoundMovePlan>('vault_plan_bound_move', { rootDir, fromRel, toRel });

export type RomHeaderInfo = {
  platform_id: string | null;
  internal_id: string | null;
  internal_title: string | null;
  maker_code: string | null;
  region_hint: string | null;
  format_note: string | null;
};

export type VaultInternalIdentifyResult = {
  item: import('./generated').VaultItemRecord;
  header: RomHeaderInfo | null;
  hasheous_title: string | null;
};

export type VaultReorgMove = {
  old_rel_path: string;
  new_rel_path: string;
  platform_id: string | null;
  reason: string;
};

export type VaultReorgPlan = {
  source_id: string;
  moves: VaultReorgMove[];
  skipped: number;
  empty_dirs_to_prune: number;
};

export type VaultReorgReport = {
  moved: number;
  skipped: number;
  pruned_dirs: number;
};

export const vaultRenameFile = (sourceId: string, relPath: string, newFilename: string) =>
  invoke<import('./generated').VaultItemRecord>('vault_rename_file', { sourceId, relPath, newFilename });

export const vaultMoveToPlatform = (
  sourceId: string,
  relPaths: string[],
  targetPlatformId: string,
  moveOnDisk = true,
) =>
  invoke<import('./generated').VaultItemRecord[]>('vault_move_to_platform', {
    sourceId,
    relPaths,
    targetPlatformId,
    moveOnDisk,
  });

/** Folders whose unfiled files the filed ones beside them would explain. Files nothing. */
export const vaultSuggestSystems = (sourceId: string) =>
  invoke<import('./generated').Suggestion[]>('vault_suggest_systems', { sourceId });

/** The user's say about a file (`dir/name`), a folder (`dir/`) or a whole source (empty); `null` takes it back. */
export const vaultSetSystem = (sourceId: string, path: string, platformId: string | null) =>
  invoke<import('./generated').VaultItemRecord[]>('vault_set_system', { sourceId, path, platformId });

export const vaultImportFiles = (
  sourceId: string,
  sourcePaths: string[],
  targetPlatformId: string | null = null,
) =>
  invoke<import('./generated').VaultItemRecord[]>('vault_import_files', {
    sourceId,
    sourcePaths,
    targetPlatformId,
  });
export const vaultCardMissingRoms = (
  card: string,
  platformId: string,
  entries: import('./generated').CardMissingRom[],
) =>
  invoke<import('./generated').CardMissingRom[]>('vault_card_missing_roms', {
    card,
    platformId,
    entries,
  });
export const vaultPullFromCardPlan = (
  card: string,
  platformId: string,
  sourceId: string,
  cardRelPaths: string[],
) =>
  invoke<import('./generated').PullFromCardPlan>('vault_pull_from_card_plan', {
    card,
    platformId,
    sourceId,
    cardRelPaths,
  });
export const vaultPullFromCardExecute = (
  card: string,
  platformId: string,
  sourceId: string,
  cardRelPaths: string[],
  confirmation: string,
) =>
  invoke<import('./generated').PullFromCardReport>('vault_pull_from_card_execute', {
    card,
    platformId,
    sourceId,
    cardRelPaths,
    confirmation,
  });

export const vaultLinkMod = (
  sourceId: string,
  modRelPath: string,
  parentRelPath: string,
  modLabel: string | null = null,
) =>
  invoke<import('./generated').VaultItemRecord>('vault_link_mod', {
    sourceId,
    modRelPath,
    parentRelPath,
    modLabel,
  });

export type ModCategory = 'hack' | 'translation' | 'undub' | 'trainer' | 'patch' | 'scene_fix';
export type ModConfidence = 'high' | 'medium';

export type DetectedModMatch = {
  mod_rel_path: string;
  mod_title: string;
  parent_rel_path: string;
  parent_title: string;
  platform_id: string;
  category: ModCategory;
  mod_label: string;
  confidence: ModConfidence;
  reason: string;
  internal_id: string | null;
};

export type ModDetectSummary = {
  scanned_items: number;
  detected_count: number;
  high_confidence_count: number;
  matches: DetectedModMatch[];
};

export type VaultModDetectResult = {
  source_id: string;
  summary: ModDetectSummary;
};

export type ModLinkApply = {
  mod_rel_path: string;
  parent_rel_path: string;
  mod_label: string | null;
};

export const vaultUnlinkMod = (sourceId: string, modRelPath: string) =>
  invoke<import('./generated').VaultItemRecord>('vault_unlink_mod', {
    sourceId,
    modRelPath,
  });

export const vaultDetectMods = (
  sourceId: string,
  platformId: string | null = null,
  includeSceneFixes = false,
) =>
  invoke<VaultModDetectResult>('vault_detect_mods', {
    sourceId,
    platformId,
    includeSceneFixes,
  });

export const vaultApplyDetectedMods = (sourceId: string, links: ModLinkApply[]) =>
  invoke<number>('vault_apply_detected_mods', { sourceId, links });

export type SaveCompatibility = 'unknown' | 'compatible' | 'minor_only' | 'new_save_required';
export type HardwareCompatibility = 'untested' | 'original_hardware' | 'emulator_only' | 'flashcart_only';
export type RetroAchievementsStatus = 'unknown' | 'supported' | 'not_supported';

export type PatchHistoryEntry = {
  version: string | null;
  patch_name: string;
  patch_format: string;
  patch_sha256: string | null;
  output_rel: string;
  output_crc32: string | null;
  output_sha256: string | null;
  applied_at_unix: number;
  note: string | null;
};

export type ModMetadataRecord = {
  source_id: string;
  rel_path: string;
  display_name: string | null;
  category: string | null;
  author: string | null;
  version: string | null;
  release_date: string | null;
  source_url: string | null;
  language: string | null;
  difficulty: string | null;
  save_compatibility: SaveCompatibility;
  hardware_compatibility: HardwareCompatibility;
  retroachievements: RetroAchievementsStatus;
  summary: string | null;
  tags: string[];
  patch_name: string | null;
  patch_format: string | null;
  patch_sha256: string | null;
  patch_path: string | null;
  base_rom_rel: string | null;
  base_rom_crc32: string | null;
  base_rom_sha256: string | null;
  derivation_id: string | null;
  patch_history: PatchHistoryEntry[];
  updated_at_unix: number;
};

export type VaultModPatchUpdateResult = {
  updated_item: import('./generated').VaultItemRecord;
  recipe: import('./generated').DerivationRecipe;
  metadata: ModMetadataRecord;
  previous_rel_path: string;
  archived_backup_path: string | null;
};

export const vaultModMetaList = (sourceId: string | null = null) =>
  invoke<ModMetadataRecord[]>('vault_mod_meta_list', { sourceId });

export const vaultModMetaUpsert = (metadata: ModMetadataRecord) =>
  invoke<ModMetadataRecord>('vault_mod_meta_upsert', { metadata });

export const vaultUpdateModPatch = (args: {
  sourceId: string;
  modRelPath: string;
  newPatchPath: string;
  newVersion?: string | null;
  outputName?: string | null;
  replaceExisting: boolean;
  updateNote?: string | null;
  headerMode?: import('./generated').HeaderMode | null;
}) => invoke<VaultModPatchUpdateResult>('vault_update_mod_patch', {
  sourceId: args.sourceId,
  modRelPath: args.modRelPath,
  newPatchPath: args.newPatchPath,
  newVersion: args.newVersion ?? null,
  outputName: args.outputName ?? null,
  replaceExisting: args.replaceExisting,
  updateNote: args.updateNote ?? null,
  headerMode: args.headerMode ?? null,
});

export const vaultRevertPpfMod = (args: {
  sourceId: string;
  modRelPath: string;
  ppfPatchPath: string;
  outputName?: string | null;
}) => invoke<import('./generated').DerivationRecipe>('vault_revert_ppf_mod', {
  sourceId: args.sourceId,
  modRelPath: args.modRelPath,
  ppfPatchPath: args.ppfPatchPath,
  outputName: args.outputName ?? null,
});

/** Reads a file's header and fingerprint. It goes online only if the user turned that on; the app decides. */
export const vaultIdentifyInternal = (sourceId: string, relPath: string) =>
  invoke<VaultInternalIdentifyResult>('vault_identify_internal', {
    sourceId,
    relPath,
  });

export const vaultPlanReorganize = (
  sourceId: string,
  platformId: string | null = null,
  useCanonicalNames = false,
) =>
  invoke<VaultReorgPlan>('vault_plan_reorganize', {
    sourceId,
    platformId,
    useCanonicalNames,
  });

export const vaultExecuteReorganize = (sourceId: string, moves: VaultReorgMove[]) =>
  invoke<VaultReorgReport>('vault_execute_reorganize', { sourceId, moves });

// M3 · v0.9: Modular Target Packs, Card Setup Wizard, RomM Adapter, 1G1R & 3-Way Save Sync
export const packsCatalog = () =>
  invoke<import('./generated').PackCatalogEntry[]>('packs_catalog');
export const packsSetEnabled = (packId: string, enabled: boolean) =>
  invoke<import('./generated').PackCatalogEntry[]>('packs_set_enabled', { packId, enabled });
export const cardDetectCandidates = (card: string) =>
  invoke<import('./generated').CardDetectionResult>('card_detect_candidates', { card });
export const cardConfirmBinding = (args: {
  card: string;
  hardwareId: string;
  revisionId?: string | null;
  stackId?: string | null;
  layoutMode: import('./generated').CardLayoutMode;
}) => invoke<import('./generated').TargetCardInspect>('card_confirm_binding', {
  card: args.card,
  hardwareId: args.hardwareId,
  revisionId: args.revisionId ?? null,
  stackId: args.stackId ?? null,
  layoutMode: args.layoutMode,
});
export const cardInspectTarget = (card: string) =>
  invoke<import('./generated').TargetCardInspect>('card_inspect_target', { card });
export const cardListBindings = () =>
  invoke<import('./generated').CardBindingRecord[]>('card_list_bindings');

export type RommConnectResult = {
  source: import('./generated').LibrarySourceConfig;
  items_synced: number;
  platforms_count: number;
};

export const rommConnectAndSync = (args: {
  sourceId: string;
  name: string;
  baseUrl: string;
  username?: string | null;
  secretToken?: string | null;
}) => invoke<RommConnectResult>('romm_connect_and_sync', {
  sourceId: args.sourceId,
  name: args.name,
  baseUrl: args.baseUrl,
  username: args.username ?? null,
  secretToken: args.secretToken ?? null,
});

export const vaultFilter1g1r = (
  sourceId: string | null = null,
  policy: import('./generated').OneG1RPolicy | null = null,
) => invoke<import('./generated').OneG1RResult>('vault_filter_1g1r', { sourceId, policy });


export type StoredMetadataLock = {
  item_key: string;
  field_name: string;
  provider_id: string;
  locked: boolean;
  value_json: string;
  updated_at: number;
};

export const metadataLocksList = (itemKey: string) =>
  invoke<StoredMetadataLock[]>('metadata_locks_list', { itemKey });
export const metadataLockUpsert = (args: {
  itemKey: string;
  fieldName: string;
  providerId: string;
  locked: boolean;
  valueJson: string;
}) => invoke<StoredMetadataLock>('metadata_lock_upsert', args);

export const offlineIntentQueue = (args: {
  cardKey: string;
  cardLabel: string;
  targetId: string;
  opKind: import('./generated').IntentOpKind;
  title: string;
  sourcePath: string | null;
  destRelPath: string;
  patchSpec?: import('./generated').SyncPatchSpec | null;
}) => invoke<import('./generated').OfflineIntentRecord>('offline_intent_queue', {
  ...args,
  patchSpec: args.patchSpec ?? null,
});

/** What belongs on each card. `card` is the connected card, if there is one. */
export const cardProfiles = (card: string | null) => invoke<import('./generated').ProfileBook>('card_profiles', { card });
export const cardProfileSave = (profile: import('./generated').CardProfile) =>
  invoke<import('./generated').CardProfile>('card_profile_save', { profile });
export const cardProfileDelete = (id: string) => invoke<void>('card_profile_delete', { id });
export const cardProfileUse = (cardId: string, profileId: string | null) =>
  invoke<void>('card_profile_use', { cardId, profileId });
/** How the connected card differs from its profile. Reads only. */
export const cardProfileReview = (args: {
  card: string;
  wanted: import('./generated').ProfileWant[];
  recipeIds: string[];
  jobId: string;
}) => invoke<import('./generated').ProfileReview>('card_profile_review', args);
/** Many changes for one card in one go, all or none. */
export const offlineIntentQueueMany = (args: {
  cardKey: string;
  cardLabel: string;
  targetId: string;
  requests: import('./generated').IntentRequest[];
  jobId: string;
}) => invoke<import('./generated').OfflineIntentRecord[]>('offline_intent_queue_many', args);
export const offlineIntentList = (cardKey: string | null = null, includeHistory = false) =>
  invoke<import('./generated').OfflineIntentRecord[]>('offline_intent_list', { cardKey, includeHistory });

export const offlineIntentDismiss = (id: string) =>
  invoke<boolean>('offline_intent_dismiss', { id });

/** The answer to "Is this the same card?" for changes Omega could not place. */
export const offlineIntentSameCard = (card: string, ids: string[], same: boolean) =>
  invoke<void>('offline_intent_same_card', { card, ids, same });
export const offlineIntentReconcile = (card: string) =>
  invoke<import('./generated').ReconcilePlan>('offline_intent_reconcile', { card });

export const offlineIntentExecute = (args: {
  card: string;
  confirmation: string;
  includeConflicts: boolean;
  intentIds?: string[] | null;
  jobId: string;
}) => invoke<import('./generated').ReconcileExecuteReport>('offline_intent_execute', {
  card: args.card,
  confirmation: args.confirmation,
  includeConflicts: args.includeConflicts,
  intentIds: args.intentIds ?? null,
  jobId: args.jobId,
});

// Virtual Patch-on-Sync Recipes, Auto-Enrichers, Safe Trash Quarantine & Collections
export type SyncPatchStepInput = {
  patch_path: string;
  header_mode?: import('./generated').HeaderMode;
};

export const vaultSyncRecipeCreate = (args: {
  sourceId: string;
  baseRelPath: string;
  steps: SyncPatchStepInput[];
  outputFilename?: string | null;
  title?: string | null;
  modLabel?: string | null;
  version?: string | null;
}) =>
  invoke<import('./generated').SyncPatchRecipe>('vault_sync_recipe_create', {
    sourceId: args.sourceId,
    baseRelPath: args.baseRelPath,
    steps: args.steps,
    outputFilename: args.outputFilename ?? null,
    title: args.title ?? null,
    modLabel: args.modLabel ?? null,
    version: args.version ?? null,
  });

export const vaultSyncRecipeList = (
  sourceId: string | null = null,
  baseRelPath: string | null = null,
) => invoke<import('./generated').SyncPatchRecipe[]>('vault_sync_recipe_list', { sourceId, baseRelPath });

export const vaultSyncRecipeDelete = (id: string) =>
  invoke<boolean>('vault_sync_recipe_delete', { id });

export interface DatabasePlan {
  enabled: boolean;
  files: number;
  without_database: number;
  databases: { platform_id: string; set: string; name: string; approx_kb: number; downloaded: boolean }[];
}

export interface DatabaseReport {
  matches: { rel_path: string; title: string; platform_id: string; set: string }[];
  checked: number;
  matched: number;
  refiled: number;
  unsure: number;
  downloaded: number;
  failed: string[];
}

/** Which game databases a folder's files could be checked against. Downloads nothing. */
export const gameDatabasePlan = (sourceId: string) => invoke<DatabasePlan>('game_database_plan', { sourceId });

/** Downloads the missing lists and checks the files on this computer. Only works once the user turned it on. */
export const gameDatabaseCheck = (sourceId: string, refresh: boolean) =>
  invoke<DatabaseReport>('game_database_check', { sourceId, refresh });

export const vaultEnricherConfigGet = () =>
  invoke<import('./generated').EnricherConfig>('vault_enricher_config_get');

export const vaultEnricherConfigSet = (config: import('./generated').EnricherConfig) =>
  invoke<import('./generated').EnricherConfig>('vault_enricher_config_set', { config });

export const vaultRunEnrichers = (args: {
  sourceId?: string | null;
  platformId?: string | null;
  configOverride?: import('./generated').EnricherConfig | null;
  jobId?: string | null;
} = {}) =>
  invoke<import('./generated').EnricherReport>('vault_run_enrichers', {
    sourceId: args.sourceId ?? null,
    platformId: args.platformId ?? null,
    configOverride: args.configOverride ?? null,
    jobId: args.jobId ?? null,
  });

export const vaultCancelEnrichers = (jobId: string) =>
  invoke<boolean>('vault_cancel_enrichers', { jobId });

export const vaultTrashMove = (
  sourceId: string,
  relPaths: string[],
  reason: string | null = null,
) =>
  invoke<import('./generated').TrashQuarantineRecord[]>('vault_trash_move', {
    sourceId,
    relPaths,
    reason,
  });

export const vaultTrashList = (sourceId: string | null = null) =>
  invoke<import('./generated').TrashQuarantineRecord[]>('vault_trash_list', { sourceId });

export const vaultTrashRestore = (id: string) =>
  invoke<import('./generated').TrashRestoreResult>('vault_trash_restore', { id });

export const vaultTrashPurge = (ids: string[]) =>
  invoke<import('./generated').TrashPurgeReport>('vault_trash_purge', { ids });

export const vaultTrashEmpty = (
  sourceId: string | null = null,
  olderThanDays: number | null = null,
) =>
  invoke<import('./generated').TrashPurgeReport>('vault_trash_empty', { sourceId, olderThanDays });

export const vaultCollectionsList = () =>
  invoke<import('./generated').LibraryCollectionRecord[]>('vault_collections_list');

export const vaultCollectionUpsert = (record: import('./generated').LibraryCollectionRecord) =>
  invoke<import('./generated').LibraryCollectionRecord>('vault_collection_upsert', { record });

export const vaultCollectionDelete = (id: string) =>
  invoke<boolean>('vault_collection_delete', { id });

export const vaultCollectionSetMembers = (id: string, itemKeys: string[]) =>
  invoke<import('./generated').LibraryCollectionRecord>('vault_collection_set_members', { id, itemKeys });

// ---------------------------------------------------------------------------
// Bit — Integrated AI Assistant (Plan-then-Confirm, Keychain-backed secrets)
// ---------------------------------------------------------------------------

export const bitConfigGet = () =>
  invoke<import('./generated').BitConfig>('bit_config_get');

export const bitConfigSet = (config: import('./generated').BitConfig) =>
  invoke<import('./generated').BitConfig>('bit_config_set', { config });

export const bitSetApiKey = (
  provider: import('./generated').BitProviderKind,
  apiKey: string,
) => invoke<import('./generated').BitConfig>('bit_set_api_key', { provider, apiKey });

export const bitDeleteApiKey = (provider: import('./generated').BitProviderKind) =>
  invoke<import('./generated').BitConfig>('bit_delete_api_key', { provider });

export const bitListModels = (
  provider: import('./generated').BitProviderKind,
  baseUrlOverride: string | null = null,
) => invoke<string[]>('bit_list_models', { provider, baseUrlOverride });

export const bitTestConnection = (
  provider: import('./generated').BitProviderKind,
  baseUrlOverride: string | null = null,
  modelOverride: string | null = null,
) => invoke<import('./generated').BitConnectionTestResult>('bit_test_connection', { provider, baseUrlOverride, modelOverride });

export const bitChat = (args: {
  history: import('./generated').BitMessage[];
  activeCard?: string | null;
  activeDevice?: string | null;
  /** Answer with the built-in assistant, sending nothing. */
  onThisComputer?: boolean;
}) =>
  invoke<import('./generated').BitChatResponse>('bit_chat', {
    history: args.history,
    activeCard: args.activeCard ?? null,
    activeDevice: args.activeDevice ?? null,
    onThisComputer: args.onThisComputer ?? false,
  });

/** The online service Bit still needs a yes for, or null when nothing would leave this computer unasked. */
export const bitOnlineNotice = () => invoke<{ service: string; host: string } | null>('bit_online_notice');
export const bitOnlineAllow = (host: string, allow: boolean) =>
  invoke<import('./generated').BitConfig>('bit_online_allow', { host, allow });

export const bitQueueToCard = (args: {
  cardKey: string;
  cardLabel: string;
  targetDevice: string;
  groupKeys: string[];
}) => invoke<number>('bit_queue_to_card', args);

/* ---------------- Import review (D-042) ---------------- */

export interface ImportScan { session: string; found: import('./generated').Found[] }
export interface ImportReport { job: string; copied: number; moved: number; linked: number; already: number; failed: string[]; sources: string[] }
export interface UndoReport { removed: number; restored: number; unlinked: number; left: string[] }
export const importScan = (session: string, paths: string[]) => invoke<ImportScan>('import_scan', { session, paths });
export const importCancel = (session: string) => invoke<void>('import_cancel', { session });
export const importPlan = (session: string, decisions: import('./generated').Decision[], destination: import('./generated').Destination | null) =>
  invoke<import('./generated').ImportPlan>('import_plan', { session, decisions, destination });
export const importExecute = (session: string, decisions: import('./generated').Decision[], destination: import('./generated').Destination | null, token: string) =>
  invoke<ImportReport>('import_execute', { session, decisions, destination, token });
export const importUndo = (job: string) => invoke<UndoReport>('import_undo', { job });
export interface PastImport { job: string; created_at: number; copied: number; moved: number; linked: number; libraries: string[]; remaining: number }
/** The latest imports, newest first; `remaining` is 0 once one is undone. */
export const importPast = () => invoke<PastImport[]>('import_past');
export const importDatabasePlan = (session: string) => invoke<DatabasePlan>('import_database_plan', { session });
/** Matches a review's files against game databases; gives the files as they are grouped afterwards. */
export const importDatabaseCheck = (session: string, refresh: boolean) =>
  invoke<{ report: DatabaseReport; found: import('./generated').Found[] }>('import_database_check', { session, refresh });

export interface UnlistedFiles { source_id: string; total: number; files: { rel_path: string; why: string }[] }
/** What the last scan of each library folder saw and did not list. */
export const vaultUnlisted = () => invoke<UnlistedFiles[]>('vault_unlisted');
export interface DiscSet { source_id: string; rel_path: string; parts: { rel_path: string; bytes: number }[] }
/** The discs the last scan found: the file that names the tracks, and those tracks. */
export const vaultDiscSets = () => invoke<DiscSet[]>('vault_disc_sets');
/** Every BIOS or boot file the cores on this card read, and whether it is there. */
export const coreNeededFiles = (card: string) => invoke<import('./types').NeededFile[]>('core_needed_files', { card });
export const vaultBringBack = (sourceId: string, relPath: string) => invoke<void>('vault_bring_back', { sourceId, relPath });

// Jotego clean names on the card: opt-in rewrite of Platforms/jt*.json display metadata (never Cores/).
export const jotegoRenameDrift = (card: string) => invoke<import('./types').JotegoDriftReport>('jotego_rename_drift', { card });
export const jotegoRenamePlan = (card: string) => invoke<import('./types').JotegoRenamePlan>('jotego_rename_plan', { card });
export const jotegoRenameExecute = (card: string, confirmation: string) => invoke<import('./types').JotegoRenameReport>('jotego_rename_execute', { card, confirmation });
export const jotegoRenameRestore = (card: string) => invoke<import('./types').JotegoRenameReport>('jotego_rename_restore', { card });

export const favoritesCores = (card: string) => invoke<FavoritesCore[]>('favorites_cores', { card });
export const favoritesOpen = (card: string, core: string) => invoke<FavoritesState>('favorites_open', { card, core });
export const favoritesChange = (card: string, core: string, seen: string, edit: FavoritesEdit) => invoke<FavoritesState>('favorites_change', { card, core, seen, edit });
export const favoritesRestore = (card: string, core: string, copy: string) => invoke<FavoritesState>('favorites_restore', { card, core, copy });
export const favoritesReadM3u = (card: string, core: string, path: string) => invoke<FavoritesImport>('favorites_read_m3u', { card, core, path });
export const favoritesWriteM3u = (card: string, core: string, seen: string, list: number, path: string) => invoke<number>('favorites_write_m3u', { card, core, seen, list, path });

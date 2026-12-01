import { invoke } from './backend';
import type { MeterPresetsView, PresetSet, PresetInstallPlan, PresetInstallReport, ManualClass, ManualInspect, ManualInspectArgs, RemoveFilesPlan, RemoveFilesReport, MigrationPlan, MigrationReport, MarkerStatus, IndexState, CoverFilePlan, LameStatus, RefreshPlan, RefreshReport, InstallPlan, InstallReport, RollbackReport, UpdateCheck, Downloaded, BackupPlan, ChangePlanView, ChangeResult, ChangeRequest, HistoryContext, HistoryEntry, Thumbnail, ConnectionInfo, EjectResult, ReadbackStatus, CardBreakdown, CoreRef, LibraryListing, Prefs, PrefsView, CapacityCheck, CheckSummary, Comparison, Core, JournalSummary, LibraryScan, MediaScan, PackageManifest, PackagePlan, PackageReport, Plan, PlaylistPlan, Problem, RemovePlan, RemoveReport, ScreenshotEntry, Setting, SyncReport, TaudReport, ThemeInput, ThemeReport, AssetsInstallPlan, AssetsInstallReport, DiagView, HalcyonPreset, ApoImport, OmegaUpdate, CatalogResult, ArtKind, MetersOnCard, SettingsFile, SettingsDeletePlan, SettingsDeleteReport, FeedbackInfo, FeedbackSent, FeedbackSend, GalleryItem, RepoDetails, CoreUpdates, MarketplaceDownload, PlatformNode, CoreDetail, CoreFiles, CoreSettings, ScreenshotView, AddPlan, AddReport, AddDestination , CoreSuggestions, DisabledCore, StatePlan, StateReport, BuildsConfig, BuildScheme, SchemeField, SchemeTry, BuildList, ResultsView, RunNote, LintReport, CheckResult, CardCheckRow, CarryCandidate, CarryPlan, CarryReport, TemplateSource, BuildSpec, TemplateInfo, BuildPlan, BuildResult, NextName, TemplateViewData, Fit, LayoutView } from './types';

export const inspectCard = (path: string) => invoke<Core[]>('inspect_card', { path });
export const describePersistedLayout = (path: string) => invoke<LayoutView | null>('describe_persisted_layout', { path });
export const readPersistedSettings = (path: string) => invoke<Setting[]>('read_persisted_settings', { path });
export const readCheckSummary = (path: string) => invoke<CheckSummary | null>('read_check_summary', { path });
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
export const readQrReport = (path: string) => invoke<TaudReport | null>('read_qr_report', { path });
export const listScreenshots = (card: string) => invoke<ScreenshotEntry[]>('list_screenshots', { card });
export const readImageDataUrl = (path: string) => invoke<string>('read_image_data_url', { path });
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
export const persistNames = () => invoke<Record<string, string>>('persist_names');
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
export const diagRead = (card: string) => invoke<DiagView>('diag_read', { card });
export const diagZip = (card: string, destDir: string) => invoke<string>('diag_zip', { card, destDir });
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
export const omegaUpdateCheck = () => invoke<OmegaUpdate | null>('omega_update_check');
export const omegaUpdateInstall = () => invoke<void>('omega_update_install');

export const lameStatus = () => invoke<LameStatus>('lame_status');
export const checkLame = (path: string) => invoke<string>('check_lame', { path });
export const installLame = (method: string) => invoke<LameStatus>('install_lame', { method });

export const marketplaceCatalog = (force = false) => invoke<CatalogResult>('marketplace_catalog', { force });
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
export const manualClassify = (input: string) => invoke<ManualClass>('manual_classify', { input });
export const manualInspect = (args: ManualInspectArgs) => invoke<ManualInspect>('manual_inspect', { args });
export const manualRegister = (args: { core_id: string; kind: string; owner: string; repo: string; tag: string; asset: string; sha256: string; card: string }) => invoke<void>('manual_register', { args });
export const executeCoreAdd = (card: string, coreId: string, platform: string, destination: AddDestination, sources: string[], replace: boolean, confirmation: string) => invoke<AddReport>('execute_core_add', { card, coreId, platform, destination, sources, replace, confirmation });

export const coreSuggestions = (card: string) => invoke<CoreSuggestions>('core_suggestions', { card });
export const disabledCores = (card: string) => invoke<DisabledCore[]>('disabled_cores', { card });
export const planCoreState = (card: string, ids: string[], enable: boolean) => invoke<StatePlan>('plan_core_state', { card, ids, enable });
export const executeCoreState = (card: string, ids: string[], enable: boolean, confirmation: string, reasons: [string, string[]][]) => invoke<StateReport>('execute_core_state', { card, ids, enable, confirmation, reasons });
export const coreKeep = (card: string, ids: string[], keep: boolean) => invoke<void>('core_keep', { card, ids, keep });

export const cardRole = (card: string) => invoke<'real' | 'test'>('card_role', { card });
export const setCardRole = (card: string, test: boolean) => invoke<'real' | 'test'>('set_card_role', { card, test });

export const buildsConfig = () => invoke<BuildsConfig>('builds_config');
export const setBuildsConfig = (dir: string | null, custom: BuildScheme[]) => invoke<BuildsConfig>('set_builds_config', { dir, custom });
export const trySchemeOn = (field: SchemeField, template: string, coreId: string, shortname: string, version: string, file: string) => invoke<SchemeTry>('try_scheme', { field, template, coreId, shortname, version, file });
export const buildsList = (card: string) => invoke<BuildList>('builds_list', { card });
export const buildZip = (path: string) => invoke<string>('build_zip', { path });

export const resultsScan = (card: string) => invoke<ResultsView>('results_scan', { card });
export const setLastInstall = (card: string, stamp: string | null) => invoke<void>('set_last_install', { card, stamp });

export const runNotesList = (card: string) => invoke<RunNote[]>('run_notes_list', { card });
export const runNoteRecord = (card: string, zip: string, backupDir: string, filesWritten: number, stamp: string, lintOverrides: string[] = []) => invoke<RunNote>('run_note_record', { card, zip, backupDir, filesWritten, stamp, lintOverrides });
export const lintPackage = (zip: string) => invoke<LintReport>('lint_package', { zip });
export const runNoteText = (id: string, text: string) => invoke<RunNote>('run_note_text', { id, text });
export const runNoteDelete = (id: string) => invoke<void>('run_note_delete', { id });
export const runNoteAttach = (card: string, id: string, now: string) => invoke<RunNote>('run_note_attach', { card, id, now });
export const runNoteReport = (id: string) => invoke<string>('run_note_report', { id });
export const runNoteExport = (id: string, destDir: string) => invoke<string>('run_note_export', { id, destDir });

export const checkSource = (path: string) => invoke<CheckResult>('check_source', { path });
export const checkInstalled = (card: string, coreId: string) => invoke<CheckResult>('check_installed', { card, coreId });
export const checkCard = (card: string) => invoke<CardCheckRow[]>('check_card', { card });

export const carryCandidates = (card: string, newId: string, older: [string, string][]) => invoke<CarryCandidate[]>('carry_candidates', { card, newId, older });
export const carryPlan = (card: string, fromId: string, toId: string, platform: string) => invoke<CarryPlan>('carry_plan', { card, fromId, toId, platform });
export const carryExecute = (card: string, fromId: string, toId: string, platform: string, confirmation: string) => invoke<CarryReport>('carry_execute', { card, fromId, toId, platform, confirmation });

export const builderTemplateInfo = (source: TemplateSource) => invoke<TemplateInfo>('builder_template_info', { source });
export const builderPlan = (spec: BuildSpec) => invoke<BuildPlan>('builder_plan', { spec });
export const builderBuild = (spec: BuildSpec, outDir: string | null) => invoke<BuildResult>('builder_build', { spec, outDir });
export const builderNextName = (field: SchemeField, text: string) => invoke<NextName | null>('builder_next_name', { field, text });

export const builderTemplateView = (source: TemplateSource) => invoke<TemplateViewData>('builder_template_view', { source });
export const builderPreviewImage = (path: string, kind: 'icon' | 'banner', fit: Fit) => invoke<string>('builder_preview_image', { path, kind, fit });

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

export const gameArtSetOverride = (args: {
  platformId: string;
  romName: string;
  libretroSystem?: string | null;
  libretroKind?: import('./types').GameArtKind | null;
  libretroName?: string | null;
  sourcePath?: string | null;
}) => invoke<import('./types').GameArtResult>('game_art_set_override', {
  platformId: args.platformId,
  romName: args.romName,
  libretroSystem: args.libretroSystem ?? null,
  libretroKind: args.libretroKind ?? null,
  libretroName: args.libretroName ?? null,
  sourcePath: args.sourcePath ?? null,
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
export const coreModulesList = () =>
  invoke<import('./generated').CoreModuleDescriptor[]>('core_modules_list');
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

export const vaultScanSource = (sourceId: string, computeHashes = false) =>
  invoke<import('./generated').VaultItemRecord[]>('vault_scan_source', { sourceId, computeHashes });
export const vaultListItems = (platformId: string | null = null, query: string | null = null) =>
  invoke<import('./generated').VaultItemRecord[]>('vault_list_items', { platformId, query });
export const vaultIdentifyFile = (path: string, platformId: string | null = null, datPath: string | null = null) =>
  invoke<VaultIdentifyResult>('vault_identify_file', { path, platformId, datPath });
export const vaultPreviewPatch = (baseRomPath: string, patchPath: string) =>
  invoke<import('./generated').PatchPreview>('vault_preview_patch', { baseRomPath, patchPath });
export const vaultApplyPatch = (args: {
  baseRomPath: string;
  patchPath: string;
  outputDir?: string | null;
  outputName?: string | null;
}) => invoke<import('./generated').DerivationRecipe>('vault_apply_patch', {
  baseRomPath: args.baseRomPath,
  patchPath: args.patchPath,
  outputDir: args.outputDir ?? null,
  outputName: args.outputName ?? null,
});
export const vaultListDerivations = (baseSha256: string | null = null) =>
  invoke<import('./generated').DerivationRecipe[]>('vault_list_derivations', { baseSha256 });
export const vaultPlanBoundMove = (rootDir: string, fromRel: string, toRel: string) =>
  invoke<import('./generated').BoundMovePlan>('vault_plan_bound_move', { rootDir, fromRel, toRel });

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

export const saveSyncPlan = (args: {
  gameKey: string;
  targetId: string;
  cardPath: string;
  cardSavePath: string;
  vaultSavePath: string;
  cardFormat: import('./generated').SaveFormat;
  vaultFormat: import('./generated').SaveFormat;
}) => invoke<import('./generated').SaveSyncPlan>('save_sync_plan', args);

export const saveSyncExecute = (args: {
  gameKey: string;
  targetId: string;
  cardPath: string;
  cardSavePath: string;
  vaultSavePath: string;
  cardFormat: import('./generated').SaveFormat;
  vaultFormat: import('./generated').SaveFormat;
  direction: import('./generated').SaveSyncDirection;
}) => invoke<import('./generated').SaveSyncPlan>('save_sync_execute', args);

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

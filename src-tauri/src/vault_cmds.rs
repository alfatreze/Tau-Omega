//! Tauri commands for M2 Local Vault scanning, Layer-2 headerless hashing, bound-artifact move
//! planning, and non-destructive IPS/BPS/UPS ROM patching (`D-027`, `D-030`).

use crate::{filetype_cmds, game_art_cmds, host_cmds::HostState, TauError};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager};
use tau_core::{ErrorCode, game_art::GameArtKind};
use tau_engine::{
    enricher::HashLookupConsent,
    bound_artifacts::{self, BoundMovePlan},
    collections::{self, LibraryCollectionRecord},
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    enricher::{EnricherConfig, EnricherProgress, EnricherReport},
    identity::{self, ContentIdentity, DatMatch},
    library_source::{LibrarySourceConfig, LibrarySourceKind, VaultItemRecord},
    mod_detect::{self, ModConfidence, ModDetectOptions, ModDetectSummary},
    mod_meta::{self, ModMetadataRecord, PatchHistoryEntry},
    offline_intent::{SyncPatchRecipe, SyncPatchStep},
    patch::{self, DerivationRecipe, HeaderMode, PatchChainPreview, PatchFormat, PatchPreview},
    platforms,
    rom_header::{self, RomHeaderInfo},
    staging::ApprovedTempRoot,
    trash::{self, TrashPurgeReport, TrashQuarantineRecord, TrashRestoreResult},
};
use tau_net::libretro_thumbs;
use tau_providers::{LocalVaultAdapter, VAULT_SCAN_CANCELLED, VaultScanControl, transfer};

#[derive(Debug, Clone, serde::Serialize)]
pub struct VaultScanProgress {
    pub scan_id: String,
    pub source_id: String,
    pub source_name: String,
    pub location: String,
    pub phase: String,
    pub paused: bool,
    pub compute_hashes: bool,
    pub dirs_scanned: u64,
    pub files_seen: u64,
    pub roms_found: u64,
    pub top_dirs_done: u64,
    pub top_dirs_total: u64,
    pub items_done: u64,
    pub items_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub elapsed_ms: u64,
    pub eta_seconds: Option<u64>,
    pub current_path: String,
}

struct ActiveVaultScan {
    control: Arc<VaultScanControl>,
    started_at: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    last_snapshot: VaultScanProgress,
}

static ACTIVE_VAULT_SCANS: OnceLock<Mutex<HashMap<String, ActiveVaultScan>>> = OnceLock::new();

fn scan_registry() -> &'static Mutex<HashMap<String, ActiveVaultScan>> {
    ACTIVE_VAULT_SCANS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct ScanCleanupGuard {
    scan_id: String,
}

impl Drop for ScanCleanupGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = scan_registry().lock() {
            map.remove(&self.scan_id);
        }
    }
}

fn active_pause_snapshot(scan: &ActiveVaultScan, now: Instant) -> Duration {
    scan.paused_total
        + scan
            .paused_at
            .map_or(Duration::ZERO, |p| now.saturating_duration_since(p))
}

fn update_and_emit(app: &tauri::AppHandle, scan_id: &str, mut snap: VaultScanProgress) {
    let payload = {
        let mut map = scan_registry().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = map.get_mut(scan_id) {
            let now = Instant::now();
            let paused_dur = active_pause_snapshot(entry, now);
            snap.elapsed_ms = now
                .saturating_duration_since(entry.started_at)
                .saturating_sub(paused_dur)
                .as_millis() as u64;
            snap.paused = entry.control.is_paused();
            entry.last_snapshot = snap.clone();
            snap
        } else {
            snap
        }
    };
    let _ = app.emit("tau://vault-scan-progress", &payload);
}

fn active_elapsed_and_pause_for(scan_id: &str) -> (u64, Duration) {
    let map = scan_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = map.get(scan_id) {
        let now = Instant::now();
        let pause_dur = active_pause_snapshot(entry, now);
        let elapsed = now
            .saturating_duration_since(entry.started_at)
            .saturating_sub(pause_dur)
            .as_millis() as u64;
        (elapsed, pause_dur)
    } else {
        (0, Duration::ZERO)
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

#[derive(serde::Serialize)]
pub struct VaultIdentifyResult {
    pub identity: ContentIdentity,
    pub dat_match: Option<DatMatch>,
}

#[tauri::command(async)]
pub fn vault_scan_pause(app: tauri::AppHandle, scan_id: String) -> Result<bool, TauError> {
    let snapshot = {
        let mut map = scan_registry().lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = map.get_mut(scan_id.trim()) else {
            return Ok(false);
        };
        if entry.paused_at.is_none() {
            entry.paused_at = Some(Instant::now());
        }
        entry.control.set_paused(true);
        let now = Instant::now();
        let pause_dur = active_pause_snapshot(entry, now);
        entry.last_snapshot.paused = true;
        entry.last_snapshot.elapsed_ms = now
            .saturating_duration_since(entry.started_at)
            .saturating_sub(pause_dur)
            .as_millis() as u64;
        entry.last_snapshot.clone()
    };
    let _ = app.emit("tau://vault-scan-progress", &snapshot);
    Ok(true)
}

#[tauri::command(async)]
pub fn vault_scan_resume(app: tauri::AppHandle, scan_id: String) -> Result<bool, TauError> {
    let snapshot = {
        let mut map = scan_registry().lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = map.get_mut(scan_id.trim()) else {
            return Ok(false);
        };
        if let Some(paused_at) = entry.paused_at.take() {
            entry.paused_total += paused_at.elapsed();
        }
        entry.control.set_paused(false);
        let now = Instant::now();
        let pause_dur = active_pause_snapshot(entry, now);
        entry.last_snapshot.paused = false;
        entry.last_snapshot.elapsed_ms = now
            .saturating_duration_since(entry.started_at)
            .saturating_sub(pause_dur)
            .as_millis() as u64;
        entry.last_snapshot.clone()
    };
    let _ = app.emit("tau://vault-scan-progress", &snapshot);
    Ok(true)
}

#[tauri::command(async)]
pub fn vault_scan_cancel(app: tauri::AppHandle, scan_id: String) -> Result<bool, TauError> {
    let snapshot = {
        let mut map = scan_registry().lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = map.get_mut(scan_id.trim()) else {
            return Ok(false);
        };
        entry.control.cancel();
        entry.last_snapshot.paused = false;
        entry.last_snapshot.phase = "cancelled".into();
        entry.last_snapshot.clone()
    };
    let _ = app.emit("tau://vault-scan-progress", &snapshot);
    Ok(true)
}

#[tauri::command(async)]
pub fn vault_scan_source(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    source_id: String,
    compute_hashes: bool,
    scan_id: Option<String>,
) -> Result<Vec<VaultItemRecord>, TauError> {
    let sources = state.store.library_source_list().map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    let source = sources
        .into_iter()
        .find(|s| s.id == source_id)
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("unknown library source: {source_id}"),
        })?;
    if source.kind != LibrarySourceKind::LocalVault {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "only local_vault sources can be scanned offline in M2".into(),
        });
    }

    let now = unix_now();
    let scan_key = scan_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("vscan-{}-{now}", source.id));

    let control = Arc::new(VaultScanControl::new());
    let initial_snap = VaultScanProgress {
        scan_id: scan_key.clone(),
        source_id: source.id.clone(),
        source_name: source.name.clone(),
        location: source.location.clone(),
        phase: "discovering".into(),
        paused: false,
        compute_hashes,
        dirs_scanned: 0,
        files_seen: 0,
        roms_found: 0,
        top_dirs_done: 0,
        top_dirs_total: 0,
        items_done: 0,
        items_total: 0,
        bytes_done: 0,
        bytes_total: 0,
        elapsed_ms: 0,
        eta_seconds: None,
        current_path: source.location.clone(),
    };
    {
        let mut map = scan_registry().lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            scan_key.clone(),
            ActiveVaultScan {
                control: Arc::clone(&control),
                started_at: Instant::now(),
                paused_at: None,
                paused_total: Duration::ZERO,
                last_snapshot: initial_snap.clone(),
            },
        );
    }
    let _guard = ScanCleanupGuard {
        scan_id: scan_key.clone(),
    };
    update_and_emit(&app, &scan_key, initial_snap.clone());

    let rules = filetype_cmds::rules(&state, &source.id)?;
    let mut latest_walk = tau_providers::LocalVaultWalkProgress::default();
    let (items, unlisted) = LocalVaultAdapter
        .walk_source(&source, Some(&control), &rules, |wp| {
            latest_walk = wp.clone();
            let (active_ms, _) = active_elapsed_and_pause_for(&scan_key);
            let eta_seconds = if wp.top_dirs_done >= 1
                && wp.top_dirs_total > wp.top_dirs_done
                && active_ms >= 500
            {
                let per_dir = active_ms as f64 / wp.top_dirs_done as f64;
                let rem_dirs = (wp.top_dirs_total - wp.top_dirs_done) as f64;
                Some(((per_dir * rem_dirs) / 1000.0).round() as u64)
            } else {
                None
            };
            let cur = wp
                .current_file
                .clone()
                .unwrap_or_else(|| wp.current_dir.clone());
            update_and_emit(
                &app,
                &scan_key,
                VaultScanProgress {
                    scan_id: scan_key.clone(),
                    source_id: source.id.clone(),
                    source_name: source.name.clone(),
                    location: source.location.clone(),
                    phase: "discovering".into(),
                    paused: false,
                    compute_hashes,
                    dirs_scanned: wp.dirs_scanned,
                    files_seen: wp.files_seen,
                    roms_found: wp.roms_found,
                    top_dirs_done: wp.top_dirs_done,
                    top_dirs_total: wp.top_dirs_total,
                    items_done: 0,
                    items_total: wp.roms_found,
                    bytes_done: 0,
                    bytes_total: wp.bytes_found,
                    elapsed_ms: active_ms,
                    eta_seconds,
                    current_path: cur,
                },
            );
        })
        .map_err(|msg| {
            if msg == VAULT_SCAN_CANCELLED {
                let (elapsed_ms, _) = active_elapsed_and_pause_for(&scan_key);
                update_and_emit(
                    &app,
                    &scan_key,
                    VaultScanProgress {
                        phase: "cancelled".into(),
                        elapsed_ms,
                        eta_seconds: None,
                        ..initial_snap.clone()
                    },
                );
                TauError {
                    code: ErrorCode::Cancelled,
                    message: "Scan cancelled.".into(),
                }
            } else {
                TauError {
                    code: ErrorCode::Io,
                    message: msg,
                }
            }
        })?;

    let items_total = items.len() as u64;
    let bytes_total: u64 = items.iter().map(|i| i.bytes).sum();
    let root = Path::new(&source.location);
    let mut records = Vec::with_capacity(items.len());
    let mut bytes_done = 0u64;
    let hash_started_at = Instant::now();
    let (_, hash_pause_baseline) = active_elapsed_and_pause_for(&scan_key);
    let mut last_hash_emit = Instant::now() - Duration::from_millis(200);

    for (idx, item) in items.into_iter().enumerate() {
        if !control.wait_if_paused() {
            let (elapsed_ms, _) = active_elapsed_and_pause_for(&scan_key);
            update_and_emit(
                &app,
                &scan_key,
                VaultScanProgress {
                    scan_id: scan_key.clone(),
                    source_id: source.id.clone(),
                    source_name: source.name.clone(),
                    location: source.location.clone(),
                    phase: "cancelled".into(),
                    paused: false,
                    compute_hashes,
                    dirs_scanned: latest_walk.dirs_scanned,
                    files_seen: latest_walk.files_seen,
                    roms_found: items_total,
                    top_dirs_done: latest_walk.top_dirs_done,
                    top_dirs_total: latest_walk.top_dirs_total,
                    items_done: idx as u64,
                    items_total,
                    bytes_done,
                    bytes_total,
                    elapsed_ms,
                    eta_seconds: None,
                    current_path: item.rel_path.clone(),
                },
            );
            return Err(TauError {
                code: ErrorCode::Cancelled,
                message: "Scan cancelled.".into(),
            });
        }

        let id = if compute_hashes {
            if last_hash_emit.elapsed() >= Duration::from_millis(100) || idx == 0 {
                last_hash_emit = Instant::now();
                let (elapsed_ms, total_pause_now) = active_elapsed_and_pause_for(&scan_key);
                let hash_pause_delta = total_pause_now.saturating_sub(hash_pause_baseline);
                let hash_active_ms = hash_started_at
                    .elapsed()
                    .saturating_sub(hash_pause_delta)
                    .as_millis() as u64;
                let eta_seconds = if bytes_done > 0 && bytes_total > bytes_done && hash_active_ms >= 300
                {
                    let rate = bytes_done as f64 / (hash_active_ms as f64 / 1000.0);
                    if rate > 0.0 {
                        Some(((bytes_total - bytes_done) as f64 / rate).round() as u64)
                    } else {
                        None
                    }
                } else if idx > 0 && (idx as u64) < items_total && hash_active_ms >= 300 {
                    let per_item = hash_active_ms as f64 / idx as f64;
                    Some(((per_item * (items_total - idx as u64) as f64) / 1000.0).round() as u64)
                } else {
                    None
                };
                update_and_emit(
                    &app,
                    &scan_key,
                    VaultScanProgress {
                        scan_id: scan_key.clone(),
                        source_id: source.id.clone(),
                        source_name: source.name.clone(),
                        location: source.location.clone(),
                        phase: "hashing".into(),
                        paused: false,
                        compute_hashes,
                        dirs_scanned: latest_walk.dirs_scanned,
                        files_seen: latest_walk.files_seen,
                        roms_found: items_total,
                        top_dirs_done: latest_walk.top_dirs_done,
                        top_dirs_total: latest_walk.top_dirs_total,
                        items_done: idx as u64,
                        items_total,
                        bytes_done,
                        bytes_total,
                        elapsed_ms,
                        eta_seconds,
                        current_path: item.rel_path.clone(),
                    },
                );
            }
            let full = root.join(&item.rel_path);
            fs::read(&full)
                .ok()
                .map(|bytes| identity::compute_identity(&bytes, item.platform_id.as_deref()))
        } else {
            None
        };

        bytes_done += item.bytes;
        // A database's name for the file holds while the file is filed where the database lists it.
        let listed = rules
            .known(&item.rel_path, &root.join(&item.rel_path))
            .filter(|m| item.platform_id.as_deref() == Some(m.system.as_str()));
        records.push(VaultItemRecord {
            source_id: item.source_id,
            platform_id: item.platform_id.clone(),
            title: item.title,
            canonical_title: listed.map(|m| m.title.clone()),
            region: None,
            bytes: item.bytes,
            hash_method: id.as_ref().map(|x| x.hash_method),
            raw_crc32: id.as_ref().map(|x| x.raw_crc32.clone()),
            raw_sha256: id.as_ref().map(|x| x.raw_sha256.clone()),
            normalized_crc32: id.as_ref().map(|x| x.normalized_crc32.clone()),
            normalized_sha256: id.as_ref().map(|x| x.normalized_sha256.clone()),
            dat_verified: listed.is_some(),
            updated_at_unix: now,
            system_file: tau_engine::filetypes::is_system_file(&item.rel_path),
            rel_path: item.rel_path,
            internal_id: item.internal_id,
            internal_title: item.internal_title,
            parent_rel_path: None,
            mod_label: None,
            is_recognized: item.is_recognized,
        });
    }

    let (elapsed_saving, _) = active_elapsed_and_pause_for(&scan_key);
    update_and_emit(
        &app,
        &scan_key,
        VaultScanProgress {
            scan_id: scan_key.clone(),
            source_id: source.id.clone(),
            source_name: source.name.clone(),
            location: source.location.clone(),
            phase: "saving".into(),
            paused: false,
            compute_hashes,
            dirs_scanned: latest_walk.dirs_scanned,
            files_seen: latest_walk.files_seen,
            roms_found: items_total,
            top_dirs_done: latest_walk.top_dirs_done,
            top_dirs_total: latest_walk.top_dirs_total,
            items_done: items_total,
            items_total,
            bytes_done: bytes_total,
            bytes_total,
            elapsed_ms: elapsed_saving,
            eta_seconds: Some(0),
            current_path: "Writing local library index…".into(),
        },
    );

    state
        .store
        .vault_replace_source_items(&source.id, &records)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;

    filetype_cmds::unlisted_save(&state, &source.id, &unlisted)?;
    filetype_cmds::discs_save(&state, &source, records.iter().map(|r| r.rel_path.as_str()))?;

    // Auto-link high-confidence mods/hacks/translations while respecting prior manual links.
    if let Ok(saved) = state.store.vault_list_items(None, None) {
        let source_items: Vec<VaultItemRecord> = saved
            .into_iter()
            .filter(|it| it.source_id == source.id)
            .collect();
        let summary = mod_detect::detect_mods_for_items(
            &source_items,
            &ModDetectOptions {
                include_scene_fixes: false,
                include_already_linked: false,
            },
            |it| checksum_oracle_for_source(&source.location, it),
        );
        let high_links: Vec<(String, String, Option<String>)> = summary
            .matches
            .into_iter()
            .filter(|m| m.confidence == ModConfidence::High)
            .map(|m| (m.mod_rel_path, m.parent_rel_path, Some(m.mod_label)))
            .collect();
        if !high_links.is_empty() {
            let _ = state.store.vault_link_mods_batch(&source.id, &high_links);
            if let Ok(refreshed) = state.store.vault_list_items(None, None) {
                records = refreshed
                    .into_iter()
                    .filter(|it| it.source_id == source.id)
                    .collect();
            }
        }
    }

    let (elapsed_done, _) = active_elapsed_and_pause_for(&scan_key);
    update_and_emit(
        &app,
        &scan_key,
        VaultScanProgress {
            scan_id: scan_key.clone(),
            source_id: source.id.clone(),
            source_name: source.name.clone(),
            location: source.location.clone(),
            phase: "done".into(),
            paused: false,
            compute_hashes,
            dirs_scanned: latest_walk.dirs_scanned,
            files_seen: latest_walk.files_seen,
            roms_found: items_total,
            top_dirs_done: latest_walk.top_dirs_done,
            top_dirs_total: latest_walk.top_dirs_total,
            items_done: items_total,
            items_total,
            bytes_done: bytes_total,
            bytes_total,
            elapsed_ms: elapsed_done,
            eta_seconds: Some(0),
            current_path: String::new(),
        },
    );
    Ok(records)
}

#[tauri::command(async)]
pub fn vault_list_items(
    state: tauri::State<'_, HostState>,
    platform_id: Option<String>,
    query: Option<String>,
) -> Result<Vec<VaultItemRecord>, TauError> {
    state
        .store
        .vault_list_items(platform_id.as_deref(), query.as_deref())
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn vault_identify_file(
    path: String,
    platform_id: Option<String>,
    dat_path: Option<String>,
) -> Result<VaultIdentifyResult, TauError> {
    let bytes = fs::read(Path::new(&path))?;
    let id = identity::compute_identity(&bytes, platform_id.as_deref());
    let dat_match = if let Some(dp) = dat_path.as_deref().filter(|s| !s.trim().is_empty()) {
        let xml = fs::read_to_string(Path::new(dp))?;
        let entries = identity::parse_logiqx_dat(&xml);
        identity::match_identity(&entries, &id)
    } else {
        None
    };
    Ok(VaultIdentifyResult {
        identity: id,
        dat_match,
    })
}

#[tauri::command(async)]
pub fn vault_preview_patch(
    base_rom_path: String,
    patch_path: String,
    header_mode: Option<HeaderMode>,
) -> Result<PatchPreview, TauError> {
    let base_bytes = fs::read(Path::new(&base_rom_path))?;
    let patch_bytes = fs::read(Path::new(&patch_path))?;
    let base_name = Path::new(&base_rom_path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rom.bin".into());
    let patch_name = Path::new(&patch_path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "patch".into());
    Ok(patch::preview_patch_with_header(
        &base_bytes,
        &base_name,
        &patch_bytes,
        &patch_name,
        header_mode.unwrap_or_default(),
    ))
}

#[tauri::command(async)]
pub fn vault_preview_patch_chain(
    base_rom_path: String,
    patch_paths: Vec<String>,
    header_modes: Option<Vec<HeaderMode>>,
) -> Result<PatchChainPreview, TauError> {
    let base_bytes = fs::read(Path::new(&base_rom_path))?;
    let base_name = Path::new(&base_rom_path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rom.bin".into());

    let modes = header_modes.unwrap_or_default();
    let mut loaded: Vec<(Vec<u8>, String, HeaderMode)> = Vec::with_capacity(patch_paths.len());
    for (idx, p) in patch_paths.iter().enumerate() {
        let patch_bytes = fs::read(Path::new(p.trim()))?;
        let patch_name = Path::new(p.trim())
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("patch_{}", idx + 1));
        let mode = modes.get(idx).copied().unwrap_or_default();
        loaded.push((patch_bytes, patch_name, mode));
    }
    let refs: Vec<(&[u8], &str, HeaderMode)> = loaded
        .iter()
        .map(|(b, n, m)| (b.as_slice(), n.as_str(), *m))
        .collect();
    Ok(patch::preview_patch_chain(&base_bytes, &base_name, &refs))
}

fn patch_format_label(fmt: PatchFormat) -> String {
    match fmt {
        PatchFormat::Ips => "ips",
        PatchFormat::Ips32 => "ips32",
        PatchFormat::Bps => "bps",
        PatchFormat::Ups => "ups",
        PatchFormat::Xdelta => "xdelta",
        PatchFormat::Ppf => "ppf",
        PatchFormat::ApsN64 => "aps_n64",
        PatchFormat::ApsGba => "aps_gba",
        PatchFormat::Rup => "rup",
        PatchFormat::Unknown => "unknown",
    }
    .to_string()
}

struct StagedPatchOutput {
    preview: PatchPreview,
    patched_bytes: Vec<u8>,
    out_id: ContentIdentity,
    patch_sha256: String,
    patch_name: String,
    out_file_name: String,
    stage: ApprovedTempRoot,
    staged_file: PathBuf,
}

fn validate_out_file_name(raw: &str) -> Result<(), TauError> {
    if raw.is_empty() || raw.contains('/') || raw.contains('\\') || raw.contains("..") {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "output filename cannot contain path separators or traversal".into(),
        });
    }
    Ok(())
}

fn stage_verified_patch_bytes(
    patched_bytes: &[u8],
    out_file_name: &str,
) -> Result<(ContentIdentity, ApprovedTempRoot, PathBuf), TauError> {
    validate_out_file_name(out_file_name)?;
    let out_id = identity::compute_identity(patched_bytes, None);
    let stage = ApprovedTempRoot::new_in_system_temp("tau-patch")?;
    let staged_file = stage.resolve_rel(Path::new(out_file_name))?;
    fs::write(&staged_file, patched_bytes)?;
    let staged_readback = fs::read(&staged_file)?;
    let readback_id = identity::compute_identity(&staged_readback, None);
    if readback_id.raw_sha256 != out_id.raw_sha256 {
        return Err(TauError {
            code: ErrorCode::Io,
            message: "staged patched ROM failed readback verification".into(),
        });
    }
    Ok((out_id, stage, staged_file))
}

/// Puts a finished patched file in `folder` without ever replacing another one: a taken name gets a number. Returns the
/// name it ended up with. Refuses the original's own name, also when only the capitals differ.
fn place_patched(staged: &Path, folder: &Path, name: &str, original: &Path) -> Result<String, TauError> {
    if transfer::same_file(&folder.join(name), original) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "That is the name of the original game. Choose another name for the patched one.".into(),
        });
    }
    let placed = transfer::copy_into(staged, folder, name)?;
    if transfer::same_file(&folder.join(&placed.name), original) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "This patch changes nothing in the game, so no new file was made.".into(),
        });
    }
    Ok(placed.name)
}

fn already_exists(rel: &str) -> TauError {
    TauError { code: ErrorCode::Io, message: format!("Destination already exists: {rel}") }
}

fn apply_and_stage_patch(
    base_bytes: &[u8],
    base_name: &str,
    patch_bytes: &[u8],
    patch_name: &str,
    explicit_out_name: Option<&str>,
    header_mode: HeaderMode,
) -> Result<StagedPatchOutput, TauError> {
    let preview =
        patch::preview_patch_with_header(base_bytes, base_name, patch_bytes, patch_name, header_mode);
    let out_file_name = explicit_out_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| preview.suggested_output_name.clone());

    let (patched_bytes, _) =
        patch::apply_patch_with_header(base_bytes, base_name, patch_bytes, header_mode).map_err(
            |e| TauError {
                code: ErrorCode::Io,
                message: e.0,
            },
        )?;
    let patch_sha256 = identity::compute_identity(patch_bytes, None).raw_sha256;
    let (out_id, stage, staged_file) = stage_verified_patch_bytes(&patched_bytes, &out_file_name)?;

    Ok(StagedPatchOutput {
        preview,
        patched_bytes,
        out_id,
        patch_sha256,
        patch_name: patch_name.to_string(),
        out_file_name,
        stage,
        staged_file,
    })
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn vault_apply_patch(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    base_rom_path: String,
    patch_path: String,
    output_dir: Option<String>,
    output_name: Option<String>,
    source_id: Option<String>,
    parent_rel_path: Option<String>,
    mod_label: Option<String>,
    patch_version: Option<String>,
    mod_author: Option<String>,
    header_mode: Option<HeaderMode>,
) -> Result<DerivationRecipe, TauError> {
    let base_p = Path::new(&base_rom_path);
    let patch_p = Path::new(&patch_path);
    let base_bytes = fs::read(base_p)?;
    let patch_bytes = fs::read(patch_p)?;

    let base_name = base_p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rom.bin".into());
    let patch_name = patch_p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "patch".into());

    let dest_dir: PathBuf = output_dir
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| base_p.parent().map(Path::to_path_buf))
        .ok_or_else(|| TauError {
            code: ErrorCode::InvalidPathReference,
            message: "could not resolve output directory for patched ROM".into(),
        })?;

    let mut staged = apply_and_stage_patch(
        &base_bytes,
        &base_name,
        &patch_bytes,
        &patch_name,
        output_name.as_deref(),
        header_mode.unwrap_or_default(),
    )?;

    let _card_lock = crate::begin_card_write(&app, &dest_dir.to_string_lossy())?;
    staged.out_file_name = place_patched(&staged.staged_file, &dest_dir, &staged.out_file_name, base_p)?;
    let final_path = dest_dir.join(&staged.out_file_name);
    drop(staged.stage);

    let now = unix_now();
    let recipe_id = format!("drv-{now}-{}", staged.out_id.raw_crc32);
    let recipe = DerivationRecipe {
        id: recipe_id.clone(),
        base_rel: base_rom_path.clone(),
        base_sha256: staged.preview.base_sha256.clone(),
        patch_name: staged.patch_name.clone(),
        patch_format: staged.preview.format,
        output_rel: final_path.to_string_lossy().into_owned(),
        output_sha256: staged.out_id.raw_sha256.clone(),
        output_crc32: staged.out_id.raw_crc32.clone(),
        output_bytes: staged.patched_bytes.len() as u64,
        created_at_unix: now,
    };

    state.store.derivation_insert(&recipe).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;

    // If the output lives inside a LocalVault source, automatically index it as a linked mod with full patch lineage.
    if let Ok(sources) = state.store.library_source_list() {
        let matched_src = source_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|sid| sources.iter().find(|s| s.id == sid && s.kind == LibrarySourceKind::LocalVault).cloned())
            .or_else(|| {
                sources
                    .into_iter()
                    .find(|s| s.kind == LibrarySourceKind::LocalVault && final_path.starts_with(Path::new(&s.location)))
            });

        if let Some(src) = matched_src
            && let Ok(out_rel_pb) = final_path.strip_prefix(Path::new(&src.location))
        {
            let out_rel = out_rel_pb.to_string_lossy().replace('\\', "/");
            let base_rel = parent_rel_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    base_p
                        .strip_prefix(Path::new(&src.location))
                        .ok()
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                });
            let clean_label = mod_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| Some("Patch".into()));
            let rules = filetype_cmds::rules(&state, &src.id)?;
            let hdr = filetype_cmds::header(&rules, &out_rel, &staged.patched_bytes);
            let resolved_plat = rules
                .catalog
                .resolve(
                    &out_rel,
                    hdr.as_ref().and_then(|h| h.platform_id.as_deref()),
                    &rules.choices,
                )
                .system
                .or_else(|| system_of_item(&state, &src.id, base_rel.as_deref()));
            let mod_id = identity::compute_identity(&staged.patched_bytes, resolved_plat.as_deref());
            let title = Path::new(&staged.out_file_name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| staged.out_file_name.clone());

            let item = VaultItemRecord {
                source_id: src.id.clone(),
                rel_path: out_rel.clone(),
                platform_id: resolved_plat,
                title: title.clone(),
                canonical_title: None,
                region: hdr.as_ref().and_then(|h| h.region_hint.clone()),
                bytes: staged.patched_bytes.len() as u64,
                hash_method: Some(mod_id.hash_method),
                raw_crc32: Some(mod_id.raw_crc32.clone()),
                raw_sha256: Some(mod_id.raw_sha256.clone()),
                normalized_crc32: Some(mod_id.normalized_crc32),
                normalized_sha256: Some(mod_id.normalized_sha256),
                dat_verified: false,
                updated_at_unix: now,
                internal_id: hdr.as_ref().and_then(|h| h.internal_id.clone()),
                internal_title: hdr.and_then(|h| h.internal_title),
                parent_rel_path: base_rel.clone(),
                mod_label: clean_label.clone(),
                is_recognized: true,
                system_file: tau_engine::filetypes::is_system_file(&out_rel),
            };
            let _ = state.store.vault_upsert_item(&item);

            let resolved_version = patch_version
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| mod_meta::extract_version_from_name(&staged.patch_name))
                .or_else(|| mod_meta::extract_version_from_name(&staged.out_file_name));
            let resolved_author = mod_author
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| mod_meta::extract_author_from_name(&staged.patch_name));

            let mut meta = state
                .store
                .mod_meta_get(&src.id, &out_rel)
                .ok()
                .flatten()
                .unwrap_or_default();
            meta.source_id = src.id.clone();
            meta.rel_path = out_rel.clone();
            if meta.display_name.is_none() {
                meta.display_name = Some(title);
            }
            if meta.category.is_none() {
                meta.category = clean_label;
            }
            if resolved_author.is_some() && meta.author.is_none() {
                meta.author = resolved_author;
            }
            if resolved_version.is_some() {
                meta.version = resolved_version.clone();
            }
            let fmt_str = patch_format_label(staged.preview.format);
            meta.patch_name = Some(staged.patch_name.clone());
            meta.patch_format = Some(fmt_str.clone());
            meta.patch_sha256 = Some(staged.patch_sha256.clone());
            meta.patch_path = Some(patch_path.clone());
            meta.base_rom_rel = base_rel;
            meta.base_rom_crc32 = Some(staged.preview.base_crc32.clone());
            meta.base_rom_sha256 = Some(staged.preview.base_sha256.clone());
            meta.derivation_id = Some(recipe.id.clone());
            meta.patch_history.insert(
                0,
                PatchHistoryEntry {
                    version: resolved_version,
                    patch_name: staged.patch_name.clone(),
                    patch_format: fmt_str,
                    patch_sha256: Some(staged.patch_sha256),
                    output_rel: out_rel,
                    output_crc32: Some(staged.out_id.raw_crc32.clone()),
                    output_sha256: Some(staged.out_id.raw_sha256.clone()),
                    applied_at_unix: now,
                    note: None,
                },
            );
            let _ = state.store.mod_meta_upsert(&meta);
        }
    }

    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("patch-{recipe_id}"),
        kind: ActivityKind::RomPatch,
        title: format!("Patched ROM · {}", staged.out_file_name),
        detail: format!("Applied {} non-destructively (base ROM preserved)", staged.patch_name),
        target_device: None,
        card_label: None,
        stage: DurabilityStage::Verified,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            plan_token: Some(recipe.output_crc32.clone()),
            backup_path: None,
            journal_path: None,
            bytes_written: recipe.output_bytes,
            verified_files: 1,
            flushed_at_unix: Some(now),
            verified_at_unix: Some(now),
            ejected_at_unix: None,
            host_verified_only: true,
        },
    });

    Ok(recipe)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn vault_apply_patch_chain(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    base_rom_path: String,
    patch_paths: Vec<String>,
    header_modes: Option<Vec<HeaderMode>>,
    output_dir: Option<String>,
    output_name: Option<String>,
    source_id: Option<String>,
    parent_rel_path: Option<String>,
    mod_label: Option<String>,
    patch_version: Option<String>,
    mod_author: Option<String>,
) -> Result<DerivationRecipe, TauError> {
    if patch_paths.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Select at least one patch file.".into(),
        });
    }
    let base_p = Path::new(&base_rom_path);
    let base_bytes = fs::read(base_p)?;
    let base_name = base_p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rom.bin".into());
    let base_identity = identity::compute_identity(&base_bytes, None);

    let modes = header_modes.unwrap_or_default();
    let mut loaded: Vec<(Vec<u8>, String, String, HeaderMode)> =
        Vec::with_capacity(patch_paths.len());
    for (idx, p_str) in patch_paths.iter().enumerate() {
        let trimmed = p_str.trim();
        let bytes = fs::read(Path::new(trimmed))?;
        let name = Path::new(trimmed)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("patch_{}", idx + 1));
        let mode = modes.get(idx).copied().unwrap_or_default();
        loaded.push((bytes, name, trimmed.to_string(), mode));
    }

    let refs: Vec<(&[u8], &str, HeaderMode)> = loaded
        .iter()
        .map(|(b, n, _, m)| (b.as_slice(), n.as_str(), *m))
        .collect();
    let chain_prev = patch::preview_patch_chain(&base_bytes, &base_name, &refs);
    let (patched_bytes, step_meta) =
        patch::apply_patch_chain(&base_bytes, &base_name, &refs).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.0,
        })?;

    let out_file_name = output_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| chain_prev.suggested_output_name.clone());

    let dest_dir: PathBuf = output_dir
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| base_p.parent().map(Path::to_path_buf))
        .ok_or_else(|| TauError {
            code: ErrorCode::InvalidPathReference,
            message: "could not resolve output directory for patched ROM".into(),
        })?;

    let (out_id, stage, staged_file) = stage_verified_patch_bytes(&patched_bytes, &out_file_name)?;
    let _card_lock = crate::begin_card_write(&app, &dest_dir.to_string_lossy())?;
    let out_file_name = place_patched(&staged_file, &dest_dir, &out_file_name, base_p)?;
    let final_path = dest_dir.join(&out_file_name);
    drop(stage);

    let now = unix_now();
    let recipe_id = format!("drv-{now}-{}", out_id.raw_crc32);
    let last_format = step_meta
        .last()
        .map(|s| s.format)
        .unwrap_or(PatchFormat::Unknown);
    let combined_patch_name = loaded
        .iter()
        .map(|(_, n, _, _)| n.as_str())
        .collect::<Vec<_>>()
        .join(" -> ");

    let recipe = DerivationRecipe {
        id: recipe_id.clone(),
        base_rel: base_rom_path.clone(),
        base_sha256: base_identity.raw_sha256.clone(),
        patch_name: combined_patch_name.clone(),
        patch_format: last_format,
        output_rel: final_path.to_string_lossy().into_owned(),
        output_sha256: out_id.raw_sha256.clone(),
        output_crc32: out_id.raw_crc32.clone(),
        output_bytes: patched_bytes.len() as u64,
        created_at_unix: now,
    };
    state.store.derivation_insert(&recipe).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;

    if let Ok(sources) = state.store.library_source_list() {
        let matched_src = source_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|sid| {
                sources
                    .iter()
                    .find(|s| s.id == sid && s.kind == LibrarySourceKind::LocalVault)
                    .cloned()
            })
            .or_else(|| {
                sources
                    .into_iter()
                    .find(|s| s.kind == LibrarySourceKind::LocalVault && final_path.starts_with(Path::new(&s.location)))
            });

        if let Some(src) = matched_src
            && let Ok(out_rel_pb) = final_path.strip_prefix(Path::new(&src.location))
        {
            let out_rel = out_rel_pb.to_string_lossy().replace('\\', "/");
            let base_rel = parent_rel_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    base_p
                        .strip_prefix(Path::new(&src.location))
                        .ok()
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                });
            let clean_label = mod_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| Some("Patch".into()));
            let rules = filetype_cmds::rules(&state, &src.id)?;
            let hdr = filetype_cmds::header(&rules, &out_rel, &patched_bytes);
            let resolved_plat = rules
                .catalog
                .resolve(
                    &out_rel,
                    hdr.as_ref().and_then(|h| h.platform_id.as_deref()),
                    &rules.choices,
                )
                .system
                .or_else(|| system_of_item(&state, &src.id, base_rel.as_deref()));
            let mod_id = identity::compute_identity(&patched_bytes, resolved_plat.as_deref());
            let title = Path::new(&out_file_name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| out_file_name.clone());

            let item = VaultItemRecord {
                source_id: src.id.clone(),
                rel_path: out_rel.clone(),
                platform_id: resolved_plat,
                title: title.clone(),
                canonical_title: None,
                region: hdr.as_ref().and_then(|h| h.region_hint.clone()),
                bytes: patched_bytes.len() as u64,
                hash_method: Some(mod_id.hash_method),
                raw_crc32: Some(mod_id.raw_crc32),
                raw_sha256: Some(mod_id.raw_sha256),
                normalized_crc32: Some(mod_id.normalized_crc32),
                normalized_sha256: Some(mod_id.normalized_sha256),
                dat_verified: false,
                updated_at_unix: now,
                internal_id: hdr.as_ref().and_then(|h| h.internal_id.clone()),
                internal_title: hdr.and_then(|h| h.internal_title),
                parent_rel_path: base_rel.clone(),
                mod_label: clean_label.clone(),
                is_recognized: true,
                system_file: tau_engine::filetypes::is_system_file(&out_rel),
            };
            let _ = state.store.vault_upsert_item(&item);

            let last_patch_name = loaded.last().map(|(_, n, _, _)| n.clone()).unwrap_or_default();
            let last_patch_path = loaded.last().map(|(_, _, p, _)| p.clone());
            let last_patch_sha = loaded
                .last()
                .map(|(b, _, _, _)| identity::compute_identity(b, None).raw_sha256);

            let resolved_version = patch_version
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| mod_meta::extract_version_from_name(&last_patch_name))
                .or_else(|| mod_meta::extract_version_from_name(&out_file_name));
            let resolved_author = mod_author
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .or_else(|| mod_meta::extract_author_from_name(&last_patch_name));

            let mut meta = state
                .store
                .mod_meta_get(&src.id, &out_rel)
                .ok()
                .flatten()
                .unwrap_or_default();
            meta.source_id = src.id.clone();
            meta.rel_path = out_rel.clone();
            if meta.display_name.is_none() {
                meta.display_name = Some(title);
            }
            if meta.category.is_none() {
                meta.category = clean_label;
            }
            if resolved_author.is_some() && meta.author.is_none() {
                meta.author = resolved_author;
            }
            if resolved_version.is_some() {
                meta.version = resolved_version.clone();
            }
            meta.patch_name = Some(combined_patch_name.clone());
            meta.patch_format = Some(patch_format_label(last_format));
            meta.patch_sha256 = last_patch_sha;
            meta.patch_path = last_patch_path;
            meta.base_rom_rel = base_rel;
            meta.base_rom_crc32 = Some(base_identity.raw_crc32.clone());
            meta.base_rom_sha256 = Some(base_identity.raw_sha256.clone());
            meta.derivation_id = Some(recipe.id.clone());

            for (idx, ((p_bytes, p_name, _, _), smeta)) in
                loaded.iter().zip(step_meta.iter()).enumerate()
            {
                let step_sha = identity::compute_identity(p_bytes, None).raw_sha256;
                let step_ver = mod_meta::extract_version_from_name(p_name)
                    .or_else(|| if idx + 1 == loaded.len() { resolved_version.clone() } else { None });
                meta.patch_history.insert(
                    0,
                    PatchHistoryEntry {
                        version: step_ver,
                        patch_name: p_name.clone(),
                        patch_format: patch_format_label(smeta.format),
                        patch_sha256: Some(step_sha),
                        output_rel: out_rel.clone(),
                        output_crc32: if idx + 1 == loaded.len() {
                            Some(out_id.raw_crc32.clone())
                        } else {
                            None
                        },
                        output_sha256: if idx + 1 == loaded.len() {
                            Some(out_id.raw_sha256.clone())
                        } else {
                            None
                        },
                        applied_at_unix: now,
                        note: Some(format!("Chain step {} of {}", idx + 1, loaded.len())),
                    },
                );
            }
            let _ = state.store.mod_meta_upsert(&meta);
        }
    }

    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("patch-chain-{recipe_id}"),
        kind: ActivityKind::RomPatch,
        title: format!("Stacked Patch · {}", out_file_name),
        detail: format!(
            "Applied {} patches in sequence ({combined_patch_name})",
            loaded.len()
        ),
        target_device: None,
        card_label: None,
        stage: DurabilityStage::Verified,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            plan_token: Some(recipe.output_crc32.clone()),
            backup_path: None,
            journal_path: None,
            bytes_written: recipe.output_bytes,
            verified_files: 1,
            flushed_at_unix: Some(now),
            verified_at_unix: Some(now),
            ejected_at_unix: None,
            host_verified_only: true,
        },
    });

    Ok(recipe)
}

#[tauri::command(async)]
pub fn vault_list_derivations(
    state: tauri::State<'_, HostState>,
    base_sha256: Option<String>,
) -> Result<Vec<DerivationRecipe>, TauError> {
    state
        .store
        .derivation_list(base_sha256.as_deref())
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn vault_plan_bound_move(
    root_dir: String,
    from_rel: String,
    to_rel: String,
) -> Result<BoundMovePlan, TauError> {
    let root = Path::new(&root_dir);
    let mut related = Vec::new();
    collect_rel_paths(root, root, &mut related)?;
    Ok(bound_artifacts::plan_bound_move(
        &from_rel, &to_rel, &related,
    ))
}

fn collect_rel_paths(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), TauError> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_rel_paths(root, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Vault File Operations, Mods, Internal ID Identification & Folder Reorg
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize)]
pub struct VaultInternalIdentifyResult {
    pub item: VaultItemRecord,
    pub header: Option<RomHeaderInfo>,
    pub hasheous_title: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VaultReorgMove {
    pub old_rel_path: String,
    pub new_rel_path: String,
    pub platform_id: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct VaultReorgPlan {
    pub source_id: String,
    pub moves: Vec<VaultReorgMove>,
    pub skipped: usize,
    pub empty_dirs_to_prune: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct VaultReorgReport {
    pub moved: usize,
    pub skipped: usize,
    pub pruned_dirs: usize,
}

fn validate_rel_path(rel: &str) -> Result<PathBuf, TauError> {
    let clean = rel.trim().replace('\\', "/");
    if clean.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Relative file path cannot be empty.".into(),
        });
    }
    let p = Path::new(&clean);
    if p.is_absolute() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Relative path must stay inside the vault folder.".into(),
        });
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => {
                return Err(TauError {
                    code: ErrorCode::InvalidPathReference,
                    message: format!("Disallowed path segment in '{clean}'."),
                });
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Relative file path cannot be empty.".into(),
        });
    }
    if matches!(
        out.components().next(),
        Some(Component::Normal(s)) if s == ".tau-trash"
    ) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Quarantined files in .tau-trash must be restored or purged via Trash.".into(),
        });
    }
    Ok(out)
}

fn find_source(state: &HostState, source_id: &str) -> Result<LibrarySourceConfig, TauError> {
    let sources = state.store.library_source_list().map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    sources
        .into_iter()
        .find(|s| s.id == source_id)
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Unknown library source: {source_id}"),
        })
}

/// The system of an indexed file, for something made from it.
fn system_of_item(state: &HostState, source_id: &str, rel_path: Option<&str>) -> Option<String> {
    find_vault_item(state, source_id, rel_path?).ok()?.platform_id
}

fn find_vault_item(
    state: &HostState,
    source_id: &str,
    rel_path: &str,
) -> Result<VaultItemRecord, TauError> {
    let items = state
        .store
        .vault_list_items(None, None)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    items
        .into_iter()
        .find(|it| it.source_id == source_id && it.rel_path == rel_path)
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Vault item not found: {rel_path}"),
        })
}

fn sanitize_filename_segment(raw: &str) -> Result<String, TauError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed == "."
        || trimmed == ".."
    {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Invalid filename.".into(),
        });
    }
    Ok(trimmed.to_string())
}

fn sanitize_stem_for_path(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            other => other,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModLinkApply {
    pub mod_rel_path: String,
    pub parent_rel_path: String,
    pub mod_label: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct VaultModDetectResult {
    pub source_id: String,
    pub summary: ModDetectSummary,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct VaultModPatchUpdateResult {
    pub updated_item: VaultItemRecord,
    pub recipe: DerivationRecipe,
    pub metadata: ModMetadataRecord,
    pub previous_rel_path: String,
    pub archived_backup_path: Option<String>,
}

#[tauri::command(async)]
pub fn vault_mod_meta_list(
    state: tauri::State<'_, HostState>,
    source_id: Option<String>,
) -> Result<Vec<ModMetadataRecord>, TauError> {
    state
        .store
        .mod_meta_list(source_id.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn vault_mod_meta_upsert(
    state: tauri::State<'_, HostState>,
    metadata: ModMetadataRecord,
) -> Result<ModMetadataRecord, TauError> {
    let mut rec = metadata;
    rec.source_id = rec.source_id.trim().to_string();
    rec.rel_path = rec.rel_path.trim().to_string();
    state.store.mod_meta_upsert(&rec).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    Ok(rec)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn vault_update_mod_patch(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    source_id: String,
    mod_rel_path: String,
    new_patch_path: String,
    new_version: Option<String>,
    output_name: Option<String>,
    replace_existing: bool,
    update_note: Option<String>,
    header_mode: Option<HeaderMode>,
) -> Result<VaultModPatchUpdateResult, TauError> {
    let src = find_source(&state, source_id.trim())?;
    if src.kind != LibrarySourceKind::LocalVault {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Patch updates require a Local Vault source.".into(),
        });
    }
    let mod_item = find_vault_item(&state, &src.id, mod_rel_path.trim())?;
    let parent_rel = mod_item.parent_rel_path.clone().ok_or_else(|| TauError {
        code: ErrorCode::InvalidPathReference,
        message: "This mod has no linked clean base ROM. Link a clean base ROM first before applying a patch update.".into(),
    })?;
    let parent_item = find_vault_item(&state, &src.id, &parent_rel)?;

    let root = Path::new(&src.location);
    let parent_abs = root.join(validate_rel_path(&parent_item.rel_path)?);
    if !parent_abs.is_file() {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("Clean base ROM missing on disk: {}", parent_item.rel_path),
        });
    }
    let mod_abs = root.join(validate_rel_path(&mod_item.rel_path)?);
    let patch_p = Path::new(new_patch_path.trim());
    if !patch_p.is_file() {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("Patch file not found: {new_patch_path}"),
        });
    }

    let base_bytes = fs::read(&parent_abs)?;
    let patch_bytes = fs::read(patch_p)?;
    let new_patch_sha = identity::compute_identity(&patch_bytes, None).raw_sha256;

    let mut existing_meta = state
        .store
        .mod_meta_get(&src.id, &mod_item.rel_path)
        .ok()
        .flatten()
        .unwrap_or_else(|| ModMetadataRecord {
            source_id: src.id.clone(),
            rel_path: mod_item.rel_path.clone(),
            display_name: Some(mod_item.title.clone()),
            category: mod_item.mod_label.clone(),
            ..ModMetadataRecord::default()
        });

    if existing_meta.patch_sha256.as_deref() == Some(new_patch_sha.as_str()) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "This exact patch file (matching SHA-256) is already applied to this mod.".into(),
        });
    }

    let base_name = parent_abs
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "base.bin".into());
    let patch_name = patch_p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "patch".into());

    let staged = apply_and_stage_patch(
        &base_bytes,
        &base_name,
        &patch_bytes,
        &patch_name,
        output_name.as_deref(),
        header_mode.unwrap_or_default(),
    )?;

    let dest_dir = mod_abs
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let dest_abs = dest_dir.join(&staged.out_file_name);
    if dest_abs == parent_abs || transfer::same_file(&dest_abs, &parent_abs) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Refusing to overwrite the clean base ROM file.".into(),
        });
    }
    let new_rel = dest_abs
        .strip_prefix(root)
        .map_err(|_| TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Destination must remain inside the library vault.".into(),
        })?
        .to_string_lossy()
        .replace('\\', "/");

    let _card_lock = crate::begin_card_write(&app, &dest_dir.to_string_lossy())?;
    let now = unix_now();
    let mut archived_backup_path: Option<String> = None;

    let replaces = replace_existing && mod_abs.is_file();
    if fs::symlink_metadata(&dest_abs).is_ok() && !(replaces && transfer::same_file(&mod_abs, &dest_abs)) {
        return Err(already_exists(&new_rel));
    }
    if replaces {
        let old_fname = mod_abs
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "previous-mod.bin".into());
        let backup_abs = dest_dir.join(".tau-previous").join(format!("{now}-{old_fname}"));
        // The new version is complete before the old one moves.
        transfer::replace_keeping(&staged.staged_file, &mod_abs, &dest_abs, &backup_abs)?;
        archived_backup_path = Some(backup_abs.to_string_lossy().into_owned());
    } else {
        transfer::copy_into(&staged.staged_file, &dest_dir, &staged.out_file_name)?;
    }
    drop(staged.stage);

    let eff_plat = mod_item
        .platform_id
        .clone()
        .or_else(|| parent_item.platform_id.clone());
    let hdr = rom_header::inspect_rom_header(&staged.patched_bytes, eff_plat.as_deref());
    let resolved_plat = eff_plat.or_else(|| hdr.as_ref().and_then(|h| h.platform_id.clone()));
    let new_identity = identity::compute_identity(&staged.patched_bytes, resolved_plat.as_deref());
    let new_title = Path::new(&staged.out_file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| staged.out_file_name.clone());

    if replace_existing && new_rel != mod_item.rel_path {
        state
            .store
            .vault_rename_item(&src.id, &mod_item.rel_path, &new_rel, &new_title)
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;
    }

    let updated_item = VaultItemRecord {
        source_id: src.id.clone(),
        rel_path: new_rel.clone(),
        platform_id: resolved_plat,
        title: new_title.clone(),
        canonical_title: None,
        region: hdr.as_ref().and_then(|h| h.region_hint.clone()).or(mod_item.region),
        bytes: staged.patched_bytes.len() as u64,
        hash_method: Some(new_identity.hash_method),
        raw_crc32: Some(new_identity.raw_crc32.clone()),
        raw_sha256: Some(new_identity.raw_sha256.clone()),
        normalized_crc32: Some(new_identity.normalized_crc32),
        normalized_sha256: Some(new_identity.normalized_sha256),
        dat_verified: false,
        updated_at_unix: now,
        internal_id: hdr.as_ref().and_then(|h| h.internal_id.clone()).or(mod_item.internal_id),
        internal_title: hdr.and_then(|h| h.internal_title).or(mod_item.internal_title),
        parent_rel_path: Some(parent_rel.clone()),
        mod_label: mod_item.mod_label.clone(),
        is_recognized: true,
        system_file: tau_engine::filetypes::is_system_file(&new_rel),
    };
    state
        .store
        .vault_upsert_item(&updated_item)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;

    let recipe_id = format!("drv-{now}-{}", staged.out_id.raw_crc32);
    let recipe = DerivationRecipe {
        id: recipe_id.clone(),
        base_rel: parent_abs.to_string_lossy().into_owned(),
        base_sha256: staged.preview.base_sha256.clone(),
        patch_name: staged.patch_name.clone(),
        patch_format: staged.preview.format,
        output_rel: dest_abs.to_string_lossy().into_owned(),
        output_sha256: staged.out_id.raw_sha256.clone(),
        output_crc32: staged.out_id.raw_crc32.clone(),
        output_bytes: staged.patched_bytes.len() as u64,
        created_at_unix: now,
    };
    state.store.derivation_insert(&recipe).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;

    let resolved_version = new_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| mod_meta::extract_version_from_name(&staged.patch_name))
        .or_else(|| mod_meta::extract_version_from_name(&staged.out_file_name));
    let fmt_str = patch_format_label(staged.preview.format);
    let clean_note = update_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    existing_meta.source_id = src.id.clone();
    existing_meta.rel_path = new_rel.clone();
    if existing_meta.display_name.is_none() {
        existing_meta.display_name = Some(new_title);
    }
    if existing_meta.author.is_none() {
        existing_meta.author = mod_meta::extract_author_from_name(&staged.patch_name);
    }
    existing_meta.version = resolved_version.clone().or(existing_meta.version);
    existing_meta.patch_name = Some(staged.patch_name.clone());
    existing_meta.patch_format = Some(fmt_str.clone());
    existing_meta.patch_sha256 = Some(staged.patch_sha256.clone());
    existing_meta.patch_path = Some(new_patch_path.trim().to_string());
    existing_meta.base_rom_rel = Some(parent_rel);
    existing_meta.base_rom_crc32 = Some(staged.preview.base_crc32.clone());
    existing_meta.base_rom_sha256 = Some(staged.preview.base_sha256.clone());
    existing_meta.derivation_id = Some(recipe.id.clone());
    existing_meta.patch_history.insert(
        0,
        PatchHistoryEntry {
            version: resolved_version,
            patch_name: staged.patch_name.clone(),
            patch_format: fmt_str,
            patch_sha256: Some(staged.patch_sha256),
            output_rel: new_rel.clone(),
            output_crc32: Some(staged.out_id.raw_crc32.clone()),
            output_sha256: Some(staged.out_id.raw_sha256.clone()),
            applied_at_unix: now,
            note: clean_note,
        },
    );
    state
        .store
        .mod_meta_upsert(&existing_meta)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;

    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("patch-upd-{recipe_id}"),
        kind: ActivityKind::RomPatch,
        title: format!("Updated Mod Patch · {}", staged.out_file_name),
        detail: format!("Re-patched clean base ROM with {}", staged.patch_name),
        target_device: None,
        card_label: None,
        stage: DurabilityStage::Verified,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            plan_token: Some(recipe.output_crc32.clone()),
            backup_path: archived_backup_path.clone(),
            journal_path: None,
            bytes_written: recipe.output_bytes,
            verified_files: 1,
            flushed_at_unix: Some(now),
            verified_at_unix: Some(now),
            ejected_at_unix: None,
            host_verified_only: true,
        },
    });

    Ok(VaultModPatchUpdateResult {
        updated_item,
        recipe,
        metadata: existing_meta,
        previous_rel_path: mod_item.rel_path,
        archived_backup_path,
    })
}

/// Reverts a PPF 3.0 modded ROM/disc image using embedded undo records, writing the restored file
/// non-destructively alongside the mod and registering it in the Local Vault.
#[tauri::command(async)]
pub fn vault_revert_ppf_mod(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    source_id: String,
    mod_rel_path: String,
    ppf_patch_path: String,
    output_name: Option<String>,
) -> Result<DerivationRecipe, TauError> {
    let src = find_source(&state, source_id.trim())?;
    if src.kind != LibrarySourceKind::LocalVault {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "PPF revert requires a Local Vault source.".into(),
        });
    }
    let mod_item = find_vault_item(&state, &src.id, mod_rel_path.trim())?;
    let root = Path::new(&src.location);
    let mod_abs = root.join(validate_rel_path(&mod_item.rel_path)?);
    if !mod_abs.is_file() {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("Modded file missing on disk: {}", mod_item.rel_path),
        });
    }
    let patch_p = Path::new(ppf_patch_path.trim());
    if !patch_p.is_file() {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("PPF file not found: {ppf_patch_path}"),
        });
    }

    let mod_bytes = fs::read(&mod_abs)?;
    let patch_bytes = fs::read(patch_p)?;
    if !patch::ppf_has_undo(&patch_bytes) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "This PPF file does not contain PPF 3.0 undo records.".into(),
        });
    }

    let mod_id = identity::compute_identity(&mod_bytes, None);
    let reverted_bytes = patch::apply_ppf_undo(&mod_bytes, &patch_bytes).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.0,
    })?;

    let mod_ext = mod_abs
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("bin");
    let mod_stem = mod_abs
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".into());
    let default_name = format!("{mod_stem} (Reverted).{mod_ext}");
    let out_file_name = output_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or(default_name);

    let dest_dir = mod_abs
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let final_path = dest_dir.join(&out_file_name);
    if final_path == mod_abs || transfer::same_file(&final_path, &mod_abs) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Refusing to overwrite the modded source file during PPF revert.".into(),
        });
    }
    if final_path.exists() {
        return Err(TauError {
            code: ErrorCode::Io,
            message: format!("Destination already exists: {out_file_name}"),
        });
    }

    let (out_id, stage, staged_file) = stage_verified_patch_bytes(&reverted_bytes, &out_file_name)?;
    let _card_lock = crate::begin_card_write(&app, &dest_dir.to_string_lossy())?;
    transfer::copy_into(&staged_file, &dest_dir, &out_file_name)?;
    drop(stage);

    let out_rel = final_path
        .strip_prefix(root)
        .map_err(|_| TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Restored output must remain inside the library vault.".into(),
        })?
        .to_string_lossy()
        .replace('\\', "/");

    let now = unix_now();
    let patch_name = patch_p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "undo.ppf".into());
    let eff_plat = mod_item.platform_id.clone();
    let hdr = rom_header::inspect_rom_header(&reverted_bytes, eff_plat.as_deref());
    let resolved_plat = eff_plat.or_else(|| hdr.as_ref().and_then(|h| h.platform_id.clone()));
    let full_id = identity::compute_identity(&reverted_bytes, resolved_plat.as_deref());
    let title = Path::new(&out_file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| out_file_name.clone());

    let restored_item = VaultItemRecord {
        source_id: src.id.clone(),
        system_file: tau_engine::filetypes::is_system_file(&out_rel),
        rel_path: out_rel,
        platform_id: resolved_plat,
        title,
        canonical_title: None,
        region: hdr.as_ref().and_then(|h| h.region_hint.clone()).or(mod_item.region),
        bytes: reverted_bytes.len() as u64,
        hash_method: Some(full_id.hash_method),
        raw_crc32: Some(full_id.raw_crc32),
        raw_sha256: Some(full_id.raw_sha256),
        normalized_crc32: Some(full_id.normalized_crc32),
        normalized_sha256: Some(full_id.normalized_sha256),
        dat_verified: false,
        updated_at_unix: now,
        internal_id: hdr.as_ref().and_then(|h| h.internal_id.clone()),
        internal_title: hdr.and_then(|h| h.internal_title),
        parent_rel_path: None,
        mod_label: None,
        is_recognized: true,
    };
    let _ = state.store.vault_upsert_item(&restored_item);

    let recipe_id = format!("drv-undo-{now}-{}", out_id.raw_crc32);
    let recipe = DerivationRecipe {
        id: recipe_id.clone(),
        base_rel: mod_abs.to_string_lossy().into_owned(),
        base_sha256: mod_id.raw_sha256,
        patch_name: format!("Revert {patch_name}"),
        patch_format: PatchFormat::Ppf,
        output_rel: final_path.to_string_lossy().into_owned(),
        output_sha256: out_id.raw_sha256,
        output_crc32: out_id.raw_crc32,
        output_bytes: reverted_bytes.len() as u64,
        created_at_unix: now,
    };
    state.store.derivation_insert(&recipe).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;

    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("patch-undo-{recipe_id}"),
        kind: ActivityKind::RomPatch,
        title: format!("Reverted PPF3 Patch · {out_file_name}"),
        detail: format!("Restored clean image using undo records in {patch_name}"),
        target_device: None,
        card_label: None,
        stage: DurabilityStage::Verified,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            plan_token: Some(recipe.output_crc32.clone()),
            backup_path: None,
            journal_path: None,
            bytes_written: recipe.output_bytes,
            verified_files: 1,
            flushed_at_unix: Some(now),
            verified_at_unix: Some(now),
            ejected_at_unix: None,
            host_verified_only: true,
        },
    });

    Ok(recipe)
}

fn checksum_oracle_for_source(source_location: &str, item: &VaultItemRecord) -> Option<bool> {
    if item.bytes == 0 || item.bytes > 16 * 1024 * 1024 {
        return None;
    }
    let plat = item.platform_id.as_deref()?;
    let canon = platforms::library_family(plat);
    if !matches!(canon.as_str(), "snes" | "gb" | "gbc" | "genesis" | "32x") {
        return None;
    }
    let rel_pb = validate_rel_path(&item.rel_path).ok()?;
    let abs = Path::new(source_location).join(rel_pb);
    let bytes = fs::read(abs).ok()?;
    rom_header::verify_rom_checksum(&bytes, Some(plat))
}

fn run_mod_detection_for_source(
    state: &HostState,
    src: &LibrarySourceConfig,
    platform_id: Option<&str>,
    include_scene_fixes: bool,
) -> Result<ModDetectSummary, TauError> {
    let all = state
        .store
        .vault_list_items(None, None)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    let want_plat = platform_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(platforms::library_family);

    let mut scoped: Vec<VaultItemRecord> = all
        .into_iter()
        .filter(|it| it.source_id == src.id)
        .filter(|it| match want_plat.as_deref() {
            Some(wp) => it
                .platform_id
                .as_deref()
                .is_some_and(|p| platforms::library_family(p) == wp),
            None => true,
        })
        .collect();

    // On-the-fly header backfill for vaults scanned before binary header upgrades.
    if src.kind == LibrarySourceKind::LocalVault {
        let root = Path::new(&src.location);
        let rules = filetype_cmds::rules(state, &src.id)?;
        for it in &mut scoped {
            if it.internal_id.is_some() {
                continue;
            }
            let Ok(rel_pb) = validate_rel_path(&it.rel_path) else {
                continue;
            };
            let abs = root.join(rel_pb);
            let Ok(mut f) = fs::File::open(&abs) else {
                continue;
            };
            let mut buf = vec![0u8; 65536];
            let Ok(n) = f.read(&mut buf) else {
                continue;
            };
            if let Some(hdr) = rom_header::inspect_rom_header(&buf[..n], it.platform_id.as_deref()) {
                filetype_cmds::settle(state, &rules, src, it)?;
                if hdr.internal_id.is_some() || hdr.internal_title.is_some() {
                    let _ = state.store.vault_update_internal_meta(
                        &src.id,
                        &it.rel_path,
                        hdr.internal_id.as_deref(),
                        hdr.internal_title.as_deref(),
                        None,
                        None,
                        it.dat_verified,
                    );
                    if it.internal_id.is_none() {
                        it.internal_id = hdr.internal_id;
                    }
                    if it.internal_title.is_none() {
                        it.internal_title = hdr.internal_title;
                    }
                }
            }
        }
    }

    let summary = mod_detect::detect_mods_for_items(
        &scoped,
        &ModDetectOptions {
            include_scene_fixes,
            include_already_linked: false,
        },
        |it| checksum_oracle_for_source(&src.location, it),
    );
    Ok(summary)
}

#[tauri::command(async)]
pub fn vault_detect_mods(
    state: tauri::State<'_, HostState>,
    source_id: String,
    platform_id: Option<String>,
    include_scene_fixes: bool,
) -> Result<VaultModDetectResult, TauError> {
    let src = find_source(&state, source_id.trim())?;
    let summary =
        run_mod_detection_for_source(&state, &src, platform_id.as_deref(), include_scene_fixes)?;
    Ok(VaultModDetectResult {
        source_id: src.id,
        summary,
    })
}

#[tauri::command(async)]
pub fn vault_apply_detected_mods(
    state: tauri::State<'_, HostState>,
    source_id: String,
    links: Vec<ModLinkApply>,
) -> Result<usize, TauError> {
    let src = find_source(&state, source_id.trim())?;
    let pairs: Vec<(String, String, Option<String>)> = links
        .into_iter()
        .filter(|l| !l.mod_rel_path.trim().is_empty() && !l.parent_rel_path.trim().is_empty())
        .map(|l| {
            let lbl = l
                .mod_label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            (
                l.mod_rel_path.trim().to_string(),
                l.parent_rel_path.trim().to_string(),
                lbl,
            )
        })
        .collect();
    state
        .store
        .vault_link_mods_batch(&src.id, &pairs)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn vault_rename_file(
    state: tauri::State<'_, HostState>,
    source_id: String,
    rel_path: String,
    new_filename: String,
) -> Result<VaultItemRecord, TauError> {
    let src = find_source(&state, source_id.trim())?;
    let mut item = find_vault_item(&state, &src.id, rel_path.trim())?;
    let clean_name = sanitize_filename_segment(&new_filename)?;
    let old_rel_pb = validate_rel_path(&item.rel_path)?;
    let new_rel_pb = match old_rel_pb.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(&clean_name),
        _ => PathBuf::from(&clean_name),
    };
    let new_rel = new_rel_pb.to_string_lossy().replace('\\', "/");
    let discs = filetype_cmds::discs(&state)?;
    if new_rel != item.rel_path
        && let Some(message) = filetype_cmds::disc_block(&discs, &src.id, &item.rel_path, true)
    {
        return Err(TauError { code: ErrorCode::InvalidPathReference, message });
    }
    if new_rel != item.rel_path && src.kind == LibrarySourceKind::LocalVault {
        let root = Path::new(&src.location);
        let old_abs = root.join(&old_rel_pb);
        let new_abs = root.join(&new_rel_pb);
        if !old_abs.is_file() {
            return Err(TauError {
                code: ErrorCode::NotFound,
                message: format!("Source file missing on disk: {}", item.rel_path),
            });
        }
        if new_abs.exists() {
            return Err(TauError {
                code: ErrorCode::Io,
                message: format!("Destination already exists: {new_rel}"),
            });
        }
        fs::rename(&old_abs, &new_abs).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: format!("Failed to rename file: {e}"),
        })?;
    }

    let new_title = Path::new(&clean_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| clean_name.clone());

    state
        .store
        .vault_rename_item(&src.id, &item.rel_path, &new_rel, &new_title)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    if filetype_cmds::disc_named_by(&discs, &src.id, &item.rel_path).is_some() {
        filetype_cmds::discs_refresh(&state, &src)?;
    }
    item.rel_path = new_rel;
    item.title = new_title;
    item.updated_at_unix = unix_now();
    Ok(item)
}

#[tauri::command(async)]
pub fn vault_move_to_platform(
    state: tauri::State<'_, HostState>,
    source_id: String,
    rel_paths: Vec<String>,
    target_platform_id: String,
    move_on_disk: bool,
) -> Result<Vec<VaultItemRecord>, TauError> {
    let src = find_source(&state, source_id.trim())?;
    let plat_lc = target_platform_id.trim().to_ascii_lowercase();
    if plat_lc.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Choose a target platform.".into(),
        });
    }
    let canon_plat = platforms::find(&plat_lc)
        .map(|p| p.id.to_string())
        .unwrap_or(plat_lc);

    let mut updated = Vec::new();
    if move_on_disk {
        let discs = filetype_cmds::discs(&state)?;
        if let Some(message) = rel_paths
            .iter()
            .find_map(|rel| filetype_cmds::disc_block(&discs, &src.id, rel.trim(), false))
        {
            return Err(TauError { code: ErrorCode::InvalidPathReference, message });
        }
    }
    for rel in rel_paths {
        let mut item = find_vault_item(&state, &src.id, rel.trim())?;
        let fname = Path::new(&item.rel_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&item.rel_path)
            .to_string();
        let target_rel = if move_on_disk && src.kind == LibrarySourceKind::LocalVault {
            let candidate = format!("{canon_plat}/{fname}");
            let old_rel_pb = validate_rel_path(&item.rel_path)?;
            let new_rel_pb = validate_rel_path(&candidate)?;
            if old_rel_pb != new_rel_pb {
                let root = Path::new(&src.location);
                let old_abs = root.join(&old_rel_pb);
                let new_abs = root.join(&new_rel_pb);
                if let Some(parent) = new_abs.parent() {
                    fs::create_dir_all(parent).map_err(|e| TauError {
                        code: ErrorCode::Io,
                        message: e.to_string(),
                    })?;
                }
                if new_abs.exists() {
                    return Err(TauError {
                        code: ErrorCode::Io,
                        message: format!("Destination already exists: {candidate}"),
                    });
                }
                if old_abs.is_file() {
                    fs::rename(&old_abs, &new_abs).map_err(|e| TauError {
                        code: ErrorCode::Io,
                        message: format!("Failed to move file on disk: {e}"),
                    })?;
                }
            }
            candidate
        } else {
            item.rel_path.clone()
        };

        state
            .store
            .vault_move_item(&src.id, &item.rel_path, &target_rel, Some(&canon_plat), true)
            .and_then(|()| {
                state
                    .store
                    .file_system_choice_set(&src.id, &target_rel, Some(&canon_plat))
            })
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;

        item.rel_path = target_rel;
        item.platform_id = Some(canon_plat.clone());
        item.is_recognized = true;
        item.updated_at_unix = unix_now();
        updated.push(item);
    }
    Ok(updated)
}

#[tauri::command(async)]
pub fn vault_import_files(
    state: tauri::State<'_, HostState>,
    source_id: String,
    source_paths: Vec<String>,
    target_platform_id: Option<String>,
) -> Result<Vec<VaultItemRecord>, TauError> {
    let src = find_source(&state, source_id.trim())?;
    if src.kind != LibrarySourceKind::LocalVault {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Imports are only supported into local vault sources.".into(),
        });
    }
    let root = Path::new(&src.location);
    let hint_plat = target_platform_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|p| {
            platforms::find(p)
                .map(|spec| spec.id.to_string())
                .unwrap_or_else(|| p.to_ascii_lowercase())
        });

    let rules = filetype_cmds::rules(&state, &src.id)?;
    let mut imported = Vec::new();
    let now = unix_now();
    for raw_src in source_paths {
        let src_path = Path::new(raw_src.trim());
        if !src_path.is_file() {
            continue;
        }
        let fname = src_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| TauError {
                code: ErrorCode::InvalidPathReference,
                message: format!("Invalid source filename: {raw_src}"),
            })?
            .to_string();
        // Where the file comes from helps file it; the source's choices are about paths inside the source.
        let from = src_path.to_string_lossy().replace('\\', "/");
        let header = fs::File::open(src_path).ok().and_then(|mut f| {
            let mut buf = vec![0u8; 65536];
            let n = f.read(&mut buf).ok()?;
            rom_header::inspect_rom_header(
                &buf[..n],
                hint_plat
                    .as_deref()
                    .or(rules.catalog.header_hint(&from).as_deref()),
            )
        });
        let inside = tau_engine::filetypes::archive_names(src_path);

        let resolved_plat = hint_plat.clone().or_else(|| {
            rules
                .catalog
                .resolve_with(
                    &from,
                    &tau_engine::filetypes::Evidence {
                        header: header.as_ref().and_then(|h| h.platform_id.as_deref()),
                        inside: inside.as_deref(),
                        ..Default::default()
                    },
                    &Default::default(),
                )
                .system
        });
        let folder = resolved_plat.as_deref().unwrap_or("unrecognized");
        // Never over another file: a different one of the same name gets a number.
        let dest_dir = root.join(validate_rel_path(folder)?);
        let placed = tau_providers::transfer::copy_into(src_path, &dest_dir, &fname).map_err(|e| {
            TauError {
                code: ErrorCode::Io,
                message: format!("Failed importing {fname}: {e}"),
            }
        })?;
        let rel_path = format!("{folder}/{}", placed.name);
        if !placed.written
            && let Ok(there) = find_vault_item(&state, &src.id, &rel_path)
        {
            imported.push(there);
            continue;
        }
        let bytes = placed.bytes;
        let fname = placed.name;
        let title = Path::new(&fname)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| fname.clone());
        let is_recognized = resolved_plat.is_some();
        let rec = VaultItemRecord {
            source_id: src.id.clone(),
            system_file: tau_engine::filetypes::is_system_file(&rel_path),
            rel_path,
            platform_id: resolved_plat,
            title,
            canonical_title: None,
            region: header.as_ref().and_then(|h| h.region_hint.clone()),
            bytes,
            hash_method: None,
            raw_crc32: None,
            raw_sha256: None,
            normalized_crc32: None,
            normalized_sha256: None,
            dat_verified: false,
            updated_at_unix: now,
            internal_id: header.as_ref().and_then(|h| h.internal_id.clone()),
            internal_title: header.and_then(|h| h.internal_title),
            parent_rel_path: None,
            mod_label: None,
            is_recognized,
        };
        let mut rec = rec;
        // A system picked for the import is the user's say; so is one already given to where the file lands.
        if hint_plat.is_some() {
            state
                .store
                .file_system_choice_set(&src.id, &rec.rel_path, hint_plat.as_deref())
                .map_err(|e| TauError {
                    code: ErrorCode::Io,
                    message: e.to_string(),
                })?;
        } else if let Some(chosen) = rules.choices.of(&rec.rel_path) {
            rec.platform_id = Some(chosen.to_string());
            rec.is_recognized = true;
        }
        state.store.vault_upsert_item(&rec).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
        imported.push(rec);
    }
    Ok(imported)
}

#[tauri::command(async)]
pub fn vault_link_mod(
    state: tauri::State<'_, HostState>,
    source_id: String,
    mod_rel_path: String,
    parent_rel_path: String,
    mod_label: Option<String>,
) -> Result<VaultItemRecord, TauError> {
    if mod_rel_path.trim() == parent_rel_path.trim() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "A ROM cannot be linked as a mod of itself.".into(),
        });
    }
    let _parent = find_vault_item(&state, source_id.trim(), parent_rel_path.trim())?;
    let mut mod_item = find_vault_item(&state, source_id.trim(), mod_rel_path.trim())?;
    let clean_label = mod_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    state
        .store
        .vault_set_mod_link(
            &mod_item.source_id,
            &mod_item.rel_path,
            Some(parent_rel_path.trim()),
            clean_label.as_deref(),
        )
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    mod_item.parent_rel_path = Some(parent_rel_path.trim().to_string());
    mod_item.mod_label = clean_label;
    mod_item.updated_at_unix = unix_now();
    Ok(mod_item)
}

#[tauri::command(async)]
pub fn vault_unlink_mod(
    state: tauri::State<'_, HostState>,
    source_id: String,
    mod_rel_path: String,
) -> Result<VaultItemRecord, TauError> {
    let mut mod_item = find_vault_item(&state, source_id.trim(), mod_rel_path.trim())?;
    state
        .store
        .vault_set_mod_link(&mod_item.source_id, &mod_item.rel_path, None, None)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    mod_item.parent_rel_path = None;
    mod_item.mod_label = None;
    mod_item.updated_at_unix = unix_now();
    Ok(mod_item)
}

#[tauri::command(async)]
pub fn vault_identify_internal(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    source_id: String,
    rel_path: String,
) -> Result<VaultInternalIdentifyResult, TauError> {
    use tauri::Manager as _;
    let art_cache = app.path().app_cache_dir().ok().map(|r| r.join("game-art-v2"));
    identify_internal(&state, art_cache.as_deref(), &source_id, &rel_path)
}

pub(crate) fn identify_internal(
    state: &HostState,
    art_cache: Option<&Path>,
    source_id: &str,
    rel_path: &str,
) -> Result<VaultInternalIdentifyResult, TauError> {
    let src = find_source(state, source_id.trim())?;
    let mut item = find_vault_item(state, &src.id, rel_path.trim())?;
    let abs = Path::new(&src.location).join(validate_rel_path(&item.rel_path)?);
    if !abs.is_file() {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("File missing on disk: {}", item.rel_path),
        });
    }
    let bytes = fs::read(&abs).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: format!("Failed reading file: {e}"),
    })?;
    let rules = filetype_cmds::rules(state, &src.id)?;
    let header = filetype_cmds::header(&rules, &item.rel_path, &bytes);
    // The system is the resolver's answer (D-040): a header never outranks the user's choice.
    filetype_cmds::settle(state, &rules, &src, &mut item)?;
    let eff_plat = item.platform_id.clone();
    let id = identity::compute_identity(&bytes, eff_plat.as_deref());

    let mut hasheous_title = None;
    if let Some(consent) = hash_lookup_consent(state)
        && let Some(art_cache) = art_cache
        && let Some(hl) = tau_net::art_sources::lookup_hasheous_by_hash(
            consent,
            art_cache,
            Some(&id.normalized_crc32),
            Some(&id.normalized_sha256),
        )
    {
        hasheous_title = hl.canonical_title;
    }

    let internal_id = header
        .as_ref()
        .and_then(|h| h.internal_id.clone())
        .or_else(|| item.internal_id.clone());
    let internal_title = header
        .as_ref()
        .and_then(|h| h.internal_title.clone())
        .or_else(|| item.internal_title.clone());
    let canonical_title = hasheous_title
        .clone()
        .or_else(|| item.canonical_title.clone());

    state
        .store
        .vault_update_internal_meta(
            &src.id,
            &item.rel_path,
            internal_id.as_deref(),
            internal_title.as_deref(),
            canonical_title.as_deref(),
            Some(&id),
            item.dat_verified || hasheous_title.is_some(),
        )
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;

    item.internal_id = internal_id;
    item.internal_title = internal_title;
    item.canonical_title = canonical_title;
    item.hash_method = Some(id.hash_method);
    item.raw_crc32 = Some(id.raw_crc32);
    item.raw_sha256 = Some(id.raw_sha256);
    item.normalized_crc32 = Some(id.normalized_crc32);
    item.normalized_sha256 = Some(id.normalized_sha256);
    item.updated_at_unix = unix_now();

    Ok(VaultInternalIdentifyResult {
        item,
        header,
        hasheous_title,
    })
}

fn count_empty_dirs(root: &Path, dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut subdirs = 0usize;
    let mut files = 0usize;
    let mut nested = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let p = entry.path();
        if p.is_dir() {
            subdirs += 1;
            nested += count_empty_dirs(root, &p);
        } else {
            files += 1;
        }
    }
    if dir != root && subdirs == 0 && files == 0 {
        nested + 1
    } else {
        nested
    }
}

fn prune_empty_dirs(root: &Path, dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut pruned = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let p = entry.path();
        if p.is_dir() {
            pruned += prune_empty_dirs(root, &p);
        }
    }
    if dir != root
        && fs::read_dir(dir)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false)
        && fs::remove_dir(dir).is_ok()
    {
        pruned += 1;
    }
    pruned
}

#[tauri::command(async)]
pub fn vault_plan_reorganize(
    state: tauri::State<'_, HostState>,
    source_id: String,
    platform_id: Option<String>,
    use_canonical_names: bool,
) -> Result<VaultReorgPlan, TauError> {
    let src = find_source(&state, source_id.trim())?;
    let all = state
        .store
        .vault_list_items(platform_id.as_deref(), None)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    let mut moves = Vec::new();
    let mut skipped = 0usize;
    let mut seen_targets = std::collections::HashSet::new();
    let discs = filetype_cmds::discs(&state)?;

    for it in all.into_iter().filter(|x| x.source_id == src.id) {
        if filetype_cmds::disc_block(&discs, &src.id, &it.rel_path, false).is_some() {
            skipped += 1;
            continue;
        }
        let Some(plat) = it.platform_id.as_deref().filter(|s| !s.is_empty()) else {
            skipped += 1;
            continue;
        };
        let fname = Path::new(&it.rel_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&it.rel_path)
            .to_string();
        let ext = Path::new(&fname)
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| format!(".{e}"))
            .unwrap_or_default();

        let target_name = if use_canonical_names
            && let Some(canon) = it.canonical_title.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            let clean = sanitize_stem_for_path(canon);
            if clean.is_empty() { fname.clone() } else { format!("{clean}{ext}") }
        } else {
            fname.clone()
        };

        let target_rel = if it.parent_rel_path.is_some() {
            format!("{plat}/mods/{target_name}")
        } else {
            format!("{plat}/{target_name}")
        };

        if target_rel == it.rel_path || !seen_targets.insert(target_rel.clone()) {
            skipped += 1;
            continue;
        }
        let reason = if use_canonical_names && it.canonical_title.is_some() {
            "Sort by platform + canonical title"
        } else if it.parent_rel_path.is_some() {
            "Organize mod into <platform>/mods/"
        } else {
            "Organize into canonical <platform>/ folder"
        };
        moves.push(VaultReorgMove {
            old_rel_path: it.rel_path,
            new_rel_path: target_rel,
            platform_id: Some(plat.to_string()),
            reason: reason.into(),
        });
    }

    let empty_dirs_to_prune = if src.kind == LibrarySourceKind::LocalVault {
        let root = Path::new(&src.location);
        count_empty_dirs(root, root)
    } else {
        0
    };

    Ok(VaultReorgPlan {
        source_id: src.id,
        moves,
        skipped,
        empty_dirs_to_prune,
    })
}

#[tauri::command(async)]
pub fn vault_execute_reorganize(
    state: tauri::State<'_, HostState>,
    source_id: String,
    moves: Vec<VaultReorgMove>,
) -> Result<VaultReorgReport, TauError> {
    let src = find_source(&state, source_id.trim())?;
    let root = Path::new(&src.location);
    let mut moved = 0usize;
    let mut skipped = 0usize;

    for m in moves {
        let old_pb = validate_rel_path(&m.old_rel_path)?;
        let new_pb = validate_rel_path(&m.new_rel_path)?;
        if old_pb == new_pb {
            skipped += 1;
            continue;
        }
        if src.kind == LibrarySourceKind::LocalVault {
            let old_abs = root.join(&old_pb);
            let new_abs = root.join(&new_pb);
            if !old_abs.is_file() || new_abs.exists() {
                skipped += 1;
                continue;
            }
            if let Some(parent) = new_abs.parent() {
                fs::create_dir_all(parent).map_err(|e| TauError {
                    code: ErrorCode::Io,
                    message: e.to_string(),
                })?;
            }
            if fs::rename(&old_abs, &new_abs).is_err() {
                skipped += 1;
                continue;
            }
        }
        let is_rec = m.platform_id.is_some();
        state
            .store
            .vault_move_item(
                &src.id,
                &m.old_rel_path,
                &m.new_rel_path,
                m.platform_id.as_deref(),
                is_rec,
            )
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;
        moved += 1;
    }

    let pruned_dirs = if src.kind == LibrarySourceKind::LocalVault {
        prune_empty_dirs(root, root)
    } else {
        0
    };

    Ok(VaultReorgReport {
        moved,
        skipped,
        pruned_dirs,
    })
}

// ---------------------------------------------------------------------------
// Virtual Patch-on-Sync Recipes (0 duplicate bytes in vault)
// ---------------------------------------------------------------------------

static OP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, serde::Deserialize)]
pub struct SyncPatchStepInput {
    pub patch_path: String,
    pub header_mode: Option<HeaderMode>,
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn vault_sync_recipe_create(
    state: tauri::State<'_, HostState>,
    source_id: String,
    base_rel_path: String,
    steps: Vec<SyncPatchStepInput>,
    output_filename: Option<String>,
    title: Option<String>,
    mod_label: Option<String>,
    version: Option<String>,
) -> Result<SyncPatchRecipe, TauError> {
    if steps.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Select at least one patch file.".into(),
        });
    }
    let src = find_source(&state, source_id.trim())?;
    let base_item = find_vault_item(&state, &src.id, base_rel_path.trim())?;
    let base_pb = validate_rel_path(&base_item.rel_path)?;
    let base_abs = Path::new(&src.location).join(&base_pb);
    let base_bytes = fs::read(&base_abs)?;
    let base_name = base_abs
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("rom.bin");

    let mut loaded: Vec<(Vec<u8>, String, String, HeaderMode)> = Vec::with_capacity(steps.len());
    for (idx, step) in steps.iter().enumerate() {
        let trimmed = step.patch_path.trim();
        let p = Path::new(trimmed);
        if !p.is_file() {
            return Err(TauError {
                code: ErrorCode::NotFound,
                message: format!("Patch file not found: {trimmed}"),
            });
        }
        let bytes = fs::read(p)?;
        let sha = identity::compute_identity(&bytes, None).raw_sha256;
        let pname = p
            .file_name()
            .and_then(|s| s.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("patch_{}", idx + 1));
        loaded.push((bytes, pname, sha, step.header_mode.unwrap_or_default()));
    }

    let refs: Vec<(&[u8], &str, HeaderMode)> = loaded
        .iter()
        .map(|(b, n, _, m)| (b.as_slice(), n.as_str(), *m))
        .collect();
    let chain_prev = patch::preview_patch_chain(&base_bytes, base_name, &refs);
    let (patched_bytes, _) =
        patch::apply_patch_chain(&base_bytes, base_name, &refs).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.0,
        })?;
    let out_ident = identity::compute_identity(&patched_bytes, None);

    let out_name = output_filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(sanitize_filename_segment)
        .transpose()?
        .unwrap_or_else(|| chain_prev.suggested_output_name.clone());

    let rec_title = title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            Path::new(&out_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&out_name)
                .to_string()
        });

    let now = unix_now();
    let seq = OP_SEQ.fetch_add(1, Ordering::Relaxed);
    let recipe = SyncPatchRecipe {
        id: format!("rcp-{now}-{seq}"),
        source_id: src.id,
        base_rel_path: base_item.rel_path,
        platform_id: base_item.platform_id,
        title: rec_title,
        output_filename: out_name,
        steps: steps
            .into_iter()
            .zip(loaded)
            .map(|(in_step, (_, pname, sha, mode))| SyncPatchStep {
                patch_path: in_step.patch_path.trim().to_string(),
                patch_name: pname,
                patch_sha256: Some(sha),
                header_mode: mode,
            })
            .collect(),
        mod_label: mod_label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        version: version
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        expected_output_crc32: Some(out_ident.raw_crc32),
        expected_output_sha256: Some(out_ident.raw_sha256),
        expected_output_bytes: Some(out_ident.bytes),
        created_at_unix: now,
        updated_at_unix: now,
    };
    state
        .store
        .sync_patch_recipe_upsert(&recipe)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    Ok(recipe)
}

#[tauri::command(async)]
pub fn vault_sync_recipe_list(
    state: tauri::State<'_, HostState>,
    source_id: Option<String>,
    base_rel_path: Option<String>,
) -> Result<Vec<SyncPatchRecipe>, TauError> {
    state
        .store
        .sync_patch_recipe_list(
            source_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            base_rel_path.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        )
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn vault_sync_recipe_delete(
    state: tauri::State<'_, HostState>,
    id: String,
) -> Result<bool, TauError> {
    state
        .store
        .sync_patch_recipe_delete(id.trim())
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

// ---------------------------------------------------------------------------
// Auto-Enrichers (Headers -> Hashes/Hasheous -> Mod Links -> Artwork)
// ---------------------------------------------------------------------------

static ACTIVE_ENRICH_JOBS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();

fn enrich_registry() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    ACTIVE_ENRICH_JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct EnrichCleanupGuard {
    job_id: String,
}

impl Drop for EnrichCleanupGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = enrich_registry().lock() {
            map.remove(&self.job_id);
        }
    }
}

fn emit_enrich_progress(app: &tauri::AppHandle, p: &EnricherProgress) {
    let _ = app.emit("tau://vault-enrich-progress", p);
}

fn read_header_prefix(path: &Path) -> std::io::Result<Vec<u8>> {
    const MAX_HEADER_READ: usize = 0x420000;
    let mut f = fs::File::open(path)?;
    let mut buf = Vec::with_capacity(64 * 1024);
    let mut chunk = [0u8; 64 * 1024];
    while buf.len() < MAX_HEADER_READ {
        let want = (MAX_HEADER_READ - buf.len()).min(chunk.len());
        let n = f.read(&mut chunk[..want])?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

#[tauri::command(async)]
pub fn vault_enricher_config_get(state: tauri::State<'_, HostState>) -> Result<EnricherConfig, TauError> {
    enricher_config(&state)
}

pub(crate) fn enricher_config(state: &HostState) -> Result<EnricherConfig, TauError> {
    let raw = state.store.kv_get("library", "enricher_config").map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    match raw {
        Some(json) => Ok(serde_json::from_str::<EnricherConfig>(&json).unwrap_or_default()),
        None => Ok(EnricherConfig::default()),
    }
}

/// Whether fingerprints may be sent online right now. Settings that cannot be read mean no.
pub(crate) fn hash_lookup_consent(state: &HostState) -> Option<HashLookupConsent> {
    enricher_config(state).ok()?.hash_lookup_consent()
}

#[tauri::command(async)]
pub fn vault_enricher_config_set(
    state: tauri::State<'_, HostState>,
    config: EnricherConfig,
) -> Result<EnricherConfig, TauError> {
    let json = serde_json::to_string(&config).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    state
        .store
        .kv_set("library", "enricher_config", &json)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    Ok(config)
}

#[tauri::command(async)]
pub fn vault_cancel_enrichers(job_id: String) -> Result<bool, TauError> {
    let map = enrich_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(flag) = map.get(job_id.trim()) {
        flag.store(true, Ordering::SeqCst);
        return Ok(true);
    }
    Ok(false)
}

fn canon_plat_id(raw: &str) -> String {
    platforms::find(raw.trim())
        .map(|p| p.id.to_string())
        .unwrap_or_else(|| raw.trim().to_ascii_lowercase())
}

#[tauri::command(async)]
pub fn vault_run_enrichers(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    source_id: Option<String>,
    platform_id: Option<String>,
    config_override: Option<EnricherConfig>,
    job_id: Option<String>,
) -> Result<EnricherReport, TauError> {
    let started = Instant::now();
    let cfg = match config_override {
        Some(c) => c,
        None => vault_enricher_config_get(state.clone())?,
    };
    let clean_source = source_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let clean_plat = platform_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(canon_plat_id);

    let jid = job_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("enrich-{}-{}", unix_now(), OP_SEQ.fetch_add(1, Ordering::Relaxed)));

    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = enrich_registry().lock().unwrap_or_else(|e| e.into_inner());
        map.insert(jid.clone(), Arc::clone(&cancel_flag));
    }
    let _guard = EnrichCleanupGuard {
        job_id: jid.clone(),
    };

    let sources = state.store.library_source_list().map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    let src_roots: HashMap<String, String> = sources
        .iter()
        .filter(|s| s.kind == LibrarySourceKind::LocalVault)
        .map(|s| (s.id.clone(), s.location.clone()))
        .collect();

    let sources_by_id: HashMap<String, LibrarySourceConfig> =
        sources.iter().map(|s| (s.id.clone(), s.clone())).collect();
    let mut rules_by_source = HashMap::new();
    for id in src_roots.keys() {
        rules_by_source.insert(id.clone(), filetype_cmds::rules(&state, id)?);
    }

    let all_items = state.store.vault_list_items(None, None).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    let mut scoped: Vec<VaultItemRecord> = all_items
        .into_iter()
        .filter(|it| clean_source.as_ref().is_none_or(|sid| &it.source_id == sid))
        .filter(|it| {
            clean_plat.as_ref().is_none_or(|pid| {
                it.platform_id
                    .as_deref()
                    .map(canon_plat_id)
                    .as_deref()
                    == Some(pid.as_str())
            })
        })
        .collect();

    let report_src = clean_source
        .clone()
        .unwrap_or_else(|| "all-local".to_string());
    let mut report = EnricherReport {
        source_id: report_src.clone(),
        ..EnricherReport::default()
    };

    let mut prog = EnricherProgress {
        job_id: jid.clone(),
        source_id: report_src.clone(),
        stage: "headers".into(),
        items_done: 0,
        items_total: scoped.len() as u64,
        headers_enriched: 0,
        hashes_enriched: 0,
        mods_linked: 0,
        artwork_fetched: 0,
        current_item: None,
    };
    let mut last_emit = Instant::now();

    // Stage 1: Internal ROM headers
    if cfg.extract_headers && !scoped.is_empty() {
        emit_enrich_progress(&app, &prog);
        for (idx, it) in scoped.iter_mut().enumerate() {
            if cancel_flag.load(Ordering::SeqCst) {
                report.cancelled = true;
                prog.stage = "cancelled".into();
                emit_enrich_progress(&app, &prog);
                report.elapsed_ms = started.elapsed().as_millis() as u64;
                return Ok(report);
            }
            prog.items_done = idx as u64 + 1;
            prog.current_item = Some(it.rel_path.clone());
            if last_emit.elapsed() >= Duration::from_millis(100) {
                emit_enrich_progress(&app, &prog);
                last_emit = Instant::now();
            }
            if it.internal_id.is_some() && it.is_recognized {
                continue;
            }
            let Some(root) = src_roots.get(&it.source_id) else {
                continue;
            };
            let Ok(rel_pb) = validate_rel_path(&it.rel_path) else {
                continue;
            };
            let full = Path::new(root).join(rel_pb);
            let Ok(prefix) = read_header_prefix(&full) else {
                continue;
            };
            let Some(hdr) = rom_header::inspect_rom_header(&prefix, it.platform_id.as_deref()) else {
                continue;
            };
            let new_id = hdr.internal_id.clone().or_else(|| it.internal_id.clone());
            let new_title = hdr.internal_title.clone().or_else(|| it.internal_title.clone());
            let was_recognized = it.is_recognized;
            if let Some(rules) = rules_by_source.get(&it.source_id)
                && let Some(source) = sources_by_id.get(&it.source_id)
            {
                filetype_cmds::settle(&state, rules, source, it)?;
            }
            if !was_recognized && it.is_recognized {
                report.platforms_recognized += 1;
            }
            if new_id != it.internal_id || new_title != it.internal_title {
                let _ = state.store.vault_update_internal_meta(
                    &it.source_id,
                    &it.rel_path,
                    new_id.as_deref(),
                    new_title.as_deref(),
                    it.canonical_title.as_deref(),
                    None,
                    it.dat_verified,
                );
                it.internal_id = new_id;
                it.internal_title = new_title;
                report.headers_enriched += 1;
                prog.headers_enriched = report.headers_enriched as u64;
            }
        }
    }

    // Stage 2: Headerless hashes & optional Hasheous lookup. A one-off configuration can narrow what is sent, never
    // add to what the saved setting allows.
    let online = cfg.hash_lookup_consent().and(hash_lookup_consent(&state));
    if (cfg.compute_hashes || online.is_some()) && !scoped.is_empty() {
        prog.stage = "hashes".into();
        prog.items_done = 0;
        prog.items_total = scoped.len() as u64;
        emit_enrich_progress(&app, &prog);
        let art_cache = app.path().app_cache_dir().ok().map(|r| r.join("game-art-v2"));
        let mut online_lookups = 0usize;

        for (idx, it) in scoped.iter_mut().enumerate() {
            if cancel_flag.load(Ordering::SeqCst) {
                report.cancelled = true;
                prog.stage = "cancelled".into();
                emit_enrich_progress(&app, &prog);
                report.elapsed_ms = started.elapsed().as_millis() as u64;
                return Ok(report);
            }
            prog.items_done = idx as u64 + 1;
            prog.current_item = Some(it.rel_path.clone());
            if last_emit.elapsed() >= Duration::from_millis(100) {
                emit_enrich_progress(&app, &prog);
                last_emit = Instant::now();
            }

            let need_hash = cfg.compute_hashes && it.normalized_sha256.is_none();
            let need_online = online.is_some() && !it.dat_verified && online_lookups < 60;
            if !need_hash && !need_online {
                continue;
            }
            let Some(root) = src_roots.get(&it.source_id) else {
                continue;
            };
            let Ok(rel_pb) = validate_rel_path(&it.rel_path) else {
                continue;
            };
            let full = Path::new(root).join(rel_pb);

            let ident = if let (Some(crc), Some(sha), Some(hm)) = (
                it.normalized_crc32.clone(),
                it.normalized_sha256.clone(),
                it.hash_method,
            ) {
                ContentIdentity {
                    platform_id: it.platform_id.clone(),
                    raw_crc32: it.raw_crc32.clone().unwrap_or_else(|| crc.clone()),
                    raw_sha256: it.raw_sha256.clone().unwrap_or_else(|| sha.clone()),
                    normalized_crc32: crc,
                    normalized_sha256: sha,
                    hash_method: hm,
                    bytes: it.bytes,
                    header_bytes_stripped: 0,
                }
            } else {
                let Ok(bytes) = fs::read(&full) else {
                    continue;
                };
                let computed = identity::compute_identity(&bytes, it.platform_id.as_deref());
                report.hashes_computed += 1;
                prog.hashes_enriched = report.hashes_computed as u64;
                computed
            };

            let mut matched_title: Option<String> = None;
            if let Some(consent) = online
                && !it.dat_verified
                && online_lookups < 60
                && let Some(cache) = art_cache.as_deref()
            {
                online_lookups += 1;
                if let Some(hl) = tau_net::art_sources::lookup_hasheous_by_hash(
                    consent,
                    cache,
                    Some(&ident.normalized_crc32),
                    Some(&ident.normalized_sha256),
                ) {
                    matched_title = hl.canonical_title;
                    if matched_title.is_some() {
                        report.hasheous_matched += 1;
                    }
                }
            }

            let new_canon = matched_title.clone().or_else(|| it.canonical_title.clone());
            let verified = it.dat_verified || matched_title.is_some();
            let _ = state.store.vault_update_internal_meta(
                &it.source_id,
                &it.rel_path,
                it.internal_id.as_deref(),
                it.internal_title.as_deref(),
                new_canon.as_deref(),
                Some(&ident),
                verified,
            );
            it.hash_method = Some(ident.hash_method);
            it.raw_crc32 = Some(ident.raw_crc32);
            it.raw_sha256 = Some(ident.raw_sha256);
            it.normalized_crc32 = Some(ident.normalized_crc32);
            it.normalized_sha256 = Some(ident.normalized_sha256);
            it.canonical_title = new_canon;
            it.dat_verified = verified;
        }
    }

    // Stage 3: Auto-link High-confidence ROM mods
    if cfg.auto_link_high_confidence_mods {
        prog.stage = "mods".into();
        prog.items_done = 0;
        prog.items_total = 1;
        prog.current_item = None;
        emit_enrich_progress(&app, &prog);

        if cancel_flag.load(Ordering::SeqCst) {
            report.cancelled = true;
            prog.stage = "cancelled".into();
            emit_enrich_progress(&app, &prog);
            report.elapsed_ms = started.elapsed().as_millis() as u64;
            return Ok(report);
        }

        for src in sources
            .iter()
            .filter(|s| s.kind == LibrarySourceKind::LocalVault)
            .filter(|s| clean_source.as_ref().is_none_or(|sid| &s.id == sid))
        {
            if let Ok(summary) =
                run_mod_detection_for_source(&state, src, clean_plat.as_deref(), false)
            {
                let high: Vec<(String, String, Option<String>)> = summary
                    .matches
                    .into_iter()
                    .filter(|m| m.confidence == ModConfidence::High)
                    .map(|m| (m.mod_rel_path, m.parent_rel_path, Some(m.mod_label)))
                    .collect();
                if !high.is_empty()
                    && let Ok(cnt) = state.store.vault_link_mods_batch(&src.id, &high)
                {
                    report.mods_linked += cnt;
                    prog.mods_linked = report.mods_linked as u64;
                }
            }
        }
        prog.items_done = 1;
        emit_enrich_progress(&app, &prog);
    }

    // Stage 4: Prefetch cover art
    if cfg.prefetch_artwork
        && let (Ok(cache), Ok(overrides)) = (
            game_art_cmds::cache_dir(&app),
            game_art_cmds::overrides_dir(&app),
        )
    {
        let fresh_items = state.store.vault_list_items(None, None).unwrap_or_default();
        let mut by_plat: HashMap<String, Vec<String>> = HashMap::new();
        for it in &fresh_items {
            if !it.is_recognized {
                continue;
            }
            if clean_source.as_ref().is_some_and(|sid| &it.source_id != sid) {
                continue;
            }
            let Some(raw_pid) = it.platform_id.as_deref() else {
                continue;
            };
            let canon = canon_plat_id(raw_pid);
            if clean_plat.as_ref().is_some_and(|p| p != &canon) {
                continue;
            }
            let fname = it
                .rel_path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&it.rel_path)
                .to_string();
            let list = by_plat.entry(canon).or_default();
            if !list.contains(&fname) {
                list.push(fname);
            }
        }
        let total_roms: usize = by_plat.values().map(Vec::len).sum();
        prog.stage = "artwork".into();
        prog.items_done = 0;
        prog.items_total = total_roms as u64;
        emit_enrich_progress(&app, &prog);

        let mut done_roms = 0usize;
        for (pid, roms) in by_plat {
            for chunk in roms.chunks(24) {
                if cancel_flag.load(Ordering::SeqCst) {
                    report.cancelled = true;
                    prog.stage = "cancelled".into();
                    emit_enrich_progress(&app, &prog);
                    report.elapsed_ms = started.elapsed().as_millis() as u64;
                    return Ok(report);
                }
                let hints = game_art_cmds::build_art_hints(&state, &pid, chunk);
                let resolved = libretro_thumbs::resolve_batch_with_hints(
                    &cache,
                    &overrides,
                    &pid,
                    chunk,
                    GameArtKind::Boxart,
                    false,
                    &hints,
                );
                done_roms += chunk.len();
                report.artwork_fetched += resolved.len();
                prog.items_done = done_roms as u64;
                prog.artwork_fetched = report.artwork_fetched as u64;
                prog.current_item = chunk.last().cloned();
                emit_enrich_progress(&app, &prog);
            }
        }
    }

    report.elapsed_ms = started.elapsed().as_millis() as u64;
    prog.stage = "done".into();
    prog.current_item = None;
    emit_enrich_progress(&app, &prog);

    let now = unix_now();
    let _ = state.store.activity_upsert(&ActivityRecord {
        id: jid,
        kind: ActivityKind::LibrarySync,
        title: "Auto-enriched library metadata".into(),
        detail: format!(
            "{} headers, {} hashes, {} Hasheous matches, {} mods linked, {} covers",
            report.headers_enriched,
            report.hashes_computed,
            report.hasheous_matched,
            report.mods_linked,
            report.artwork_fetched
        ),
        target_device: None,
        card_label: None,
        stage: DurabilityStage::Committed,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            verified_files: u32::try_from(
                report.headers_enriched + report.hashes_computed + report.mods_linked,
            )
            .unwrap_or(u32::MAX),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    Ok(report)
}

// ---------------------------------------------------------------------------
// Safe Trash Quarantine (.tau-trash inside vault root)
// ---------------------------------------------------------------------------

fn validate_trash_rel_path(trash_root: &Path, trash_rel: &str) -> Result<PathBuf, TauError> {
    let clean = trash_rel.trim().replace('\\', "/");
    let pb = Path::new(&clean);
    let mut out = PathBuf::new();
    for c in pb.components() {
        match c {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => {
                return Err(TauError {
                    code: ErrorCode::InvalidPathReference,
                    message: format!("Invalid trash path: {trash_rel}"),
                });
            }
        }
    }
    if !matches!(out.components().next(), Some(Component::Normal(s)) if s == ".tau-trash") {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: format!("Quarantine path escapes .tau-trash: {trash_rel}"),
        });
    }
    Ok(trash_root.join(out))
}

fn move_file_safe(from: &Path, to: &Path) -> Result<(), TauError> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    let _ = fs::OpenOptions::new().write(true).open(to).and_then(|f| f.sync_all());
    let from_bytes = fs::metadata(from).map(|m| m.len()).unwrap_or(0);
    let to_bytes = fs::metadata(to).map(|m| m.len()).unwrap_or(1);
    if from_bytes != to_bytes {
        let _ = fs::remove_file(to);
        return Err(TauError {
            code: ErrorCode::VerificationFailed,
            message: format!("Copy verification failed moving {}", from.display()),
        });
    }
    fs::remove_file(from)?;
    Ok(())
}

#[tauri::command(async)]
pub fn vault_trash_move(
    state: tauri::State<'_, HostState>,
    source_id: String,
    rel_paths: Vec<String>,
    reason: Option<String>,
) -> Result<Vec<TrashQuarantineRecord>, TauError> {
    let src = find_source(&state, source_id.trim())?;
    let root = Path::new(&src.location);
    let clean_reason = reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Moved to Trash")
        .to_string();
    let mut moved = Vec::new();
    let now = unix_now();

    let discs = filetype_cmds::discs(&state)?;
    let mut items: Vec<VaultItemRecord> = Vec::new();
    for rel in rel_paths {
        let item = find_vault_item(&state, &src.id, rel.trim())?;
        // A disc goes with its tracks, listed or not.
        for part in filetype_cmds::disc_named_by(&discs, &src.id, &item.rel_path)
            .iter()
            .flat_map(|d| &d.parts)
            .filter(|p| root.join(&p.rel_path).is_file())
        {
            items.push(find_vault_item(&state, &src.id, &part.rel_path).unwrap_or_else(|_| {
                VaultItemRecord {
                    rel_path: part.rel_path.clone(),
                    title: part.rel_path.clone(),
                    bytes: part.bytes,
                    canonical_title: None,
                    raw_crc32: None,
                    raw_sha256: None,
                    normalized_crc32: None,
                    normalized_sha256: None,
                    dat_verified: false,
                    ..item.clone()
                }
            }));
        }
        items.push(item);
    }
    let mut seen = std::collections::HashSet::new();
    items.retain(|it| seen.insert(it.rel_path.clone()));

    for item in items {
        let rel_pb = validate_rel_path(&item.rel_path)?;
        let abs = root.join(&rel_pb);

        let seq = OP_SEQ.fetch_add(1, Ordering::Relaxed);
        let trash_id = format!("trash-{now}-{seq}");
        let fname = rel_pb
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file.bin")
            .to_string();
        let trash_rel = format!(".tau-trash/{trash_id}/{fname}");
        let trash_abs = root.join(".tau-trash").join(&trash_id).join(&fname);

        if src.kind == LibrarySourceKind::LocalVault && abs.is_file() {
            move_file_safe(&abs, &trash_abs)?;
            let _ = prune_empty_dirs(root, abs.parent().unwrap_or(root));
        }

        let item_snap = serde_json::to_string(&item).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
        let (mod_meta_opt, _) = state
            .store
            .vault_delete_item_and_unlink_children(&src.id, &item.rel_path)
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;
        let mod_meta_snap = mod_meta_opt
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;

        let rec = TrashQuarantineRecord {
            id: trash_id,
            source_id: src.id.clone(),
            original_rel_path: item.rel_path.clone(),
            trash_rel_path: trash_rel,
            platform_id: item.platform_id.clone(),
            title: item.title.clone(),
            bytes: item.bytes,
            sha256: item.normalized_sha256.clone().or(item.raw_sha256.clone()),
            reason: clean_reason.clone(),
            quarantined_at_unix: now,
        };
        state
            .store
            .trash_insert(&rec, &item_snap, mod_meta_snap.as_deref())
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;
        moved.push(rec);
    }

    if !moved.is_empty() {
        let total_bytes: u64 = moved.iter().map(|r| r.bytes).sum();
        let _ = state.store.activity_upsert(&ActivityRecord {
            id: format!("trash-move-{now}-{}", OP_SEQ.fetch_add(1, Ordering::Relaxed)),
            kind: ActivityKind::LibrarySync,
            title: format!("Moved {} file(s) to Trash quarantine", moved.len()),
            detail: clean_reason,
            target_device: None,
            card_label: None,
            stage: DurabilityStage::Committed,
            status: ActivityStatus::Completed,
            created_at_unix: now,
            updated_at_unix: now,
            completed_at_unix: Some(now),
            error_code: None,
            error_message: None,
            evidence: DurabilityEvidence {
                bytes_written: total_bytes,
                verified_files: u32::try_from(moved.len()).unwrap_or(u32::MAX),
                host_verified_only: true,
                ..DurabilityEvidence::default()
            },
        });
    }

    Ok(moved)
}

#[tauri::command(async)]
pub fn vault_trash_list(
    state: tauri::State<'_, HostState>,
    source_id: Option<String>,
) -> Result<Vec<TrashQuarantineRecord>, TauError> {
    state
        .store
        .trash_list(source_id.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn vault_trash_restore(
    state: tauri::State<'_, HostState>,
    id: String,
) -> Result<TrashRestoreResult, TauError> {
    let Some((rec, item_json, mod_meta_json)) =
        state.store.trash_get_full(id.trim()).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?
    else {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("Trash entry not found: {id}"),
        });
    };

    let src = find_source(&state, &rec.source_id)?;
    let root = Path::new(&src.location);
    let trash_abs = validate_trash_rel_path(root, &rec.trash_rel_path)?;

    let restored_rel = trash::non_colliding_restore_rel(&rec.original_rel_path, |candidate| {
        if let Ok(pb) = validate_rel_path(candidate)
            && root.join(pb).exists()
        {
            return true;
        }
        false
    });
    let renamed_on_collision = restored_rel != rec.original_rel_path;
    let restored_pb = validate_rel_path(&restored_rel)?;
    let restored_abs = root.join(&restored_pb);

    if src.kind == LibrarySourceKind::LocalVault && trash_abs.is_file() {
        move_file_safe(&trash_abs, &restored_abs)?;
        if let Some(bucket_dir) = trash_abs.parent()
            && fs::read_dir(bucket_dir).map(|mut it| it.next().is_none()).unwrap_or(false)
        {
            let _ = fs::remove_dir(bucket_dir);
        }
    }

    let mut item: VaultItemRecord = serde_json::from_str(&item_json).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    item.rel_path = restored_rel.clone();
    item.updated_at_unix = unix_now();
    state.store.vault_upsert_item(&item).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;

    if let Some(meta_str) = mod_meta_json
        && let Ok(mut meta) = serde_json::from_str::<ModMetadataRecord>(&meta_str)
    {
        meta.rel_path = restored_rel.clone();
        meta.updated_at_unix = item.updated_at_unix;
        let _ = state.store.mod_meta_upsert(&meta);
    }

    state.store.trash_delete(&rec.id).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;

    Ok(TrashRestoreResult {
        restored_rel_path: restored_rel,
        renamed_on_collision,
        item,
    })
}

fn purge_one_trash(state: &HostState, id: &str) -> Result<Option<u64>, TauError> {
    let Some((rec, _, _)) = state.store.trash_get_full(id).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?
    else {
        return Ok(None);
    };
    if let Ok(src) = find_source(state, &rec.source_id) {
        let root = Path::new(&src.location);
        if let Ok(trash_abs) = validate_trash_rel_path(root, &rec.trash_rel_path) {
            if trash_abs.is_file() {
                fs::remove_file(&trash_abs)?;
            }
            if let Some(bucket_dir) = trash_abs.parent()
                && bucket_dir != root.join(".tau-trash")
                && fs::read_dir(bucket_dir).map(|mut it| it.next().is_none()).unwrap_or(false)
            {
                let _ = fs::remove_dir(bucket_dir);
            }
        }
    }
    state.store.trash_delete(&rec.id).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    Ok(Some(rec.bytes))
}

#[tauri::command(async)]
pub fn vault_trash_purge(
    state: tauri::State<'_, HostState>,
    ids: Vec<String>,
) -> Result<TrashPurgeReport, TauError> {
    let mut purged_count = 0usize;
    let mut freed_bytes = 0u64;
    for id in ids {
        if let Some(bytes) = purge_one_trash(&state, id.trim())? {
            purged_count += 1;
            freed_bytes += bytes;
        }
    }
    Ok(TrashPurgeReport {
        purged_count,
        freed_bytes,
    })
}

#[tauri::command(async)]
pub fn vault_trash_empty(
    state: tauri::State<'_, HostState>,
    source_id: Option<String>,
    older_than_days: Option<u32>,
) -> Result<TrashPurgeReport, TauError> {
    let all = state
        .store
        .trash_list(source_id.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    let cutoff = older_than_days.map(|d| unix_now().saturating_sub(i64::from(d) * 86_400));
    let mut purged_count = 0usize;
    let mut freed_bytes = 0u64;
    for rec in all {
        if let Some(cut) = cutoff
            && rec.quarantined_at_unix > cut
        {
            continue;
        }
        if let Some(bytes) = purge_one_trash(&state, &rec.id)? {
            purged_count += 1;
            freed_bytes += bytes;
        }
    }
    Ok(TrashPurgeReport {
        purged_count,
        freed_bytes,
    })
}

// ---------------------------------------------------------------------------
// Collections & Smart Collections
// ---------------------------------------------------------------------------

#[tauri::command(async)]
pub fn vault_collections_list(
    state: tauri::State<'_, HostState>,
) -> Result<Vec<LibraryCollectionRecord>, TauError> {
    let saved = state.store.collection_list().map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    let saved_map: HashMap<String, LibraryCollectionRecord> = saved
        .iter()
        .cloned()
        .map(|c| (c.id.clone(), c))
        .collect();

    let mut merged = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for b in collections::builtin_smart_collections() {
        seen.insert(b.id.clone());
        if let Some(ov) = saved_map.get(&b.id) {
            merged.push(ov.clone());
        } else {
            merged.push(b);
        }
    }
    for c in saved {
        if !seen.contains(&c.id) {
            merged.push(c);
        }
    }
    Ok(merged)
}

#[tauri::command(async)]
pub fn vault_collection_upsert(
    state: tauri::State<'_, HostState>,
    record: LibraryCollectionRecord,
) -> Result<LibraryCollectionRecord, TauError> {
    let name = record.name.trim().to_string();
    if name.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Collection name cannot be empty.".into(),
        });
    }
    let now = unix_now();
    let id = if record.id.trim().is_empty() {
        format!("col-{now}-{}", OP_SEQ.fetch_add(1, Ordering::Relaxed))
    } else {
        record.id.trim().to_string()
    };
    let clean = LibraryCollectionRecord {
        id,
        name,
        description: record
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        icon: record
            .icon
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        kind: record.kind,
        is_builtin: record.id.starts_with("builtin-"),
        match_mode: record.match_mode,
        rules: record.rules,
        item_keys: record.item_keys,
        created_at_unix: if record.created_at_unix > 0 {
            record.created_at_unix
        } else {
            now
        },
        updated_at_unix: now,
    };
    state
        .store
        .collection_upsert(&clean)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
    Ok(clean)
}

#[tauri::command(async)]
pub fn vault_collection_delete(
    state: tauri::State<'_, HostState>,
    id: String,
) -> Result<bool, TauError> {
    let clean = id.trim();
    if clean.starts_with("builtin-") {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Built-in smart collections cannot be deleted.".into(),
        });
    }
    state
        .store
        .collection_delete(clean)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn vault_collection_set_members(
    state: tauri::State<'_, HostState>,
    id: String,
    item_keys: Vec<String>,
) -> Result<LibraryCollectionRecord, TauError> {
    let mut deduped = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for k in item_keys {
        let trimmed = k.trim().to_string();
        if !trimmed.is_empty() && seen.insert(trimmed.clone()) {
            deduped.push(trimmed);
        }
    }
    let updated = state
        .store
        .collection_set_members(id.trim(), &deduped)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Collection not found: {id}"),
        })?;
    Ok(updated)
}

fn canonical_vault_platform(platform_id: &str) -> String {
    let trimmed = platform_id.trim();
    platforms::find(trimmed)
        .map(|spec| spec.id.to_string())
        .unwrap_or_else(|| trimmed.to_ascii_lowercase())
}

fn card_file_safe(card_root: &Path, rel: &str) -> Result<PathBuf, TauError> {
    let clean_rel = validate_rel_path(rel)?;
    let mut path = card_root.to_path_buf();
    for part in clean_rel.components() {
        let Component::Normal(name) = part else {
            return Err(TauError {
                code: ErrorCode::InvalidPathReference,
                message: format!("Invalid card path: {rel}"),
            });
        };
        path.push(name);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(TauError {
                code: ErrorCode::InvalidPathReference,
                message: format!("{rel} goes through a symlink, which Omega will not follow"),
            });
        }
    }
    Ok(path)
}

fn stem_key(name: &str) -> String {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    let (clean, _) = tau_engine::variants::split_title(stem);
    tau_engine::variants::group_key(&clean)
}

fn card_missing_roms_inner(
    store: &tau_host::HostStore,
    card: &str,
    platform_id: &str,
    entries: Vec<tau_engine::variants::CardMissingRom>,
) -> Result<Vec<tau_engine::variants::CardMissingRom>, TauError> {
    let clean_card = card.trim();
    if clean_card.is_empty() || !Path::new(clean_card).is_dir() {
        return Ok(Vec::new());
    }
    let canon_plat = canonical_vault_platform(platform_id);
    let items = store
        .vault_list_items(Some(&canon_plat), None)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;

    let mut known_filenames = std::collections::BTreeSet::new();
    let mut known_stem_sizes = std::collections::BTreeSet::new();
    for item in &items {
        if let Some(fname) = Path::new(&item.rel_path)
            .file_name()
            .and_then(|s| s.to_str())
        {
            known_filenames.insert(fname.to_ascii_lowercase());
            known_stem_sizes.insert((stem_key(fname), item.bytes));
        }
    }

    let missing = entries
        .into_iter()
        .filter(|entry| {
            let fname_lower = entry.name.to_ascii_lowercase();
            let by_name = known_filenames.contains(&fname_lower);
            let by_stem_size = entry.bytes > 0
                && known_stem_sizes.contains(&(stem_key(&entry.name), entry.bytes));
            !by_name && !by_stem_size
        })
        .collect();
    Ok(missing)
}

fn vault_pull_from_card_plan_inner(
    store: &tau_host::HostStore,
    card: &str,
    platform_id: &str,
    source_id: &str,
    card_rel_paths: &[String],
) -> Result<tau_engine::variants::PullFromCardPlan, TauError> {
    let clean_card = card.trim();
    if clean_card.is_empty() || !Path::new(clean_card).is_dir() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Open a card first.".into(),
        });
    }
    let card_root = Path::new(clean_card);
    let src = store
        .library_source_list()
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?
        .into_iter()
        .find(|s| s.id == source_id.trim())
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Unknown library source: {source_id}"),
        })?;
    if src.kind != LibrarySourceKind::LocalVault {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Card sync destination must be a local library folder.".into(),
        });
    }

    let src_root = Path::new(&src.location);
    let mut blockers = Vec::new();
    let mut notes = Vec::new();
    if !src_root.is_dir() {
        blockers.push(format!("Library folder {} is unavailable on disk.", src.location));
    }
    let canon_plat = canonical_vault_platform(platform_id);
    let dest_folder = crate::plugins::preferred_platform_subdir(
        store,
        &src.id,
        &canon_plat,
        std::slice::from_ref(&canon_plat),
    );
    let dest_dir = src_root.join(&dest_folder);

    let vault_shas: std::collections::BTreeSet<String> = store
        .vault_list_items(None, Some(&src.id))
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?
        .into_iter()
        .filter_map(|i| i.raw_sha256.map(|s| s.to_ascii_lowercase()))
        .collect();

    let mut dedup_paths = Vec::new();
    let mut seen_paths = std::collections::BTreeSet::new();
    for raw in card_rel_paths {
        let trimmed = raw.trim().replace('\\', "/");
        if !trimmed.is_empty() && seen_paths.insert(trimmed.clone()) {
            dedup_paths.push(trimmed);
        }
    }
    if dedup_paths.is_empty() {
        blockers.push("Select at least one ROM to copy.".into());
    }

    let mut files = Vec::new();
    let (mut files_to_copy, mut already_in_library, mut missing_on_card, mut bytes_to_copy) =
        (0u32, 0u32, 0u32, 0u64);

    for rel in dedup_paths {
        let file_name = Path::new(&rel)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel.clone());
        let src_path = card_file_safe(card_root, &rel)?;
        let (exists, bytes, sha_opt) = tau_engine::offline_intent::sha256_file_if_exists(&src_path);
        let (sha, dest_name, status) = match (exists, sha_opt) {
            (true, Some(sha)) if bytes > 0 => {
                if vault_shas.contains(&sha) {
                    already_in_library += 1;
                    (sha, file_name.clone(), "already_in_library".to_string())
                } else {
                    let (picked_name, same_there) =
                        tau_providers::transfer::name_in(&dest_dir, &file_name, &sha);
                    if same_there {
                        already_in_library += 1;
                        (sha, picked_name, "already_in_library".to_string())
                    } else {
                        files_to_copy += 1;
                        bytes_to_copy = bytes_to_copy.saturating_add(bytes);
                        let st = if picked_name != file_name {
                            "rename_copy"
                        } else {
                            "copy"
                        };
                        (sha, picked_name, st.to_string())
                    }
                }
            }
            _ => {
                missing_on_card += 1;
                (String::new(), file_name.clone(), "missing_on_card".to_string())
            }
        };
        let game_title = Path::new(&file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&file_name)
            .to_string();
        files.push(tau_engine::variants::PullFromCardFile {
            sha256: sha,
            game_id: rel.clone(),
            game_title,
            label: Path::new(&file_name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_uppercase())
                .unwrap_or_else(|| "ROM".into()),
            card_rel_path: rel,
            dest_rel_path: format!("{dest_folder}/{dest_name}"),
            bytes,
            status,
        });
    }

    if bytes_to_copy > 0
        && src_root.is_dir()
        && !tau_core::storage::check_capacity(src_root, bytes_to_copy, 16 * 1024 * 1024)?.fits
    {
        blockers.push("There is not enough free space in the selected library folder.".into());
    }
    if missing_on_card > 0 {
        notes.push(format!(
            "{missing_on_card} selected {} missing on the card and will be skipped.",
            if missing_on_card == 1 {
                "file is"
            } else {
                "files are"
            }
        ));
    }

    let mut digest_input = format!("{clean_card}\n{}\n{canon_plat}\n{dest_folder}\n", src.id);
    for f in &files {
        digest_input.push_str(&format!(
            "{}|{}|{}|{}\n",
            f.sha256, f.card_rel_path, f.dest_rel_path, f.status
        ));
    }
    digest_input.push_str(&blockers.join("\n"));

    Ok(tau_engine::variants::PullFromCardPlan {
        plan_id: identity::compute_identity(digest_input.as_bytes(), None).raw_sha256,
        source_id: src.id,
        source_name: src.name,
        dest_folder,
        games_count: files.len() as u32,
        files,
        files_to_copy,
        already_in_library,
        missing_on_card,
        bytes_to_copy,
        blockers,
        notes,
    })
}

fn vault_pull_from_card_execute_inner(
    store: &tau_host::HostStore,
    card: &str,
    platform_id: &str,
    source_id: &str,
    card_rel_paths: &[String],
    confirmation: &str,
) -> Result<tau_engine::variants::PullFromCardReport, TauError> {
    let planned =
        vault_pull_from_card_plan_inner(store, card, platform_id, source_id, card_rel_paths)?;
    if planned.plan_id != confirmation {
        return Err(TauError {
            code: ErrorCode::ConfirmationMismatch,
            message: "The card or library changed after this review. Review the selection again."
                .into(),
        });
    }
    if let Some(first) = planned.blockers.first() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: first.clone(),
        });
    }

    let card_root = Path::new(card.trim());
    let src = store
        .library_source_list()
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?
        .into_iter()
        .find(|s| s.id == source_id.trim())
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Unknown library source: {source_id}"),
        })?;
    let src_root = Path::new(&src.location);
    let canon_plat = canonical_vault_platform(platform_id);
    let now = unix_now();

    let (mut files_copied, mut already_present, mut bytes_written) = (0u32, 0u32, 0u64);
    for entry in &planned.files {
        match entry.status.as_str() {
            "missing_on_card" => continue,
            "already_in_library" => {
                already_present += 1;
                continue;
            }
            "copy" | "rename_copy" => {}
            _ => continue,
        }
        let card_src = card_file_safe(card_root, &entry.card_rel_path)?;
        let dest_name = Path::new(&entry.dest_rel_path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| entry.card_rel_path.clone());
        let dest_dir = src_root.join(&planned.dest_folder);
        let placed =
            tau_providers::transfer::copy_into(&card_src, &dest_dir, &dest_name).map_err(|e| {
                TauError {
                    code: ErrorCode::Io,
                    message: format!("Failed copying {}: {e}", entry.card_rel_path),
                }
            })?;
        let final_rel = format!("{}/{}", planned.dest_folder, placed.name);
        let dest_path = dest_dir.join(&placed.name);
        let bytes = fs::read(&dest_path)?;
        let ident = identity::compute_identity(&bytes, Some(&canon_plat));
        if ident.raw_sha256 != entry.sha256 {
            if placed.written {
                let _ = fs::remove_file(&dest_path);
            }
            return Err(TauError {
                code: ErrorCode::VerificationFailed,
                message: format!(
                    "{} did not read back with the expected checksum.",
                    entry.game_title
                ),
            });
        }
        let header = rom_header::inspect_rom_header(&bytes[..bytes.len().min(65536)], Some(&canon_plat));
        let stem = Path::new(&placed.name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| placed.name.clone());
        let rec = VaultItemRecord {
            source_id: src.id.clone(),
            rel_path: final_rel.clone(),
            platform_id: Some(canon_plat.clone()),
            title: stem,
            canonical_title: None,
            region: header.as_ref().and_then(|h| h.region_hint.clone()),
            bytes: ident.bytes,
            hash_method: Some(ident.hash_method),
            raw_crc32: Some(ident.raw_crc32),
            raw_sha256: Some(ident.raw_sha256),
            normalized_crc32: Some(ident.normalized_crc32),
            normalized_sha256: Some(ident.normalized_sha256),
            dat_verified: false,
            updated_at_unix: now,
            internal_id: header.as_ref().and_then(|h| h.internal_id.clone()),
            internal_title: header.and_then(|h| h.internal_title),
            parent_rel_path: None,
            mod_label: None,
            is_recognized: true,
            system_file: false,
        };
        store
            .file_system_choice_set(&src.id, &final_rel, Some(&canon_plat))
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;
        store.vault_upsert_item(&rec).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
        if placed.written {
            files_copied += 1;
            bytes_written = bytes_written.saturating_add(ident.bytes);
        } else {
            already_present += 1;
        }
    }

    let card_label = card_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let _ = store.activity_upsert(&ActivityRecord {
        id: format!("vault-pull-{}-{now}", &planned.plan_id[..12]),
        kind: ActivityKind::LibrarySync,
        title: format!("Synced {} ROMs from card", canon_plat.to_uppercase()),
        detail: format!("{files_copied} files copied into {}", src.name),
        target_device: None,
        card_label,
        stage: DurabilityStage::Committed,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            bytes_written,
            verified_files: files_copied,
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    Ok(tau_engine::variants::PullFromCardReport {
        games_imported: files_copied.saturating_add(already_present),
        files_copied,
        already_present,
        bytes_written,
        controls_imported: 0,
    })
}

/// Identifies ROM files on a card folder that are not present in the local library.
#[tauri::command(async)]
pub fn vault_card_missing_roms(
    state: tauri::State<'_, HostState>,
    card: String,
    platform_id: String,
    entries: Vec<tau_engine::variants::CardMissingRom>,
) -> Result<Vec<tau_engine::variants::CardMissingRom>, TauError> {
    card_missing_roms_inner(&state.store, &card, &platform_id, entries)
}

/// Plans copying selected ROM files from a card folder into a local library source.
#[tauri::command(async)]
pub fn vault_pull_from_card_plan(
    state: tauri::State<'_, HostState>,
    card: String,
    platform_id: String,
    source_id: String,
    card_rel_paths: Vec<String>,
) -> Result<tau_engine::variants::PullFromCardPlan, TauError> {
    vault_pull_from_card_plan_inner(&state.store, &card, &platform_id, &source_id, &card_rel_paths)
}

/// Executes a reviewed ROM copy from an open card into a local library source.
#[tauri::command(async)]
pub fn vault_pull_from_card_execute(
    state: tauri::State<'_, HostState>,
    card: String,
    platform_id: String,
    source_id: String,
    card_rel_paths: Vec<String>,
    confirmation: String,
) -> Result<tau_engine::variants::PullFromCardReport, TauError> {
    vault_pull_from_card_execute_inner(
        &state.store,
        &card,
        &platform_id,
        &source_id,
        &card_rel_paths,
        &confirmation,
    )
}

#[cfg(test)]
mod card_pull_tests {
    use super::*;

    #[test]
    fn identifies_missing_card_roms_and_pulls_safely_with_sha_verification() {
        let root = ApprovedTempRoot::new_in_system_temp("vault-card-pull").unwrap();
        let vault = root.path().join("vault");
        let card = root.path().join("card");
        fs::create_dir_all(vault.join("gb")).unwrap();
        fs::create_dir_all(card.join("Assets/gb/common")).unwrap();

        fs::write(vault.join("gb/Existing.gb"), b"existing-bytes").unwrap();
        fs::write(card.join("Assets/gb/common/Existing.gb"), b"existing-bytes").unwrap();
        fs::write(card.join("Assets/gb/common/NewCardGame.gb"), b"new-card-rom").unwrap();

        let store = tau_host::HostStore::open_in_memory().unwrap();
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "v1", "kind": "local_vault", "name": "Main", "location": vault.to_string_lossy(),
            "enabled": true, "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        store.library_source_upsert(&source).unwrap();
        store
            .vault_upsert_item(
                &serde_json::from_value(serde_json::json!({
                    "source_id": "v1", "rel_path": "gb/Existing.gb", "platform_id": "gb",
                    "title": "Existing", "canonical_title": null, "region": null,
                    "bytes": 14, "hash_method": null, "raw_crc32": null, "raw_sha256": null,
                    "normalized_crc32": null, "normalized_sha256": null, "dat_verified": false,
                    "updated_at_unix": 0
                }))
                .unwrap(),
            )
            .unwrap();

        let card_str = card.to_string_lossy().into_owned();
        let entries = vec![
            tau_engine::variants::CardMissingRom {
                name: "Existing.gb".into(),
                card_rel_path: "Assets/gb/common/Existing.gb".into(),
                folder_rel: "Assets/gb/common".into(),
                bytes: 14,
                kind: "Rom".into(),
                modified: 0,
            },
            tau_engine::variants::CardMissingRom {
                name: "NewCardGame.gb".into(),
                card_rel_path: "Assets/gb/common/NewCardGame.gb".into(),
                folder_rel: "Assets/gb/common".into(),
                bytes: 12,
                kind: "Rom".into(),
                modified: 0,
            },
        ];

        let missing = card_missing_roms_inner(&store, &card_str, "gb", entries).unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].name, "NewCardGame.gb");

        let rels = vec![missing[0].card_rel_path.clone()];
        let planned = vault_pull_from_card_plan_inner(&store, &card_str, "gb", "v1", &rels).unwrap();
        assert_eq!(planned.files_to_copy, 1);
        assert_eq!(planned.files[0].dest_rel_path, "gb/NewCardGame.gb");
        assert!(
            vault_pull_from_card_execute_inner(&store, &card_str, "gb", "v1", &rels, "wrong")
                .is_err()
        );

        let report =
            vault_pull_from_card_execute_inner(&store, &card_str, "gb", "v1", &rels, &planned.plan_id)
                .unwrap();
        assert_eq!(report.files_copied, 1);
        assert_eq!(
            fs::read(vault.join("gb/NewCardGame.gb")).unwrap(),
            b"new-card-rom"
        );
        // Re-checking missing returns empty.
        let missing_after = card_missing_roms_inner(&store, &card_str, "gb", missing).unwrap();
        assert!(missing_after.is_empty());
    }
}

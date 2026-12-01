//! Tauri commands for M2 Local Vault scanning, Layer-2 headerless hashing, bound-artifact move
//! planning, and non-destructive IPS/BPS/UPS ROM patching (`D-027`, `D-030`).

use crate::{host_cmds::HostState, TauError};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::Emitter;
use tau_core::ErrorCode;
use tau_engine::{
    bound_artifacts::{self, BoundMovePlan},
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    identity::{self, ContentIdentity, DatMatch},
    library_source::{LibrarySourceKind, VaultItemRecord},
    patch::{self, DerivationRecipe, PatchPreview},
    staging::ApprovedTempRoot,
};
use tau_providers::{LocalVaultAdapter, VAULT_SCAN_CANCELLED, VaultScanControl};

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

    let mut latest_walk = tau_providers::LocalVaultWalkProgress::default();
    let items = LocalVaultAdapter
        .list_items_with_progress(&source, Some(&control), |wp| {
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
        records.push(VaultItemRecord {
            source_id: item.source_id,
            rel_path: item.rel_path,
            platform_id: item.platform_id,
            title: item.title,
            canonical_title: None,
            region: None,
            bytes: item.bytes,
            hash_method: id.as_ref().map(|x| x.hash_method),
            raw_crc32: id.as_ref().map(|x| x.raw_crc32.clone()),
            raw_sha256: id.as_ref().map(|x| x.raw_sha256.clone()),
            normalized_crc32: id.as_ref().map(|x| x.normalized_crc32.clone()),
            normalized_sha256: id.as_ref().map(|x| x.normalized_sha256.clone()),
            dat_verified: false,
            updated_at_unix: now,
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
    Ok(patch::preview_patch(
        &base_bytes,
        &base_name,
        &patch_bytes,
        &patch_name,
    ))
}

#[tauri::command(async)]
pub fn vault_apply_patch(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    base_rom_path: String,
    patch_path: String,
    output_dir: Option<String>,
    output_name: Option<String>,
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
    let preview = patch::preview_patch(&base_bytes, &base_name, &patch_bytes, &patch_name);

    let dest_dir: PathBuf = output_dir
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| base_p.parent().map(Path::to_path_buf))
        .ok_or_else(|| TauError {
            code: ErrorCode::InvalidPathReference,
            message: "could not resolve output directory for patched ROM".into(),
        })?;
    let out_file_name = output_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| preview.suggested_output_name.clone());

    if out_file_name.contains('/') || out_file_name.contains('\\') || out_file_name.contains("..") {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "output filename cannot contain path separators or traversal".into(),
        });
    }

    let final_path = dest_dir.join(&out_file_name);
    if final_path == base_p {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "non-destructive patcher refuses to overwrite the base ROM file".into(),
        });
    }

    let patched_bytes = patch::apply_patch_bytes(&base_bytes, &patch_bytes).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.0,
    })?;
    let out_id = identity::compute_identity(&patched_bytes, None);

    // Stage patched output inside ApprovedTempRoot and verify before writing out.
    let stage = ApprovedTempRoot::new_in_system_temp("tau-patch")?;
    let staged_file = stage.resolve_rel(Path::new(&out_file_name))?;
    fs::write(&staged_file, &patched_bytes)?;
    let staged_readback = fs::read(&staged_file)?;
    let readback_id = identity::compute_identity(&staged_readback, None);
    if readback_id.raw_sha256 != out_id.raw_sha256 {
        return Err(TauError {
            code: ErrorCode::Io,
            message: "staged patched ROM failed readback verification".into(),
        });
    }

    let _card_lock = crate::begin_card_write(&app, &dest_dir.to_string_lossy())?;
    fs::create_dir_all(&dest_dir)?;
    fs::copy(&staged_file, &final_path)?;

    let now = unix_now();
    let recipe_id = format!("drv-{now}-{}", out_id.raw_crc32);
    let recipe = DerivationRecipe {
        id: recipe_id.clone(),
        base_rel: base_rom_path,
        base_sha256: preview.base_sha256,
        patch_name: patch_name.clone(),
        patch_format: preview.format,
        output_rel: final_path.to_string_lossy().into_owned(),
        output_sha256: out_id.raw_sha256,
        output_crc32: out_id.raw_crc32,
        output_bytes: patched_bytes.len() as u64,
        created_at_unix: now,
    };

    state.store.derivation_insert(&recipe).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("patch-{recipe_id}"),
        kind: ActivityKind::RomPatch,
        title: format!("Patched ROM · {out_file_name}"),
        detail: format!("Applied {patch_name} non-destructively (base ROM preserved)"),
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

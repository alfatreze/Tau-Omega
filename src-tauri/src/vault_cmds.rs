//! Tauri commands for M2 Local Vault scanning, Layer-2 headerless hashing, bound-artifact move
//! planning, and non-destructive IPS/BPS/UPS ROM patching (`D-027`, `D-030`).

use crate::{host_cmds::HostState, TauError};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::ErrorCode;
use tau_engine::{
    bound_artifacts::{self, BoundMovePlan},
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    identity::{self, ContentIdentity, DatMatch},
    library_source::{LibrarySourceAdapter, LibrarySourceKind, VaultItemRecord},
    patch::{self, DerivationRecipe, PatchPreview},
    staging::ApprovedTempRoot,
};
use tau_providers::LocalVaultAdapter;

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
pub fn vault_scan_source(
    state: tauri::State<'_, HostState>,
    source_id: String,
    compute_hashes: bool,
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

    let items = LocalVaultAdapter
        .list_items(&source)
        .map_err(|msg| TauError {
            code: ErrorCode::Io,
            message: msg,
        })?;
    let now = unix_now();
    let root = Path::new(&source.location);
    let mut records = Vec::with_capacity(items.len());

    for item in items {
        let id = if compute_hashes {
            let full = root.join(&item.rel_path);
            fs::read(&full)
                .ok()
                .map(|bytes| identity::compute_identity(&bytes, item.platform_id.as_deref()))
        } else {
            None
        };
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

    state
        .store
        .vault_replace_source_items(&source.id, &records)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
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

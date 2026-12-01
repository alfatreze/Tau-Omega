//! Tauri commands for M3 RomM LibrarySourceAdapter, 1G1R filtering, 3-Way Save Sync,
//! and metadata field locks (`D-029`, `D-030`).

use crate::{begin_card_write, host_cmds::HostState, TauError};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::ErrorCode;
use tau_engine::{
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    filter_1g1r::{OneG1RPolicy, OneG1RResult, filter_one_game_one_rom},
    library_source::{LibrarySourceCapabilities, LibrarySourceConfig, LibrarySourceKind},
    save_sync::{
        SaveFormat, SaveSyncBaseline, SaveSyncDirection, SaveSyncPlan, normalize_save_bytes,
        plan_three_way_save_sync,
    },
    staging::ApprovedTempRoot,
    target_pack::canonical_sha256,
};
use tau_host::{SecretStore, StoredMetadataLock};

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn map_host_err(err: tau_host::HostError) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: err.to_string(),
    }
}

fn canonical_card_key(card: &str) -> String {
    let trimmed = card.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    fs::canonicalize(trimmed)
        .unwrap_or_else(|_| Path::new(trimmed).to_path_buf())
        .to_string_lossy()
        .into_owned()
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RommConnectResult {
    pub source: LibrarySourceConfig,
    pub items_synced: usize,
    pub platforms_count: usize,
}

/// Saves optional credentials strictly in OS Keychain and syncs ROM metadata from RomM.
#[tauri::command(async)]
pub fn romm_connect_and_sync(
    state: tauri::State<'_, HostState>,
    source_id: String,
    name: String,
    base_url: String,
    username: Option<String>,
    secret_token: Option<String>,
) -> Result<RommConnectResult, TauError> {
    let clean_url = tau_net::romm::normalize_romm_base_url(&base_url).map_err(|msg| TauError {
        code: ErrorCode::InvalidPathReference,
        message: msg,
    })?;
    let sid = source_id.trim().to_string();
    if sid.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "RomM source ID cannot be empty.".into(),
        });
    }

    let secret_account = format!("romm:{sid}");
    let provided_secret = secret_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(sec) = &provided_secret {
        state
            .secrets
            .set_secret(&secret_account, sec)
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?;
    }
    let resolved_secret = match provided_secret {
        Some(s) => Some(s),
        None => state
            .secrets
            .get_secret(&secret_account)
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: e.to_string(),
            })?,
    };

    let sync = tau_net::romm::fetch_romm_library(
        &clean_url,
        username.as_deref(),
        resolved_secret.as_deref(),
        &sid,
    )
    .map_err(|msg| TauError {
        code: ErrorCode::Io,
        message: msg,
    })?;

    let cfg = LibrarySourceConfig {
        id: sid.clone(),
        kind: LibrarySourceKind::Romm,
        name: if name.trim().is_empty() {
            "RomM Server".into()
        } else {
            name.trim().to_string()
        },
        location: clean_url,
        enabled: true,
        capabilities: LibrarySourceCapabilities {
            offline_available: false,
            supports_collections: true,
            supports_saves_sync: true,
            requires_auth: resolved_secret.is_some(),
        },
    };
    state
        .store
        .library_source_upsert(&cfg)
        .map_err(map_host_err)?;
    state
        .store
        .vault_replace_source_items(&sid, &sync.items)
        .map_err(map_host_err)?;

    let now = unix_now();
    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("romm-sync-{sid}-{now}"),
        kind: ActivityKind::LibrarySync,
        title: format!("Synced RomM source '{}'", cfg.name),
        detail: format!(
            "Indexed {} item(s) across {} platform(s) from {}",
            sync.items.len(),
            sync.platforms_count,
            sync.server_url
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
            verified_files: sync.items.len() as u32,
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    Ok(RommConnectResult {
        source: cfg,
        items_synced: sync.items.len(),
        platforms_count: sync.platforms_count,
    })
}

/// Applies non-destructive 1G1R filtering over persisted Vault items.
#[tauri::command(async)]
pub fn vault_filter_1g1r(
    state: tauri::State<'_, HostState>,
    source_id: Option<String>,
    policy: Option<OneG1RPolicy>,
) -> Result<OneG1RResult, TauError> {
    let mut items = state
        .store
        .vault_list_items(None, None)
        .map_err(map_host_err)?;
    if let Some(sid) = source_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        items.retain(|i| i.source_id == sid);
    }
    Ok(filter_one_game_one_rom(
        &items,
        &policy.unwrap_or_default(),
    ))
}

fn read_optional_bytes(path: &str) -> Result<Option<Vec<u8>>, TauError> {
    match fs::read(Path::new(path)) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(TauError::from(e)),
    }
}

#[tauri::command(async)]
pub fn save_sync_plan(
    state: tauri::State<'_, HostState>,
    game_key: String,
    target_id: String,
    card_path: String,
    card_save_path: String,
    vault_save_path: String,
    card_format: SaveFormat,
    vault_format: SaveFormat,
) -> Result<SaveSyncPlan, TauError> {
    let card_key = canonical_card_key(&card_path);
    let baseline = state
        .store
        .get_save_sync_baseline(&game_key, &target_id, &card_key)
        .map_err(map_host_err)?;
    let card_bytes = read_optional_bytes(&card_save_path)?;
    let vault_bytes = read_optional_bytes(&vault_save_path)?;

    Ok(plan_three_way_save_sync(
        baseline.as_ref().map(|b| b.base_sha256.as_str()),
        card_bytes.as_deref(),
        vault_bytes.as_deref(),
        card_format,
        vault_format,
    ))
}

#[tauri::command(async)]
pub fn save_sync_execute(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    game_key: String,
    target_id: String,
    card_path: String,
    card_save_path: String,
    vault_save_path: String,
    card_format: SaveFormat,
    vault_format: SaveFormat,
    direction: SaveSyncDirection,
) -> Result<SaveSyncPlan, TauError> {
    if direction == SaveSyncDirection::Noop {
        return save_sync_plan(
            state,
            game_key,
            target_id,
            card_path,
            card_save_path,
            vault_save_path,
            card_format,
            vault_format,
        );
    }

    let stage = ApprovedTempRoot::new_in_system_temp("tau-save-sync").map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;
    let staged_file = stage.resolve_rel(Path::new("normalized.sav")).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })?;

    let (normalized_sha, bytes_written) = match direction {
        SaveSyncDirection::CardToVault => {
            let raw = fs::read(Path::new(&card_save_path))?;
            let canonical = normalize_save_bytes(&raw, card_format, SaveFormat::RawSav);
            let out_bytes = normalize_save_bytes(&canonical, SaveFormat::RawSav, vault_format);
            fs::write(&staged_file, &out_bytes)?;
            let dest = Path::new(&vault_save_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&staged_file, dest)?;
            (canonical_sha256(&canonical), out_bytes.len() as u64)
        }
        SaveSyncDirection::VaultToCard => {
            let raw = fs::read(Path::new(&vault_save_path))?;
            let canonical = normalize_save_bytes(&raw, vault_format, SaveFormat::RawSav);
            let out_bytes = normalize_save_bytes(&canonical, SaveFormat::RawSav, card_format);
            fs::write(&staged_file, &out_bytes)?;
            let _guard = begin_card_write(&app, &card_path)?;
            let dest = Path::new(&card_save_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&staged_file, dest)?;
            (canonical_sha256(&canonical), out_bytes.len() as u64)
        }
        SaveSyncDirection::Noop => unreachable!(),
    };

    let now = unix_now();
    let card_key = canonical_card_key(&card_path);
    state
        .store
        .upsert_save_sync_baseline(&SaveSyncBaseline {
            game_key: game_key.clone(),
            target_id: target_id.clone(),
            card_key: card_key.clone(),
            base_sha256: normalized_sha.clone(),
            card_sha256: normalized_sha.clone(),
            vault_sha256: normalized_sha,
            synced_at: now,
        })
        .map_err(map_host_err)?;

    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("savesync-{target_id}-{now}"),
        kind: ActivityKind::SaveSync,
        title: format!("Synced save for {game_key}"),
        detail: format!("3-way save sync ({direction:?}) to {target_id}"),
        target_device: None,
        card_label: Path::new(&card_path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned()),
        stage: DurabilityStage::Verified,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            bytes_written,
            verified_files: 1,
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    save_sync_plan(
        state,
        game_key,
        target_id,
        card_path,
        card_save_path,
        vault_save_path,
        card_format,
        vault_format,
    )
}

#[tauri::command(async)]
pub fn metadata_locks_list(
    state: tauri::State<'_, HostState>,
    item_key: String,
) -> Result<Vec<StoredMetadataLock>, TauError> {
    state
        .store
        .list_metadata_locks(&item_key)
        .map_err(map_host_err)
}

#[tauri::command(async)]
pub fn metadata_lock_upsert(
    state: tauri::State<'_, HostState>,
    item_key: String,
    field_name: String,
    provider_id: String,
    locked: bool,
    value_json: String,
) -> Result<StoredMetadataLock, TauError> {
    let lock = StoredMetadataLock {
        item_key,
        field_name,
        provider_id,
        locked,
        value_json,
        updated_at: unix_now(),
    };
    state
        .store
        .upsert_metadata_lock(&lock)
        .map_err(map_host_err)?;
    Ok(lock)
}

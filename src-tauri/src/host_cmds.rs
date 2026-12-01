//! Tauri commands for unified SQLite state, OS Keychain credentials, Activity durability
//! records, built-in core modules, and hybrid local/remote library sources (`D-027`..`D-030`).

use crate::TauError;
use std::{collections::BTreeMap, sync::Arc};
use tau_core::ErrorCode;
use tau_engine::{
    durability::{ActivityRecord, ActivityStatus, DurabilityStage},
    library_source::LibrarySourceConfig,
    plugin::CoreModuleDescriptor,
};
use tau_host::{HostError, HostStore, OsKeychainStore, SecretStore};

pub struct HostState {
    pub store: Arc<HostStore>,
    pub secrets: Arc<OsKeychainStore>,
}

impl HostState {
    pub fn new(store: HostStore) -> Self {
        Self {
            store: Arc::new(store),
            secrets: Arc::new(OsKeychainStore::default()),
        }
    }
}

fn map_host_err(err: HostError) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: err.to_string(),
    }
}

#[tauri::command(async)]
pub fn host_kv_get(
    state: tauri::State<'_, HostState>,
    namespace: String,
    key: String,
) -> Result<Option<String>, TauError> {
    state.store.kv_get(&namespace, &key).map_err(map_host_err)
}

#[tauri::command(async)]
pub fn host_kv_set(
    state: tauri::State<'_, HostState>,
    namespace: String,
    key: String,
    value_json: String,
) -> Result<(), TauError> {
    state
        .store
        .kv_set(&namespace, &key, &value_json)
        .map_err(map_host_err)
}

#[tauri::command(async)]
pub fn host_kv_list(
    state: tauri::State<'_, HostState>,
    namespace: String,
) -> Result<BTreeMap<String, String>, TauError> {
    state.store.kv_list(&namespace).map_err(map_host_err)
}

#[tauri::command(async)]
pub fn host_kv_import_batch(
    state: tauri::State<'_, HostState>,
    namespace: String,
    entries: BTreeMap<String, String>,
) -> Result<usize, TauError> {
    state
        .store
        .kv_import_missing_batch(&namespace, &entries)
        .map_err(map_host_err)
}

#[tauri::command(async)]
pub fn host_secret_has(
    state: tauri::State<'_, HostState>,
    account: String,
) -> Result<bool, TauError> {
    state.secrets.has_secret(&account).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })
}

#[tauri::command(async)]
pub fn host_secret_set(
    state: tauri::State<'_, HostState>,
    account: String,
    secret: String,
) -> Result<(), TauError> {
    state
        .secrets
        .set_secret(&account, &secret)
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })
}

#[tauri::command(async)]
pub fn host_secret_delete(
    state: tauri::State<'_, HostState>,
    account: String,
) -> Result<(), TauError> {
    state.secrets.delete_secret(&account).map_err(|e| TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    })
}

#[tauri::command(async)]
pub fn activity_list(
    state: tauri::State<'_, HostState>,
    limit: Option<usize>,
    problems_only: Option<bool>,
) -> Result<Vec<ActivityRecord>, TauError> {
    state
        .store
        .activity_list(limit.unwrap_or(100), problems_only.unwrap_or(false))
        .map_err(map_host_err)
}

#[tauri::command(async)]
pub fn activity_record(
    state: tauri::State<'_, HostState>,
    record: ActivityRecord,
) -> Result<(), TauError> {
    state.store.activity_upsert(&record).map_err(map_host_err)
}

#[tauri::command(async)]
pub fn activity_advance_stage(
    state: tauri::State<'_, HostState>,
    id: String,
    next_stage: DurabilityStage,
    status: ActivityStatus,
    error_code: Option<u16>,
    error_message: Option<String>,
) -> Result<ActivityRecord, TauError> {
    state
        .store
        .activity_advance_stage(&id, next_stage, status, error_code, error_message)
        .map_err(map_host_err)
}

#[tauri::command]
pub fn core_modules_list() -> Vec<CoreModuleDescriptor> {
    tau_modules::builtin_modules()
}

#[tauri::command(async)]
pub fn library_sources_list(
    state: tauri::State<'_, HostState>,
) -> Result<Vec<LibrarySourceConfig>, TauError> {
    state.store.library_source_list().map_err(map_host_err)
}

#[tauri::command(async)]
pub fn library_sources_upsert(
    state: tauri::State<'_, HostState>,
    source: LibrarySourceConfig,
) -> Result<(), TauError> {
    state
        .store
        .library_source_upsert(&source)
        .map_err(map_host_err)
}

#[tauri::command(async)]
pub fn library_sources_delete(
    state: tauri::State<'_, HostState>,
    id: String,
) -> Result<(), TauError> {
    state.store.library_source_delete(&id).map_err(map_host_err)
}

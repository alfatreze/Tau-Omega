//! Tauri commands for Game Bub multi-device support (`D-026`, G0–G3): device detection, read-only card/core/BIOS
//! inspection, verified zip download, and reviewed plan/execute for install, update, and removal.

use crate::{ErrorCode, PREFS_FILE, TauError, begin_card_write, config_dir, install_backup_root, read_prefs};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::{
    device::{self, CardDeviceInfo, DeviceKind},
    gamebub::{self, GameBubCardView},
    gamebub_files::{
        self, GameBubAddPlan, GameBubAddReport, GameBubCoreFilesView, GameBubDeletePlan,
        GameBubDeleteReport,
    },
    gamebub_install::{
        self, GameBubInstallPlan, GameBubInstallReport, GameBubRemovePlan, GameBubRemoveReport,
    },
};
use tau_net::marketplace::{self, Http, Transport};
use tauri::Manager;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn cache(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    app.path()
        .app_cache_dir()
        .map_err(|e| TauError { code: ErrorCode::Io, message: e.to_string() })
}

/// Detects whether a card root is for Analogue Pocket, Game Bub, or blank/unknown. Read-only.
#[tauri::command(async)]
pub fn card_detect_device(card: String) -> CardDeviceInfo {
    device::detect_card(Path::new(&card))
}

/// Inspects a Game Bub card: installed cores under `/cores/` and built-in BIOS files under `/system/`. Read-only.
#[tauri::command(async)]
pub fn gamebub_inspect_card(card: String) -> GameBubCardView {
    gamebub::inspect_card(Path::new(&card))
}

#[derive(Serialize)]
pub struct GameBubDownloaded {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    pub bundled_core_ids: Vec<String>,
}

/// Downloads a Game Bub core zip from `cores.gamebub.net`'s catalog entry, checks `asset_sha256` and zip safety.
#[tauri::command(async)]
pub fn gamebub_download_core(
    app: tauri::AppHandle,
    core_id: String,
) -> Result<GameBubDownloaded, TauError> {
    let dir = cache(&app)?;
    let cat = marketplace::fetch_gamebub_catalog(&Http, &dir, now(), false)?.catalog;
    let core = cat
        .cores
        .iter()
        .find(|c| c.device == DeviceKind::GameBub && c.id == core_id)
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Game Bub core '{core_id}' is not in the catalog."),
        })?;
    if core.download_url.is_empty() {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("'{core_id}' has no published download URL."),
        });
    }
    let dl_dir = dir.join("marketplace").join("gamebub-downloads");
    fs::create_dir_all(&dl_dir)?;
    let safe_name = format!(
        "{}-{}.zip",
        core.id.replace(['/', '\\'], "_"),
        core.version.replace(['/', '\\'], "_")
    );
    let dest = dl_dir.join(safe_name);
    let (status, bytes, sha256) = Http.download(&core.download_url, 64 * 1024 * 1024, &dest)?;
    if status != 200 {
        let _ = fs::remove_file(&dest);
        return Err(TauError {
            code: ErrorCode::Io,
            message: format!("Download failed with HTTP status {status}."),
        });
    }
    let raw = fs::read(&dest)?;
    let expected = (!core.asset_sha256.is_empty()).then_some(core.asset_sha256.as_str());
    let vetted = match gamebub_install::inspect_zip(&raw, expected) {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_file(&dest);
            return Err(e);
        }
    };
    let bundled_core_ids = vetted.cores.iter().map(|c| c.core.id.clone()).collect();
    Ok(GameBubDownloaded {
        path: dest.to_string_lossy().into_owned(),
        sha256,
        bytes,
        bundled_core_ids,
    })
}

/// Plans installing one or all cores from a Game Bub zip onto `card`. Read-only.
#[tauri::command(async)]
pub fn gamebub_plan_install(
    card: String,
    zip_path: String,
    only_core: Option<String>,
    expected_sha256: Option<String>,
) -> Result<GameBubInstallPlan, TauError> {
    let raw = fs::read(&zip_path)?;
    gamebub_install::plan_install(
        Path::new(&card),
        &raw,
        only_core.as_deref(),
        expected_sha256.as_deref(),
    )
}

/// Executes a reviewed Game Bub core install/update onto `card`.
#[tauri::command(async)]
pub fn gamebub_execute_install(
    app: tauri::AppHandle,
    card: String,
    zip_path: String,
    only_core: Option<String>,
    expected_sha256: Option<String>,
    confirmation: String,
) -> Result<GameBubInstallReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let backup = install_backup_root(&app)?;
    let raw = fs::read(&zip_path)?;
    gamebub_install::execute_install(
        Path::new(&card),
        &raw,
        only_core.as_deref(),
        expected_sha256.as_deref(),
        &confirmation,
        &backup,
    )
}

/// Plans removing an installed Game Bub core from `card`. Read-only.
#[tauri::command(async)]
pub fn gamebub_plan_remove(card: String, core_id: String) -> Result<GameBubRemovePlan, TauError> {
    gamebub_install::plan_remove(Path::new(&card), &core_id)
}

/// Executes a reviewed Game Bub core removal after verified backup outside the card.
#[tauri::command(async)]
pub fn gamebub_execute_remove(
    app: tauri::AppHandle,
    card: String,
    core_id: String,
    confirmation: String,
) -> Result<GameBubRemoveReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let backup = install_backup_root(&app)?;
    gamebub_install::execute_remove(Path::new(&card), &core_id, &confirmation, &backup)
}

fn rom_folder_key(card: &str, core_id: &str) -> String {
    format!(
        "{}::{}",
        card.trim_end_matches(['/', '\\']),
        core_id.to_ascii_lowercase()
    )
}

/// The folder the user pinned for this core on this card, if any.
pub(crate) fn pinned_folder(app: &tauri::AppHandle, card: &str, core_id: &str) -> Result<Option<String>, TauError> {
    Ok(read_prefs(app)?.gamebub_rom_folders.get(&rom_folder_key(card, core_id)).cloned())
}

/// Scans ROMs (filtered by declared extensions) and stem-matched companion saves/save states for one Game Bub core.
#[tauri::command(async)]
pub fn gamebub_core_files(
    app: tauri::AppHandle,
    card: String,
    core_id: String,
) -> Result<GameBubCoreFilesView, TauError> {
    let pinned = pinned_folder(&app, &card, &core_id)?;
    gamebub_files::scan_core_files(Path::new(&card), &core_id, pinned.as_deref())
}

/// Pins (or clears) a card-relative folder for one Game Bub core's ROM & save scanning.
#[tauri::command(async)]
pub fn gamebub_set_rom_folder(
    app: tauri::AppHandle,
    card: String,
    core_id: String,
    folder: Option<String>,
) -> Result<Option<String>, TauError> {
    let clean = match folder.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let norm = gamebub_files::normalize_rel_folder(raw)?;
            if norm.is_empty() { None } else { Some(norm) }
        }
        None => None,
    };
    let key = rom_folder_key(&card, &core_id);
    let mut prefs = read_prefs(&app)?;
    if let Some(ref f) = clean {
        prefs.gamebub_rom_folders.insert(key, f.clone());
    } else {
        prefs.gamebub_rom_folders.remove(&key);
    }
    let dir = config_dir(&app)?;
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join(PREFS_FILE),
        serde_json::to_vec_pretty(&prefs).map_err(|e| TauError {
            code: ErrorCode::Json,
            message: e.to_string(),
        })?,
    )?;
    Ok(clean)
}

/// Plans adding ROM files to a destination folder on a Game Bub card. Read-only.
#[tauri::command(async)]
pub fn gamebub_plan_add_files(
    card: String,
    core_id: String,
    dest_folder: String,
    sources: Vec<String>,
    replace: bool,
) -> Result<GameBubAddPlan, TauError> {
    gamebub_files::plan_add_files(Path::new(&card), &core_id, &dest_folder, &sources, replace)
}

/// Executes a reviewed ROM copy plan onto a Game Bub card with atomic + read-back verification.
#[tauri::command(async)]
pub fn gamebub_execute_add_files(
    app: tauri::AppHandle,
    card: String,
    core_id: String,
    dest_folder: String,
    sources: Vec<String>,
    replace: bool,
    confirmation: String,
) -> Result<GameBubAddReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let backup = install_backup_root(&app)?;
    gamebub_files::execute_add_files(
        Path::new(&card),
        &core_id,
        &dest_folder,
        &sources,
        replace,
        &confirmation,
        &backup,
    )
}

/// Plans removing selected ROM/save files from a Game Bub card. Read-only.
#[tauri::command(async)]
pub fn gamebub_plan_delete_files(
    card: String,
    core_id: String,
    rel_paths: Vec<String>,
) -> Result<GameBubDeletePlan, TauError> {
    gamebub_files::plan_delete_files(Path::new(&card), &core_id, &rel_paths)
}

/// Executes a reviewed file removal on a Game Bub card after verified external backup.
#[tauri::command(async)]
pub fn gamebub_execute_delete_files(
    app: tauri::AppHandle,
    card: String,
    core_id: String,
    rel_paths: Vec<String>,
    confirmation: String,
) -> Result<GameBubDeleteReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let backup = install_backup_root(&app)?;
    gamebub_files::execute_delete_files(
        Path::new(&card),
        &core_id,
        &rel_paths,
        &confirmation,
        &backup,
    )
}

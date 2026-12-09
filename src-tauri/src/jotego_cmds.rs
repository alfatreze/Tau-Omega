//! Tauri commands for the opt-in Jotego platform renaming (`Platforms/jt*.json` only, never `Cores/`).

use super::*;
use tau_core::jotego_card::{self, JotegoDriftReport, JotegoRenamePlan, JotegoRenameReport};

/// Read-only: how many installed Jotego platforms still show stock `jt*` names, and whether another rename tool seems to manage them.
#[tauri::command(async)]
pub fn jotego_rename_drift(card: String) -> Result<JotegoDriftReport, TauError> {
    jotego_card::detect_drift(Path::new(&card))
}

/// Read-only: the reviewable rename plan with its confirmation token.
#[tauri::command(async)]
pub fn jotego_rename_plan(card: String) -> Result<JotegoRenamePlan, TauError> {
    jotego_card::plan_rename(Path::new(&card))
}

/// Runs a reviewed plan: originals are backed up outside the card first, customized names are never touched, Pocket catalog caches are cleared.
#[tauri::command(async)]
pub fn jotego_rename_execute(app: tauri::AppHandle, card: String, confirmation: String) -> Result<JotegoRenameReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    jotego_card::execute_rename(Path::new(&card), &confirmation, &jotego_backup_root(&app)?)
}

/// Puts the backed-up original stock `Platforms/jt*.json` files back and clears the Pocket catalog caches.
#[tauri::command(async)]
pub fn jotego_rename_restore(app: tauri::AppHandle, card: String) -> Result<JotegoRenameReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    jotego_card::restore_originals(Path::new(&card), &jotego_backup_root(&app)?)
}

/// Post-install hook. Only when the user opted in (`manage_jotego_names`): renames stock Jotego platforms the install just (re)wrote.
/// Every failure is ignored so a core install never fails because of a rename.
pub(crate) fn auto_reapply(app: &tauri::AppHandle, card: &Path) {
    if !read_prefs(app).map(|p| p.manage_jotego_names).unwrap_or(false) {
        return;
    }
    if let Ok(root) = jotego_backup_root(app) {
        let _ = jotego_card::reapply_stock_names(card, &root);
    }
}

//! Opt-in, safe renaming of Jotego platforms on an Analogue Pocket SD card.
//!
//! Jotego's `jt*` cores ship `Platforms/jt<name>.json` files whose display name is the raw slug
//! (`"jtbiocom"`) and whose manufacturer is `"JT FPGA"`. This module replaces only those stock
//! placeholders with the clean metadata from [`crate::jotego_names`].
//!
//! Safety rules (enforced here, relied on by the UI):
//! - `Cores/` is never touched (renaming a core folder or editing `core.json` would break the
//!   Pocket's asset paths and the updater's identification).
//! - Only `Platforms/jt*.json` files whose slug is known to `jotego_names` are ever written.
//! - Only `platform.name`, `platform.manufacturer` and `platform.year` change; every other JSON
//!   field is kept.
//! - Names that a user, an artwork pack or another tool already customised are never overwritten.
//! - Originals are copied outside the card before any write; Pocket catalog caches are cleared
//!   afterwards so the new names show on the next boot.

use crate::{ErrorCode, TauError, jotego_names, sync, update::CATALOG_CACHES};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Folder (inside the backup root) holding the first-ever copy of each stock platform file.
const ORIGINALS_DIR: &str = "originals";
/// Card-root settings files of `pupdate`, the community Pocket updater.
const PUPDATE_SETTINGS_FILES: [&str; 3] = [
    "pupdate_settings.json",
    "pocket_updater_settings.json",
    "pupdate/pupdate_settings.json",
];
/// This many customised `jt*` platform names mean another tool (or the user) manages them.
const EXTERNAL_CUSTOMIZED_THRESHOLD: usize = 2;
/// Most example lines in a drift report.
const MAX_SAMPLES: usize = 6;

/// How one installed `Platforms/jt*.json` relates to the clean Jotego metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum PlatformStatus {
    /// Still Jotego's raw placeholder: safe to rename.
    Stock,
    /// Already shows the clean name: nothing to do.
    AlreadyClean,
    /// The user, an artwork pack or another tool set a different name or manufacturer: skipped.
    Customized,
    /// A `jt*` file Tau Omega has no clean metadata for: skipped.
    Unmapped,
}

/// One `Platforms/jt*.json` file as found on the card.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JotegoPlatformEntry {
    pub slug: String,
    /// Card-relative path, e.g. `"Platforms/jtbiocom.json"`.
    pub rel_path: String,
    pub status: PlatformStatus,
    pub current_name: String,
    pub current_manufacturer: String,
    pub current_year: Option<u32>,
    /// What the file would show after renaming (equal to the current values when nothing would change).
    pub target_name: String,
    pub target_manufacturer: String,
    pub target_year: Option<u32>,
    pub reason: String,
}

/// Cheap, read-only summary the UI shows to explain whether renaming is worthwhile.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JotegoDriftReport {
    /// Installed Jotego platforms still showing raw `jt*` stock names.
    pub stock_count: usize,
    pub clean_count: usize,
    pub customized_count: usize,
    /// Stock + clean + customised platforms Tau Omega knows (unmapped `jt*` files are not counted).
    pub total_jotego: usize,
    pub external_manager_detected: Option<String>,
    /// Up to six examples such as `"jtbiocom -> Bionic Commando"`.
    pub sample_slugs: Vec<String>,
}

/// A reviewed, token-guarded rename plan. Reading it writes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JotegoRenamePlan {
    pub token: String,
    pub to_update: Vec<JotegoPlatformEntry>,
    pub already_clean: usize,
    pub skipped_customized: Vec<JotegoPlatformEntry>,
    pub skipped_unmapped: Vec<JotegoPlatformEntry>,
    /// Card-relative catalog caches that exist now and will be cleared after writing.
    pub caches_to_clear: Vec<String>,
    pub external_manager_detected: Option<String>,
    pub warnings: Vec<String>,
}

/// What a rename, auto-reapply or restore did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JotegoRenameReport {
    pub updated: usize,
    pub skipped: usize,
    pub caches_cleared: usize,
    /// This run's session backup folder (outside the card).
    pub backup_dir: PathBuf,
}

struct Scanned {
    entry: JotegoPlatformEntry,
    /// SHA-256 of the raw file, so a plan goes stale if the file changes.
    hash: String,
}

fn is_jt_slug(slug: &str) -> bool {
    slug.len() >= 2 && slug.is_char_boundary(2) && slug[..2].eq_ignore_ascii_case("jt")
}

/// A platform id usable as a file stem: ASCII letters, digits, `_` and `-` only.
fn is_safe_slug(slug: &str) -> bool {
    is_jt_slug(slug)
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn json_year(value: Option<&Value>) -> Option<u32> {
    match value? {
        Value::Number(n) => n.as_u64().and_then(|y| u32::try_from(y).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn json_text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn parse_platform(bytes: &[u8]) -> Option<Value> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let value: Value = serde_json::from_slice(bytes).ok()?;
    value.get("platform").filter(|p| p.is_object())?;
    Some(value)
}

fn classify(slug: &str, name: &str, manufacturer: &str) -> (PlatformStatus, Option<&'static str>) {
    let Some(meta) = jotego_names::lookup(slug) else {
        return (PlatformStatus::Unmapped, None);
    };
    if jotego_names::is_stock_jotego_platform(slug, name, manufacturer) {
        return (PlatformStatus::Stock, Some(meta.name.as_str()));
    }
    if name.trim().eq_ignore_ascii_case(&meta.name) {
        return (PlatformStatus::AlreadyClean, Some(meta.name.as_str()));
    }
    (PlatformStatus::Customized, Some(meta.name.as_str()))
}

fn scan_file(card: &Path, slug: &str) -> Result<Scanned, TauError> {
    let rel_path = format!("Platforms/{slug}.json");
    let bytes = fs::read(card.join(&rel_path))?;
    let hash = sync::sha256_bytes(&bytes);
    let meta = jotego_names::lookup(slug);
    let mut entry = JotegoPlatformEntry {
        slug: slug.to_string(),
        rel_path,
        status: PlatformStatus::Unmapped,
        current_name: String::new(),
        current_manufacturer: String::new(),
        current_year: None,
        target_name: String::new(),
        target_manufacturer: String::new(),
        target_year: None,
        reason: String::new(),
    };
    let Some(meta) = meta else {
        entry.reason = "No clean Jotego name known for this platform".into();
        return Ok(Scanned { entry, hash });
    };
    entry.target_name = meta.name.clone();
    entry.target_manufacturer = meta.manufacturer.clone();
    let Some(doc) = parse_platform(&bytes) else {
        // Unreadable or not the Pocket `{"platform": {...}}` shape: never touch it.
        entry.status = PlatformStatus::Customized;
        entry.reason = "Platform file is not in the expected format".into();
        entry.target_name.clear();
        entry.target_manufacturer.clear();
        return Ok(Scanned { entry, hash });
    };
    let platform = &doc["platform"];
    entry.current_name = json_text(platform.get("name"));
    entry.current_manufacturer = json_text(platform.get("manufacturer"));
    entry.current_year = json_year(platform.get("year"));
    let (status, _) = classify(slug, &entry.current_name, &entry.current_manufacturer);
    entry.status = status;
    match status {
        PlatformStatus::Stock => {
            // The whole file is still Jotego's placeholder, so its year is a placeholder too.
            entry.target_year = Some(meta.year);
            entry.reason = "Stock Jotego name".into();
        }
        PlatformStatus::AlreadyClean => {
            entry.target_name = entry.current_name.clone();
            entry.target_manufacturer = entry.current_manufacturer.clone();
            entry.target_year = entry.current_year;
            entry.reason = "Already renamed".into();
        }
        PlatformStatus::Customized => {
            entry.target_name = entry.current_name.clone();
            entry.target_manufacturer = entry.current_manufacturer.clone();
            entry.target_year = entry.current_year;
            entry.reason = "Custom name already set".into();
        }
        PlatformStatus::Unmapped => {}
    }
    Ok(Scanned { entry, hash })
}

fn scan_card(card: &Path) -> Result<Vec<Scanned>, TauError> {
    let dir = card.join("Platforms");
    let read = match fs::read_dir(&dir) {
        Ok(read) => read,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut slugs = Vec::new();
    for item in read {
        let item = item?;
        let path = item.path();
        if !path.is_file() {
            continue;
        }
        let (Some(stem), Some(ext)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.extension().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        if ext.eq_ignore_ascii_case("json") && is_safe_slug(stem) {
            slugs.push(stem.to_string());
        }
    }
    slugs.sort();
    slugs.iter().map(|slug| scan_file(card, slug)).collect()
}

fn detect_external_manager(card: &Path, customized_count: usize) -> Option<String> {
    for rel in PUPDATE_SETTINGS_FILES {
        let Ok(bytes) = fs::read(card.join(rel)) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
        let mentions_rename = text.contains("rename")
            || text.contains("platform-names")
            || text.contains("platform_names")
            || text.contains("platform name");
        if text.contains("jotego") && mentions_rename {
            return Some(format!(
                "pupdate ({rel}) is set up to rename Jotego platforms"
            ));
        }
    }
    (customized_count >= EXTERNAL_CUSTOMIZED_THRESHOLD).then(|| {
        format!(
            "{customized_count} Jotego platforms already have custom names (another rename tool or an artwork pack may manage them)"
        )
    })
}

fn count(scanned: &[Scanned], status: PlatformStatus) -> usize {
    scanned.iter().filter(|s| s.entry.status == status).count()
}

/// Reads the card and reports how many Jotego platforms still show stock names. Writes nothing.
pub fn detect_drift(card: &Path) -> Result<JotegoDriftReport, TauError> {
    let scanned = scan_card(card)?;
    let stock_count = count(&scanned, PlatformStatus::Stock);
    let clean_count = count(&scanned, PlatformStatus::AlreadyClean);
    let customized_count = count(&scanned, PlatformStatus::Customized);
    let sample_slugs = scanned
        .iter()
        .filter(|s| s.entry.status == PlatformStatus::Stock)
        .take(MAX_SAMPLES)
        .map(|s| format!("{} -> {}", s.entry.slug, s.entry.target_name))
        .collect();
    Ok(JotegoDriftReport {
        stock_count,
        clean_count,
        customized_count,
        total_jotego: stock_count + clean_count + customized_count,
        external_manager_detected: detect_external_manager(card, customized_count),
        sample_slugs,
    })
}

fn existing_caches(card: &Path) -> Vec<String> {
    CATALOG_CACHES
        .iter()
        .filter(|rel| card.join(rel).is_file())
        .map(|rel| (*rel).to_string())
        .collect()
}

fn plan_token(card: &Path, scanned: &[Scanned]) -> String {
    let mut hasher = Sha256::new();
    let mut feed = |part: &str| {
        hasher.update(part.as_bytes());
        hasher.update([0u8]);
    };
    feed("jotego-rename-v1");
    feed(&card.to_string_lossy());
    for s in scanned
        .iter()
        .filter(|s| s.entry.status == PlatformStatus::Stock)
    {
        let e = &s.entry;
        feed(&e.rel_path);
        feed(&s.hash);
        feed(&e.target_name);
        feed(&e.target_manufacturer);
        feed(&e.target_year.unwrap_or(0).to_string());
    }
    format!("{:x}", hasher.finalize())
}

fn build_plan(card: &Path, scanned: Vec<Scanned>) -> JotegoRenamePlan {
    let customized_count = count(&scanned, PlatformStatus::Customized);
    let external = detect_external_manager(card, customized_count);
    let token = plan_token(card, &scanned);
    let already_clean = count(&scanned, PlatformStatus::AlreadyClean);
    let (mut to_update, mut skipped_customized, mut skipped_unmapped) =
        (Vec::new(), Vec::new(), Vec::new());
    for s in scanned {
        match s.entry.status {
            PlatformStatus::Stock => to_update.push(s.entry),
            PlatformStatus::Customized => skipped_customized.push(s.entry),
            PlatformStatus::Unmapped => skipped_unmapped.push(s.entry),
            PlatformStatus::AlreadyClean => {}
        }
    }
    let mut warnings = Vec::new();
    if let Some(manager) = &external {
        warnings.push(format!(
            "{manager}. Renaming here may fight with it; automatic renaming after installs is paused."
        ));
    }
    if !skipped_customized.is_empty() {
        warnings.push(format!(
            "{} platform(s) with custom names will be left untouched.",
            skipped_customized.len()
        ));
    }
    JotegoRenamePlan {
        token,
        caches_to_clear: if to_update.is_empty() {
            Vec::new()
        } else {
            existing_caches(card)
        },
        to_update,
        already_clean,
        skipped_customized,
        skipped_unmapped,
        external_manager_detected: external,
        warnings,
    }
}

/// Plans renaming stock Jotego platforms. Reads the card; writes nothing.
pub fn plan_rename(card: &Path) -> Result<JotegoRenamePlan, TauError> {
    Ok(build_plan(card, scan_card(card)?))
}

fn ensure_backup_root_safe(backup_root: &Path, card: &Path) -> Result<(), TauError> {
    if backup_root.as_os_str().is_empty() || sync::backup_is_inside(backup_root, card) {
        return Err(TauError::e(
            ErrorCode::UnsafeBackupLocation,
            "Jotego name backup folder must be outside the card.",
        ));
    }
    Ok(())
}

fn unique_session_dir(backup_root: &Path, label: &str) -> PathBuf {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let base = backup_root.join(format!("{label}-{millis}"));
    if !base.exists() {
        return base;
    }
    let mut n = 1usize;
    loop {
        let candidate = backup_root.join(format!("{label}-{millis}-{n}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Copies `bytes` to `dest` and checks the copy reads back identically.
fn write_verified(dest: &Path, bytes: &[u8], what: &str) -> Result<(), TauError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    sync::write_durable(dest, bytes)?;
    if sync::sha256_bytes(&sync::read_back_bytes(dest)?) != sync::sha256_bytes(bytes) {
        return Err(TauError::e(
            ErrorCode::VerificationFailed,
            format!("{what} did not read back identically; nothing was changed."),
        ));
    }
    Ok(())
}

/// Atomic `.part` + rename + read-back write onto the card.
fn write_card_atomic(dest: &Path, bytes: &[u8], rel: &str) -> Result<(), TauError> {
    let part = dest.with_extension("json.part");
    let result = (|| {
        sync::write_durable(&part, bytes)?;
        fs::rename(&part, dest)?;
        if sync::sha256_bytes(&sync::read_back_bytes(dest)?) != sync::sha256_bytes(bytes) {
            return Err(TauError::e(
                ErrorCode::VerificationFailed,
                format!("Read-back verification failed after writing {rel}."),
            ));
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn clear_caches(card: &Path) -> usize {
    CATALOG_CACHES
        .iter()
        .filter(|rel| fs::remove_file(card.join(rel)).is_ok())
        .count()
}

/// Backs up and rewrites the given stock entries. Re-reads each file and skips any that is no
/// longer stock, so a customisation made after planning always wins.
fn apply_entries(
    card: &Path,
    entries: &[JotegoPlatformEntry],
    backup_root: &Path,
) -> Result<JotegoRenameReport, TauError> {
    ensure_backup_root_safe(backup_root, card)?;
    let session = unique_session_dir(backup_root, "session");
    let mut updated = 0usize;
    let mut skipped = 0usize;
    for entry in entries {
        if entry.status != PlatformStatus::Stock || !is_safe_slug(&entry.slug) {
            skipped += 1;
            continue;
        }
        let path = card.join(&entry.rel_path);
        let bytes = fs::read(&path)?;
        let Some(mut doc) = parse_platform(&bytes) else {
            skipped += 1;
            continue;
        };
        let platform = &doc["platform"];
        let (status, _) = classify(
            &entry.slug,
            &json_text(platform.get("name")),
            &json_text(platform.get("manufacturer")),
        );
        if status != PlatformStatus::Stock {
            skipped += 1;
            continue;
        }
        // Backups first: the first-ever original is kept forever; every run also gets a session copy.
        let original = backup_root
            .join(ORIGINALS_DIR)
            .join(format!("{}.json", entry.slug));
        if !original.exists() {
            write_verified(&original, &bytes, &format!("Backup of {}", entry.rel_path))?;
        }
        write_verified(
            &session.join(format!("{}.json", entry.slug)),
            &bytes,
            &format!("Session backup of {}", entry.rel_path),
        )?;
        let Some(map) = doc["platform"].as_object_mut() else {
            skipped += 1;
            continue;
        };
        map.insert("name".into(), Value::String(entry.target_name.clone()));
        map.insert(
            "manufacturer".into(),
            Value::String(entry.target_manufacturer.clone()),
        );
        if let Some(year) = entry.target_year {
            map.insert("year".into(), Value::from(year));
        }
        let out = serde_json::to_vec_pretty(&doc)
            .map_err(|e| TauError::e(ErrorCode::Json, e.to_string()))?;
        write_card_atomic(&path, &out, &entry.rel_path)?;
        updated += 1;
    }
    let caches_cleared = if updated > 0 { clear_caches(card) } else { 0 };
    Ok(JotegoRenameReport {
        updated,
        skipped,
        caches_cleared,
        backup_dir: session,
    })
}

/// Runs a reviewed plan: re-plans, checks the confirmation token, backs up originals outside the
/// card, rewrites the stock platform files atomically and clears the Pocket catalog caches.
pub fn execute_rename(
    card: &Path,
    confirmation: &str,
    backup_root: &Path,
) -> Result<JotegoRenameReport, TauError> {
    let plan = plan_rename(card)?;
    if plan.token != confirmation {
        return Err(TauError::e(
            ErrorCode::ConfirmationMismatch,
            "Confirmation token does not match the current Jotego rename plan; review again.",
        ));
    }
    ensure_backup_root_safe(backup_root, card)?;
    let mut report = apply_entries(card, &plan.to_update, backup_root)?;
    report.skipped += plan.skipped_customized.len() + plan.skipped_unmapped.len();
    Ok(report)
}

/// Post-install hook: renames stock platforms only, never customised ones. When another rename
/// manager is detected it does nothing (`updated: 0`) rather than fight with it.
pub fn reapply_stock_names(
    card: &Path,
    backup_root: &Path,
) -> Result<JotegoRenameReport, TauError> {
    let plan = plan_rename(card)?;
    if plan.external_manager_detected.is_some() || plan.to_update.is_empty() {
        return Ok(JotegoRenameReport {
            updated: 0,
            skipped: plan.to_update.len()
                + plan.skipped_customized.len()
                + plan.skipped_unmapped.len(),
            caches_cleared: 0,
            backup_dir: backup_root.to_path_buf(),
        });
    }
    let mut report = apply_entries(card, &plan.to_update, backup_root)?;
    report.skipped += plan.skipped_customized.len() + plan.skipped_unmapped.len();
    Ok(report)
}

/// Puts the saved original stock `Platforms/jt*.json` files back on the card and clears the
/// Pocket catalog caches. Platforms no longer on the card are not recreated; whatever is on the
/// card now is copied to a session folder first.
pub fn restore_originals(card: &Path, backup_root: &Path) -> Result<JotegoRenameReport, TauError> {
    ensure_backup_root_safe(backup_root, card)?;
    let session = unique_session_dir(backup_root, "restore");
    let originals = backup_root.join(ORIGINALS_DIR);
    let mut slugs = Vec::new();
    if let Ok(read) = fs::read_dir(&originals) {
        for item in read.flatten() {
            let path = item.path();
            if let (Some(stem), Some("json")) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension().and_then(|s| s.to_str()),
            ) && is_safe_slug(stem)
                && path.is_file()
            {
                slugs.push(stem.to_string());
            }
        }
    }
    slugs.sort();
    let (mut updated, mut skipped) = (0usize, 0usize);
    for slug in slugs {
        let rel = format!("Platforms/{slug}.json");
        let dest = card.join(&rel);
        if !dest.is_file() {
            skipped += 1;
            continue;
        }
        let saved = fs::read(originals.join(format!("{slug}.json")))?;
        let current = fs::read(&dest)?;
        if current == saved {
            skipped += 1;
            continue;
        }
        write_verified(
            &session.join(format!("{slug}.json")),
            &current,
            &format!("Backup of {rel}"),
        )?;
        write_card_atomic(&dest, &saved, &rel)?;
        updated += 1;
    }
    let caches_cleared = if updated > 0 { clear_caches(card) } else { 0 };
    Ok(JotegoRenameReport {
        updated,
        skipped,
        caches_cleared,
        backup_dir: session,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK_BIOCOM: &str = r#"{"platform":{"category":"Arcade","name":"jtbiocom","manufacturer":"JT FPGA","year":0,"extra_key":{"keep":[1,2,3]}},"top_level_extra":"keep me"}"#;
    const CUSTOM_CPS1: &str = r#"{"platform":{"category":"Arcade","name":"My Custom CPS1","manufacturer":"Me","year":1988}}"#;
    const CORE_JSON: &str = r#"{"core":{"metadata":{"platform_ids":["jtbiocom"]}}}"#;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("tau-jotego-{name}-{}", crate::test_uniq()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn put(card: &Path, rel: &str, text: &str) {
        let path = card.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn card_with_stock(name: &str) -> (PathBuf, PathBuf) {
        let root = scratch(name);
        let card = root.join("card");
        put(&card, "Platforms/jtbiocom.json", STOCK_BIOCOM);
        put(&card, "Cores/jotego.jtbiocom/core.json", CORE_JSON);
        put(&card, "System/platforms_cache.bin", "cache");
        (card, root.join("backups"))
    }

    fn read_json(card: &Path, rel: &str) -> Value {
        serde_json::from_slice(&fs::read(card.join(rel)).unwrap()).unwrap()
    }

    #[test]
    fn stock_platform_is_renamed_with_backup_and_cache_clear() {
        let (card, backups) = card_with_stock("rename");
        let plan = plan_rename(&card).unwrap();
        assert_eq!(plan.to_update.len(), 1);
        assert_eq!(plan.to_update[0].status, PlatformStatus::Stock);
        assert_eq!(plan.to_update[0].rel_path, "Platforms/jtbiocom.json");
        assert_eq!(plan.caches_to_clear, vec!["System/platforms_cache.bin"]);

        let report = execute_rename(&card, &plan.token, &backups).unwrap();
        assert_eq!((report.updated, report.caches_cleared), (1, 1));
        assert!(report.backup_dir.starts_with(&backups));

        let doc = read_json(&card, "Platforms/jtbiocom.json");
        assert_eq!(doc["platform"]["name"], "Bionic Commando");
        assert_eq!(doc["platform"]["manufacturer"], "Capcom");
        assert_eq!(doc["platform"]["year"], 1987);
        assert_eq!(doc["platform"]["category"], "Arcade");
        assert_eq!(doc["platform"]["extra_key"]["keep"][2], 3);
        assert_eq!(doc["top_level_extra"], "keep me");
        // Cores are never touched.
        assert_eq!(
            fs::read_to_string(card.join("Cores/jotego.jtbiocom/core.json")).unwrap(),
            CORE_JSON
        );
        // Original and session backups live outside the card.
        assert_eq!(
            fs::read_to_string(backups.join("originals/jtbiocom.json")).unwrap(),
            STOCK_BIOCOM
        );
        assert_eq!(
            fs::read_to_string(report.backup_dir.join("jtbiocom.json")).unwrap(),
            STOCK_BIOCOM
        );
        assert!(!card.join("System/platforms_cache.bin").exists());
        assert!(!card.join("Platforms/jtbiocom.json.part").exists());
    }

    #[test]
    fn customized_platform_is_never_overwritten() {
        let (card, backups) = card_with_stock("custom");
        put(&card, "Platforms/jtcps1.json", CUSTOM_CPS1);
        let plan = plan_rename(&card).unwrap();
        assert_eq!(plan.to_update.len(), 1);
        assert_eq!(plan.skipped_customized.len(), 1);
        let entry = &plan.skipped_customized[0];
        assert_eq!(entry.slug, "jtcps1");
        assert_eq!(entry.status, PlatformStatus::Customized);
        assert_eq!(entry.reason, "Custom name already set");
        execute_rename(&card, &plan.token, &backups).unwrap();
        assert_eq!(
            fs::read_to_string(card.join("Platforms/jtcps1.json")).unwrap(),
            CUSTOM_CPS1
        );
        assert!(!backups.join("originals/jtcps1.json").exists());
    }

    #[test]
    fn unmapped_and_non_jotego_files_are_skipped() {
        let (card, _) = card_with_stock("unmapped");
        put(&card, "Platforms/jtnotreal.json", STOCK_BIOCOM);
        put(&card, "Platforms/gba.json", STOCK_BIOCOM);
        put(&card, "Platforms/._jtbiocom.json", "junk");
        let plan = plan_rename(&card).unwrap();
        assert_eq!(plan.to_update.len(), 1);
        assert_eq!(plan.skipped_unmapped.len(), 1);
        assert_eq!(plan.skipped_unmapped[0].status, PlatformStatus::Unmapped);
        let drift = detect_drift(&card).unwrap();
        assert_eq!(drift.total_jotego, 1);
    }

    #[test]
    fn rerun_after_execute_reports_clean() {
        let (card, backups) = card_with_stock("rerun");
        let before = detect_drift(&card).unwrap();
        assert_eq!((before.stock_count, before.clean_count), (1, 0));
        assert_eq!(before.sample_slugs, vec!["jtbiocom -> Bionic Commando"]);
        let plan = plan_rename(&card).unwrap();
        execute_rename(&card, &plan.token, &backups).unwrap();
        let after = detect_drift(&card).unwrap();
        assert_eq!((after.stock_count, after.clean_count), (0, 1));
        assert_eq!(after.total_jotego, 1);
        let again = plan_rename(&card).unwrap();
        assert!(again.to_update.is_empty());
        assert_eq!(again.already_clean, 1);
        let report = execute_rename(&card, &again.token, &backups).unwrap();
        assert_eq!(report.updated, 0);
    }

    #[test]
    fn restore_brings_back_exact_original_and_clears_cache() {
        let (card, backups) = card_with_stock("restore");
        let plan = plan_rename(&card).unwrap();
        execute_rename(&card, &plan.token, &backups).unwrap();
        put(&card, "System/platforms_cache.bin", "rebuilt by pocket");
        let report = restore_originals(&card, &backups).unwrap();
        assert_eq!((report.updated, report.caches_cleared), (1, 1));
        assert_eq!(
            fs::read_to_string(card.join("Platforms/jtbiocom.json")).unwrap(),
            STOCK_BIOCOM
        );
        assert!(!card.join("System/platforms_cache.bin").exists());
        assert!(
            fs::read_to_string(report.backup_dir.join("jtbiocom.json"))
                .unwrap()
                .contains("Bionic Commando")
        );
        // Restoring again changes nothing.
        assert_eq!(restore_originals(&card, &backups).unwrap().updated, 0);
    }

    #[test]
    fn restore_without_backups_does_nothing() {
        let (card, backups) = card_with_stock("restore-none");
        let report = restore_originals(&card, &backups).unwrap();
        assert_eq!((report.updated, report.caches_cleared), (0, 0));
        assert!(card.join("System/platforms_cache.bin").exists());
    }

    #[test]
    fn core_update_resetting_a_platform_is_seen_as_drift_and_reapplied() {
        let (card, backups) = card_with_stock("drift");
        let plan = plan_rename(&card).unwrap();
        execute_rename(&card, &plan.token, &backups).unwrap();
        assert_eq!(detect_drift(&card).unwrap().stock_count, 0);
        // A core update drops the stock file back in.
        put(&card, "Platforms/jtbiocom.json", STOCK_BIOCOM);
        put(&card, "System/platforms_cache.bin", "cache");
        let drift = detect_drift(&card).unwrap();
        assert_eq!((drift.stock_count, drift.clean_count), (1, 0));
        let report = reapply_stock_names(&card, &backups).unwrap();
        assert_eq!((report.updated, report.caches_cleared), (1, 1));
        assert_eq!(detect_drift(&card).unwrap().clean_count, 1);
    }

    #[test]
    fn reapply_never_touches_customized_platforms() {
        let (card, backups) = card_with_stock("reapply-custom");
        put(&card, "Platforms/jtcps1.json", CUSTOM_CPS1);
        let report = reapply_stock_names(&card, &backups).unwrap();
        assert_eq!(report.updated, 1);
        assert_eq!(
            fs::read_to_string(card.join("Platforms/jtcps1.json")).unwrap(),
            CUSTOM_CPS1
        );
    }

    #[test]
    fn pupdate_config_is_detected_and_reapply_defers() {
        let (card, backups) = card_with_stock("pupdate");
        assert!(
            detect_drift(&card)
                .unwrap()
                .external_manager_detected
                .is_none()
        );
        put(
            &card,
            "pupdate_settings.json",
            r#"{"rename_jotego_platforms": true}"#,
        );
        let drift = detect_drift(&card).unwrap();
        assert!(drift.external_manager_detected.unwrap().contains("pupdate"));
        let plan = plan_rename(&card).unwrap();
        assert!(plan.external_manager_detected.is_some());
        assert!(!plan.warnings.is_empty());
        let report = reapply_stock_names(&card, &backups).unwrap();
        assert_eq!(report.updated, 0);
        assert_eq!(
            fs::read_to_string(card.join("Platforms/jtbiocom.json")).unwrap(),
            STOCK_BIOCOM
        );
        assert!(!backups.exists());
        // An unrelated pupdate settings file is not a rename manager.
        put(
            &card,
            "pupdate_settings.json",
            r#"{"download_assets": true}"#,
        );
        assert!(
            detect_drift(&card)
                .unwrap()
                .external_manager_detected
                .is_none()
        );
    }

    #[test]
    fn several_custom_names_signal_an_external_manager() {
        let (card, _) = card_with_stock("multi-custom");
        put(&card, "Platforms/jtcps1.json", CUSTOM_CPS1);
        assert!(
            detect_drift(&card)
                .unwrap()
                .external_manager_detected
                .is_none()
        );
        put(
            &card,
            "Platforms/jtcps2.json",
            &CUSTOM_CPS1.replace("My Custom CPS1", "Other"),
        );
        let drift = detect_drift(&card).unwrap();
        assert_eq!(drift.customized_count, 2);
        assert!(drift.external_manager_detected.is_some());
    }

    #[test]
    fn invalid_token_is_refused_before_touching_the_card() {
        let (card, backups) = card_with_stock("badtoken");
        let err = execute_rename(&card, "wrong-token", &backups).unwrap_err();
        assert_eq!(err.code(), ErrorCode::ConfirmationMismatch);
        assert_eq!(
            fs::read_to_string(card.join("Platforms/jtbiocom.json")).unwrap(),
            STOCK_BIOCOM
        );
        assert!(card.join("System/platforms_cache.bin").exists());
        assert!(!backups.exists());
    }

    #[test]
    fn stale_token_is_refused_when_the_file_changed() {
        let (card, backups) = card_with_stock("stale");
        let plan = plan_rename(&card).unwrap();
        put(
            &card,
            "Platforms/jtbiocom.json",
            &STOCK_BIOCOM.replace("Arcade", "Other"),
        );
        let err = execute_rename(&card, &plan.token, &backups).unwrap_err();
        assert_eq!(err.code(), ErrorCode::ConfirmationMismatch);
    }

    #[test]
    fn backup_inside_the_card_is_refused() {
        let (card, _) = card_with_stock("unsafe-backup");
        let plan = plan_rename(&card).unwrap();
        let err = execute_rename(&card, &plan.token, &card.join("backups")).unwrap_err();
        assert_eq!(err.code(), ErrorCode::UnsafeBackupLocation);
        assert_eq!(
            fs::read_to_string(card.join("Platforms/jtbiocom.json")).unwrap(),
            STOCK_BIOCOM
        );
    }

    #[test]
    fn unreadable_platform_file_is_left_alone() {
        let (card, backups) = card_with_stock("garbled");
        put(&card, "Platforms/jtcps1.json", "not json {");
        let plan = plan_rename(&card).unwrap();
        assert_eq!(plan.skipped_customized.len(), 1);
        execute_rename(&card, &plan.token, &backups).unwrap();
        assert_eq!(
            fs::read_to_string(card.join("Platforms/jtcps1.json")).unwrap(),
            "not json {"
        );
    }

    #[test]
    fn card_without_platforms_folder_is_empty_not_an_error() {
        let root = scratch("empty");
        let drift = detect_drift(&root).unwrap();
        assert_eq!(drift.total_jotego, 0);
        assert!(plan_rename(&root).unwrap().to_update.is_empty());
    }
}

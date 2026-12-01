//! Safe management operations (export, rename, delete) for a core's saves,
//! save states, and screenshots on an SD card.
//!
//! Every delete and rename goes through a two-phase plan -> verified-backup
//! -> card mutation flow (`core_remove` pattern):
//! - Scope-enforced to the core's save/state folders (`Saves/<platform>/common`,
//!   `Saves/<platform>/<core>`, `Memories/Save States/<core>`) or plain `.png`
//!   files in `Memories/Screenshots/`.
//! - Refuses `Assets/`, `Cores/`, `System/`, Pocket Sync backup zips in `Saves/`,
//!   hidden files, path traversals, and backups/exports targeting inside the card.
//! - Every backup and export is SHA-256 verified before mutating or finishing.

use crate::{
    ErrorCode, TauError,
    core_files::{self, FolderRole},
    core_screens, corehub,
    sync::{backup_is_inside, sha256_file},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub const MAX_ITEMS: usize = 500;
const MAX_FILENAME_BYTES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum MediaScope {
    Save,
    Screenshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MediaDeleteItem {
    pub rel_path: String,
    pub bytes: u64,
    pub shared_with: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MediaDeletePlan {
    pub id: String,
    pub core_id: String,
    pub scope: MediaScope,
    pub items: Vec<MediaDeleteItem>,
    pub total_bytes: u64,
    pub warnings: Vec<String>,
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MediaDeleteReport {
    pub removed: usize,
    pub bytes_removed: u64,
    pub backup_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MediaRenamePlan {
    pub id: String,
    pub core_id: String,
    pub scope: MediaScope,
    pub old_rel_path: String,
    pub new_rel_path: String,
    pub bytes: u64,
    pub warnings: Vec<String>,
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MediaRenameReport {
    pub old_rel_path: String,
    pub new_rel_path: String,
    pub backup_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MediaExportReport {
    pub exported: usize,
    pub bytes_exported: u64,
    pub dest_paths: Vec<PathBuf>,
}

fn err(code: ErrorCode, msg: impl Into<String>) -> TauError {
    TauError::e(code, msg)
}

fn bad_rel(rel: &str) -> bool {
    rel.is_empty()
        || rel.starts_with('/')
        || rel.contains('\\')
        || rel.contains('\0')
        || rel
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == ".." || p.starts_with('.'))
}

fn validate_new_filename(name: &str, scope: MediaScope) -> Result<(), TauError> {
    if name.is_empty() {
        return Err(err(ErrorCode::InvalidPathReference, "Enter a file name."));
    }
    if name.len() > MAX_FILENAME_BYTES {
        return Err(err(
            ErrorCode::InvalidPathReference,
            format!("File name exceeds the {MAX_FILENAME_BYTES}-byte Pocket limit."),
        ));
    }
    if name == "." || name == ".." || name.starts_with('.') {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "File name cannot start with a dot or be a relative path segment.",
        ));
    }
    if name.contains(['/', '\\', '\0']) {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "File name cannot contain folder separators.",
        ));
    }
    if name
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "File name contains characters not allowed on FAT32/exFAT SD cards (< > : \" | ? *).",
        ));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "File name cannot end with a dot or space on FAT32/exFAT SD cards.",
        ));
    }
    if scope == MediaScope::Screenshot && !name.to_ascii_lowercase().ends_with(".png") {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "Screenshot file names must end with .png.",
        ));
    }
    Ok(())
}

struct ResolvedEntry {
    rel_path: String,
    abs_path: PathBuf,
    bytes: u64,
    mtime: u64,
    shared_with: Vec<String>,
}

fn resolve_save_entry(card: &Path, core_id: &str, rel: &str) -> Result<ResolvedEntry, TauError> {
    if bad_rel(rel) {
        return Err(err(
            ErrorCode::InstallRefused,
            format!("{rel} is not a valid save path on this card."),
        ));
    }
    let detail = corehub::core_detail(card, core_id)?;
    let folders: Vec<_> = core_files::folders(&detail)
        .into_iter()
        .filter(|f| {
            matches!(
                f.role,
                FolderRole::SavesShared | FolderRole::SavesCore | FolderRole::SaveStates
            )
        })
        .collect();
    let Some(folder) = folders
        .iter()
        .find(|f| rel.starts_with(&format!("{}/", f.rel_path)))
    else {
        return Err(err(
            ErrorCode::InstallRefused,
            format!("{rel} is not inside {core_id}'s save or save-state folders."),
        ));
    };

    let abs_path = card.join(rel);
    let meta = fs::symlink_metadata(&abs_path).map_err(|_| {
        err(
            ErrorCode::NotFound,
            format!("{rel} is no longer on this card."),
        )
    })?;
    if !meta.is_file() {
        return Err(err(
            ErrorCode::InstallRefused,
            format!("{rel} is not a regular file."),
        ));
    }
    let shared_with = if folder.role == FolderRole::SavesShared {
        corehub::platform_tree(card)?
            .into_iter()
            .flat_map(|n| n.cores)
            .filter(|c| c.id != core_id && c.platforms.contains(&folder.platform))
            .map(|c| c.id)
            .collect()
    } else {
        Vec::new()
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());

    Ok(ResolvedEntry {
        rel_path: rel.to_string(),
        abs_path,
        bytes: meta.len(),
        mtime,
        shared_with,
    })
}

fn resolve_screenshot_entry(card: &Path, rel: &str) -> Result<ResolvedEntry, TauError> {
    if bad_rel(rel) {
        return Err(err(
            ErrorCode::InstallRefused,
            format!("{rel} is not a valid screenshot path."),
        ));
    }
    let file = rel.strip_prefix("Memories/Screenshots/").ok_or_else(|| {
        err(
            ErrorCode::InstallRefused,
            format!("{rel} is not inside Memories/Screenshots/."),
        )
    })?;
    let abs_path = core_screens::screenshot_path(card, file)?;
    let meta = fs::symlink_metadata(&abs_path)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(ResolvedEntry {
        rel_path: format!("Memories/Screenshots/{file}"),
        abs_path,
        bytes: meta.len(),
        mtime,
        shared_with: Vec::new(),
    })
}

fn resolve_entry(
    card: &Path,
    core_id: &str,
    scope: MediaScope,
    rel: &str,
) -> Result<ResolvedEntry, TauError> {
    match scope {
        MediaScope::Save => resolve_save_entry(card, core_id, rel),
        MediaScope::Screenshot => resolve_screenshot_entry(card, rel),
    }
}

fn unique_dest_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(file_name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 2..1000 {
        let next = dir.join(format!("{stem} ({n}){ext}"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem} (copy){ext}"))
}

fn copy_and_verify(src: &Path, dest: &Path) -> Result<u64, TauError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let sha = sha256_file(src)?;
    let bytes = fs::copy(src, dest)?;
    if sha256_file(dest)? != sha {
        let _ = fs::remove_file(dest);
        return Err(err(
            ErrorCode::VerificationFailed,
            format!(
                "Verification failed after copying {}; no card files were modified.",
                src.display()
            ),
        ));
    }
    Ok(bytes)
}

fn unique_backup_dir(backup_root: &Path, tag: &str) -> PathBuf {
    let base = backup_root.join(tag);
    if !base.exists() {
        return base;
    }
    for n in 2..1000 {
        let cand = backup_root.join(format!("{tag}-{n}"));
        if !cand.exists() {
            return cand;
        }
    }
    base
}

/// Copies save/state or screenshot files from the card to `dest_dir` outside the card,
/// verifying every copied file by SHA-256.
pub fn export_core_media(
    card: &Path,
    core_id: &str,
    scope: MediaScope,
    rels: &[String],
    dest_dir: &Path,
) -> Result<MediaExportReport, TauError> {
    if rels.is_empty() {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "Select at least one item to export.",
        ));
    }
    if rels.len() > MAX_ITEMS {
        return Err(err(
            ErrorCode::InvalidPathReference,
            format!("Cannot export more than {MAX_ITEMS} items at once."),
        ));
    }
    if backup_is_inside(dest_dir, card) {
        return Err(err(
            ErrorCode::InstallRefused,
            "Choose an export folder outside this SD card.",
        ));
    }
    fs::create_dir_all(dest_dir)?;

    let mut seen = BTreeSet::new();
    let mut resolved = Vec::new();
    for rel in rels {
        if !seen.insert(rel.clone()) {
            continue;
        }
        resolved.push(resolve_entry(card, core_id, scope, rel)?);
    }

    let mut dest_paths = Vec::with_capacity(resolved.len());
    let mut bytes_exported = 0u64;
    for entry in &resolved {
        let fname = entry
            .abs_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("export.bin");
        let dest = unique_dest_path(dest_dir, fname);
        copy_and_verify(&entry.abs_path, &dest)?;
        bytes_exported += entry.bytes;
        dest_paths.push(dest);
    }

    Ok(MediaExportReport {
        exported: dest_paths.len(),
        bytes_exported,
        dest_paths,
    })
}

/// Plans deleting saves, save states, or screenshots from the card. Reads only.
pub fn plan_delete_core_media(
    card: &Path,
    core_id: &str,
    scope: MediaScope,
    rels: &[String],
) -> Result<MediaDeletePlan, TauError> {
    let mut seen = BTreeSet::new();
    let mut items = Vec::new();
    let mut hasher = Sha256::new();
    hasher.update(card.to_string_lossy().as_bytes());
    hasher.update([0]);
    hasher.update(core_id.as_bytes());
    hasher.update([match scope {
        MediaScope::Save => 1,
        MediaScope::Screenshot => 2,
    }]);

    for rel in rels {
        if !seen.insert(rel.clone()) {
            continue;
        }
        let e = resolve_entry(card, core_id, scope, rel)?;
        hasher.update([0]);
        hasher.update(e.rel_path.as_bytes());
        hasher.update(e.bytes.to_le_bytes());
        hasher.update(e.mtime.to_le_bytes());
        items.push(MediaDeleteItem {
            rel_path: e.rel_path,
            bytes: e.bytes,
            shared_with: e.shared_with,
        });
    }

    let mut blocked = None;
    if items.is_empty() {
        blocked = Some("Nothing is selected.".to_string());
    } else if items.len() > MAX_ITEMS {
        blocked = Some(format!(
            "Cannot delete more than {MAX_ITEMS} items at once."
        ));
    }

    let mut warnings = Vec::new();
    let shared_count = items.iter().filter(|i| !i.shared_with.is_empty()).count();
    if shared_count > 0 {
        warnings.push(format!(
            "{shared_count} save file(s) are in a shared folder that other cores of this platform also read."
        ));
    }

    let total_bytes = items.iter().map(|i| i.bytes).sum();
    Ok(MediaDeletePlan {
        id: format!("{:x}", hasher.finalize()),
        core_id: core_id.to_string(),
        scope,
        items,
        total_bytes,
        warnings,
        blocked,
    })
}

/// Executes a reviewed save/screenshot delete after backing up every file outside the card and verifying SHA-256.
pub fn execute_delete_core_media(
    card: &Path,
    core_id: &str,
    scope: MediaScope,
    rels: &[String],
    confirmation: &str,
    backup_root: &Path,
) -> Result<MediaDeleteReport, TauError> {
    let plan = plan_delete_core_media(card, core_id, scope, rels)?;
    if confirmation != plan.id {
        return Err(err(
            ErrorCode::ConfirmationMismatch,
            "The confirmation does not match the current files; review the selection again.",
        ));
    }
    if let Some(why) = &plan.blocked {
        return Err(err(ErrorCode::InstallRefused, why.clone()));
    }
    if backup_is_inside(backup_root, card) {
        return Err(err(
            ErrorCode::InstallRefused,
            "The backup folder must be outside the card.",
        ));
    }

    let backup_dir = unique_backup_dir(backup_root, &format!("media-del-{}", &plan.id[..16]));
    let mut removed = 0usize;
    let mut bytes_removed = 0u64;
    for item in &plan.items {
        let src = card.join(&item.rel_path);
        let bak = backup_dir.join(&item.rel_path);
        copy_and_verify(&src, &bak)?;
        fs::remove_file(&src)?;
        if let (Some(parent), Some(name)) = (src.parent(), src.file_name()) {
            let _ = fs::remove_file(parent.join(format!("._{}", name.to_string_lossy())));
        }
        removed += 1;
        bytes_removed += item.bytes;
    }

    Ok(MediaDeleteReport {
        removed,
        bytes_removed,
        backup_dir,
    })
}

/// Plans renaming a single save, save state, or screenshot file inside its current folder.
pub fn plan_rename_core_media(
    card: &Path,
    core_id: &str,
    scope: MediaScope,
    rel_path: &str,
    new_name: &str,
) -> Result<MediaRenamePlan, TauError> {
    let trimmed = new_name.trim();
    validate_new_filename(trimmed, scope)?;
    let entry = resolve_entry(card, core_id, scope, rel_path)?;
    let old_name = entry
        .abs_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if old_name.eq_ignore_ascii_case(trimmed) {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "Choose a different name than the current file name.",
        ));
    }

    let parent_dir = entry
        .abs_path
        .parent()
        .ok_or_else(|| err(ErrorCode::Io, "Missing parent folder for file."))?;
    let collision = fs::read_dir(parent_dir)?.flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(trimmed)
    });
    if collision {
        return Err(err(
            ErrorCode::InstallRefused,
            format!("A file named '{trimmed}' already exists in this folder."),
        ));
    }

    let parent_rel = entry.rel_path.rsplit_once('/').map_or("", |(p, _)| p);
    let new_rel_path = if parent_rel.is_empty() {
        trimmed.to_string()
    } else {
        format!("{parent_rel}/{trimmed}")
    };

    let mut warnings = Vec::new();
    match scope {
        MediaScope::Save => {
            warnings.push(
                "Analogue Pocket matches saves to games by filename. Renaming a save means the core will treat it as a new slot unless it matches the ROM name.".into(),
            );
            if !entry.shared_with.is_empty() {
                warnings.push(
                    "This save lives in a shared platform folder read by other cores.".into(),
                );
            }
        }
        MediaScope::Screenshot => {
            warnings.push(
                "Pocket screenshot timestamps come from the YYYYMMDD_HHMMSS.png prefix; changing the prefix may alter chronological sorting.".into(),
            );
        }
    }

    let mut hasher = Sha256::new();
    hasher.update(card.to_string_lossy().as_bytes());
    hasher.update([0]);
    hasher.update(core_id.as_bytes());
    hasher.update([match scope {
        MediaScope::Save => 1,
        MediaScope::Screenshot => 2,
    }]);
    hasher.update(entry.rel_path.as_bytes());
    hasher.update([0]);
    hasher.update(new_rel_path.as_bytes());
    hasher.update(entry.bytes.to_le_bytes());
    hasher.update(entry.mtime.to_le_bytes());

    Ok(MediaRenamePlan {
        id: format!("{:x}", hasher.finalize()),
        core_id: core_id.to_string(),
        scope,
        old_rel_path: entry.rel_path,
        new_rel_path,
        bytes: entry.bytes,
        warnings,
        blocked: None,
    })
}

/// Executes a reviewed save/screenshot rename after backing up the original outside the card and verifying SHA-256.
pub fn execute_rename_core_media(
    card: &Path,
    core_id: &str,
    scope: MediaScope,
    rel_path: &str,
    new_name: &str,
    confirmation: &str,
    backup_root: &Path,
) -> Result<MediaRenameReport, TauError> {
    let plan = plan_rename_core_media(card, core_id, scope, rel_path, new_name)?;
    if confirmation != plan.id {
        return Err(err(
            ErrorCode::ConfirmationMismatch,
            "The confirmation does not match the current file or target name; review again.",
        ));
    }
    if let Some(why) = &plan.blocked {
        return Err(err(ErrorCode::InstallRefused, why.clone()));
    }
    if backup_is_inside(backup_root, card) {
        return Err(err(
            ErrorCode::InstallRefused,
            "The backup folder must be outside the card.",
        ));
    }

    let old_abs = card.join(&plan.old_rel_path);
    let new_abs = card.join(&plan.new_rel_path);
    let backup_dir = unique_backup_dir(backup_root, &format!("media-ren-{}", &plan.id[..16]));
    let bak = backup_dir.join(&plan.old_rel_path);
    copy_and_verify(&old_abs, &bak)?;
    fs::rename(&old_abs, &new_abs)?;
    if let (Some(parent), Some(old_fn)) = (old_abs.parent(), old_abs.file_name()) {
        let _ = fs::remove_file(parent.join(format!("._{}", old_fn.to_string_lossy())));
    }

    Ok(MediaRenameReport {
        old_rel_path: plan.old_rel_path,
        new_rel_path: plan.new_rel_path,
        backup_dir,
    })
}

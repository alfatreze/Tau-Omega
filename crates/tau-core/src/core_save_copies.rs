//! Dated copies of a core's saves, kept on this computer, and putting them back (D-043).
//!
//! A copy is a folder `<root>/<id>/` with the files under `files/<path on the card>` and a `copy.json` that lists each one with its
//! SHA-256. It is built under a hidden name and renamed when every file has been checked, so a folder without `copy.json` is never a
//! copy. Backing up only reads the card. Restoring follows plan, confirmation, execute: only where the core reads saves on
//! *this* card, only files whose copy still matches its SHA-256, and what would be replaced is first copied the same way.

use crate::{
    ErrorCode, TauError,
    core_files::{self, FolderRole},
    corehub, gamebub_files, meter_settings, storage,
    sync::{backup_is_inside, sha256_file},
    user_state::card,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

const MANIFEST: &str = "copy.json";
const FILES: &str = "files";
/// The music library index a copied `tau-user.bin` was saved for, when it is known.
const LIBRARY: &str = "library.tdb";
const VERSION: u64 = 1;
const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;

/// How the card keeps a core's saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveLayout<'a> {
    /// In the core's own save folders (`Saves/`, `Memories/Save States/`).
    Pocket,
    /// Beside the games, named after them. `folder` is the one the user pinned for this core.
    GameBub { folder: Option<&'a str> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum SaveCopyReason {
    /// The user asked for it.
    Asked,
    /// Made by a restore, of the files it was about to replace.
    BeforeRestore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SavedFile {
    /// Relative to the card, forward slashes.
    pub rel_path: String,
    pub bytes: u64,
    pub sha256: String,
    /// The card's modified time, Unix seconds; 0 when unknown.
    pub modified: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SaveCopy {
    pub id: String,
    pub core_id: String,
    pub card_label: String,
    /// Unix seconds.
    pub created_at: i64,
    pub reason: SaveCopyReason,
    pub files: Vec<SavedFile>,
    pub total_bytes: u64,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BackUpReport {
    pub copy: SaveCopy,
    /// The newest copy already held exactly these files, so no new one was made.
    pub already_backed_up: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum RestoreAction {
    /// Not on the card.
    Add,
    /// The card has a different file.
    Replace,
    /// The card has the same file.
    Same,
    /// This card has no save folder for it, or the copy no longer matches.
    Cannot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RestoreItem {
    pub rel_path: String,
    pub bytes: u64,
    pub action: RestoreAction,
    /// The card's file was changed after the saved one.
    pub card_is_newer: bool,
    /// The card's modified time, Unix seconds; 0 when it is not there or unknown.
    pub card_modified: i64,
    pub saved_modified: i64,
    /// Other cores on this card that read the same save.
    pub shared_with: Vec<String>,
    pub why_not: Option<String>,
}

impl RestoreItem {
    fn writes(&self) -> bool {
        matches!(self.action, RestoreAction::Add | RestoreAction::Replace)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RestorePlan {
    pub id: String,
    pub core_id: String,
    pub copy_id: String,
    pub items: Vec<RestoreItem>,
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RestoreReport {
    pub added: usize,
    pub replaced: usize,
    pub bytes_written: u64,
    /// The copy made of the files that were to be replaced.
    pub before: Option<SaveCopy>,
    /// Where and why it stopped, when it did not put back every chosen file.
    pub stopped: Option<String>,
}

fn err(code: ErrorCode, msg: impl Into<String>) -> TauError {
    TauError::e(code, msg)
}

fn modified(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn safe_rel(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.contains(['\\', '\0', ':'])
        && !rel.split('/').any(|p| p.is_empty() || p.starts_with('.'))
}

/// `root/rel`, refusing anything that would leave `root`, including through a link.
fn inside(root: &Path, rel: &str) -> Result<PathBuf, TauError> {
    if !safe_rel(rel) {
        return Err(err(
            ErrorCode::InvalidPathReference,
            format!("{rel} is not a valid save path."),
        ));
    }
    let mut path = root.to_path_buf();
    for part in Path::new(rel).components() {
        let Component::Normal(name) = part else {
            return Err(err(
                ErrorCode::InvalidPathReference,
                format!("{rel} is not a valid save path."),
            ));
        };
        path.push(name);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(err(
                ErrorCode::InvalidPathReference,
                format!("{rel} goes through a link, which Tau Omega does not follow."),
            ));
        }
    }
    Ok(path)
}

/// Where one core reads saves on one card.
enum Places {
    /// Each folder, with the other cores that read it.
    Folders(Vec<(String, Vec<String>)>),
    Beside(gamebub_files::GameBubCoreFilesView),
}

fn places(card: &Path, core_id: &str, layout: SaveLayout<'_>) -> Result<Places, TauError> {
    if let SaveLayout::GameBub { folder } = layout {
        return gamebub_files::scan_core_files(card, core_id, folder).map(Places::Beside);
    }
    let detail = corehub::core_detail(card, core_id)?;
    let others: Vec<_> = corehub::platform_tree(card)?
        .into_iter()
        .flat_map(|n| n.cores)
        .filter(|c| c.id != core_id)
        .collect();
    let folders = core_files::folders(&detail)
        .into_iter()
        .filter_map(|f| {
            let shared_with = match f.role {
                FolderRole::SavesShared => {
                    let mut ids: Vec<String> = others
                        .iter()
                        .filter(|c| c.platforms.contains(&f.platform))
                        .map(|c| c.id.clone())
                        .collect();
                    ids.sort();
                    ids.dedup();
                    ids
                }
                FolderRole::SavesCore | FolderRole::SaveStates => Vec::new(),
                FolderRole::AssetsShared | FolderRole::AssetsCore => return None,
            };
            Some((f.rel_path, shared_with))
        })
        .collect();
    Ok(Places::Folders(folders))
}

/// A file among the saves that the core writes for itself and Tau Omega never does.
fn is_the_cores_own(rel: &str) -> bool {
    rel.rsplit('/')
        .next()
        .is_some_and(|n| n.eq_ignore_ascii_case(meter_settings::FILE_NAME))
}

impl Places {
    /// Every save and save state, as paths on the card. Not the capped list the screens show.
    fn saves(&self, card: &Path) -> Vec<String> {
        let mut out: Vec<String> = match self {
            Self::Folders(folders) => folders
                .iter()
                .flat_map(|(folder, _)| {
                    core_files::walk(&card.join(folder))
                        .into_iter()
                        .map(move |(rel, _)| format!("{folder}/{rel}"))
                })
                .collect(),
            Self::Beside(view) => view.saves.iter().map(|s| s.rel_path.clone()).collect(),
        };
        out.retain(|rel| !is_the_cores_own(rel));
        out.sort();
        out.dedup();
        out
    }

    /// Whether the core would read a save at this path: the other cores that read it too, or why not.
    fn takes(&self, rel: &str) -> Result<Vec<String>, &'static str> {
        if is_the_cores_own(rel) {
            return Err("The core keeps this file itself.");
        }
        match self {
            Self::Folders(folders) => folders
                .iter()
                .find(|(folder, _)| rel.starts_with(&format!("{folder}/")))
                .map(|(_, shared_with)| shared_with.clone())
                .ok_or("This core keeps its saves somewhere else on this card."),
            Self::Beside(view) => {
                let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
                let name = name.to_lowercase();
                let is_save = name
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| view.save_extensions.iter().any(|e| e == ext));
                let beside_its_game = view.roms.iter().any(|r| {
                    r.folder_rel.eq_ignore_ascii_case(folder)
                        && name
                            .strip_prefix(&r.stem.to_lowercase())
                            .is_some_and(|rest| rest.starts_with(['.', '_']))
                });
                if is_save && beside_its_game {
                    Ok(Vec::new())
                } else {
                    Err("The game this save belongs to is not in that folder on this card.")
                }
            }
        }
    }
}

fn copy_checked(src: &Path, dest: &Path) -> Result<String, TauError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let sha = sha256_file(src)?;
    let mut from = fs::File::open(src)?;
    let mut to = fs::File::create(dest)?;
    std::io::copy(&mut from, &mut to)?;
    to.flush()?;
    to.sync_all()?;
    drop(to);
    if sha256_file(dest)? != sha {
        return Err(err(
            ErrorCode::VerificationFailed,
            format!("{} did not read back as written.", dest.display()),
        ));
    }
    Ok(sha)
}

fn to_json(copy: &SaveCopy) -> Value {
    json!({
        "version": VERSION,
        "core_id": copy.core_id,
        "card_label": copy.card_label,
        "created_at": copy.created_at,
        "reason": match copy.reason { SaveCopyReason::Asked => "asked", SaveCopyReason::BeforeRestore => "before_restore" },
        "files": copy.files.iter().map(|f| json!({
            "rel_path": f.rel_path, "bytes": f.bytes, "sha256": f.sha256, "modified": f.modified,
        })).collect::<Vec<_>>(),
    })
}

/// The copy in `folder`, or `None` when it is not one this version can read.
fn read_copy(folder: &Path) -> Option<SaveCopy> {
    let path = folder.join(MANIFEST);
    if fs::metadata(&path).ok()?.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let v: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if v["version"].as_u64()? != VERSION {
        return None;
    }
    let files = v["files"]
        .as_array()?
        .iter()
        .map(|f| {
            let rel_path = f["rel_path"].as_str()?.to_string();
            safe_rel(&rel_path).then_some(SavedFile {
                rel_path,
                bytes: f["bytes"].as_u64()?,
                sha256: f["sha256"].as_str()?.to_string(),
                modified: f["modified"].as_i64()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(SaveCopy {
        id: folder.file_name()?.to_str()?.to_string(),
        core_id: v["core_id"].as_str()?.to_string(),
        card_label: v["card_label"].as_str()?.to_string(),
        created_at: v["created_at"].as_i64()?,
        reason: if v["reason"].as_str()? == "before_restore" {
            SaveCopyReason::BeforeRestore
        } else {
            SaveCopyReason::Asked
        },
        total_bytes: files.iter().map(|f| f.bytes).sum(),
        files,
        folder: folder.to_path_buf(),
    })
}

/// Copies the named files into a new dated folder, which gets its name only once every file is checked.
fn make_copy(
    card: &Path,
    core_id: &str,
    card_label: &str,
    rels: &[String],
    root: &Path,
    now: i64,
    reason: SaveCopyReason,
) -> Result<SaveCopy, TauError> {
    fs::create_dir_all(root)?;
    let safe_core: String = core_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let base = format!("{now}-{safe_core}");
    let id = std::iter::once(base.clone())
        .chain((2..1000).map(|n| format!("{base}-{n}")))
        .find(|id| !root.join(id).exists())
        .ok_or_else(|| {
            err(
                ErrorCode::Io,
                "Too many save copies were made at the same moment.",
            )
        })?;
    let part = root.join(format!(".{id}.part"));
    if part.exists() {
        fs::remove_dir_all(&part)?;
    }
    let built = (|| {
        let mut files = Vec::with_capacity(rels.len());
        for rel in rels {
            let src = inside(card, rel)?;
            let meta = fs::metadata(&src)?;
            let sha256 = copy_checked(&src, &part.join(FILES).join(rel))?;
            files.push(SavedFile {
                rel_path: rel.clone(),
                bytes: meta.len(),
                sha256,
                modified: modified(&meta),
            });
            // Favorites and play counts mean nothing without the music library they were saved for.
            if let Some(index) = card::index_for_copy(card, rel) {
                crate::sync::write_durable(&part.join(LIBRARY), &index)?;
            }
        }
        let copy = SaveCopy {
            id: id.clone(),
            core_id: core_id.to_string(),
            card_label: card_label.to_string(),
            created_at: now,
            reason,
            total_bytes: files.iter().map(|f| f.bytes).sum(),
            files,
            folder: root.join(&id),
        };
        let mut manifest = fs::File::create(part.join(MANIFEST))?;
        manifest.write_all(to_json(&copy).to_string().as_bytes())?;
        manifest.sync_all()?;
        drop(manifest);
        fs::rename(&part, &copy.folder)?;
        Ok(copy)
    })();
    if built.is_err() {
        let _ = fs::remove_dir_all(&part);
    }
    built
}

fn outside_card(root: &Path, card: &Path) -> Result<(), TauError> {
    if backup_is_inside(root, card) {
        return Err(err(
            ErrorCode::InstallRefused,
            "Save copies must be kept outside the card.",
        ));
    }
    Ok(())
}

/// Copies every save and save state of the core to this computer. Only reads the card. When the newest copy of this core from this
/// card already holds exactly the same files, that copy is returned instead.
pub fn back_up(
    card: &Path,
    core_id: &str,
    layout: SaveLayout<'_>,
    card_label: &str,
    root: &Path,
    now: i64,
) -> Result<BackUpReport, TauError> {
    outside_card(root, card)?;
    let rels = places(card, core_id, layout)?.saves(card);
    if rels.is_empty() {
        return Err(err(
            ErrorCode::NotFound,
            "This core has no saves on this card yet.",
        ));
    }
    if let Some(last) = list(root, Some(core_id))
        .into_iter()
        .find(|c| c.card_label == card_label && c.reason == SaveCopyReason::Asked)
        && holds_exactly(&last, card, &rels)?
    {
        return Ok(BackUpReport {
            copy: last,
            already_backed_up: true,
        });
    }
    let needed = rels
        .iter()
        .filter_map(|r| fs::metadata(card.join(r)).ok())
        .map(|m| m.len())
        .sum();
    if !storage::check_capacity(root, needed, storage::DEFAULT_MARGIN_BYTES)?.fits {
        return Err(err(
            ErrorCode::InsufficientSpace,
            "There is not enough free space on this computer for the copy.",
        ));
    }
    make_copy(
        card,
        core_id,
        card_label,
        &rels,
        root,
        now,
        SaveCopyReason::Asked,
    )
    .map(|copy| BackUpReport {
        copy,
        already_backed_up: false,
    })
}

/// Whether the copy holds these files, unchanged, and still has them itself.
fn holds_exactly(copy: &SaveCopy, card: &Path, rels: &[String]) -> Result<bool, TauError> {
    if copy.files.len() != rels.len() {
        return Ok(false);
    }
    for (file, rel) in copy.files.iter().zip(rels) {
        if &file.rel_path != rel
            || fs::metadata(card.join(rel))?.len() != file.bytes
            || !copy_is_intact(copy, file)
            || sha256_file(&card.join(rel))? != file.sha256
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn copy_is_intact(copy: &SaveCopy, file: &SavedFile) -> bool {
    inside(&copy.folder.join(FILES), &file.rel_path)
        .and_then(|p| sha256_file(&p))
        .is_ok_and(|sha| sha == file.sha256)
}

/// The copies kept on this computer, newest first; of one core, or of all.
pub fn list(root: &Path, core_id: Option<&str>) -> Vec<SaveCopy> {
    let mut out: Vec<SaveCopy> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| read_copy(&e.path()))
        .filter(|c| core_id.is_none_or(|id| c.core_id == id))
        .collect();
    out.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
    out
}

fn find(root: &Path, core_id: &str, copy_id: &str) -> Result<SaveCopy, TauError> {
    list(root, Some(core_id))
        .into_iter()
        .find(|c| c.id == copy_id)
        .ok_or_else(|| {
            err(
                ErrorCode::NotFound,
                "That copy is no longer on this computer.",
            )
        })
}

/// Plans putting a copy back on the card: what would happen to each file. Writes nothing.
pub fn plan_restore(
    card: &Path,
    core_id: &str,
    layout: SaveLayout<'_>,
    root: &Path,
    copy_id: &str,
) -> Result<RestorePlan, TauError> {
    let copy = find(root, core_id, copy_id)?;
    let places = places(card, core_id, layout)?;
    let mut hasher = Sha256::new();
    for part in [&card.to_string_lossy() as &str, core_id, copy_id] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    let mut items = Vec::new();
    for file in &copy.files {
        let (shared_with, why_not) = match places.takes(&file.rel_path) {
            Ok(shared_with) => (shared_with, None),
            Err(why) => (Vec::new(), Some(why.to_string())),
        };
        let mut item = RestoreItem {
            rel_path: file.rel_path.clone(),
            bytes: file.bytes,
            action: RestoreAction::Cannot,
            card_is_newer: false,
            card_modified: 0,
            saved_modified: file.modified,
            shared_with,
            why_not,
        };
        let mut on_card = String::new();
        if item.why_not.is_some() {
        } else if !copy_is_intact(&copy, file) {
            item.why_not = Some("The copy on this computer is damaged or missing.".into());
        } else {
            let dest = inside(card, &file.rel_path)?;
            match fs::symlink_metadata(&dest) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    item.action = RestoreAction::Add;
                }
                Err(e) => return Err(e.into()),
                Ok(m) if !m.is_file() => {
                    item.why_not = Some("The card has a folder with this name.".into());
                }
                Ok(m) => {
                    on_card = sha256_file(&dest)?;
                    item.card_modified = modified(&m);
                    item.action = if on_card == file.sha256 {
                        RestoreAction::Same
                    } else {
                        RestoreAction::Replace
                    };
                    item.card_is_newer = item.action == RestoreAction::Replace
                        && file.modified > 0
                        && item.card_modified > file.modified;
                }
            }
        }
        for part in [&file.rel_path, &file.sha256, &on_card] {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
        hasher.update([item.action as u8]);
        items.push(item);
    }
    let blocked = if items.iter().any(RestoreItem::writes) {
        None
    } else if items.iter().any(|i| i.action == RestoreAction::Same) {
        Some("The card already has these saves.".to_string())
    } else {
        Some("None of these saves can be put on this card.".to_string())
    };
    Ok(RestorePlan {
        id: format!("{:x}", hasher.finalize()),
        core_id: core_id.to_string(),
        copy_id: copy_id.to_string(),
        items,
        blocked,
    })
}

/// Writes beside the target, checks what landed, then takes its place, so an interrupted write never leaves half a save.
fn put(src: &Path, dest: &Path, sha: &str) -> Result<(), TauError> {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".omega-part");
    let part = dest.with_file_name(name);
    let written = copy_checked(src, &part).and_then(|written| {
        if written != sha {
            return Err(err(
                ErrorCode::VerificationFailed,
                "The copy on this computer changed while it was being read.",
            ));
        }
        fs::rename(&part, dest)?;
        Ok(())
    });
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// Puts the chosen files of the reviewed copy back. The files it replaces are copied to this computer first. When it stops partway, the
/// report says so; an error means nothing on the card was changed.
#[allow(clippy::too_many_arguments)]
pub fn execute_restore(
    card: &Path,
    core_id: &str,
    layout: SaveLayout<'_>,
    card_label: &str,
    root: &Path,
    copy_id: &str,
    files: &[String],
    confirmation: &str,
    now: i64,
) -> Result<RestoreReport, TauError> {
    outside_card(root, card)?;
    let plan = plan_restore(card, core_id, layout, root, copy_id)?;
    if plan.id != confirmation {
        return Err(err(
            ErrorCode::ConfirmationMismatch,
            "The card changed since you looked. Review the restore again.",
        ));
    }
    if let Some(why) = &plan.blocked {
        return Err(err(ErrorCode::InstallRefused, why.clone()));
    }
    let chosen: Vec<&RestoreItem> = plan
        .items
        .iter()
        .filter(|i| i.writes() && files.contains(&i.rel_path))
        .collect();
    if chosen.is_empty() {
        return Err(err(
            ErrorCode::InstallRefused,
            "Choose at least one save to put back.",
        ));
    }
    let needed = chosen.iter().map(|i| i.bytes).sum();
    if !storage::check_capacity(card, needed, storage::DEFAULT_MARGIN_BYTES)?.fits {
        return Err(err(
            ErrorCode::InsufficientSpace,
            "There is not enough free space on the card.",
        ));
    }
    let copy = find(root, core_id, copy_id)?;
    let replaced: Vec<String> = chosen
        .iter()
        .filter(|i| i.action == RestoreAction::Replace)
        .map(|i| i.rel_path.clone())
        .collect();
    let before = if replaced.is_empty() {
        None
    } else {
        Some(make_copy(
            card,
            core_id,
            card_label,
            &replaced,
            root,
            now,
            SaveCopyReason::BeforeRestore,
        )?)
    };
    let mut report = RestoreReport {
        added: 0,
        replaced: 0,
        bytes_written: 0,
        before,
        stopped: None,
    };
    for item in chosen {
        let sha = copy
            .files
            .iter()
            .find(|f| f.rel_path == item.rel_path)
            .map(|f| f.sha256.as_str())
            .unwrap_or_default();
        let written = inside(&copy.folder.join(FILES), &item.rel_path)
            .and_then(|src| put(&src, &inside(card, &item.rel_path)?, sha));
        if let Err(e) = written {
            report.stopped = Some(format!("Stopped at {}. {}", item.rel_path, e.message));
            break;
        }
        if item.action == RestoreAction::Add {
            report.added += 1;
        } else {
            report.replaced += 1;
        }
        report.bytes_written += item.bytes;
        let library = fs::read(copy.folder.join(LIBRARY)).ok();
        card::after_restore(card, &item.rel_path, library.as_deref());
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corehub::testcard::card;

    const CORE: &str = "Spiritualized.GBA";
    const A: &str = "Saves/gba/common/A.sav";

    fn write(path: PathBuf, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    /// A card with two saves and a save state, and an empty place for copies.
    fn setup(name: &str) -> (PathBuf, PathBuf) {
        let card = card(name);
        for dir in ["Saves", "Memories"] {
            let _ = fs::remove_dir_all(card.join(dir));
        }
        write(card.join(A), b"first");
        write(card.join("Saves/gba/common/RPG/B.sav"), b"second");
        write(
            card.join(format!("Memories/Save States/{CORE}/state.sta")),
            b"state",
        );
        write(card.join("Saves/gba/common/._A.sav"), b"mac");
        let root = card.with_extension("copies");
        let _ = fs::remove_dir_all(&root);
        (card, root)
    }

    fn done(card: &Path, root: &Path) {
        let _ = fs::remove_dir_all(card);
        let _ = fs::remove_dir_all(root);
    }

    fn restore(card: &Path, root: &Path, id: &str, now: i64) -> Result<RestoreReport, TauError> {
        let plan = plan_restore(card, CORE, SaveLayout::Pocket, root, id)?;
        let all: Vec<_> = plan.items.iter().map(|i| i.rel_path.clone()).collect();
        execute_restore(
            card,
            CORE,
            SaveLayout::Pocket,
            "Pocket",
            root,
            id,
            &all,
            &plan.id,
            now,
        )
    }

    #[test]
    fn backs_up_every_save_and_only_reads_the_card() {
        let (card, root) = setup("copies-backup");
        let made = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100).unwrap();
        assert!(!made.already_backed_up);
        let rels: Vec<_> = made
            .copy
            .files
            .iter()
            .map(|f| f.rel_path.as_str())
            .collect();
        assert_eq!(
            rels,
            [
                "Memories/Save States/Spiritualized.GBA/state.sta",
                A,
                "Saves/gba/common/RPG/B.sav"
            ]
        );
        assert_eq!(
            fs::read(made.copy.folder.join(FILES).join(A)).unwrap(),
            b"first"
        );
        assert_eq!(list(&root, Some(CORE)), vec![made.copy.clone()]);
        assert!(list(&root, Some("other.GBAlt")).is_empty());

        // Nothing changed: the same copy answers.
        let again = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 200).unwrap();
        assert!(again.already_backed_up);
        assert_eq!(again.copy.id, made.copy.id);
        // One save changed: a new copy, newest first, and the old one stays.
        write(card.join(A), b"later");
        back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 300).unwrap();
        let dates: Vec<_> = list(&root, Some(CORE))
            .iter()
            .map(|c| c.created_at)
            .collect();
        assert_eq!(dates, [300, 100]);
        done(&card, &root);
    }

    #[test]
    fn a_damaged_copy_is_not_mistaken_for_a_good_one() {
        let (card, root) = setup("copies-damaged");
        let first = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy;
        write(first.folder.join(FILES).join(A), b"FIRST");
        assert!(
            !back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 200)
                .unwrap()
                .already_backed_up
        );
        write(card.join(A), b"later");
        let plan = plan_restore(&card, CORE, SaveLayout::Pocket, &root, &first.id).unwrap();
        let damaged = plan.items.iter().find(|i| i.rel_path == A).unwrap();
        assert_eq!(damaged.action, RestoreAction::Cannot);
        assert!(damaged.why_not.is_some() && plan.blocked.is_some());
        assert_eq!(fs::read(card.join(A)).unwrap(), b"later");
        done(&card, &root);
    }

    #[test]
    fn restores_what_changed_and_keeps_what_it_replaced() {
        let (card, root) = setup("copies-restore");
        let id = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy
            .id;
        write(card.join(A), b"later");
        fs::remove_file(card.join("Saves/gba/common/RPG/B.sav")).unwrap();

        let r = restore(&card, &root, &id, 200).unwrap();
        assert_eq!((r.added, r.replaced), (1, 1));
        assert_eq!(fs::read(card.join(A)).unwrap(), b"first");
        assert_eq!(
            fs::read(card.join("Saves/gba/common/RPG/B.sav")).unwrap(),
            b"second"
        );
        // The replaced save can be put back in turn.
        let before = r.before.unwrap();
        assert_eq!(before.reason, SaveCopyReason::BeforeRestore);
        restore(&card, &root, &before.id, 300).unwrap();
        assert_eq!(fs::read(card.join(A)).unwrap(), b"later");
        // Nothing of ours is left beside the saves.
        let left = fs::read_dir(card.join("Saves/gba/common"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("omega"))
            .count();
        assert_eq!(left, 0);
        done(&card, &root);
    }

    #[test]
    fn says_when_the_card_is_newer_and_who_else_reads_the_save() {
        let (card, root) = setup("copies-newer");
        let id = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy
            .id;
        write(card.join(A), b"later");
        let ahead = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(card.join(A))
            .unwrap()
            .set_modified(ahead)
            .unwrap();
        let plan = plan_restore(&card, CORE, SaveLayout::Pocket, &root, &id).unwrap();
        let newer = plan.items.iter().find(|i| i.rel_path == A).unwrap();
        assert_eq!(newer.action, RestoreAction::Replace);
        assert!(newer.card_is_newer);
        assert_eq!(newer.shared_with, ["other.GBAlt"]);
        done(&card, &root);
    }

    #[test]
    fn a_card_that_changed_after_the_review_is_not_written() {
        let (card, root) = setup("copies-stale");
        let id = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy
            .id;
        write(card.join(A), b"later");
        let plan = plan_restore(&card, CORE, SaveLayout::Pocket, &root, &id).unwrap();
        write(card.join(A), b"newest");
        let e = execute_restore(
            &card,
            CORE,
            SaveLayout::Pocket,
            "Pocket",
            &root,
            &id,
            &[A.to_string()],
            &plan.id,
            200,
        )
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::ConfirmationMismatch);
        assert_eq!(fs::read(card.join(A)).unwrap(), b"newest");
        assert_eq!(list(&root, None).len(), 1);
        done(&card, &root);
    }

    #[test]
    fn refuses_a_place_on_the_card_and_paths_that_leave_the_save_folders() {
        let (card, root) = setup("copies-refuse");
        assert!(
            back_up(
                &card,
                CORE,
                SaveLayout::Pocket,
                "Pocket",
                &card.join("copies"),
                100
            )
            .is_err()
        );
        let made = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy;
        let edit = |to: &str| {
            let path = made.folder.join(MANIFEST);
            let text = to_json(&made).to_string().replace(A, to);
            fs::write(path, text).unwrap();
        };
        // A manifest that points outside is not read at all.
        edit("../../outside.sav");
        assert!(list(&root, None).is_empty());
        // One that points at another folder of the card is never written.
        edit("Cores/Spiritualized.GBA/core.json");
        write(
            made.folder
                .join(FILES)
                .join("Cores/Spiritualized.GBA/core.json"),
            b"first",
        );
        let plan = plan_restore(&card, CORE, SaveLayout::Pocket, &root, &made.id).unwrap();
        let item = plan
            .items
            .iter()
            .find(|i| i.rel_path.starts_with("Cores/"))
            .unwrap();
        assert_eq!(item.action, RestoreAction::Cannot);
        done(&card, &root);
    }

    #[test]
    fn a_core_without_saves_makes_no_copy() {
        let (card, root) = setup("copies-none");
        fs::remove_dir_all(card.join("Saves")).unwrap();
        fs::remove_dir_all(card.join("Memories")).unwrap();
        let e = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100).unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
        assert!(!root.exists());
        done(&card, &root);
    }

    #[test]
    fn only_the_chosen_saves_are_put_back() {
        let (card, root) = setup("copies-chosen");
        let id = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy
            .id;
        let b = "Saves/gba/common/RPG/B.sav";
        write(card.join(A), b"later");
        write(card.join(b), b"later");
        let plan = plan_restore(&card, CORE, SaveLayout::Pocket, &root, &id).unwrap();
        let go = |files: &[String]| {
            execute_restore(
                &card,
                CORE,
                SaveLayout::Pocket,
                "Pocket",
                &root,
                &id,
                files,
                &plan.id,
                200,
            )
        };
        assert!(go(&[]).is_err());
        assert_eq!(go(&[b.to_string()]).unwrap().replaced, 1);
        assert_eq!(fs::read(card.join(A)).unwrap(), b"later");
        assert_eq!(fs::read(card.join(b)).unwrap(), b"second");
        done(&card, &root);
    }

    #[cfg(unix)]
    #[test]
    fn a_restore_that_stops_says_what_it_wrote_and_where_the_old_saves_are() {
        use std::os::unix::fs::PermissionsExt;
        let (card, root) = setup("copies-stopped");
        let id = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy
            .id;
        let folder = card.join("Saves/gba/common/RPG");
        write(card.join(A), b"later");
        write(folder.join("B.sav"), b"later");
        let lock = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
        lock(0o555);
        let r = restore(&card, &root, &id, 200).unwrap();
        lock(0o755);
        assert_eq!((r.replaced, r.bytes_written), (1, 5));
        assert!(r.stopped.unwrap().contains("RPG/B.sav"));
        assert_eq!(r.before.unwrap().files.len(), 2);
        assert_eq!(fs::read(folder.join("B.sav")).unwrap(), b"later");
        done(&card, &root);
    }

    #[test]
    fn the_cores_own_settings_file_is_neither_copied_nor_written() {
        let (card, root) = setup("copies-own");
        let own = format!("Saves/gba/{CORE}/{}", meter_settings::FILE_NAME);
        write(card.join(&own), b"settings");
        let made = back_up(&card, CORE, SaveLayout::Pocket, "Pocket", &root, 100)
            .unwrap()
            .copy;
        assert!(made.files.iter().all(|f| f.rel_path != own));
        // Not even when a copy says it holds one.
        fs::write(
            made.folder.join(MANIFEST),
            to_json(&made).to_string().replace(A, &own),
        )
        .unwrap();
        write(made.folder.join(FILES).join(&own), b"first");
        let plan = plan_restore(&card, CORE, SaveLayout::Pocket, &root, &made.id).unwrap();
        let item = plan.items.iter().find(|i| i.rel_path == own).unwrap();
        assert_eq!(item.action, RestoreAction::Cannot);
        assert_eq!(fs::read(card.join(&own)).unwrap(), b"settings");
        done(&card, &root);
    }

    #[test]
    fn game_bub_saves_go_back_only_beside_their_game() {
        let (card, root) = setup("copies-bub");
        let _ = fs::remove_dir_all(card.join("Cores"));
        let core = "jeremy.SNES";
        write(
            card.join(format!("cores/{core}/core.json")),
            br#"{"metadata":{"id":"jeremy.SNES","name":"SNES","author":"jeremy","version":"0.2.1"},"bitstreams":[{"target":"gamebub_rev4","filename":"snes.bit"}]}"#,
        );
        write(
            card.join(format!("cores/{core}/files.json")),
            br#"{"files":[{"id":0,"label":"ROM","user_selected":true,"extensions":["sfc"]},{"id":1,"label":"Save","dependent_on_0":true,"extensions":["srm"]}]}"#,
        );
        write(card.join("ROMs/Metroid.sfc"), b"rom");
        write(card.join("ROMs/Metroid.srm"), b"first");
        let layout = SaveLayout::GameBub { folder: None };
        let made = back_up(&card, core, layout, "Bub", &root, 100)
            .unwrap()
            .copy;
        assert_eq!(made.files.len(), 1);
        fs::remove_file(card.join("ROMs/Metroid.srm")).unwrap();
        let plan = plan_restore(&card, core, layout, &root, &made.id).unwrap();
        assert_eq!(plan.items[0].action, RestoreAction::Add);
        execute_restore(
            &card,
            core,
            layout,
            "Bub",
            &root,
            &made.id,
            &["ROMs/Metroid.srm".into()],
            &plan.id,
            200,
        )
        .unwrap();
        assert_eq!(fs::read(card.join("ROMs/Metroid.srm")).unwrap(), b"first");
        // Without its game there is no place for it.
        fs::remove_file(card.join("ROMs/Metroid.sfc")).unwrap();
        let plan = plan_restore(&card, core, layout, &root, &made.id).unwrap();
        assert_eq!(plan.items[0].action, RestoreAction::Cannot);
        done(&card, &root);
    }
}

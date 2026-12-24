//! Sending a plugin's library to a card (D-039): plan, confirm, execute. The card's own games stay. Omega writes the
//! game files and then the library files in the backend's order, each checked after writing, and nothing else.

use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind as IoKind, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::Engine;
use tau_core::{game_art::GameArtKind, image::decode_picture_rgb, storage::check_capacity};
use tau_engine::{
    backend::{CardFiles, Covered, Picture, SendGame},
    durability::{
        ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage,
    },
    identity,
    variants::{self, GameView, PublishFile, PublishOptions, PublishPlan, PublishReport, ReleaseView},
};
use tau_host::HostStore;

use super::{Plugin, failed, pictures, refresh};
use crate::{ErrorCode, TauError};

/// Left free on the card after sending.
pub(super) const SPACE_MARGIN: u64 = 16 * 1024 * 1024;

/// Finds cover pictures for the named files, by file name.
pub(super) type Covers = dyn Fn(&[String]) -> BTreeMap<String, Picture>;

fn refused(code: ErrorCode, message: impl Into<String>) -> TauError {
    TauError {
        code,
        message: message.into(),
    }
}

pub(super) fn sha_of(bytes: &[u8]) -> String {
    identity::compute_identity(bytes, None).raw_sha256
}

/// `root/rel`, refusing anything that would leave the card, including through a link.
pub(super) fn on_card(root: &Path, rel: &str) -> Result<PathBuf, TauError> {
    let mut path = root.to_path_buf();
    for part in Path::new(rel).components() {
        let Component::Normal(name) = part else {
            return Err(refused(
                ErrorCode::InvalidPathReference,
                format!("unsafe path: {rel}"),
            ));
        };
        path.push(name);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(refused(
                ErrorCode::InvalidPathReference,
                format!("{rel} goes through a link, which Omega will not follow"),
            ));
        }
    }
    Ok(path)
}

/// The file's contents, or `None` when it is not there.
fn read_if_there(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, TauError> {
    match fs::metadata(path) {
        Err(e) if e.kind() == IoKind::NotFound => Ok(None),
        Err(e) => Err(failed(e)),
        Ok(m) if !m.is_file() => Err(failed(format!("{} is not a file", path.display()))),
        Ok(m) if m.len() > limit => Err(failed(format!("{} is too large", path.display()))),
        Ok(_) => fs::read(path).map(Some).map_err(failed),
    }
}

/// Writes beside the target, checks what landed, then takes its place. Contents only: no Mac extras travel with it.
fn put(dest: &Path, bytes: &[u8]) -> Result<(), TauError> {
    let parent = dest.parent().ok_or_else(|| failed("no folder"))?;
    fs::create_dir_all(parent)?;
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".omega-part");
    let part = parent.join(name);
    let written = (|| {
        let mut file = fs::File::create(&part)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if fs::read(&part)? != bytes {
            return Err(refused(
                ErrorCode::VerificationFailed,
                format!("{} did not read back as written", dest.display()),
            ));
        }
        fs::rename(&part, dest)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// The card's library as it stands.
struct Card {
    /// Each library file: where it goes and what is there now, in writing order.
    files: Vec<(&'static str, PathBuf, Option<Vec<u8>>)>,
    /// The files with something in them; empty when the library is to be replaced.
    filled: CardFiles,
    covered: Covered,
    unreadable: Option<String>,
}

fn read_card(plugin: &Plugin, root: &Path) -> Result<Card, TauError> {
    let mut files = Vec::new();
    for &name in plugin.backend.library_files() {
        let path = on_card(root, &format!("{}/{name}", plugin.library.core_dir))?;
        let old = read_if_there(&path, plugin.backend.max_library_bytes())?;
        files.push((name, path, old));
    }
    // A core's package may ship empty files where the library goes.
    let filled: CardFiles = files
        .iter()
        .filter_map(|(name, _, old)| {
            let bytes = old.as_ref().filter(|b| !b.is_empty())?;
            Some((name.to_string(), bytes.clone()))
        })
        .collect();
    Ok(match plugin.backend.read_library(&filled) {
        Ok(covered) => Card {
            files,
            filled,
            covered,
            unreadable: None,
        },
        Err(problem) => Card {
            files,
            filled: CardFiles::new(),
            covered: Covered::default(),
            unreadable: Some(problem),
        },
    })
}

struct Prepared {
    plan: PublishPlan,
    card: Card,
    /// Library files to write, in order.
    library: Vec<(String, Vec<u8>)>,
    /// Source file, card destination, expected hash and the name shown.
    copies: Vec<(PathBuf, PathBuf, String, String)>,
}

fn prepare(
    store: &HostStore,
    plugin: &Plugin,
    card_root: &str,
    options: &PublishOptions,
    covers: &Covers,
    converted: &Path,
) -> Result<Prepared, TauError> {
    let manifest = &plugin.library;
    let root = Path::new(card_root.trim());
    if card_root.trim().is_empty() || !root.is_dir() {
        return Err(refused(
            ErrorCode::InvalidPathReference,
            "Open a card first.",
        ));
    }
    let view = refresh(
        store,
        plugin,
        Some(card_root),
        converted,
        &options.conversions,
        &options.providers,
    )?;
    let mut sources: BTreeMap<String, String> = store
        .library_source_list()
        .map_err(failed)?
        .into_iter()
        .map(|s| (s.id, s.location))
        .collect();
    sources.insert(
        super::conversions::SOURCE.into(),
        converted.to_string_lossy().into_owned(),
    );
    let mut blockers = Vec::new();
    let mut notes = Vec::new();
    let name = &plugin.name;
    if !on_card(root, &manifest.core_folder)?.is_dir() {
        blockers.push(format!(
            "{name} is not installed on this card. Install the core first."
        ));
    }
    let card = read_card(plugin, root)?;
    if card.unreadable.is_some() && !options.replace_unreadable {
        blockers.push(
            "Omega cannot read the library on this card. Choose to replace it (it is backed up first) or leave it."
                .into(),
        );
    }
    for needed in &manifest.needed_files {
        if !on_card(root, &format!("{}/{needed}", manifest.core_dir))?.is_file() {
            notes.push(format!(
                "The card has no {needed} for {name}. The core needs it to run; Omega does not supply it."
            ));
        }
    }

    struct ChosenRelease<'a> {
        game: &'a GameView,
        release_view: &'a ReleaseView,
        part_order: Option<u32>,
        is_default: bool,
        path: PathBuf,
        bytes: Vec<u8>,
    }

    // The file(s) chosen for each game (multiple releases for multi-side/tape sets), checked against the user's copy.
    let mut chosen: Vec<ChosenRelease<'_>> = Vec::new();
    let mut missing = 0;
    for game in &view.games {
        for (release_view, part_order, is_default) in variants::releases_to_send(game) {
            let source = sources
                .get(&release_view.release.source_id)
                .map(|location| Path::new(location).join(&release_view.release.rel_path));
            let read = source.and_then(|path| {
                let bytes = fs::read(&path).ok()?;
                (sha_of(&bytes) == release_view.release.sha256 && !bytes.is_empty())
                    .then_some((path, bytes))
            });
            match read {
                Some((path, bytes)) if u32::try_from(bytes.len()).is_ok() => {
                    chosen.push(ChosenRelease {
                        game,
                        release_view,
                        part_order,
                        is_default,
                        path,
                        bytes,
                    });
                }
                _ => missing += 1,
            }
        }
    }
    if missing > 0 {
        notes.push(format!(
            "{missing} {} left out because the file is missing or has changed. Scan the folder again in Library.",
            if missing == 1 { "game is" } else { "games are" }
        ));
    }

    let mut games = Vec::new();
    let mut sources_by_sha: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut need_cover: Vec<(usize, &GameView)> = Vec::new();
    for item in chosen {
        let game = item.game;
        let file = &item.release_view.release;
        sources_by_sha.insert(file.sha256.clone(), item.path);
        let launchable = item.release_view.launchable;
        let has_cover = card.covered.game_ids.contains(&game.game_id)
            || card.covered.files.contains(&file.sha256);
        if item.is_default && options.covers && launchable && (!has_cover || options.replace_covers)
        {
            need_cover.push((games.len(), game));
        }
        games.push(SendGame {
            game_id: game.game_id.clone(),
            title: game.title.clone(),
            details: game.details.clone(),
            model: game.model.clone(),
            sha256: file.sha256.clone(),
            bytes: item.bytes.len() as u32,
            extension: file.format.clone(),
            label: file.label.clone(),
            launchable,
            is_default: item.is_default,
            part_order: item.part_order,
            cover: None,
            replace_cover: options.replace_covers,
            controls_json: game.controls_json.clone(),
            replace_controls: options.replace_controls,
        });
    }
    let mut from_screens = 0;
    if !need_cover.is_empty() {
        let wanted: Vec<_> = need_cover
            .iter()
            .map(|&(_, game)| pictures::Wanted::of(game))
            .collect();
        let found = pictures::find(&wanted, plugin.backend, covers, &sources);
        for ((at, _), found) in need_cover.iter().zip(found) {
            from_screens += u32::from(matches!(found, Some((_, pictures::From::Screen))));
            games[*at].cover = found.map(|(cover, _)| cover);
        }
    }
    if from_screens > 0 {
        notes.push(format!(
            "{from_screens} {} the game's own loading screen as the cover.",
            if from_screens == 1 {
                "game uses"
            } else {
                "games use"
            }
        ));
    }
    let copy_only = games.iter().filter(|g| !g.launchable).count();
    if copy_only > 0 {
        notes.push(format!(
            "{copy_only} {} copied but will not appear in the core's library, which cannot start that kind of file yet.",
            if copy_only == 1 { "file is" } else { "files are" }
        ));
    }

    let merged = plugin
        .backend
        .merge(&card.filled, &games, &manifest.media_dir)
        .map_err(failed)?;
    notes.extend(merged.notes);

    let mut files = Vec::new();
    let mut copies = Vec::new();
    for media in &merged.media {
        let rel = media.rel_path.clone();
        let dest = on_card(root, &rel)?;
        let Some(source) = sources_by_sha.get(&media.sha256) else {
            continue;
        };
        match fs::metadata(&dest) {
            Err(e) if e.kind() == IoKind::NotFound => {}
            Err(e) => return Err(failed(e)),
            Ok(m) => {
                let same = m.is_file()
                    && m.len() == media.bytes
                    && fs::read(&dest).is_ok_and(|b| sha_of(&b) == media.sha256);
                if !same {
                    blockers.push(format!(
                        "A different file is already at {rel}. Move or rename it first."
                    ));
                }
                continue;
            }
        }
        files.push(PublishFile {
            rel_path: rel,
            title: media.title.clone(),
            bytes: media.bytes,
            copy_only: media.copy_only,
        });
        copies.push((
            source.clone(),
            dest,
            media.sha256.clone(),
            media.title.clone(),
        ));
    }
    let bytes_to_write = files.iter().map(|f| f.bytes).sum::<u64>()
        + merged
            .files
            .iter()
            .map(|(_, b)| b.len() as u64)
            .sum::<u64>();
    if bytes_to_write > 0 && !check_capacity(root, bytes_to_write, SPACE_MARGIN)?.fits {
        blockers.push("There is not enough free space on the card.".into());
    }

    let mut seen = format!("{card_root}\n{options:?}\n");
    for (name, _, old) in &card.files {
        let new = merged.files.iter().find(|(n, _)| n == name);
        for part in [old.as_ref(), new.map(|(_, b)| b)] {
            seen.push_str(&part.map_or_else(|| "-".to_string(), |b| sha_of(b)));
            seen.push('\n');
        }
    }
    for (_, dest, sha, _) in &copies {
        seen.push_str(&format!("{sha} {}\n", dest.display()));
    }
    seen.push_str(&blockers.join("\n"));

    Ok(Prepared {
        plan: PublishPlan {
            plan_id: sha_of(seen.as_bytes()),
            games_added: merged.added,
            games_updated: merged.updated,
            covers_added: merged.covers_added,
            controls_count: merged.controls_count,
            controls_replaced: merged.controls_replaced,
            files,
            bytes_to_write,
            writes_library: !merged.files.is_empty(),
            unreadable: card.unreadable.clone(),
            blockers,
            notes,
        },
        card,
        library: merged.files,
        copies,
    })
}

pub(super) fn plan(
    store: &HostStore,
    plugin: &Plugin,
    card: &str,
    options: &PublishOptions,
    covers: &Covers,
    converted: &Path,
) -> Result<PublishPlan, TauError> {
    Ok(prepare(store, plugin, card, options, covers, converted)?.plan)
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Carries out the plan with this id. The caller holds the card write lock.
#[allow(clippy::too_many_arguments)]
pub(super) fn execute(
    store: &HostStore,
    plugin: &Plugin,
    card: &str,
    options: &PublishOptions,
    covers: &Covers,
    converted: &Path,
    confirmation: &str,
    backups: &Path,
) -> Result<PublishReport, TauError> {
    let ready = prepare(store, plugin, card, options, covers, converted)?;
    if ready.plan.plan_id != confirmation {
        return Err(refused(
            ErrorCode::ConfirmationMismatch,
            "The card or your files changed after this was reviewed. Review it again.",
        ));
    }
    if let Some(first) = ready.plan.blockers.first() {
        return Err(refused(ErrorCode::InvalidPathReference, first.clone()));
    }

    // Backups first, outside the card.
    let mut backup_dir = None;
    for (name, _) in &ready.library {
        let old = ready
            .card
            .files
            .iter()
            .find(|(n, _, _)| n == name)
            .and_then(|(_, _, old)| old.as_ref())
            .filter(|b| !b.is_empty());
        if let Some(old) = old {
            let dir = backups.join(&ready.plan.plan_id[..12]);
            put(&dir.join(name), old)?;
            backup_dir = Some(dir.to_string_lossy().into_owned());
        }
    }

    let mut copied = 0u32;
    let mut bytes = 0u64;
    let written = (|| {
        for (source, dest, sha, title) in &ready.copies {
            let contents = fs::read(source)?;
            if sha_of(&contents) != *sha {
                return Err(refused(
                    ErrorCode::VerificationFailed,
                    format!("{title}: the file changed while sending."),
                ));
            }
            put(dest, &contents)?;
            copied += 1;
            bytes += contents.len() as u64;
        }
        // In the backend's order, so the file that makes the others live lands last.
        for (name, new) in &ready.library {
            let (_, dest, _) = ready
                .card
                .files
                .iter()
                .find(|(n, _, _)| n == name)
                .ok_or_else(|| failed(format!("{name} is not a library file")))?;
            put(dest, new)?;
            bytes += new.len() as u64;
        }
        Ok(())
    })();

    let now = unix_now();
    let label = Path::new(card)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let _ = store.activity_upsert(&ActivityRecord {
        id: format!("{}-send-{}-{now}", plugin.id, &ready.plan.plan_id[..12]),
        kind: ActivityKind::LibrarySync,
        title: format!("Sent the {} library", plugin.library.title),
        detail: format!("{copied} files copied"),
        target_device: None,
        card_label: label,
        stage: if written.is_ok() {
            DurabilityStage::SafeToEject
        } else {
            DurabilityStage::Staged
        },
        status: if written.is_ok() {
            ActivityStatus::Completed
        } else {
            ActivityStatus::Failed
        },
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: written.as_ref().err().map(|e: &TauError| e.message.clone()),
        evidence: DurabilityEvidence {
            backup_path: backup_dir.clone(),
            bytes_written: bytes,
            verified_files: copied,
            verified_at_unix: written.is_ok().then_some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });
    written?;
    Ok(PublishReport {
        files_copied: copied,
        bytes_written: bytes,
        backup_dir,
    })
}

/// Covers from Omega's own artwork: the user's choice for a file, else what the artwork sources have for its name.
pub(super) fn artwork_covers(
    app: &tauri::AppHandle,
    store: &HostStore,
    plugin: &Plugin,
) -> Result<Box<Covers>, TauError> {
    let platform = plugin.library.platform.clone();
    let cache = crate::game_art_cmds::cache_dir(app)?;
    let overrides = crate::game_art_cmds::overrides_dir(app)?;
    let enhance = crate::game_art_cmds::read_enhance_config(store);
    let hints = crate::game_art_cmds::build_art_hints_from_store(store, None, &platform, &[]);
    Ok(Box::new(move |names: &[String]| {
        let mut out = BTreeMap::new();
        for batch in names.chunks(48) {
            let found = tau_net::libretro_thumbs::resolve_batch_with_hints_config(
                &cache,
                &overrides,
                &platform,
                batch,
                GameArtKind::Boxart,
                false,
                &hints,
                enhance,
            );
            for result in found {
                let picture = result
                    .data_url
                    .split_once(";base64,")
                    .and_then(|(_, data)| {
                        base64::engine::general_purpose::STANDARD.decode(data).ok()
                    })
                    .and_then(|bytes| decode_picture_rgb(&bytes).ok())
                    .map(|(width, height, rgb)| Picture { width, height, rgb });
                if let Some(picture) = picture {
                    out.insert(result.rom_name.clone(), picture);
                }
            }
        }
        out
    }))
}

#[cfg(test)]
mod tests;

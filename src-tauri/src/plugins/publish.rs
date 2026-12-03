//! Sending the Spectrum library to a card (D-038): plan, confirm, execute. The card's own games stay. Omega writes
//! the media files, `artwork.bin` and `index.bin`, in that order, each checked after writing, and nothing else: saved
//! controls, `boot.rom` and the fonts are never touched.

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
    durability::{
        ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage,
    },
    identity,
    plugin::LibraryManifest,
    variants::{GameView, PublishFile, PublishOptions, PublishPlan, PublishReport},
};
use tau_host::HostStore;
use tau_spectrum::{
    MAX_BYTES,
    artwork::{self, Artwork, Tile},
    catalog::{self, Catalog, Model},
    cover, ids,
    publish::{self, Incoming},
};

use super::{failed, library_of, pictures, refresh};
use crate::{ErrorCode, TauError};

const PLUGIN: &str = "spectrumdeck";
const CORE: &str = "Cores/alfatreze.SpectrumDeck";
/// Left free on the card after sending.
const SPACE_MARGIN: u64 = 16 * 1024 * 1024;

/// Finds cover pictures for the named files, by file name.
pub(super) type Covers = dyn Fn(&[String]) -> BTreeMap<String, Tile>;

fn refused(code: ErrorCode, message: impl Into<String>) -> TauError {
    TauError {
        code,
        message: message.into(),
    }
}

fn sha_of(bytes: &[u8]) -> String {
    identity::compute_identity(bytes, None).raw_sha256
}

/// `root/rel`, refusing anything that would leave the card, including through a link.
fn on_card(root: &Path, rel: &str) -> Result<PathBuf, TauError> {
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
fn read_if_there(path: &Path) -> Result<Option<Vec<u8>>, TauError> {
    match fs::metadata(path) {
        Err(e) if e.kind() == IoKind::NotFound => Ok(None),
        Err(e) => Err(failed(e)),
        Ok(m) if !m.is_file() => Err(failed(format!("{} is not a file", path.display()))),
        Ok(m) if m.len() > MAX_BYTES as u64 => {
            Err(failed(format!("{} is too large", path.display())))
        }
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
    index: Option<Vec<u8>>,
    art: Option<Vec<u8>>,
    library: Option<(Catalog, Option<Artwork>)>,
    unreadable: Option<String>,
}

fn read_card(index_path: &Path, art_path: &Path) -> Result<Card, TauError> {
    let index = read_if_there(index_path)?;
    let art = read_if_there(art_path)?;
    // The core's package ships empty files where the library goes.
    let filled = |f: &Option<Vec<u8>>| f.clone().filter(|b| !b.is_empty());
    let parsed = (|| -> Result<Option<(Catalog, Option<Artwork>)>, tau_spectrum::Error> {
        let Some(index) = filled(&index) else {
            return Ok(None);
        };
        let library = catalog::decode(&index)?;
        let covers = filled(&art).map(|b| artwork::decode(&b)).transpose()?;
        let count = covers.as_ref().map_or(0, |a| a.tiles.len());
        if library
            .games
            .iter()
            .any(|g| g.cover.is_some_and(|t| t as usize >= count))
        {
            return Err(tau_spectrum::Error("covers are missing".into()));
        }
        Ok(Some((library, covers)))
    })();
    let (library, unreadable) = match parsed {
        Ok(library) => (library, None),
        Err(e) => (None, Some(e.to_string())),
    };
    Ok(Card {
        index,
        art,
        library,
        unreadable,
    })
}

struct Prepared {
    plan: PublishPlan,
    card: Card,
    index_path: PathBuf,
    art_path: PathBuf,
    new_index: Option<Vec<u8>>,
    new_art: Option<Vec<u8>>,
    /// Source file, card destination, expected hash and the name shown.
    copies: Vec<(PathBuf, PathBuf, String, String)>,
}

fn model_of(name: &str) -> Model {
    Model::from_name(name).unwrap_or(Model::Spectrum48k)
}

fn hex32(sha: &str) -> Option<[u8; 32]> {
    if sha.len() != 64 || !sha.is_ascii() {
        return None;
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&sha[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn prepare(
    store: &HostStore,
    card_root: &str,
    options: &PublishOptions,
    covers: &Covers,
    converted: &Path,
) -> Result<Prepared, TauError> {
    let manifest: LibraryManifest = library_of(PLUGIN)?;
    let root = Path::new(card_root.trim());
    if card_root.trim().is_empty() || !root.is_dir() {
        return Err(refused(
            ErrorCode::InvalidPathReference,
            "Open a card first.",
        ));
    }
    let view = refresh(
        store,
        PLUGIN,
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
    if !on_card(root, CORE)?.is_dir() {
        blockers.push("SpectrumDeck is not installed on this card. Install the core first.".into());
    }
    let index_path = on_card(root, &format!("{}/index.bin", manifest.core_dir))?;
    let art_path = on_card(root, &format!("{}/artwork.bin", manifest.core_dir))?;
    let card = read_card(&index_path, &art_path)?;
    if card.unreadable.is_some() && !options.replace_unreadable {
        blockers.push(
            "Omega cannot read the library on this card. Choose to replace it (it is backed up first) or leave it."
                .into(),
        );
    }
    if !on_card(root, &format!("{}/boot.rom", manifest.core_dir))?.is_file() {
        notes.push("The card has no boot.rom for SpectrumDeck. The core needs it to run; Omega does not supply it.".into());
    }

    // The file chosen for each game, checked against the user's own copy.
    let mut chosen: Vec<(&GameView, PathBuf, Vec<u8>)> = Vec::new();
    let mut missing = 0;
    for game in &view.games {
        let Some(file) = game.releases.iter().find(|r| r.preferred) else {
            continue;
        };
        let source = sources
            .get(&file.release.source_id)
            .map(|location| Path::new(location).join(&file.release.rel_path));
        let read = source.and_then(|path| {
            let bytes = fs::read(&path).ok()?;
            (sha_of(&bytes) == file.release.sha256 && !bytes.is_empty()).then_some((path, bytes))
        });
        match read {
            Some((path, bytes)) if u32::try_from(bytes.len()).is_ok() => {
                chosen.push((game, path, bytes))
            }
            _ => missing += 1,
        }
    }
    if missing > 0 {
        notes.push(format!(
            "{missing} {} left out because the file is missing or has changed. Scan the folder again in Library.",
            if missing == 1 { "game is" } else { "games are" }
        ));
    }

    let has_cover = |id: &[u8; 16], sha: &[u8; 32]| {
        card.library.as_ref().is_some_and(|(c, _)| {
            c.games.iter().any(|g| {
                g.cover.is_some() && (g.id == *id || g.releases.iter().any(|r| r.sha256 == *sha))
            })
        })
    };
    let mut incoming = Vec::new();
    let mut sources_by_sha: BTreeMap<[u8; 32], (PathBuf, String)> = BTreeMap::new();
    let mut need_cover: Vec<(usize, &GameView)> = Vec::new();
    for (game, path, bytes) in chosen {
        let file = &game.releases[0].release;
        let (Some(id), Some(sha256)) = (ids::parse_id(&game.game_id), hex32(&file.sha256)) else {
            continue;
        };
        sources_by_sha.insert(sha256, (path, file.sha256.clone()));
        let launchable = game.releases[0].launchable;
        if options.covers && launchable && !has_cover(&id, &sha256) {
            need_cover.push((incoming.len(), game));
        }
        incoming.push(Incoming {
            id,
            title: game.title.clone(),
            details: game.details.clone(),
            model: model_of(&game.model),
            sha256,
            bytes: bytes.len() as u32,
            extension: file.format.clone(),
            label: file.label.clone(),
            launchable,
            cover: None,
        });
    }
    let mut from_screens = 0;
    if !need_cover.is_empty() {
        let wanted: Vec<_> = need_cover
            .iter()
            .map(|&(_, game)| pictures::Wanted::of(game))
            .collect();
        let found = pictures::find(&wanted, covers, &sources);
        for ((at, _), found) in need_cover.iter().zip(found) {
            from_screens += u32::from(matches!(found, Some((_, pictures::From::Screen))));
            incoming[*at].cover = found.map(|(tile, _)| tile);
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
    let copy_only = incoming.iter().filter(|i| !i.launchable).count();
    if copy_only > 0 {
        notes.push(format!(
            "{copy_only} {} copied but will not appear in the core's library, which cannot start that kind of file yet.",
            if copy_only == 1 { "file is" } else { "files are" }
        ));
    }

    let merged = publish::merge(card.library.clone(), &incoming).map_err(failed)?;
    if merged.covers_dropped > 0 {
        notes.push(format!(
            "The artwork file is full: {} covers are left out.",
            merged.covers_dropped
        ));
    }
    let old = card.library.as_ref();
    let index_changes = match old {
        Some((catalog, _)) => *catalog != merged.catalog,
        None => !merged.catalog.games.is_empty(),
    };
    let art_changes =
        merged.artwork.is_some() && old.and_then(|(_, a)| a.as_ref()) != merged.artwork.as_ref();
    let tiles = merged.artwork.as_ref().map(|a| a.tiles.len() as u32);
    let new_index = index_changes
        .then(|| catalog::encode(&merged.catalog, tiles))
        .transpose()
        .map_err(failed)?;
    let new_art = merged
        .artwork
        .as_ref()
        .filter(|_| art_changes)
        .map(artwork::encode)
        .transpose()
        .map_err(failed)?;

    let mut files = Vec::new();
    let mut copies = Vec::new();
    for media in &merged.media {
        // The media folder is the shared one inside the platform's folder, which a card's own paths may name.
        let platform = manifest
            .media_dir
            .rsplit_once('/')
            .map_or("", |(dir, _)| dir);
        let rel = format!("{platform}/{}", catalog::in_platform_folder(&media.path));
        let dest = on_card(root, &rel)?;
        let Some((source, sha)) = sources_by_sha.get(&media.sha256) else {
            continue;
        };
        match fs::metadata(&dest) {
            Err(e) if e.kind() == IoKind::NotFound => {}
            Err(e) => return Err(failed(e)),
            Ok(m) => {
                let same = m.is_file()
                    && m.len() == u64::from(media.bytes)
                    && fs::read(&dest).is_ok_and(|b| sha_of(&b) == *sha);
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
            bytes: u64::from(media.bytes),
            copy_only: media.copy_only,
        });
        copies.push((source.clone(), dest, sha.clone(), media.title.clone()));
    }
    let bytes_to_write = files.iter().map(|f| f.bytes).sum::<u64>()
        + new_index.as_ref().map_or(0, |b| b.len() as u64)
        + new_art.as_ref().map_or(0, |b| b.len() as u64);
    if bytes_to_write > 0 && !check_capacity(root, bytes_to_write, SPACE_MARGIN)?.fits {
        blockers.push("There is not enough free space on the card.".into());
    }

    let mut seen = format!("{card_root}\n{options:?}\n");
    for part in [&card.index, &card.art, &new_index, &new_art] {
        seen.push_str(&part.as_ref().map_or_else(|| "-".to_string(), |b| sha_of(b)));
        seen.push('\n');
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
            files,
            bytes_to_write,
            writes_library: new_index.is_some() || new_art.is_some(),
            unreadable: card.unreadable.clone(),
            blockers,
            notes,
        },
        card,
        index_path,
        art_path,
        new_index,
        new_art,
        copies,
    })
}

pub(super) fn plan(
    store: &HostStore,
    card: &str,
    options: &PublishOptions,
    covers: &Covers,
    converted: &Path,
) -> Result<PublishPlan, TauError> {
    Ok(prepare(store, card, options, covers, converted)?.plan)
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Carries out the plan with this id. The caller holds the card write lock.
pub(super) fn execute(
    store: &HostStore,
    card: &str,
    options: &PublishOptions,
    covers: &Covers,
    converted: &Path,
    confirmation: &str,
    backups: &Path,
) -> Result<PublishReport, TauError> {
    let ready = prepare(store, card, options, covers, converted)?;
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
    let replaced = [
        (ready.new_index.is_some(), "index.bin", &ready.card.index),
        (ready.new_art.is_some(), "artwork.bin", &ready.card.art),
    ];
    for (changes, name, old) in replaced {
        if let (true, Some(old)) = (changes, old.as_ref().filter(|b| !b.is_empty())) {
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
        // Covers before the index that points at them: until the index lands, the old one still reads.
        for (dest, new) in [
            (&ready.art_path, &ready.new_art),
            (&ready.index_path, &ready.new_index),
        ] {
            if let Some(new) = new {
                put(dest, new)?;
                bytes += new.len() as u64;
            }
        }
        Ok(())
    })();

    let now = unix_now();
    let label = Path::new(card)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let _ = store.activity_upsert(&ActivityRecord {
        id: format!("spectrum-send-{}-{now}", &ready.plan.plan_id[..12]),
        kind: ActivityKind::LibrarySync,
        title: "Sent the Spectrum library".into(),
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
pub(super) fn artwork_covers(app: &tauri::AppHandle) -> Result<Box<Covers>, TauError> {
    let cache = crate::game_art_cmds::cache_dir(app)?;
    let overrides = crate::game_art_cmds::overrides_dir(app)?;
    Ok(Box::new(move |names: &[String]| {
        let mut out = BTreeMap::new();
        for batch in names.chunks(48) {
            let found = tau_net::libretro_thumbs::resolve_batch_with_hints(
                &cache,
                &overrides,
                "zxspectrum",
                batch,
                GameArtKind::Boxart,
                false,
                &Default::default(),
            );
            for result in found {
                let tile = result
                    .data_url
                    .split_once(";base64,")
                    .and_then(|(_, data)| {
                        base64::engine::general_purpose::STANDARD.decode(data).ok()
                    })
                    .and_then(|bytes| decode_picture_rgb(&bytes).ok())
                    .and_then(|(w, h, rgb)| cover::tile_from_rgb(w, h, &rgb).ok());
                if let Some(tile) = tile {
                    out.insert(result.rom_name.clone(), tile);
                }
            }
        }
        out
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::{
        library_source::LibrarySourceConfig, staging::ApprovedTempRoot,
        variants::ConversionSettings,
    };

    struct Rig {
        root: ApprovedTempRoot,
        store: HostStore,
        card: String,
    }

    impl Rig {
        fn new(name: &str) -> Self {
            let root = ApprovedTempRoot::new_in_system_temp(name).unwrap();
            let store = HostStore::open_in_memory().unwrap();
            let vault = root.path().join("vault");
            fs::create_dir_all(&vault).unwrap();
            let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
                "id": "s", "kind": "local_vault", "name": "v", "location": vault.to_string_lossy(),
                "enabled": true, "capabilities": {"offline_available": true, "supports_collections": false,
                    "supports_saves_sync": false, "requires_auth": false}
            }))
            .unwrap();
            store.library_source_upsert(&source).unwrap();
            let card = root.path().join("card");
            fs::create_dir_all(card.join(CORE)).unwrap();
            let rig = Self {
                card: card.to_string_lossy().into_owned(),
                root,
                store,
            };
            rig.card_file(
                "Assets/spectrumdeck/alfatreze.SpectrumDeck/controls.sav",
                b"controls",
            );
            rig.card_file(
                "Assets/spectrumdeck/alfatreze.SpectrumDeck/boot.rom",
                b"rom",
            );
            rig
        }

        fn add(&self, name: &str, contents: &[u8]) {
            fs::write(self.root.path().join("vault").join(name), contents).unwrap();
            let item = serde_json::from_value(serde_json::json!({
                "source_id": "s", "rel_path": name, "platform_id": "zxspectrum", "title": name,
                "canonical_title": null, "region": null, "bytes": contents.len(), "hash_method": null,
                "raw_crc32": null, "raw_sha256": null, "normalized_crc32": null,
                "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
            }))
            .unwrap();
            self.store.vault_upsert_item(&item).unwrap();
        }

        fn path(&self, rel: &str) -> PathBuf {
            Path::new(&self.card).join(rel)
        }

        fn card_file(&self, rel: &str, contents: &[u8]) {
            let path = self.path(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }

        fn lib(&self, name: &str) -> PathBuf {
            self.path(&format!(
                "Assets/spectrumdeck/alfatreze.SpectrumDeck/{name}"
            ))
        }

        fn converted(&self) -> PathBuf {
            self.root.path().join("converted")
        }

        fn plan(&self, replace: bool) -> PublishPlan {
            plan(
                &self.store,
                &self.card,
                &options(replace),
                &covers(),
                &self.converted(),
            )
            .unwrap()
        }

        fn send(&self, replace: bool, id: &str) -> Result<PublishReport, TauError> {
            let backups = self.root.path().join("backups");
            execute(
                &self.store,
                &self.card,
                &options(replace),
                &covers(),
                &self.converted(),
                id,
                &backups,
            )
        }
    }

    fn options(replace_unreadable: bool) -> PublishOptions {
        PublishOptions {
            providers: Vec::new(),
            conversions: ConversionSettings::default(),
            covers: true,
            replace_unreadable,
        }
    }

    fn covers() -> Box<Covers> {
        Box::new(|names: &[String]| {
            names
                .iter()
                .filter(|n| n.starts_with("Jet"))
                .map(|n| (n.clone(), cover::tile_from_rgb(2, 2, &[200; 12]).unwrap()))
                .collect()
        })
    }

    #[test]
    fn sends_to_a_new_card_and_leaves_the_rest_alone() {
        let rig = Rig::new("publish-new");
        rig.add("Jet Pac.tap", b"tape");
        rig.add("Elite.trd", b"disk");
        rig.card_file("Assets/spectrumdeck/alfatreze.SpectrumDeck/index.bin", b"");
        let planned = rig.plan(false);
        assert!(planned.blockers.is_empty(), "{:?}", planned.blockers);
        assert_eq!(
            (
                planned.games_added,
                planned.covers_added,
                planned.files.len()
            ),
            (1, 1, 2)
        );
        assert!(
            !rig.path("Assets/spectrumdeck/common").exists(),
            "planning wrote to the card"
        );

        let report = rig.send(false, &planned.plan_id).unwrap();
        assert_eq!(report.files_copied, 2);
        let library = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
        assert_eq!(library.games.len(), 1);
        let media = rig.path(&format!(
            "Assets/spectrumdeck/common/{}",
            library.games[0].releases[0].path
        ));
        assert_eq!(fs::read(media).unwrap(), b"tape");
        assert_eq!(
            artwork::decode(&fs::read(rig.lib("artwork.bin")).unwrap())
                .unwrap()
                .tiles
                .len(),
            1
        );
        assert_eq!(fs::read(rig.lib("controls.sav")).unwrap(), b"controls");
        assert_eq!(fs::read(rig.lib("boot.rom")).unwrap(), b"rom");

        // Nothing left to do.
        let again = rig.plan(false);
        assert_eq!(
            (
                again.games_added,
                again.games_updated,
                again.files.len(),
                again.writes_library
            ),
            (0, 0, 0, false)
        );
        assert_eq!(rig.store.activity_list(10, false).unwrap().len(), 1);
    }

    #[test]
    fn keeps_the_cards_games_and_backs_up_what_it_replaces() {
        let rig = Rig::new("publish-merge");
        let fixtures = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../testdata/spectrumdeck/library-v1"
        );
        for name in ["index.bin", "artwork.bin"] {
            fs::copy(format!("{fixtures}/{name}"), rig.lib(name)).unwrap();
        }
        let before = fs::read(rig.lib("index.bin")).unwrap();
        rig.add("Jet Pac.tap", b"tape");
        let planned = rig.plan(false);
        let report = rig.send(false, &planned.plan_id).unwrap();
        let library = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
        assert_eq!(library.games.len(), 21);
        for old in catalog::decode(&before).unwrap().games {
            assert!(library.games.contains(&old));
        }
        assert_eq!(
            fs::read(Path::new(&report.backup_dir.unwrap()).join("index.bin")).unwrap(),
            before
        );
    }

    /// SpectrumDeck's own tools name files from the platform folder (`common/...`), as the core accepts.
    #[test]
    fn finds_the_cards_files_where_the_core_looks_and_keeps_what_it_starts() {
        let rig = Rig::new("publish-card-paths");
        let files: [(&str, &[u8]); 2] = [
            ("Jet Pac (a).tap", b"first"),
            ("Jet Pac (b).tap", b"second"),
        ];
        let releases = files.map(|(name, bytes)| {
            rig.add(name, bytes);
            let sha = sha_of(bytes);
            catalog::Release {
                sha256: hex32(&sha).unwrap(),
                path: format!("common/games/{}.tap", &sha[..8]),
                bytes: bytes.len() as u32,
                format: catalog::Format::from_name("tap").unwrap(),
                model: catalog::Model::Spectrum48k,
                label: "TAP".into(),
            }
        });
        for (release, (_, bytes)) in releases.iter().zip(files) {
            rig.card_file(&format!("Assets/spectrumdeck/{}", release.path), bytes);
        }
        let library = catalog::Catalog {
            generation: 1,
            games: vec![catalog::Game {
                id: [7; 16],
                title: "Jet Pac".into(),
                sort: "jet pac".into(),
                details: String::new(),
                releases: releases.to_vec(),
                // Not the file Omega would pick by itself.
                default_release: 1,
                collection_mask: 0,
                cover: None,
            }],
            collections: Default::default(),
        };
        fs::write(
            rig.lib("index.bin"),
            catalog::encode(&library, None).unwrap(),
        )
        .unwrap();
        let planned = rig.plan(false);
        assert_eq!(planned.blockers, Vec::<String>::new());
        assert!(planned.files.is_empty(), "{:?}", planned.files);
        // Sending adds a cover and nothing else.
        rig.send(false, &planned.plan_id).unwrap();
        let sent = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
        assert_eq!(sent.games[0].releases, library.games[0].releases);
        assert_eq!(sent.games[0].default_release, 1);

        // A file the card lists but has lost goes back to the place its library names.
        fs::remove_file(rig.path(&format!("Assets/spectrumdeck/{}", releases[1].path))).unwrap();
        let planned = rig.plan(false);
        assert_eq!(
            planned.files[0].rel_path,
            format!("Assets/spectrumdeck/{}", releases[1].path)
        );
    }

    #[test]
    fn refuses_a_stale_plan_and_an_interrupted_send_leaves_the_old_index() {
        let rig = Rig::new("publish-stale");
        rig.add("Jet Pac.tap", b"tape");
        let first = rig.plan(false);
        rig.send(false, &first.plan_id).unwrap();
        let index = fs::read(rig.lib("index.bin")).unwrap();

        rig.add("Atic Atac.tap", b"other");
        let planned = rig.plan(false);
        rig.add("Zub.tap", b"third");
        assert!(rig.send(false, &planned.plan_id).is_err());
        assert_eq!(fs::read(rig.lib("index.bin")).unwrap(), index);

        // A folder where the artwork should go stops the send before the index.
        let planned = rig.plan(false);
        fs::create_dir_all(rig.path("Assets/spectrumdeck/common/Games")).unwrap();
        let blocked = rig.path(&planned.files[0].rel_path).with_file_name(format!(
            "{}.omega-part",
            Path::new(&planned.files[0].rel_path)
                .file_name()
                .unwrap()
                .to_string_lossy()
        ));
        fs::create_dir_all(&blocked).unwrap();
        assert!(rig.send(false, &planned.plan_id).is_err());
        assert_eq!(fs::read(rig.lib("index.bin")).unwrap(), index);
    }

    #[test]
    fn sends_a_converted_tape_and_keeps_the_original() {
        let rig = Rig::new("publish-converted");
        let mut pzx = b"PZXT\x02\0\0\0\x01\0".to_vec();
        pzx.extend_from_slice(b"PULS\x04\0\0\0\x20\x80\x78\x08");
        rig.add("Jet Pac.pzx", &pzx);
        rig.add("Broken.csw", b"not a recording");
        let planned = rig.plan(false);
        assert!(planned.blockers.is_empty(), "{:?}", planned.blockers);
        assert_eq!(planned.games_added, 1);
        assert!(
            planned
                .files
                .iter()
                .any(|f| f.rel_path.ends_with(".tzx") && !f.copy_only)
        );
        rig.send(false, &planned.plan_id).unwrap();
        let library = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
        let path = &library.games[0].releases[0].path;
        let media = rig.path(&format!("Assets/spectrumdeck/common/{path}"));
        assert!(fs::read(media).unwrap().starts_with(b"ZXTape!"));
        assert_eq!(
            fs::read(rig.root.path().join("vault/Jet Pac.pzx")).unwrap(),
            pzx
        );

        let look = || {
            let settings = ConversionSettings::default();
            refresh(&rig.store, PLUGIN, None, &rig.converted(), &settings, &[]).unwrap()
        };
        let view = look();
        assert_eq!(view.conversion_problems.len(), 1);
        let jet = view.games.iter().find(|g| g.title == "Jet Pac").unwrap();
        assert_eq!(jet.releases.len(), 2);
        assert!(jet.releases[0].preferred && jet.releases[0].present && !jet.releases[0].untested);
        let original = jet.releases[0].converted_from.clone().unwrap();

        // Going back to the original is the user's choice and it holds.
        rig.store
            .plugin_set_preferred(PLUGIN, &jet.game_id, Some(&original))
            .unwrap();
        let bad = rig
            .store
            .plugin_set_preferred(PLUGIN, &jet.game_id, Some("nope"));
        assert!(bad.is_err());
        let view = look();
        let jet = view.games.iter().find(|g| g.title == "Jet Pac").unwrap();
        assert!(jet.chosen && jet.releases[0].release.sha256 == original);
    }

    #[test]
    fn will_not_write_over_what_it_does_not_understand() {
        let rig = Rig::new("publish-foreign");
        rig.add("Jet Pac.tap", b"tape");
        rig.card_file(
            "Assets/spectrumdeck/alfatreze.SpectrumDeck/index.bin",
            b"someone else's library",
        );
        let planned = rig.plan(false);
        assert!(planned.unreadable.is_some() && !planned.blockers.is_empty());
        assert!(rig.send(false, &planned.plan_id).is_err());

        let replacing = rig.plan(true);
        assert!(replacing.blockers.is_empty(), "{:?}", replacing.blockers);
        let report = rig.send(true, &replacing.plan_id).unwrap();
        assert_eq!(
            fs::read(Path::new(&report.backup_dir.unwrap()).join("index.bin")).unwrap(),
            b"someone else's library"
        );

        // A different file where a game would go is never replaced.
        let media = replacing.files[0].rel_path.clone();
        rig.card_file(&media, b"not the same");
        assert!(!rig.plan(false).blockers.is_empty());

        fs::remove_dir_all(rig.path(CORE)).unwrap();
        assert!(
            rig.plan(false)
                .blockers
                .iter()
                .any(|b| b.contains("not installed"))
        );
    }

    #[test]
    fn a_screen_file_named_after_the_game_is_its_cover() {
        let rig = Rig::new("publish-screen-beside");
        // A snapshot with nothing drawn, and a screen saved under a longer name.
        let blank = vec![0; 49_179];
        fs::write(rig.root.path().join("vault/Zub Zub.sna"), &blank).unwrap();
        rig.add("Zub Zub.sna", &blank);
        let mut scr = vec![0; 6912];
        scr[..2048].fill(0xff);
        scr[6144..].fill(0x4a);
        fs::write(rig.root.path().join("vault/ZubZub(SomeHouse).scr"), &scr).unwrap();
        let nothing: Box<Covers> = Box::new(|_: &[String]| Default::default());
        let planned = plan(
            &rig.store,
            &rig.card,
            &options(false),
            &nothing,
            &rig.converted(),
        )
        .unwrap();
        assert_eq!(planned.covers_added, 1);
    }

    #[test]
    fn a_game_with_no_box_picture_takes_its_loading_screen() {
        let rig = Rig::new("publish-screen");
        let mut sna = vec![0; 49_179];
        sna[27..27 + 2048].fill(0xff);
        sna[27 + 6144..27 + 6912].fill(0x4a);
        fs::write(rig.root.path().join("vault/Zub.sna"), &sna).unwrap();
        rig.add("Zub.sna", &sna);
        let nothing: Box<Covers> = Box::new(|_: &[String]| Default::default());
        let planned = plan(
            &rig.store,
            &rig.card,
            &options(false),
            &nothing,
            &rig.converted(),
        )
        .unwrap();
        assert_eq!(planned.covers_added, 1);
        assert!(planned.notes.iter().any(|n| n.contains("loading screen")));

        let ids: Vec<String> = rig
            .store
            .plugin_library_load(PLUGIN)
            .unwrap()
            .games
            .iter()
            .map(|g| g.game_id.clone())
            .collect();
        let shown = |card: Option<&str>| {
            pictures::for_screen(&rig.store, PLUGIN, card, &ids, &nothing, &rig.converted())
                .unwrap()
        };
        let before = shown(Some(&rig.card));
        assert_eq!(before[0].source, "screen");
        assert!(before[0].data_url.starts_with("data:image/png;base64,"));
        rig.send(false, &rig.plan(false).plan_id).unwrap();
        assert_eq!(shown(Some(&rig.card))[0].source, "card");
        assert_eq!(shown(None)[0].source, "screen");
    }
}

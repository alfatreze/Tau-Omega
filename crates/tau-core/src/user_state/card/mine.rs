//! Showing and editing the favorites and playlists of one TAU core on a card in the computer.
//!
//! One edit is one new generation in the older half of the file, after a copy of the file on this computer. The page says which state it
//! shows (`seen`): when the file or the library changed since then, nothing is written, because an edit names tracks and places in lists
//! by number. A file is never created: the Pocket makes it.

use super::{
    BANK, Found, Outcome, Reads, Rebase, Refusal, Settled, TauError, copy_all, files_dir,
    find_files, folders, library_of, lock, names, old_index, short_sha, store, write_generation,
};
use crate::{
    ErrorCode, Index, parse, sync, u16_at, u32_at,
    user_state::{
        FILE_NAME, Parsed, core_uses_it,
        edit::{self, Change, Edit},
        holds_something, index_keys, parse_file, rebase,
    },
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A track of the library on the card.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct List {
    pub name: String,
    /// Track numbers; `None` = not in the library on the card.
    pub tracks: Vec<Option<u16>>,
}

/// A copy on this computer, made before an earlier write.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Backup {
    pub name: String,
    /// Seconds since 1970.
    pub time: u64,
    pub favorites: usize,
    pub playlists: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Mine {
    pub core: String,
    /// The state this shows; an edit gives it back.
    pub seen: String,
    /// The library's tracks by number; empty after an edit, which does not change them.
    pub library: Vec<Track>,
    pub favorites: Vec<u16>,
    /// Track and how often it was played.
    pub plays: Vec<(u16, u8)>,
    pub listened_seconds: u32,
    pub playlists: Vec<List>,
    pub playlists_problem: Option<String>,
    pub next_number: u16,
    /// How many more tracks fit in all playlists together.
    pub room: usize,
    /// Newest first.
    pub copies: Vec<Backup>,
}

/// One TAU core that keeps favorites and playlists (TAU 0.9 and later).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CoreState {
    pub core: String,
    /// Why it cannot be opened, in plain words.
    pub problem: Option<String>,
    /// There are copies on this computer that can be put back.
    pub copies: Vec<Backup>,
}

/// A `.m3u` read for a new playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Import {
    pub name: String,
    pub tracks: Vec<u16>,
    /// Lines that are not in the library.
    pub left_out: usize,
}

fn cannot(message: impl Into<String>) -> TauError {
    TauError::e(ErrorCode::InvalidPathReference, message)
}

fn why(refusal: Refusal) -> TauError {
    let one = Settled {
        cores: vec![(String::new(), Outcome::Refused(refusal))],
    };
    let text = one.messages().pop().unwrap_or_default();
    cannot(text.split_once(": ").map_or(text.as_str(), |(_, t)| t))
}

/// Everything an edit of one core's file needs, read from the card.
struct Open {
    card: PathBuf,
    media_root: PathBuf,
    file: Found,
    index: Index,
    keys: Vec<u64>,
}

impl Open {
    fn read(card: &Path, core: &str) -> Result<Self, TauError> {
        let known = folders(&card.join("Cores"))?
            .into_iter()
            .any(|(n, _)| n == core);
        if !known || !core_uses_it(&card.join("Cores").join(core)) {
            return Err(cannot(format!(
                "{core} on this card does not keep favorites. That needs TAU 0.9 or later."
            )));
        }
        let Reads::Platform(platform) = library_of(card, core) else {
            return Err(cannot(format!(
                "The files of {core} on the card cannot be read. Install it again."
            )));
        };
        let media_root = card.join("Assets").join(&platform).join("common");
        let index = fs::read(media_root.join(sync::LIVE_INDEX))
            .ok()
            .and_then(|b| parse(&b).ok())
            .ok_or_else(|| cannot("There is no music library on the card that Tau Omega can read. Refresh the library first."))?;
        let keys = index_keys(&index)?;
        let mut file = None;
        for (platform, dir) in folders(&card.join("Saves"))? {
            let path = dir.join(core).join(FILE_NAME);
            if path.is_file() {
                let data = sync::read_back_bytes(&path)?;
                let core = core.to_string();
                file = Some(Found {
                    path,
                    platform,
                    core,
                    data,
                });
                break;
            }
        }
        let file = file.ok_or_else(|| {
            cannot("Start TAU on the Pocket once and quit it, so that it makes the file for your favorites. Then put the card back in this computer.")
        })?;
        Ok(Self {
            card: card.to_path_buf(),
            media_root,
            file,
            index,
            keys,
        })
    }

    fn seen(&self) -> String {
        format!("{}-{:08x}", short_sha(&self.file.data), self.index.build_id)
    }

    /// The writes that bring this file to the library on the card, none when it is there already.
    fn moved(&self, data: &[u8]) -> Result<Change, TauError> {
        let build = match parse_file(data) {
            Parsed::Valid(g) if g.build == 0 => {
                return Err(cannot(
                    "TAU has not used this file with a library yet. Start it on the Pocket once and quit it.",
                ));
            }
            Parsed::Empty if holds_something(data) => {
                return Err(cannot(
                    "The file on the card is damaged. You can put back one of the copies on this computer.",
                ));
            }
            Parsed::Valid(g) => g.build,
            _ => 0,
        };
        let old = old_index(&self.media_root, store().as_deref(), build);
        let old_keys = old.as_ref().map(|(keys, _)| keys.as_slice());
        match rebase(data, old_keys, &self.keys, self.index.build_id) {
            Rebase::Nothing => Ok(None),
            Rebase::Refused(r) => Err(why(r)),
            Rebase::Write {
                bank, generation, ..
            } => Ok(Some((bank, generation))),
        }
    }

    fn show(&self, with_library: bool) -> Result<Mine, TauError> {
        let data = with(&self.file.data, self.moved(&self.file.data)?.as_ref());
        let c = edit::contents(&data, self.keys.len())?;
        let place = edit::first_with_key(&self.keys);
        let list = |l: &edit::Playlist| List {
            name: l.name.clone(),
            tracks: l.keys.iter().map(|k| place.get(k).copied()).collect(),
        };
        Ok(Mine {
            core: self.file.core.clone(),
            seen: self.seen(),
            library: if with_library {
                library(&self.index)?
            } else {
                Vec::new()
            },
            favorites: c.favorites,
            plays: c.plays,
            listened_seconds: c.listened_seconds,
            playlists: c.playlists.lists.iter().map(list).collect(),
            playlists_problem: c.playlists_problem,
            next_number: c.playlists.next_number,
            room: c.room,
            copies: copies(&self.file.platform, &self.file.core),
        })
    }

    /// Writes the generations in order, each after a copy of the file as it is then.
    fn write(&mut self, store: &Path, changes: &[Change]) -> Result<(), TauError> {
        for (bank, generation) in changes.iter().flatten() {
            copy_all(store, &self.media_root, &find_files(&self.card)?)?;
            write_generation(&self.file.path, &self.file.data, *bank, generation)?;
            self.file.data = with(&self.file.data, Some(&(*bank, generation.clone())));
        }
        Ok(())
    }
}

/// The file after a change.
fn with(data: &[u8], change: Option<&(usize, Vec<u8>)>) -> Vec<u8> {
    let mut out = data.to_vec();
    if let Some((bank, generation)) = change {
        out[bank * BANK..(bank + 1) * BANK].copy_from_slice(generation);
    }
    out
}

fn library(ix: &Index) -> Result<Vec<Track>, TauError> {
    let at = |section: &str| ix.sections[section].0;
    let (tracks, albums, artists) = (at("tracks"), at("albums"), at("artists"));
    (0..usize::from(ix.counts.tracks))
        .map(|id| {
            let track = tracks + id * 16;
            let album = albums + usize::from(u16_at(&ix.data, track + 12)) * 20;
            let artist = artists + usize::from(u16_at(&ix.data, album + 8)) * 8;
            Ok(Track {
                title: ix.pool_text(u32_at(&ix.data, track))?,
                artist: ix.pool_text(u32_at(&ix.data, artist))?,
                album: ix.pool_text(u32_at(&ix.data, album))?,
            })
        })
        .collect()
}

fn copies(platform: &str, core: &str) -> Vec<Backup> {
    let Some(dir) = store().map(|s| files_dir(&s, platform, core)) else {
        return Vec::new();
    };
    let read = |name: String| {
        let time: u64 = name.split('-').next()?.parse().ok()?;
        let data = fs::read(dir.join(&name)).ok()?;
        let Parsed::Valid(g) = parse_file(&data) else {
            return None;
        };
        let c = edit::contents(&data, usize::MAX).ok()?;
        let backup = Backup {
            name,
            time,
            favorites: c.favorites.len(),
            playlists: c.playlists.lists.len(),
        };
        // Several edits in one second are told apart by the file's own counter.
        Some(((time, g.seq), backup))
    };
    let mut all: Vec<_> = names(&dir).into_iter().filter_map(read).collect();
    all.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    all.into_iter().map(|(_, backup)| backup).collect()
}

/// The TAU cores on a card that keep favorites and playlists.
pub fn cores(card: &Path) -> Vec<CoreState> {
    folders(&card.join("Cores"))
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, dir)| core_uses_it(dir))
        .map(|(core, _)| {
            let open = Open::read(card, &core);
            let problem = match &open {
                Ok(o) => o.moved(&o.file.data).err().map(|e| e.message),
                Err(e) => Some(e.message.clone()),
            };
            let copies = open.map_or_else(|_| Vec::new(), |o| copies(&o.file.platform, &core));
            CoreState {
                core,
                problem,
                copies,
            }
        })
        .collect()
}

/// What one core has, with the library's tracks. Reads only.
pub fn open(card: &Path, core: &str) -> Result<Mine, TauError> {
    Open::read(card, core)?.show(true)
}

fn changing(
    card: &Path,
    core: &str,
    seen: Option<&str>,
    work: impl FnOnce(&Open, &Path) -> Result<Vec<Change>, TauError>,
) -> Result<Mine, TauError> {
    let store =
        store().ok_or_else(|| super::cannot_copy("There is no folder set for the copies."))?;
    if sync::backup_is_inside(&store, card) {
        return Err(super::cannot_copy(
            "The folder for the copies is on the card.",
        ));
    }
    let _lock = lock(&store)?;
    let mut open = Open::read(card, core)?;
    if seen.is_some_and(|s| s != open.seen()) {
        return Err(TauError::e(
            ErrorCode::SourceChangedSincePlan,
            "The favorites or the library on the card changed since this page was opened. Nothing was written; open it again.",
        ));
    }
    let changes = work(&open, &store)?;
    open.write(&store, &changes)?;
    open.show(false)
}

/// Makes one edit. A file that belongs to an earlier library, or has plays the player noted meanwhile, is moved first.
pub fn change(card: &Path, core: &str, seen: &str, edit: &Edit) -> Result<Mine, TauError> {
    changing(card, core, Some(seen), |open, _| {
        let first = open.moved(&open.file.data)?;
        let data = with(&open.file.data, first.as_ref());
        // Worked out before the first write: an edit that is refused, or changes nothing, writes nothing.
        let second = edit::apply(&data, &open.keys, open.index.build_id, edit)?;
        Ok(match second {
            Some(_) => vec![first, second],
            None => Vec::new(),
        })
    })
}

/// Puts back the favorites, play counts and playlists of a copy on this computer.
pub fn restore(card: &Path, core: &str, copy: &str) -> Result<Mine, TauError> {
    changing(card, core, None, |open, store| {
        let dir = files_dir(store, &open.file.platform, &open.file.core);
        if !names(&dir).iter().any(|n| n == copy) {
            return Err(TauError::e(
                ErrorCode::NotFound,
                "That copy is not on this computer any more.",
            ));
        }
        let data = fs::read(dir.join(copy))?;
        let same_library =
            matches!(parse_file(&data), Parsed::Valid(g) if g.build == open.index.build_id);
        let data = if same_library {
            data
        } else {
            with(&data, open.moved(&data)?.as_ref())
        };
        Ok(vec![edit::restore(
            &open.file.data,
            &data,
            open.index.build_id,
        )?])
    })
}

/// Reads a `.m3u` for a new playlist: which tracks of the library it names. Writes nothing.
pub fn read_m3u(card: &Path, core: &str, path: &Path) -> Result<Import, TauError> {
    let open = Open::read(card, core)?;
    let folder = path
        .parent()
        .and_then(|p| p.strip_prefix(&open.media_root).ok())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let (tracks, left_out) = edit::read_m3u(&fs::read(path)?, &folder, &open.index)?;
    Ok(Import {
        name: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        tracks,
        left_out,
    })
}

/// Writes a playlist as a `.m3u` file, never over an existing one. Returns how many entries such a file has no place for.
pub fn write_m3u(
    card: &Path,
    core: &str,
    seen: &str,
    list: usize,
    to: &Path,
) -> Result<usize, TauError> {
    use std::io::Write;
    let open = Open::read(card, core)?;
    if seen != open.seen() {
        return Err(TauError::e(
            ErrorCode::SourceChangedSincePlan,
            "The favorites or the library on the card changed since this page was opened. Open it again.",
        ));
    }
    let playlists = edit::contents(&open.file.data, open.keys.len())?
        .playlists
        .lists;
    let list = playlists
        .get(list)
        .ok_or_else(|| cannot("That playlist is not in the file any more."))?;
    let (text, left_out) = edit::to_m3u(&open.index, &open.keys, list)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => TauError::e(
                ErrorCode::NameCollision,
                "There is already a file with that name. Choose another name.",
            ),
            _ => e.into(),
        })?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(left_out)
}

#[cfg(test)]
mod tests;

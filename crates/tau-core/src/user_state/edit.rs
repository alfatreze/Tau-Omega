//! Editing the player's favorites and playlists on a computer: one edit, on the bytes of the file.
//!
//! Written from Tau Alpha's `USER_STATE_FILE_SPEC.md` (sections 10 and 12) and checked byte for byte against their thirteen example
//! edits in `testdata/user_state/edits`. Whether a file may be edited at all, the copies and the write are in [`super::card`]. Play
//! counts are never edited.

use super::{
    FAVS, FAVS_LEN, Generation, PLST, Parsed, SOVF, SOVF_LEN, STAT, STAT_LEN, Section, build_bank,
    key_bytes, parse_file,
};
use crate::{ErrorCode, Index, TF_CUE, TauError, string_at, track_path, u16_at, u32_at};
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

pub const MAX_LISTS: usize = 32;
pub const MAX_LIST_TRACKS: usize = 300;
pub const MAX_NAME: usize = 31;
/// What a reader accepts, and what an edit may make (the rest is for themes made on the Pocket).
const PLST_READ: usize = 10_156;
const PLST_WRITE: usize = 9_420;
const PLST_VERSION: u8 = 1;
const PLST_HEAD: usize = 4;
const LIST_HEAD: usize = 4;
const KEY: usize = 6;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Playlist {
    pub name: String,
    /// Track keys; one that no track of the library has is a missing track.
    pub keys: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlists {
    pub lists: Vec<Playlist>,
    /// The number of the next "Playlist N".
    pub next_number: u16,
}

impl Default for Playlists {
    fn default() -> Self {
        Self {
            lists: Vec::new(),
            next_number: 1,
        }
    }
}

/// One change. Tracks are numbers in the library on the card, entries of a playlist are addressed by their position.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "op", rename_all = "snake_case"))]
pub enum Edit {
    Favorite {
        tracks: Vec<u16>,
        on: bool,
    },
    /// A new playlist at the end; no name = "Playlist N".
    Create {
        name: Option<String>,
        tracks: Vec<u16>,
    },
    Rename {
        list: usize,
        name: String,
    },
    Duplicate {
        list: usize,
        name: String,
    },
    Delete {
        list: usize,
    },
    MoveList {
        list: usize,
        to: usize,
    },
    Add {
        list: usize,
        tracks: Vec<u16>,
    },
    Remove {
        list: usize,
        at: Vec<usize>,
    },
    Move {
        list: usize,
        at: usize,
        to: usize,
    },
}

/// The generation to write and the half of the file it goes in; `None` = the edit changes nothing.
pub type Change = Option<(usize, Vec<u8>)>;

fn refused(message: impl Into<String>) -> TauError {
    TauError::e(ErrorCode::InvalidPathReference, message)
}

pub(super) fn unpack(section: &[u8]) -> Result<Playlists, TauError> {
    if section.is_empty() {
        return Ok(Playlists::default());
    }
    if section[0] > PLST_VERSION {
        return Err(refused(
            "The playlists were written by a newer TAU. Update Tau Omega to change them.",
        ));
    }
    let damaged = || refused("The playlists in the file cannot be read, so they were left alone.");
    if section.len() < PLST_HEAD
        || section.len() > PLST_READ
        || section[0] != PLST_VERSION
        || usize::from(section[1]) > MAX_LISTS
    {
        return Err(damaged());
    }
    let mut lists = Vec::new();
    let mut at = PLST_HEAD;
    for _ in 0..section[1] {
        let head = section.get(at..at + LIST_HEAD).ok_or_else(damaged)?;
        let (chars, tracks) = (usize::from(head[0]), usize::from(u16_at(head, 2)));
        if !(1..=MAX_NAME).contains(&chars) || head[1] != 0 || tracks > MAX_LIST_TRACKS {
            return Err(damaged());
        }
        at += LIST_HEAD;
        let name = section.get(at..at + chars).ok_or_else(damaged)?;
        at += chars;
        let keys = section.get(at..at + KEY * tracks).ok_or_else(damaged)?;
        at += KEY * tracks;
        lists.push(Playlist {
            name: name.iter().map(|b| char::from(*b)).collect(),
            keys: keys
                .as_chunks::<KEY>()
                .0
                .iter()
                .map(|k| u64::from_le_bytes([k[0], k[1], k[2], k[3], k[4], k[5], 0, 0]))
                .collect(),
        });
    }
    if at != section.len() {
        return Err(damaged());
    }
    Ok(Playlists {
        lists,
        next_number: u16_at(section, 2),
    })
}

fn pack(p: &Playlists) -> Vec<u8> {
    let mut out = vec![PLST_VERSION, p.lists.len() as u8];
    out.extend_from_slice(&p.next_number.to_le_bytes());
    for list in &p.lists {
        // Names are checked before they get here: every character is one byte of Latin-1.
        let name: Vec<u8> = list.name.chars().map(|c| c as u32 as u8).collect();
        out.extend_from_slice(&[name.len() as u8, 0]);
        out.extend_from_slice(&(list.keys.len() as u16).to_le_bytes());
        out.extend_from_slice(&name);
        list.keys.iter().for_each(|k| out.extend(key_bytes(*k)));
    }
    out
}

/// How many more tracks fit in the section, whatever the playlist.
fn room(section: &[u8]) -> usize {
    PLST_WRITE.saturating_sub(section.len().max(PLST_HEAD)) / KEY
}

/// A name as it will be stored, or why the Pocket cannot show it.
pub fn checked_name(name: &str) -> Result<String, TauError> {
    let name: String = name.nfc().collect();
    let chars = name.chars().count();
    if chars == 0 || name.trim().is_empty() {
        return Err(refused("Give the playlist a name."));
    }
    if chars > MAX_NAME {
        return Err(refused(format!(
            "The name has {chars} characters; the Pocket shows at most {MAX_NAME}."
        )));
    }
    if let Some(c) = name.chars().find(|c| *c as u32 > 0xFF || c.is_control()) {
        return Err(refused(if c.is_control() {
            "The name has a character that cannot be shown.".to_string()
        } else {
            format!("The Pocket cannot show “{c}” in a name. Use Western European letters.")
        }));
    }
    Ok(name)
}

/// The parts of the file an edit works on. A file of zeros has none of them yet.
struct Parts {
    bank: usize,
    seq: u32,
    favs: Vec<u8>,
    stat: Vec<u8>,
    sovf: Vec<u8>,
    plst: Vec<u8>,
    others: Vec<Section>,
}

impl Parts {
    fn of(data: &[u8]) -> Result<Self, TauError> {
        let g = match parse_file(data) {
            Parsed::Valid(g) => g,
            // The first generation goes in the first half.
            Parsed::Empty => Generation {
                bank: 1,
                seq: 0,
                build: 0,
                sections: Vec::new(),
            },
            Parsed::Newer => {
                return Err(refused(
                    "The file was written by a newer TAU. Update Tau Omega to change it.",
                ));
            }
            Parsed::WrongSize => {
                return Err(refused(
                    "The file does not have the size the Pocket expects, so it was left as it is.",
                ));
            }
        };
        let take = |id, len| {
            let found = g.sections.iter().find(|(s, _)| *s == id);
            found.map_or_else(|| vec![0; len], |(_, p)| p.clone())
        };
        Ok(Self {
            bank: g.bank,
            seq: g.seq,
            favs: take(FAVS, FAVS_LEN),
            stat: take(STAT, STAT_LEN),
            sovf: take(SOVF, SOVF_LEN),
            plst: take(PLST, 0),
            others: g
                .sections
                .iter()
                .filter(|(id, _)| ![FAVS, STAT, SOVF, PLST].contains(id))
                .cloned()
                .collect(),
        })
    }

    fn next_generation(self, build: u32) -> Result<(usize, Vec<u8>), TauError> {
        let mut sections = vec![
            (FAVS, self.favs),
            (STAT, self.stat),
            (SOVF, self.sovf),
            (PLST, self.plst),
        ];
        sections.extend(self.others);
        build_bank(self.seq.wrapping_add(1), build, &sections)
            .map(|generation| (1 - self.bank, generation))
            .ok_or_else(|| refused("There is no room left in the file, so nothing was changed."))
    }
}

fn is_favorite(favs: &[u8], id: usize) -> bool {
    favs[id / 8] >> (id % 8) & 1 == 1
}

fn list_at(p: &mut Playlists, list: usize) -> Result<&mut Playlist, TauError> {
    p.lists
        .get_mut(list)
        .ok_or_else(|| refused("That playlist is not in the file any more."))
}

fn move_item<T>(items: &mut Vec<T>, at: usize, to: usize) -> Result<(), TauError> {
    if at >= items.len() || to >= items.len() {
        return Err(refused("That place is not in the list any more."));
    }
    let item = items.remove(at);
    items.insert(to, item);
    Ok(())
}

/// Applies one edit to a file that belongs to the library with these keys and this build id (or holds nothing yet).
pub fn apply(data: &[u8], keys: &[u64], build: u32, edit: &Edit) -> Result<Change, TauError> {
    let mut parts = Parts::of(data)?;
    let key_of = |id: &u16| {
        keys.get(usize::from(*id))
            .copied()
            .ok_or_else(|| refused("A track is not in the library on the card."))
    };
    if let Edit::Favorite { tracks, on } = edit {
        let mut changed = false;
        for id in tracks {
            key_of(id)?;
            let id = usize::from(*id);
            if id >= super::MAX_TRACKS {
                return Err(refused("A track is not in the library on the card."));
            }
            if is_favorite(&parts.favs, id) != *on {
                parts.favs[id / 8] ^= 1 << (id % 8);
                changed = true;
            }
        }
        return changed.then(|| parts.next_generation(build)).transpose();
    }

    let mut p = unpack(&parts.plst)?;
    let before = p.clone();
    let free = room(&parts.plst);
    let keys_of = |tracks: &[u16]| tracks.iter().map(key_of).collect::<Result<Vec<u64>, _>>();
    let add = |p: &mut Playlists, name: String, keys: Vec<u64>| {
        if p.lists.len() >= MAX_LISTS {
            return Err(refused(format!(
                "The Pocket keeps at most {MAX_LISTS} playlists. Delete one first."
            )));
        }
        p.lists.push(Playlist { name, keys });
        p.next_number = p.next_number.saturating_add(1);
        Ok(())
    };
    match edit {
        Edit::Favorite { .. } => {}
        Edit::Create { name, tracks } => {
            let name = match name {
                Some(name) => checked_name(name)?,
                None => format!("Playlist {}", p.next_number),
            };
            add(&mut p, name, keys_of(tracks)?)?;
        }
        Edit::Duplicate { list, name } => {
            let keys = list_at(&mut p, *list)?.keys.clone();
            add(&mut p, checked_name(name)?, keys)?;
        }
        Edit::Rename { list, name } => list_at(&mut p, *list)?.name = checked_name(name)?,
        Edit::Delete { list } => {
            list_at(&mut p, *list)?;
            p.lists.remove(*list);
        }
        Edit::MoveList { list, to } => move_item(&mut p.lists, *list, *to)?,
        Edit::Add { list, tracks } => {
            let more = keys_of(tracks)?;
            list_at(&mut p, *list)?.keys.extend(more);
        }
        Edit::Remove { list, at } => {
            let keys = &mut list_at(&mut p, *list)?.keys;
            if at.iter().any(|i| *i >= keys.len()) {
                return Err(refused("That place is not in the list any more."));
            }
            let mut i = 0;
            keys.retain(|_| {
                i += 1;
                !at.contains(&(i - 1))
            });
        }
        Edit::Move { list, at, to } => move_item(&mut list_at(&mut p, *list)?.keys, *at, *to)?,
    }
    if p == before {
        return Ok(None);
    }
    if let Some(list) = p.lists.iter().find(|l| l.keys.len() > MAX_LIST_TRACKS) {
        let had = match edit {
            Edit::Add { list, .. } => before.lists.get(*list).map_or(0, |l| l.keys.len()),
            _ => 0,
        };
        let fit = (MAX_LIST_TRACKS - had.min(MAX_LIST_TRACKS)).min(free);
        return Err(refused(format!(
            "A playlist holds at most {MAX_LIST_TRACKS} tracks, and “{}” would have {}. {fit} more fit. Nothing was added.",
            list.name,
            list.keys.len()
        )));
    }
    let packed = pack(&p);
    if packed.len() > PLST_WRITE && packed.len() > parts.plst.len() {
        return Err(refused(format!(
            "The playlists on this core have no room for that: {free} more tracks fit in all of them together. Nothing was changed."
        )));
    }
    parts.plst = packed;
    parts.next_generation(build).map(Some)
}

/// Puts the favorites, play counts and playlists of a backup in the file, as a new generation. `backup` belongs to the library on the
/// card already; every other section stays as the file has it.
pub fn restore(data: &[u8], backup: &[u8], build: u32) -> Result<Change, TauError> {
    let (mut now, old) = (Parts::of(data)?, Parts::of(backup)?);
    if (&now.favs, &now.stat, &now.sovf, &now.plst) == (&old.favs, &old.stat, &old.sovf, &old.plst)
    {
        return Ok(None);
    }
    (now.favs, now.stat, now.sovf, now.plst) = (old.favs, old.stat, old.sovf, old.plst);
    now.next_generation(build).map(Some)
}

/// What the file holds, by track number of the library it belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contents {
    pub favorites: Vec<u16>,
    /// Track and how often it was played, for every track that was.
    pub plays: Vec<(u16, u8)>,
    pub listened_seconds: u32,
    pub playlists: Playlists,
    /// Why the playlists cannot be shown or changed.
    pub playlists_problem: Option<String>,
    /// How many more tracks fit in all playlists together.
    pub room: usize,
}

pub fn contents(data: &[u8], tracks: usize) -> Result<Contents, TauError> {
    let parts = Parts::of(data)?;
    let ids = || (0..tracks.min(super::MAX_TRACKS)).map(|id| (id, id as u16));
    let (playlists, problem) = match unpack(&parts.plst) {
        Ok(p) => (p, None),
        Err(e) => (Playlists::default(), Some(e.message)),
    };
    Ok(Contents {
        favorites: ids()
            .filter(|(id, _)| is_favorite(&parts.favs, *id))
            .map(|(_, n)| n)
            .collect(),
        plays: ids()
            .map(|(id, n)| (n, parts.stat[4 + 3 * id]))
            .filter(|(_, plays)| *plays > 0)
            .collect(),
        listened_seconds: u32_at(&parts.stat, 0),
        playlists,
        playlists_problem: problem,
        room: room(&parts.plst),
    })
}

/// Paths under the media folder, one for each track number.
fn paths(ix: &Index) -> Result<Vec<String>, TauError> {
    let root = string_at(ix, ix.root)?;
    (0..ix.counts.tracks)
        .map(|id| {
            let path = track_path(ix, id)?;
            let under = path.strip_prefix(root.as_str()).unwrap_or(&path);
            Ok(under.nfc().collect())
        })
        .collect()
}

/// The tracks a `.m3u` names, in its order, and how many of its lines are not in the library. Read as the library builder reads one;
/// `folder` is the folder of the file under the media folder, empty for a file from elsewhere.
pub fn read_m3u(bytes: &[u8], folder: &str, ix: &Index) -> Result<(Vec<u16>, usize), TauError> {
    let mut by_path: HashMap<String, Vec<u16>> = HashMap::new();
    for (id, path) in paths(ix)?.into_iter().enumerate() {
        by_path.entry(path).or_default().push(id as u16);
    }
    let (mut tracks, mut left_out) = (Vec::new(), 0);
    for path in crate::scan::m3u_paths(bytes, folder) {
        match by_path.get(&path) {
            Some(ids) => tracks.extend(ids),
            None => left_out += 1,
        }
    }
    Ok((tracks, left_out))
}

/// A playlist as a `.m3u`, and how many of its entries a plain file has no place for: missing tracks and tracks of a cue sheet.
pub fn to_m3u(ix: &Index, keys: &[u64], list: &Playlist) -> Result<(String, usize), TauError> {
    let place = first_with_key(keys);
    let paths = paths(ix)?;
    let (mut text, mut left_out) = (String::from("#EXTM3U\n"), 0);
    for key in &list.keys {
        match place.get(key) {
            Some(id) if ix.track_flags(*id) & TF_CUE == 0 => {
                text.push_str(&format!("/{}\n", paths[usize::from(*id)]));
            }
            _ => left_out += 1,
        }
    }
    Ok((text, left_out))
}

/// Track key to track number (the first, when two tracks have one key).
pub fn first_with_key(keys: &[u64]) -> HashMap<u64, u16> {
    let mut out = HashMap::with_capacity(keys.len());
    for (id, key) in keys.iter().enumerate() {
        out.entry(*key).or_insert(id as u16);
    }
    out
}

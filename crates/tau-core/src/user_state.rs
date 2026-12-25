//! The player's own data, `Saves/<platform>/<core>/tau-user.bin` (TAU 0.9): favorites, play counts, last-played days.
//!
//! The file stores them **by track number**, bound to one build of the library index. When Omega writes another index they must be
//! moved to it, or the player sets them aside. This module is the file format and the move itself, on bytes only; [`card`] does it
//! on a card, with the copies on this computer.
//!
//! Written from Tau Alpha's `USER_STATE_FILE_SPEC.md` (sections 6, 9, 11) and `TRACK_KEY.md` (format 1), and checked byte for byte
//! against their example files in `testdata/user_state`. What Omega does not know in the file is copied unchanged.

pub mod card;
pub mod edit;

use crate::{ErrorCode, Index, TF_CUE, TauError, u16_at, u32_at};
use crc32fast::Hasher;
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

/// The Pocket refuses the file at any other size.
pub const FILE_SIZE: usize = 2 * BANK;
/// One generation. The file holds two: the newest valid one counts, the other is written next.
pub const BANK: usize = 65_536;
pub const FILE_NAME: &str = "tau-user.bin";
const MAGIC: [u8; 4] = *b"TUSR";
const VERSION: u16 = 1;
const HEADER: usize = 32;
const SECTION_HEADER: usize = 12;
const MAX_SECTIONS: usize = 16;
const MAX_TRACKS: usize = 16_384;

const FAVS: [u8; 4] = *b"FAVS";
const STAT: [u8; 4] = *b"STAT";
const SOVF: [u8; 4] = *b"SOVF";
const PLST: [u8; 4] = *b"PLST";
const FAVS_LEN: usize = MAX_TRACKS / 8;
const STAT_LEN: usize = 4 + 3 * MAX_TRACKS;
const SOVF_LEN: usize = 4096;
/// An overflow record: track key (6 bytes), plays, flags, last day (2 bytes).
const RECORD: usize = 10;
const USED: u8 = 0x80;
const FAVORITE: u8 = 0x01;
const NOT_FAVORITE: u8 = 0x02;
/// Records a move may leave in the overflow table; the rest stay free for the player.
const KEEP_ASIDE: usize = 300;

type Section = ([u8; 4], Vec<u8>);

/// The newest complete generation of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generation {
    bank: usize,
    seq: u32,
    /// The library index the track numbers belong to; 0 = not bound to one yet.
    pub build: u32,
    sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Valid(Generation),
    /// Nothing the player has saved (a new file, or no complete generation).
    Empty,
    /// Written by a newer TAU: neither read nor written.
    Newer,
    WrongSize,
}

enum Bank {
    Valid(Generation),
    Newer,
    Bad,
}

fn fixed_len(id: [u8; 4]) -> Option<usize> {
    match id {
        FAVS => Some(FAVS_LEN),
        STAT => Some(STAT_LEN),
        SOVF => Some(SOVF_LEN),
        _ => None,
    }
}

fn section_crc(id: [u8; 4], payload: &[u8]) -> u32 {
    let mut h = Hasher::new();
    h.update(&id);
    h.update(&(payload.len() as u32).to_le_bytes());
    h.update(payload);
    h.finalize()
}

fn read_bank(g: &[u8], bank: usize) -> Bank {
    if g[..4] != MAGIC {
        return Bank::Bad;
    }
    let version = u16_at(g, 4);
    if version > VERSION {
        return Bank::Newer;
    }
    let (count, used) = (usize::from(u16_at(g, 6)), u32_at(g, 16) as usize);
    if version != VERSION
        || count > MAX_SECTIONS
        || used > BANK - HEADER
        || u32_at(g, 20) != 0
        || u32_at(g, 24) != 0
    {
        return Bank::Bad;
    }
    let body = &g[HEADER..HEADER + used];
    let mut header_crc = Hasher::new();
    header_crc.update(&g[..28]);
    let mut sections: Vec<Section> = Vec::with_capacity(count);
    let mut at = 0;
    for _ in 0..count {
        if at + SECTION_HEADER > used {
            return Bank::Bad;
        }
        let id = [body[at], body[at + 1], body[at + 2], body[at + 3]];
        let (len, crc) = (u32_at(body, at + 4) as usize, u32_at(body, at + 8));
        let start = at + SECTION_HEADER;
        if len > used - start
            || fixed_len(id).is_some_and(|want| want != len)
            || sections.iter().any(|(s, _)| *s == id)
        {
            return Bank::Bad;
        }
        let payload = &body[start..start + len];
        if section_crc(id, payload) != crc {
            return Bank::Bad;
        }
        header_crc.update(&crc.to_le_bytes());
        sections.push((id, payload.to_vec()));
        at = start + len.next_multiple_of(4);
    }
    if at != used || header_crc.finalize() != u32_at(g, 28) {
        return Bank::Bad;
    }
    Bank::Valid(Generation {
        bank,
        seq: u32_at(g, 8),
        build: u32_at(g, 12),
        sections,
    })
}

pub fn parse_file(data: &[u8]) -> Parsed {
    if data.len() != FILE_SIZE {
        return Parsed::WrongSize;
    }
    match (read_bank(&data[..BANK], 0), read_bank(&data[BANK..], 1)) {
        (Bank::Newer, _) | (_, Bank::Newer) => Parsed::Newer,
        (Bank::Valid(a), Bank::Valid(b)) => {
            // Newer by signed difference, so the counter may wrap.
            let b_is_newer = b.seq.wrapping_sub(a.seq).cast_signed() > 0;
            Parsed::Valid(if b_is_newer { b } else { a })
        }
        (Bank::Valid(g), Bank::Bad) | (Bank::Bad, Bank::Valid(g)) => Parsed::Valid(g),
        (Bank::Bad, Bank::Bad) => Parsed::Empty,
    }
}

/// Whether a file holds anything at all: a generation, readable by this version or not.
fn holds_something(data: &[u8]) -> bool {
    [0, BANK]
        .iter()
        .any(|&at| data.get(at..at + 4) == Some(&MAGIC[..]))
}

fn build_bank(seq: u32, build: u32, sections: &[Section]) -> Option<Vec<u8>> {
    if sections.len() > MAX_SECTIONS {
        return None;
    }
    let mut body = Vec::with_capacity(BANK);
    let mut crcs = Vec::with_capacity(4 * sections.len());
    for (id, payload) in sections {
        let crc = section_crc(*id, payload).to_le_bytes();
        body.extend_from_slice(id);
        body.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        body.extend_from_slice(&crc);
        body.extend_from_slice(payload);
        body.resize(body.len().next_multiple_of(4), 0);
        crcs.extend_from_slice(&crc);
    }
    if HEADER + body.len() > BANK {
        return None;
    }
    let mut out = Vec::with_capacity(BANK);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(sections.len() as u16).to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&build.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0; 8]);
    let mut h = Hasher::new();
    h.update(&out);
    h.update(&crcs);
    out.extend_from_slice(&h.finalize().to_le_bytes());
    out.extend_from_slice(&body);
    out.resize(BANK, 0);
    Some(out)
}

/// The key of a track, from its path under the library's root as the card stores it (code page 437 bytes) and, for a track of a cue
/// sheet, its first sample. It does not change when the index is rebuilt.
pub fn track_key(path: &[u8], cue_start: Option<u32>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: u8| h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    path.iter().for_each(|b| eat(b.to_ascii_lowercase()));
    if let Some(start) = cue_start {
        eat(0);
        start.to_le_bytes().into_iter().for_each(eat);
    }
    ((h ^ (h >> 48)) & 0xffff_ffff_ffff).max(1)
}

/// Whether a core (its folder in `Cores`) keeps this file: TAU 0.9 and later. The core's own list of files says so, which also holds
/// for a test build, whose version number does not.
pub fn core_uses_it(core_dir: &Path) -> bool {
    std::fs::read(core_dir.join("data.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|d| d["data"]["data_slots"].as_array().cloned())
        .is_some_and(|slots| slots.iter().any(|s| s["filename"] == FILE_NAME))
}

/// The bytes of a name in the index, as the card stores them.
fn pool_bytes(ix: &Index, offset: u32) -> Result<&[u8], TauError> {
    let (start, len) = ix.sections["strings"];
    let pool = &ix.data[start..start + len];
    let text = pool
        .get(offset as usize..)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| TauError::e(ErrorCode::IndexRecordRange, "string offset"))?;
    Ok(&text[..text.iter().position(|b| *b == 0).unwrap_or(text.len())])
}

/// The key of every track of an index, by track number.
pub fn index_keys(ix: &Index) -> Result<Vec<u64>, TauError> {
    let (tracks, albums) = (ix.sections["tracks"].0, ix.sections["albums"].0);
    (0..ix.counts.tracks)
        .map(|id| {
            let at = tracks + usize::from(id) * 16;
            let album = u16_at(&ix.data, at + 12);
            if album >= ix.counts.albums {
                return Err(TauError::e(ErrorCode::IndexRecordRange, "track album"));
            }
            let dir = pool_bytes(ix, u32_at(&ix.data, albums + usize::from(album) * 20 + 4))?;
            let file = pool_bytes(ix, u32_at(&ix.data, at + 4))?;
            let mut path = dir.to_vec();
            if !dir.is_empty() {
                path.push(b'/');
            }
            path.extend_from_slice(file);
            let cue = (ix.track_flags(id) & TF_CUE != 0)
                .then(|| ix.track_mark(id).map(|(start, _)| start))
                .flatten();
            Ok(track_key(&path, cue))
        })
        .collect()
}

/// Why a file was left exactly as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Refusal {
    WrongSize,
    /// Written by a newer TAU.
    Newer,
    /// The index it belongs to is not known.
    UnknownLibrary,
    /// The old index cannot say which track a value belongs to.
    Unclear,
    /// The result does not fit in the file.
    NoRoom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moved {
    /// Tracks whose favorite or plays went to their new number.
    pub tracks: usize,
    /// Overflow records that found their track.
    pub folded: usize,
    /// Values of tracks that are not in the library, kept in the file for when they come back.
    pub aside: usize,
    /// Values that did not fit there.
    pub dropped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rebase {
    /// The file already belongs to this index, or holds nothing.
    Nothing,
    Refused(Refusal),
    /// The generation to write, and the half of the file it goes in.
    Write {
        bank: usize,
        generation: Vec<u8>,
        moved: Moved,
    },
}

#[derive(Debug, Clone, Copy, Default)]
struct Values {
    favorite: bool,
    plays: u8,
    day: u16,
}

/// The two tables by track number.
struct Tables {
    favs: Vec<u8>,
    stat: Vec<u8>,
}

impl Tables {
    fn get(&self, id: usize) -> Values {
        let at = 4 + 3 * id;
        Values {
            favorite: self.favs[id / 8] >> (id % 8) & 1 == 1,
            plays: self.stat[at],
            day: u16_at(&self.stat, at + 1),
        }
    }

    fn set(&mut self, id: usize, v: Values) {
        let (at, bit) = (4 + 3 * id, 1 << (id % 8));
        if v.favorite {
            self.favs[id / 8] |= bit;
        } else {
            self.favs[id / 8] &= !bit;
        }
        self.stat[at] = v.plays;
        self.stat[at + 1..at + 3].copy_from_slice(&v.day.to_le_bytes());
    }
}

fn key_bytes(key: u64) -> [u8; 6] {
    let b = key.to_le_bytes();
    [b[0], b[1], b[2], b[3], b[4], b[5]]
}

/// Moves a file to the index with `new_keys` and `new_build`. `old_keys` are those of the index the file belongs to now (its build
/// id), `None` when that index is not known. Reads and returns bytes only.
pub fn rebase(data: &[u8], old_keys: Option<&[u64]>, new_keys: &[u64], new_build: u32) -> Rebase {
    let old = match parse_file(data) {
        Parsed::WrongSize => return Rebase::Refused(Refusal::WrongSize),
        Parsed::Newer => return Rebase::Refused(Refusal::Newer),
        Parsed::Empty => return Rebase::Nothing,
        Parsed::Valid(g) if g.build == 0 => return Rebase::Nothing,
        Parsed::Valid(g) => g,
    };
    let section = |id: [u8; 4]| old.sections.iter().find(|(s, _)| *s == id).map(|(_, p)| p);
    let table = |id, len| section(id).cloned().unwrap_or_else(|| vec![0; len]);
    let mut tables = Tables {
        favs: table(FAVS, FAVS_LEN),
        stat: table(STAT, STAT_LEN),
    };
    let overflow = table(SOVF, SOVF_LEN);

    // Key to new number; a key that two tracks have names neither.
    let mut place: HashMap<u64, Option<usize>> = HashMap::with_capacity(new_keys.len());
    for (id, key) in new_keys.iter().enumerate() {
        place
            .entry(*key)
            .and_modify(|p| *p = None)
            .or_insert((id < MAX_TRACKS).then_some(id));
    }
    let find = |key: u64| place.get(&key).copied().flatten();

    let records: Vec<(u64, u8, u8, u16)> = overflow
        .as_chunks::<RECORD>()
        .0
        .iter()
        .filter(|r| r[7] & USED != 0)
        .map(|r| {
            let key = u64::from_le_bytes([r[0], r[1], r[2], r[3], r[4], r[5], 0, 0]);
            (key, r[6], r[7], u16_at(r, 8))
        })
        .collect();
    let mut moved = Moved {
        folded: records.iter().filter(|r| find(r.0).is_some()).count(),
        ..Moved::default()
    };
    let mut aside: BTreeMap<u64, Values> = BTreeMap::new();
    if old.build == new_build {
        if moved.folded == 0 {
            return Rebase::Nothing;
        }
    } else {
        let Some(old_keys) = old_keys else {
            return Rebase::Refused(Refusal::UnknownLibrary);
        };
        let mut times: HashMap<u64, usize> = HashMap::with_capacity(old_keys.len());
        for key in old_keys {
            *times.entry(*key).or_default() += 1;
        }
        let mut fresh = Tables {
            favs: vec![0; FAVS_LEN],
            stat: vec![0; STAT_LEN],
        };
        // The listening time is for the whole library.
        fresh.stat[..4].copy_from_slice(&tables.stat[..4]);
        for id in 0..MAX_TRACKS {
            let v = tables.get(id);
            if !v.favorite && v.plays == 0 {
                continue;
            }
            let Some(key) = old_keys.get(id).filter(|k| times[k] == 1) else {
                return Rebase::Refused(Refusal::Unclear);
            };
            if let Some(to) = find(*key) {
                fresh.set(to, v);
                moved.tracks += 1;
            } else {
                aside.insert(*key, v);
            }
        }
        tables = fresh;
    }
    // The overflow records are newer than the tables: a favorite mark wins, plays add up.
    for (key, plays, flags, day) in records {
        let to = find(key);
        let mut v = match to {
            Some(id) => tables.get(id),
            None => aside.get(&key).copied().unwrap_or_default(),
        };
        if flags & (FAVORITE | NOT_FAVORITE) != 0 {
            v.favorite = flags & FAVORITE != 0;
        }
        v.plays = v.plays.saturating_add(plays);
        if day != 0 {
            v.day = day;
        }
        match to {
            Some(id) => tables.set(id, v),
            None => {
                aside.insert(key, v);
            }
        }
    }
    let mut kept: Vec<(u64, Values)> = aside
        .into_iter()
        .filter(|(_, v)| v.favorite || v.plays > 0)
        .collect();
    // Stable, so equal ones stay in key order.
    kept.sort_by_key(|(_, v)| (!v.favorite, std::cmp::Reverse(v.plays)));
    moved.dropped = kept.len().saturating_sub(KEEP_ASIDE);
    kept.truncate(KEEP_ASIDE);
    moved.aside = kept.len();
    let mut overflow = Vec::with_capacity(SOVF_LEN);
    for (key, v) in kept {
        overflow.extend_from_slice(&key_bytes(key));
        overflow.push(v.plays);
        overflow.push(USED | if v.favorite { FAVORITE } else { 0 });
        overflow.extend_from_slice(&v.day.to_le_bytes());
    }
    overflow.resize(SOVF_LEN, 0);

    let mut sections: Vec<Section> = vec![
        (FAVS, tables.favs),
        (STAT, tables.stat),
        (SOVF, overflow),
        (PLST, section(PLST).cloned().unwrap_or_default()),
    ];
    let known = [FAVS, STAT, SOVF, PLST];
    sections.extend(
        old.sections
            .iter()
            .filter(|(id, _)| !known.contains(id))
            .cloned(),
    );
    match build_bank(old.seq.wrapping_add(1), new_build, &sections) {
        Some(generation) => Rebase::Write {
            bank: 1 - old.bank,
            generation,
            moved,
        },
        None => Rebase::Refused(Refusal::NoRoom),
    }
}

#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod tests;

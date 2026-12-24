//! What reading a library file said, kept for as long as the file stays the same (D-045).
//!
//! Only what was *read* is kept: the header, the names inside a ZIP, fingerprints. What system a file belongs to is
//! decided afresh every time (D-040). Nothing here may decide that a file can be replaced or removed.

use crate::{gamedb::Fingerprint, identity::ContentIdentity, rom_header::RomHeaderInfo};
use std::collections::BTreeMap;

/// Raise this when headers or ZIP listings are read differently, so every file is read again once.
pub const READER: u32 = 1;

/// A file changed this recently could change again without its date showing it.
const SETTLED_AFTER_SECS: i64 = 5;

/// What the start of a file and, for a ZIP, its list of contents said.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Reading {
    /// The system the header was read as, which changes what it says.
    pub hint: Option<String>,
    pub header: Option<RomHeaderInfo>,
    pub inside: Option<Vec<String>>,
}

/// Whether the game's own checksum fits it, read as a game of `system`; `None` for a game that has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ChecksumRead {
    pub system: Option<String>,
    pub good: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct FileFacts {
    pub bytes: u64,
    /// Seconds; 0 when the disk does not say, which proves nothing.
    pub modified: i64,
    pub reading: Option<Reading>,
    /// The header read further into the file, by "Fill in details".
    pub deep: Option<Reading>,
    pub identity: Option<ContentIdentity>,
    /// What a game database may know the file by.
    pub prints: Option<Vec<Fingerprint>>,
    pub checksum: Option<ChecksumRead>,
}

impl FileFacts {
    /// Whether these facts are about the file as it is now.
    pub fn holds(&self, bytes: u64, modified: i64) -> bool {
        modified != 0 && self.bytes == bytes && self.modified == modified
    }

    /// Whether the file's date can be trusted to show a later change.
    pub fn settled(&self, now: i64) -> bool {
        self.modified != 0 && self.modified <= now - SETTLED_AFTER_SECS
    }
}

/// A file that is somewhere else than at the last scan.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct MovedFile {
    pub from: String,
    pub to: String,
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Matches files that are gone with files that are new. The same contents are the same file. Where the old contents
/// were never taken, only the same name, size and date will do. Anything two files could claim is left alone, unless
/// their names settle it.
pub fn moved(
    gone: &BTreeMap<&str, &FileFacts>,
    new: &BTreeMap<&str, &FileFacts>,
) -> Vec<MovedFile> {
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    enum Key<'a> {
        Contents(u64, &'a str),
        Looks(u64, i64, &'a str),
    }
    let sha = |f: &'_ FileFacts| f.identity.as_ref().map(|id| id.raw_sha256.clone());
    let shas: BTreeMap<&str, Option<String>> = gone
        .iter()
        .chain(new)
        .map(|(path, f)| (*path, sha(f)))
        .collect();
    let mut claims: BTreeMap<Key<'_>, (Vec<&str>, Vec<&str>)> = BTreeMap::new();
    for (path, facts) in gone {
        let key = match &shas[path] {
            Some(sha) => Key::Contents(facts.bytes, sha),
            None => Key::Looks(facts.bytes, facts.modified, name_of(path)),
        };
        claims.entry(key).or_default().0.push(path);
    }
    for (path, facts) in new {
        // A new file may answer to either.
        let looks = Key::Looks(facts.bytes, facts.modified, name_of(path));
        let contents = shas[path].as_ref().map(|s| Key::Contents(facts.bytes, s));
        for key in contents.into_iter().chain([looks]) {
            if let Some((_, to)) = claims.get_mut(&key) {
                to.push(path);
            }
        }
    }
    let mut found = Vec::new();
    for (from, to) in claims.into_values() {
        if let ([from], [to]) = (from.as_slice(), to.as_slice()) {
            found.push((*from, *to));
            continue;
        }
        for old in &from {
            let named = |paths: &[&str]| -> Vec<usize> {
                (0..paths.len())
                    .filter(|i| name_of(paths[*i]) == name_of(old))
                    .collect()
            };
            if let ([_], [one]) = (named(&from).as_slice(), named(&to).as_slice()) {
                found.push((*old, to[*one]));
            }
        }
    }
    // One new file cannot be two old ones.
    let mut claimed: BTreeMap<&str, u32> = BTreeMap::new();
    for (_, to) in &found {
        *claimed.entry(to).or_default() += 1;
    }
    found.retain(|(_, to)| claimed[to] == 1);
    found.sort_unstable();
    found
        .into_iter()
        .map(|(from, to)| MovedFile {
            from: from.to_string(),
            to: to.to_string(),
        })
        .collect()
}

/// Where a folder went, when everything that left it went to one place and kept its name there. Both end in `/`.
pub fn moved_folder(folder: &str, moves: &[MovedFile]) -> Option<String> {
    let mut to = moves.iter().filter_map(|m| {
        let rest = m.from.strip_prefix(folder)?;
        Some(m.to.strip_suffix(rest).filter(|f| f.ends_with('/')))
    });
    let first = to.next()??;
    to.all(|other| other == Some(first))
        .then(|| first.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(contents: Option<&str>, modified: i64) -> FileFacts {
        FileFacts {
            bytes: 4,
            modified,
            identity: contents.map(|c| crate::identity::compute_identity(c.as_bytes(), None)),
            ..FileFacts::default()
        }
    }

    fn pairs(gone: &[(&str, FileFacts)], new: &[(&str, FileFacts)]) -> Vec<(String, String)> {
        moved(
            &gone.iter().map(|(p, f)| (*p, f)).collect(),
            &new.iter().map(|(p, f)| (*p, f)).collect(),
        )
        .into_iter()
        .map(|m| (m.from, m.to))
        .collect()
    }

    fn pair(from: &str, to: &str) -> (String, String) {
        (from.into(), to.into())
    }

    #[test]
    fn the_same_contents_under_another_name_are_the_same_file() {
        assert_eq!(
            pairs(
                &[("a/one.gb", file(Some("aaaa"), 1))],
                &[
                    ("b/other.gb", file(Some("aaaa"), 9)),
                    ("b/one.gb", file(Some("bbbb"), 1))
                ],
            ),
            [pair("a/one.gb", "b/other.gb")]
        );
    }

    #[test]
    fn without_contents_only_the_same_name_size_and_date_will_do() {
        let old = [("a/one.gb", file(None, 7))];
        let to = |path, modified| pairs(&old, &[(path, file(Some("aaaa"), modified))]);
        assert_eq!(to("b/one.gb", 7), [pair("a/one.gb", "b/one.gb")]);
        assert!(to("b/two.gb", 7).is_empty());
        assert!(to("b/one.gb", 8).is_empty());
        // Two places it could have gone to.
        let two = [("b/one.gb", file(None, 7)), ("c/one.gb", file(None, 7))];
        assert!(pairs(&old, &two).is_empty());
    }

    #[test]
    fn identical_files_are_told_apart_by_name_or_not_at_all() {
        let old = [
            ("a/one.gb", file(Some("aaaa"), 1)),
            ("a/two.gb", file(Some("aaaa"), 1)),
        ];
        let named = [
            ("b/one.gb", file(Some("aaaa"), 1)),
            ("b/two.gb", file(Some("aaaa"), 1)),
        ];
        assert_eq!(
            pairs(&old, &named),
            [pair("a/one.gb", "b/one.gb"), pair("a/two.gb", "b/two.gb")]
        );
        let renamed = [
            ("b/three.gb", file(Some("aaaa"), 1)),
            ("b/four.gb", file(Some("aaaa"), 1)),
        ];
        assert!(pairs(&old, &renamed).is_empty());
        // One left of two: it could be either.
        assert!(pairs(&old, &renamed[..1]).is_empty());
    }

    #[test]
    fn a_folder_moved_only_when_everything_in_it_went_to_one_place() {
        let go = |from: &str, to: &str| MovedFile {
            from: from.into(),
            to: to.into(),
        };
        let mut moves = vec![go("x/a.bin", "y/a.bin"), go("x/s/b.bin", "y/s/b.bin")];
        assert_eq!(moved_folder("x/", &moves).as_deref(), Some("y/"));
        assert_eq!(moved_folder("x/s/", &moves).as_deref(), Some("y/s/"));
        assert_eq!(moved_folder("z/", &moves), None);
        moves.push(go("x/c.bin", "z/c.bin"));
        assert_eq!(moved_folder("x/", &moves), None);
        assert_eq!(moved_folder("x/", &[go("x/a.bin", "a.bin")]), None);
    }

    #[test]
    fn facts_hold_only_for_the_same_size_and_date() {
        let facts = FileFacts {
            bytes: 10,
            modified: 1_000,
            ..FileFacts::default()
        };
        assert!(facts.holds(10, 1_000));
        assert!(!facts.holds(11, 1_000));
        assert!(!facts.holds(10, 1_001));
        assert!(!FileFacts::default().holds(0, 0));
        assert!(facts.settled(1_005));
        assert!(!facts.settled(1_004));
        // A date in the future says nothing about the next change.
        assert!(!facts.settled(900));
    }
}

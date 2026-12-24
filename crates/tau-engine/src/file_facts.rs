//! What reading a library file said, kept for as long as the file stays the same (D-045).
//!
//! Only what was *read* is kept: the header, the names inside a ZIP, fingerprints. What system a file belongs to is
//! decided afresh every time (D-040). Nothing here may decide that a file can be replaced or removed.

use crate::{gamedb::Fingerprint, identity::ContentIdentity, rom_header::RomHeaderInfo};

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

#[cfg(test)]
mod tests {
    use super::*;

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

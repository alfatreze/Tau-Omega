//! What a file holds, without reading it again when its size and date are what they were (D-045, D-047). For library
//! files and for files on a card. Good for deciding what there is to do; a file that is about to be replaced or removed
//! is always read again first ([`KnownFiles::on_card_now`], safety rule 14).

use crate::{ErrorCode, TauError, host_cmds::HostState, library_scan};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::ledger_host;
use tau_engine::{file_facts::FileFacts, offline_intent::sha256_file_if_exists};
use tau_host::store::{CardFile, CardRecord};
use tau_providers::modified_unix;

/// Whether there is a file, its size and its SHA-256.
pub type Seen = (bool, u64, Option<String>);

pub struct KnownFiles<'a> {
    state: &'a HostState,
    /// Library folders, the deepest first.
    folders: Vec<(String, PathBuf)>,
    library: BTreeMap<String, BTreeMap<String, FileFacts>>,
    learned: BTreeSet<(String, String)>,
    card: Option<&'a CardRecord>,
    on_card: BTreeMap<String, CardFile>,
    on_card_learned: BTreeSet<String>,
}

fn io(e: impl ToString) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn stat(path: &Path) -> Option<(u64, i64)> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    Some((meta.len(), modified_unix(&meta)))
}

impl<'a> KnownFiles<'a> {
    /// `card` is the connected card, if there is one.
    pub fn new(state: &'a HostState, card: Option<&'a CardRecord>) -> Result<Self, TauError> {
        let mut folders: Vec<(String, PathBuf)> = state
            .store
            .library_source_list()
            .map_err(io)?
            .into_iter()
            .map(|s| (s.id, PathBuf::from(s.location)))
            .filter(|(_, root)| root.is_absolute())
            .collect();
        folders.sort_by_key(|(_, root)| std::cmp::Reverse(root.components().count()));
        // Nothing is kept about a card that cannot be told apart from the next one.
        let card = card.filter(|c| Path::new(&c.path).is_dir());
        let on_card = match card.filter(|c| !ledger_host::is_passing(&c.id)) {
            Some(c) => state.store.card_files(&c.id).map_err(io)?,
            None => BTreeMap::new(),
        };
        Ok(Self {
            state,
            folders,
            library: BTreeMap::new(),
            learned: BTreeSet::new(),
            card,
            on_card,
            on_card_learned: BTreeSet::new(),
        })
    }

    fn place(&self, path: &Path) -> Option<(String, String)> {
        self.folders.iter().find_map(|(id, root)| {
            let rel = path.strip_prefix(root).ok()?;
            let parts: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect();
            (!parts.is_empty()).then(|| (id.clone(), parts.join("/")))
        })
    }

    /// A file on this computer.
    pub fn here(&mut self, path: &Path) -> Seen {
        let Some((id, rel)) = self.place(path) else {
            return sha256_file_if_exists(path);
        };
        let Some((bytes, modified)) = stat(path) else {
            return (false, 0, None);
        };
        if !self.library.contains_key(&id) {
            // Not knowing costs a reading, no more.
            let facts = self.state.store.file_facts(&id).unwrap_or_default();
            self.library.insert(id.clone(), facts);
        }
        let facts = self.library.entry(id.clone()).or_default();
        if let Some(known) = facts.get(&rel).filter(|f| f.holds(bytes, modified))
            && let Some(identity) = &known.identity
        {
            return (true, bytes, Some(identity.raw_sha256.clone()));
        }
        let Some((identity, ..)) = library_scan::fingerprint(path, None) else {
            return sha256_file_if_exists(path);
        };
        let sha = identity.raw_sha256.clone();
        if library_scan::note_only(facts, &rel, path, |f| f.identity = Some(identity)) {
            self.learned.insert((id, rel));
        }
        (true, bytes, Some(sha))
    }

    /// Forgets what a file on this computer holds, after it turned out to be something else.
    pub fn doubt(&mut self, path: &Path) {
        if let Some((id, rel)) = self.place(path)
            && let Some(facts) = self.library.get_mut(&id).and_then(|f| f.get_mut(&rel))
        {
            facts.identity = None;
            self.learned.insert((id, rel));
        }
    }

    /// A file on the connected card.
    pub fn on_card(&mut self, rel: &str) -> Seen {
        let Some(card) = self.card else {
            return (false, 0, None);
        };
        let Some((bytes, modified)) = stat(&Path::new(&card.path).join(rel)) else {
            return (false, 0, None);
        };
        match self.on_card.get(rel) {
            Some(known) if modified != 0 && known.modified == modified && known.bytes == bytes => {
                (true, bytes, Some(known.sha256.clone()))
            }
            _ => self.on_card_now(rel),
        }
    }

    /// A file on the card as it is now, whatever was known about it.
    pub fn on_card_now(&mut self, rel: &str) -> Seen {
        let Some(card) = self.card else {
            return (false, 0, None);
        };
        let path = Path::new(&card.path).join(rel);
        let modified = stat(&path).map_or(0, |(_, modified)| modified);
        let seen = sha256_file_if_exists(&path);
        if let (true, bytes, Some(sha256)) = &seen {
            let entry = self.on_card.entry(rel.to_string()).or_default();
            entry.bytes = *bytes;
            entry.modified = if modified <= unix_now() - 5 { modified } else { 0 };
            entry.sha256.clone_from(sha256);
            self.on_card_learned.insert(rel.to_string());
        }
        seen
    }

    /// What there is to remember of a file Omega just wrote to the card and read back. `None` for a card that cannot be
    /// named.
    pub fn sent(&mut self, rel: &str, sha256: &str) -> Option<CardFile> {
        let card = self.card.filter(|c| !ledger_host::is_passing(&c.id))?;
        let (bytes, _) = stat(&Path::new(&card.path).join(rel))?;
        let file = CardFile {
            bytes,
            // Too fresh to be told from a change made in the same moment, so it is read once more next time.
            modified: 0,
            sha256: sha256.to_string(),
            sent_sha256: Some(sha256.to_string()),
            sent_at: Some(unix_now()),
        };
        self.on_card.insert(rel.to_string(), file.clone());
        self.on_card_learned.remove(rel);
        Some(file)
    }

    pub fn gone(&mut self, rel: &str) {
        self.on_card.remove(rel);
        self.on_card_learned.remove(rel);
    }

    /// Keeps what was read. Forgetting it would cost a second reading, no more, so a failure is not one of the send.
    pub fn save(&mut self) {
        for (id, facts) in &self.library {
            let new = facts
                .iter()
                .filter(|(rel, _)| self.learned.contains(&(id.clone(), (*rel).clone())));
            let _ = self.state.store.file_facts_save(id, new, false);
        }
        self.learned.clear();
        if let Some(card) = self.card.filter(|c| !ledger_host::is_passing(&c.id)) {
            let new = self
                .on_card
                .iter()
                .filter(|(rel, _)| self.on_card_learned.contains(*rel));
            let _ = self.state.store.card_files_save(&card.id, new);
        }
        self.on_card_learned.clear();
    }
}

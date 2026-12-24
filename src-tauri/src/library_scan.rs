//! A scan of one library folder (D-045): look through it, judge every file afresh, and read only what is new or
//! changed. The Tauri command and its progress window are in `vault_cmds`.

use crate::{TauError, filetype_cmds, host_cmds::HostState, vault_cmds};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};
use tau_core::ErrorCode;
use tau_engine::{
    file_facts::{self, ChecksumRead, FileFacts, MovedFile},
    filetypes::Choices,
    identity::{self, ContentIdentity},
    library_source::{LibraryItemSummary, LibrarySourceConfig, VaultItemRecord},
    mod_detect::{self, ModConfidence, ModDetectOptions},
};
use tau_providers::{
    LocalVaultAdapter, LocalVaultWalkProgress, VAULT_SCAN_CANCELLED, VaultScanControl, modified_unix,
};

/// Files read at once. More than this gains nothing on one drive.
const READERS: usize = 4;
/// Files this large are read one at a time: a hard disk would only jump between them.
const LARGE: u64 = 64 << 20;
/// A folder that had at least this many games and lost more than half of them is asked about.
const NOTICEABLE: usize = 20;

#[derive(Debug, Clone, Copy, Default)]
pub struct ScanOptions {
    /// Take the fingerprints that are missing.
    pub fingerprints: bool,
    /// Read every file again, also those that look unchanged.
    pub fresh: bool,
    /// The user has said that a list much shorter than the last one is right.
    pub accept_fewer: bool,
}

/// How far a scan is.
pub enum Stage<'a> {
    Looking(&'a LocalVaultWalkProgress),
    Fingerprints {
        found: &'a Found,
        /// Files and bytes this scan has to read, not all it found.
        files: (u64, u64),
        bytes: (u64, u64),
        current: &'a str,
    },
    Saving(&'a Found),
}

/// What looking through the folder counted.
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub walk: LocalVaultWalkProgress,
    pub items: u64,
    pub bytes: u64,
}

/// What a scan leaves the library with.
#[derive(Debug, serde::Serialize)]
pub struct Scanned {
    pub items: Vec<VaultItemRecord>,
    /// Files known from before that are now somewhere else in the folder.
    pub moved: Vec<MovedFile>,
}

fn io(e: impl ToString) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    }
}

fn stopped(message: String) -> TauError {
    if message == VAULT_SCAN_CANCELLED {
        cancelled()
    } else {
        io(message)
    }
}

fn cancelled() -> TauError {
    TauError {
        code: ErrorCode::Cancelled,
        message: "Scan cancelled.".into(),
    }
}

/// Scans a folder on this computer and saves what it holds. Gives its items as the library now lists them.
pub fn run(
    state: &HostState,
    source: &LibrarySourceConfig,
    options: ScanOptions,
    control: &VaultScanControl,
    mut on: impl FnMut(Stage<'_>),
) -> Result<Scanned, TauError> {
    let root = Path::new(&source.location);
    let mut rules = filetype_cmds::rules(state, &source.id)?;
    let before = state.store.file_facts(&source.id).map_err(io)?;
    if !options.fresh {
        rules.facts = before.clone();
    }

    let mut found = Found::default();
    let mut walked = LocalVaultAdapter
        .walk_source(source, Some(control), &rules, |progress| {
            found.walk = progress.clone();
            on(Stage::Looking(progress));
        })
        .map_err(stopped)?;
    if !options.accept_fewer {
        refuse_a_folder_that_emptied(state, source, walked.items.len())?;
    }
    let moved = moved_files(root, &before, &mut walked.facts);
    if !moved.is_empty() {
        carry(state, source, &rules.choices, &moved)?;
        // What the user said about a file counts at its new place too, so the folder is judged again; nothing is read
        // a second time.
        rules = filetype_cmds::rules(state, &source.id)?;
        rules.facts = walked.facts;
        walked = LocalVaultAdapter
            .walk_source(source, Some(control), &rules, |_| {})
            .map_err(stopped)?;
    }
    let mut facts = walked.facts;
    found.items = walked.items.len() as u64;
    found.bytes = walked.items.iter().map(|i| i.bytes).sum();

    // An identity taken for another system may still hold: only a header in front of the game makes a difference.
    for item in &walked.items {
        if let Some(known) = facts.get_mut(&item.rel_path) {
            known.identity = known
                .identity
                .take()
                .and_then(|id| identity_as(id, item, &root.join(&item.rel_path)));
        }
    }
    if options.fingerprints {
        let missing: Vec<&LibraryItemSummary> = walked
            .items
            .iter()
            .filter(|i| facts.get(&i.rel_path).is_some_and(|f| f.identity.is_none()))
            .collect();
        let total = missing.iter().map(|i| i.bytes).sum();
        let mut taken = Vec::new();
        let finished = take_fingerprints(root, &missing, control, |file, read, current| {
            let done = taken.len() as u64 + u64::from(file.is_some());
            if let Some((rel, identity)) = file {
                taken.push((rel, identity));
            }
            on(Stage::Fingerprints {
                found: &found,
                files: (done, missing.len() as u64),
                bytes: (read, total),
                current,
            });
        });
        let mut new = Vec::new();
        for (rel, identity) in taken {
            if let (Some(known), Some(identity)) = (facts.get_mut(&rel), identity) {
                known.identity = Some(identity);
                new.push(rel);
            }
        }
        if !finished {
            // Reading them took time: the next scan goes on from here.
            let new = new.iter().filter_map(|rel| facts.get_key_value(rel));
            state
                .store
                .file_facts_save(&source.id, new, false)
                .map_err(io)?;
            return Err(cancelled());
        }
    }

    on(Stage::Saving(&found));
    let now = vault_cmds::unix_now();
    let records: Vec<VaultItemRecord> = walked
        .items
        .into_iter()
        .map(|item| {
            let id = facts.get(&item.rel_path).and_then(|f| f.identity.as_ref());
            // A database's name for the file holds while the file is filed where the database lists it.
            let listed = rules
                .known(&item.rel_path, &root.join(&item.rel_path))
                .filter(|m| item.platform_id.as_deref() == Some(m.system.as_str()));
            VaultItemRecord {
                canonical_title: listed.map(|m| m.title.clone()),
                region: None,
                hash_method: id.map(|x| x.hash_method),
                raw_crc32: id.map(|x| x.raw_crc32.clone()),
                raw_sha256: id.map(|x| x.raw_sha256.clone()),
                normalized_crc32: id.map(|x| x.normalized_crc32.clone()),
                normalized_sha256: id.map(|x| x.normalized_sha256.clone()),
                dat_verified: listed.is_some(),
                updated_at_unix: now,
                system_file: tau_engine::filetypes::is_system_file(&item.rel_path),
                source_id: item.source_id,
                rel_path: item.rel_path,
                platform_id: item.platform_id,
                title: item.title,
                bytes: item.bytes,
                internal_id: item.internal_id,
                internal_title: item.internal_title,
                parent_rel_path: None,
                mod_label: None,
                is_recognized: item.is_recognized,
            }
        })
        .collect();
    state
        .store
        .vault_replace_source_items(&source.id, &records)
        .map_err(io)?;
    filetype_cmds::unlisted_save(state, &source.id, &walked.unlisted)?;
    filetype_cmds::discs_save(state, source, records.iter().map(|r| r.rel_path.as_str()))?;
    link_mods(state, source, &mut facts)?;
    state
        .store
        .file_facts_save(&source.id, &facts, true)
        .map_err(io)?;
    Ok(Scanned {
        items: listed(state, &source.id)?,
        moved,
    })
}

/// Files that are gone from where they were and turn up somewhere else. A new file that could be one of them by size
/// and date has its fingerprint taken, to be sure.
fn moved_files(
    root: &Path,
    before: &BTreeMap<String, FileFacts>,
    now: &mut BTreeMap<String, FileFacts>,
) -> Vec<MovedFile> {
    let gone: BTreeMap<&str, &FileFacts> = before
        .iter()
        .filter(|(rel, _)| !now.contains_key(*rel) && !root.join(rel).exists())
        .map(|(rel, f)| (rel.as_str(), f))
        .collect();
    if gone.is_empty() {
        return Vec::new();
    }
    let looks: BTreeSet<(u64, i64)> = gone
        .values()
        .filter(|f| f.identity.is_some())
        .map(|f| (f.bytes, f.modified))
        .collect();
    for (rel, facts) in now.iter_mut() {
        if facts.identity.is_none()
            && looks.contains(&(facts.bytes, facts.modified))
            && !before.contains_key(rel)
        {
            facts.identity = fingerprint(&root.join(rel), None).map(|(id, ..)| id);
        }
    }
    let new = now
        .iter()
        .filter(|(rel, _)| !before.contains_key(*rel))
        .map(|(rel, f)| (rel.as_str(), f))
        .collect();
    file_facts::moved(&gone, &new)
}

/// Takes what was kept about moved files along, and what the user said about a folder that moved as a whole.
fn carry(
    state: &HostState,
    source: &LibrarySourceConfig,
    choices: &Choices,
    moved: &[MovedFile],
) -> Result<(), TauError> {
    state
        .store
        .vault_files_moved(&source.id, moved)
        .map_err(io)?;
    for (folder, system) in choices.0.iter().filter(|(path, _)| path.ends_with('/')) {
        if !Path::new(&source.location).join(folder).exists()
            && let Some(to) = file_facts::moved_folder(folder, moved)
            && !choices.0.contains_key(&to)
        {
            let set = |path: &str, system| {
                state
                    .store
                    .file_system_choice_set(&source.id, path, system)
                    .map_err(io)
            };
            set(&to, Some(system))?;
            set(folder, None)?;
        }
    }
    Ok(())
}

fn listed(state: &HostState, source_id: &str) -> Result<Vec<VaultItemRecord>, TauError> {
    let mut items = state.store.vault_list_items(None, None).map_err(io)?;
    items.retain(|i| i.source_id == source_id);
    Ok(items)
}

/// A drive that is not connected can leave an empty folder behind. Saving that would empty the library.
fn refuse_a_folder_that_emptied(
    state: &HostState,
    source: &LibrarySourceConfig,
    now: usize,
) -> Result<(), TauError> {
    let before = listed(state, &source.id)?.len();
    if (before > 0 && now == 0) || (before >= NOTICEABLE && now * 2 < before) {
        return Err(TauError {
            code: ErrorCode::LibraryShrank,
            message: format!(
                "{} had {before} {}, and now shows {now}. Is the drive connected? Your list was not changed.",
                source.name,
                if before == 1 { "game" } else { "games" },
            ),
        });
    }
    Ok(())
}

/// The identity as it would be for the item's system, if that can be told without reading the whole file.
fn identity_as(
    id: ContentIdentity,
    item: &LibraryItemSummary,
    path: &Path,
) -> Option<ContentIdentity> {
    if id.platform_id != item.platform_id {
        let mut head = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(128)
            .read_to_end(&mut head)
            .ok()?;
        let as_now = identity::header_of(&head, item.bytes, item.platform_id.as_deref());
        if as_now != (id.hash_method, id.header_bytes_stripped) {
            return None;
        }
    }
    Some(ContentIdentity {
        platform_id: item.platform_id.clone(),
        ..id
    })
}

/// A file being read: counts what went by and stops when the scan is cancelled.
struct Watched<'a> {
    file: fs::File,
    control: Option<&'a VaultScanControl>,
    read: &'a AtomicU64,
}

impl Read for Watched<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.control.is_some_and(|c| !c.wait_if_paused()) {
            return Err(std::io::Error::other(VAULT_SCAN_CANCELLED));
        }
        let n = self.file.read(out)?;
        self.read.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

/// The fingerprints of one file and what it looked like, unless it changes while it is read.
pub fn fingerprint(path: &Path, system: Option<&str>) -> Option<(ContentIdentity, u64, i64)> {
    fingerprint_watched(path, system, None, &AtomicU64::new(0))
}

fn fingerprint_watched(
    path: &Path,
    system: Option<&str>,
    control: Option<&VaultScanControl>,
    read: &AtomicU64,
) -> Option<(ContentIdentity, u64, i64)> {
    let file = fs::File::open(path).ok()?;
    let before = file.metadata().ok()?;
    let watched = Watched {
        file,
        control,
        read,
    };
    let id = identity::read_identity(watched, before.len(), system).ok()?;
    let after = fs::metadata(path).ok()?;
    let modified = modified_unix(&before);
    (after.len() == before.len() && modified_unix(&after) == modified)
        .then_some((id, before.len(), modified))
}

/// Notes something read from a file outside a scan, so the next scan or check need not read it again.
pub fn note(
    state: &HostState,
    known: &mut BTreeMap<String, FileFacts>,
    source_id: &str,
    rel: &str,
    path: &Path,
    set: impl FnOnce(&mut FileFacts),
) {
    if note_only(known, rel, path, set)
        && let Some(kept) = known.get_key_value(rel)
    {
        // Forgetting costs a second reading, no more.
        let _ = state.store.file_facts_save(source_id, [kept], false);
    }
}

/// The same without saving, for many files at once. False when the file cannot be seen.
pub fn note_only(
    known: &mut BTreeMap<String, FileFacts>,
    rel: &str,
    path: &Path,
    set: impl FnOnce(&mut FileFacts),
) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let (bytes, modified) = (meta.len(), modified_unix(&meta));
    let mut facts = known
        .get(rel)
        .filter(|f| f.holds(bytes, modified))
        .cloned()
        .unwrap_or(FileFacts {
            bytes,
            modified,
            ..FileFacts::default()
        });
    set(&mut facts);
    known.insert(rel.to_string(), facts);
    true
}

type Taken = (String, Option<ContentIdentity>);

/// Reads these files, a few at a time. `on` hears of each file done and, in between, how many bytes went by. False
/// when it was cancelled; what was done by then has been reported.
fn take_fingerprints(
    root: &Path,
    files: &[&LibraryItemSummary],
    control: &VaultScanControl,
    mut on: impl FnMut(Option<Taken>, u64, &str),
) -> bool {
    let (next, read) = (AtomicUsize::new(0), AtomicU64::new(0));
    let large = Mutex::new(());
    let current = Mutex::new(String::new());
    let (send, receive) = mpsc::channel::<Taken>();
    let readers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(READERS)
        .min(files.len());
    std::thread::scope(|scope| {
        for _ in 0..readers {
            let send = send.clone();
            let (next, read, large, current) = (&next, &read, &large, &current);
            scope.spawn(move || {
                while control.wait_if_paused()
                    && let Some(item) = files.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let _one_at_a_time = (item.bytes >= LARGE)
                        .then(|| large.lock().unwrap_or_else(|e| e.into_inner()));
                    *current.lock().unwrap_or_else(|e| e.into_inner()) = item.rel_path.clone();
                    let path = root.join(&item.rel_path);
                    let id =
                        fingerprint_watched(&path, item.platform_id.as_deref(), Some(control), read);
                    if send.send((item.rel_path.clone(), id.map(|(id, ..)| id))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(send);
        loop {
            let done = match receive.recv_timeout(Duration::from_millis(100)) {
                Ok(done) => Some(done),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let name = current.lock().unwrap_or_else(|e| e.into_inner()).clone();
            on(done, read.load(Ordering::Relaxed), &name);
        }
    });
    !control.is_cancelled()
}

/// Links mods found with high confidence, respecting the links the user made.
fn link_mods(
    state: &HostState,
    source: &LibrarySourceConfig,
    facts: &mut BTreeMap<String, FileFacts>,
) -> Result<(), TauError> {
    let summary = mod_detect::detect_mods_for_items(
        &listed(state, &source.id)?,
        &ModDetectOptions {
            include_scene_fixes: false,
            include_already_linked: false,
        },
        |item| {
            let known = facts.get(&item.rel_path).and_then(|f| f.checksum.as_ref());
            if let Some(known) = known.filter(|c| c.system == item.platform_id) {
                return known.good;
            }
            let good = vault_cmds::checksum_oracle_for_source(&source.location, item);
            if let Some(facts) = facts.get_mut(&item.rel_path) {
                facts.checksum = Some(ChecksumRead {
                    system: item.platform_id.clone(),
                    good,
                });
            }
            good
        },
    );
    let links: Vec<(String, String, Option<String>)> = summary
        .matches
        .into_iter()
        .filter(|m| m.confidence == ModConfidence::High)
        .map(|m| (m.mod_rel_path, m.parent_rel_path, Some(m.mod_label)))
        .collect();
    if !links.is_empty() {
        let _ = state.store.vault_link_mods_batch(&source.id, &links);
    }
    Ok(())
}

#[cfg(test)]
mod tests;

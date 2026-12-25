//! Keeping the player's favorites and play counts when a card's library index is replaced.
//!
//! Every path that replaces or removes `tau-library.tdb` does three things, in this order:
//! 1. [`begin`] before its first write (and [`protect`] again right before the swap): every `tau-user.bin` on the card and the index
//!    it belongs to are copied to this computer and read back. If that fails nothing is written.
//! 2. The index is replaced.
//! 3. [`settle`]: each file is moved to the new index. Only its older half is written, so the last good state is on the card at every
//!    moment. A failure here does not undo the library: the next run finds the old index in the copies and finishes.
//!
//! The copies live in `<data folder>/user-state` (never on the card): `indexes/<build>-<sha>.tdb` and
//! `files/<core>/<time>-<build>-<sha>.bin`.

pub mod mine;

use super::{
    BANK, FILE_NAME, FILE_SIZE, Moved, Parsed, Rebase, Refusal, holds_something, index_keys,
    parse_file, rebase,
};
use crate::{ErrorCode, Index, TauError, cardlayout, parse, string_at, sync};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::OsStr,
    fs,
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const KEEP_NEWEST: usize = 20;
const KEEP_DAYS: u64 = 30;
const LOCK_WAIT: Duration = Duration::from_secs(10);

static STORE: OnceLock<PathBuf> = OnceLock::new();
static EDITING: Mutex<()> = Mutex::new(());
static NOTICES: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// Each test has its own folder; `Some(None)` = a host that registered none.
    pub(crate) static TEST_STORE: std::cell::RefCell<Option<Option<PathBuf>>> = const { std::cell::RefCell::new(None) };
    /// The write to stop at, for the tests of a card pulled part way.
    pub(crate) static STOP_AT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Registers the folder for the copies, inside the app's data folder (first registration wins).
pub fn register_store(data_dir: &Path) {
    let _ = STORE.set(data_dir.join("user-state"));
}

/// The data folder the desktop app uses (`dev.tau.omega`), so the command line and the app share the copies
/// (`TAU_OMEGA_DATA_DIR` overrides it).
pub fn default_data_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = var("TAU_OMEGA_DATA_DIR") {
        return Some(dir);
    }
    let base = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else if cfg!(target_os = "windows") {
        var("APPDATA")?
    } else {
        var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")))?
    };
    Some(base.join("dev.tau.omega"))
}

/// Messages for the user since the last call: what could not be moved, and why.
pub fn take_notices() -> Vec<String> {
    std::mem::take(&mut *NOTICES.lock().unwrap_or_else(PoisonError::into_inner))
}

fn store() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(dir) = TEST_STORE.with(|s| s.borrow().clone()) {
        return dir;
    }
    STORE.get().cloned()
}

/// The card and the platform of a media folder (`<card>/Assets/<platform>/common`); `None` for any other folder.
fn card_of(media_root: &Path) -> Option<(PathBuf, String)> {
    let platform = media_root.parent()?;
    let assets = platform.parent()?;
    if !assets.file_name()?.eq_ignore_ascii_case("Assets") {
        return None;
    }
    let name = platform.file_name()?.to_string_lossy().into_owned();
    Some((assets.parent()?.to_path_buf(), name))
}

/// A `tau-user.bin` on the card that holds something.
struct Found {
    path: PathBuf,
    platform: String,
    core: String,
    data: Vec<u8>,
}

fn folders(dir: &Path) -> Result<Vec<(String, PathBuf)>, TauError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            out.push((
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            ));
        }
    }
    out.sort();
    Ok(out)
}

/// Every file on the card, `Saves/<platform>/<core>/tau-user.bin`. One that is there but cannot be read is an error: what it holds
/// could not be kept.
fn find_files(card: &Path) -> Result<Vec<Found>, TauError> {
    let mut found = Vec::new();
    for (platform, dir) in folders(&card.join("Saves"))? {
        for (core, dir) in folders(&dir)? {
            let path = dir.join(FILE_NAME);
            let data = match fs::read(&path) {
                Ok(data) => data,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    return Err(TauError::e(
                        ErrorCode::Io,
                        format!("The favorites and play counts of {core} could not be read: {e}"),
                    ));
                }
            };
            if holds_something(&data) {
                found.push(Found {
                    path,
                    platform: platform.clone(),
                    core,
                    data,
                });
            }
        }
    }
    Ok(found)
}

/// One process at a time works on the copies and the files.
struct Lock {
    _here: MutexGuard<'static, ()>,
    _file: fs::File,
}

fn lock(store: &Path) -> Result<Lock, TauError> {
    let here = EDITING.lock().unwrap_or_else(PoisonError::into_inner);
    fs::create_dir_all(store)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(store.join("lock"))?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if started.elapsed() < LOCK_WAIT => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(TauError::e(
                    ErrorCode::Io,
                    "Another copy of Tau Omega is moving favorites and play counts. Wait for it, then try again.",
                ));
            }
            // A system or a drive without file locks: this process's own lock is all there is.
            Err(fs::TryLockError::Error(_)) => break,
        }
    }
    Ok(Lock {
        _here: here,
        _file: file,
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Writes a copy and reads it back before it gets its name, so a file with that name is always complete.
fn write_checked(dir: &Path, name: &str, data: &[u8]) -> Result<(), TauError> {
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".{name}.tmp"));
    sync::write_durable(&temp, data)?;
    if sync::read_back_bytes(&temp)? != data {
        return Err(TauError::e(
            ErrorCode::VerificationFailed,
            "a copy did not read back the same",
        ));
    }
    fs::rename(&temp, dir.join(name))?;
    Ok(())
}

fn short_sha(data: &[u8]) -> String {
    sync::sha256_bytes(data)[..16].to_string()
}

fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    out.sort();
    out
}

fn keep_index(store: &Path, data: &[u8], build: u32) -> Result<(), TauError> {
    let dir = store.join("indexes");
    let name = format!("{build:08x}-{}.tdb", short_sha(data));
    if fs::read(dir.join(&name)).is_ok_and(|b| b == data) {
        return Ok(());
    }
    write_checked(&dir, &name, data)
}

/// The folder for one core's copies. The hash keeps two names apart that only differ in a character a folder cannot hold.
fn files_dir(store: &Path, platform: &str, core: &str) -> PathBuf {
    let full = format!("{platform}/{core}");
    let plain: String = full
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    store
        .join("files")
        .join(format!("{plain}-{}", &short_sha(full.as_bytes())[..6]))
}

fn build_of(data: &[u8]) -> u32 {
    match parse_file(data) {
        Parsed::Valid(g) => g.build,
        _ => 0,
    }
}

fn keep_file(store: &Path, file: &Found) -> Result<(), TauError> {
    let dir = files_dir(store, &file.platform, &file.core);
    let tail = format!(
        "-{:08x}-{}.bin",
        build_of(&file.data),
        short_sha(&file.data)
    );
    let name = format!("{:012}{tail}", now());
    // The same content again: the copy is only marked as the newest.
    if let Some(have) = names(&dir).into_iter().rfind(|n| n.ends_with(&tail))
        && fs::read(dir.join(&have)).is_ok_and(|b| b == file.data)
    {
        if have < name {
            fs::rename(dir.join(have), dir.join(name))?;
        }
        return Ok(());
    }
    write_checked(&dir, &name, &file.data)
}

/// The newest copies of each core, one a day for a month, and every index that one of them (or a file on this card) needs.
fn prune(store: &Path, on_card: &[Found]) {
    let mut needed: BTreeSet<String> = on_card
        .iter()
        .map(|f| format!("{:08x}", build_of(&f.data)))
        .collect();
    let today = now() / 86_400;
    let root = store.join("files");
    for core in names(&root) {
        let dir = root.join(core);
        let mut days = BTreeSet::new();
        let mut kept = 0;
        for name in names(&dir).into_iter().rev() {
            let mut parts = name.split('-');
            let day = parts
                .next()
                .and_then(|t| t.parse::<u64>().ok())
                .map(|t| t / 86_400);
            // A file with another name is not ours to remove, or to count.
            let Some(day) = day else { continue };
            let of_its_day = days.insert(day) && today.saturating_sub(day) < KEEP_DAYS;
            if kept < KEEP_NEWEST || of_its_day {
                kept += 1;
                needed.extend(parts.next().map(str::to_string));
            } else {
                let _ = fs::remove_file(dir.join(name));
            }
        }
    }
    let dir = store.join("indexes");
    for name in names(&dir) {
        if name
            .split_once('-')
            .is_some_and(|(build, _)| !needed.contains(build))
        {
            let _ = fs::remove_file(dir.join(name));
        }
    }
}

fn cannot_copy(why: impl std::fmt::Display) -> TauError {
    TauError::e(
        ErrorCode::UnsafeBackupLocation,
        format!(
            "The favorites and play counts on this card could not be copied to this computer first, so nothing was changed. {why}"
        ),
    )
}

/// The index files a media folder may hold: the live one, and the one an interrupted swap left.
fn indexes_on_card(media_root: &Path) -> Vec<(Vec<u8>, Index)> {
    [sync::LIVE_INDEX, sync::PREVIOUS_INDEX]
        .iter()
        .filter_map(|name| fs::read(media_root.join(name)).ok())
        .filter_map(|data| parse(&data).ok().map(|ix| (data, ix)))
        .collect()
}

/// Copies every `tau-user.bin` on the card and this folder's index to this computer, and checks the copies. Must succeed before the
/// index is replaced or removed. Does nothing on a card without such a file.
pub fn protect(media_root: &Path) -> Result<(), TauError> {
    let Some((card, _)) = card_of(media_root) else {
        return Ok(());
    };
    let files = find_files(&card)?;
    if files.is_empty() {
        return Ok(());
    }
    let store = store().ok_or_else(|| cannot_copy("There is no folder set for the copies."))?;
    if sync::backup_is_inside(&store, &card) {
        return Err(cannot_copy("The folder for the copies is on the card."));
    }
    let _lock = lock(&store).map_err(|e| cannot_copy(e.message))?;
    copy_all(&store, media_root, &files)
}

/// The copies themselves, for a caller that has the lock.
fn copy_all(store: &Path, media_root: &Path, files: &[Found]) -> Result<(), TauError> {
    let keep = || -> Result<(), TauError> {
        for (data, ix) in indexes_on_card(media_root) {
            keep_index(store, &data, ix.build_id)?;
        }
        for file in files {
            keep_file(store, file)?;
        }
        Ok(())
    };
    keep().map_err(|e| cannot_copy(e.message))?;
    prune(store, files);
    Ok(())
}

/// Before a run that will replace the index writes anything: repairs an interrupted swap, copies what must not be lost, and finishes
/// a move that an earlier run could not. A file that already belongs to this index waits for [`settle`], so that a run writes only
/// one half of it and what the player saved last stays in the other.
pub(crate) fn begin(media_root: &Path) -> Result<(), TauError> {
    sync::recover_index(media_root)?;
    protect(media_root)?;
    tell(work(media_root, Pass::Unfinished));
    Ok(())
}

/// Which library a core on the card reads.
enum Reads {
    /// The media folder of this platform.
    Platform(String),
    /// The core is not installed (or cannot be read), so only the index can tell.
    Unknown,
}

fn library_of(card: &Path, core: &str) -> Reads {
    let readable = |name: &str| {
        fs::read(card.join("Cores").join(core).join(name))
            .ok()
            .is_some_and(|b| serde_json::from_slice::<Value>(&b).is_ok())
    };
    if !readable("core.json") || !readable("data.json") {
        return Reads::Unknown;
    }
    match cardlayout::core_platforms(card, core).1 {
        p if p.is_empty() => Reads::Unknown,
        p => Reads::Platform(p),
    }
}

/// What happened to one core's file, or would happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Moved(Moved),
    Refused(Refusal),
    /// The write failed; the last good state is still in the file.
    Failed(String),
}

/// One entry per core whose file needed something.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    pub cores: Vec<(String, Outcome)>,
}

impl Settled {
    /// Cores whose values were moved (or, from [`check`], will be).
    pub fn moved(&self) -> usize {
        let moved = |o: &Outcome| matches!(o, Outcome::Moved(_));
        self.cores.iter().filter(|(_, o)| moved(o)).count()
    }

    /// Plain sentences for the user, one for each reason. Nothing to say when all went well.
    pub fn messages(&self) -> Vec<String> {
        let mut by_reason: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (core, outcome) in &self.cores {
            let why = match outcome {
                Outcome::Moved(m) if m.dropped == 0 => continue,
                Outcome::Moved(m) => format!(
                    "{} songs that are no longer in the library had favorites or play counts that did not fit in the file. A copy from before is on this computer.",
                    m.dropped
                ),
                Outcome::Refused(Refusal::WrongSize) => "The file does not have the size the Pocket expects, so it was left as it is.".into(),
                Outcome::Refused(Refusal::Newer) => "The file was written by a newer TAU, so it was left as it is. Update Tau Omega, then refresh the library.".into(),
                Outcome::Refused(Refusal::UnknownLibrary) => "They belong to an older library that this computer has no copy of, so they were left as they are.".into(),
                Outcome::Refused(Refusal::Unclear) => "The old library does not say clearly which song each one belongs to, so they were left as they are.".into(),
                Outcome::Refused(Refusal::NoRoom) => "There is no room left in the file, so it was left as it is.".into(),
                Outcome::Failed(e) => format!(
                    "They could not be written for the new library ({e}). The last good version is still on the card: refresh the library to try again."
                ),
            };
            by_reason.entry(why).or_default().push(core);
        }
        by_reason
            .into_iter()
            .map(|(why, cores)| format!("Favorites and play counts of {}: {why}", cores.join(", ")))
            .collect()
    }
}

/// Moves every file that belongs to this folder's library to the index that is there now, and queues what the user should know
/// ([`take_notices`]). Never fails the run that replaced the index.
///
/// Every path that writes the index ends here, so the lyrics of that index are written here too.
pub fn settle(media_root: &Path) -> Settled {
    let settled = tell(work(media_root, Pass::Settle));
    let lyrics = crate::lyrics::write_for_library(media_root);
    notify(lyrics.failed);
    notify(lyrics.left_out.filter(|note| first_time(note)));
    settled
}

fn notify(messages: impl IntoIterator<Item = String>) {
    let mut notices = NOTICES.lock().unwrap_or_else(PoisonError::into_inner);
    for m in messages {
        if !notices.contains(&m) {
            notices.push(m);
        }
    }
}

fn tell((settled, seen): (Settled, String)) -> Settled {
    let messages = settled.messages();
    let failed = |(_, o): &(String, Outcome)| matches!(o, Outcome::Failed(_));
    if !messages.is_empty() && (settled.cores.iter().any(failed) || first_time(&seen)) {
        notify(messages);
    }
    settled
}

/// What [`settle`] would do now. Reads only.
pub fn check(media_root: &Path) -> Settled {
    work(media_root, Pass::Check).0
}

/// A file Omega must leave alone is reported once, not at every sync.
fn first_time(seen: &str) -> bool {
    let Some(store) = store() else { return true };
    let path = store.join("told");
    let told = fs::read_to_string(&path).unwrap_or_default();
    let id = short_sha(seen.as_bytes());
    if told.lines().any(|l| l == id) {
        return false;
    }
    let mut lines: Vec<&str> = told.lines().rev().take(99).collect();
    lines.reverse();
    lines.push(&id);
    let _ = fs::create_dir_all(&store).and_then(|()| fs::write(path, lines.join("\n")));
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// Reads only.
    Check,
    /// Only files that belong to an earlier index.
    Unfinished,
    Settle,
}

/// Returns the outcomes and a text that is the same while nothing about them changes.
fn work(media_root: &Path, pass: Pass) -> (Settled, String) {
    let write = pass != Pass::Check;
    let nothing = || (Settled::default(), String::new());
    let Some((card, platform)) = card_of(media_root) else {
        return nothing();
    };
    let Ok(files) = find_files(&card) else {
        return nothing();
    };
    let Some(live) = fs::read(media_root.join(sync::LIVE_INDEX))
        .ok()
        .filter(|_| !files.is_empty())
        .and_then(|b| parse(&b).ok())
    else {
        return nothing();
    };
    let Ok(new_keys) = index_keys(&live) else {
        return nothing();
    };
    let live_root = string_at(&live, live.root).unwrap_or_default();
    let store = store();
    let lock = match (&store, write) {
        (Some(dir), true) => Some(lock(dir)),
        _ => None,
    };
    let mut known: HashMap<u32, Option<(Vec<u64>, String)>> = HashMap::new();
    let mut settled = Settled::default();
    let mut seen = String::new();
    for file in files {
        let build = build_of(&file.data);
        if pass == Pass::Unfinished && build == live.build_id {
            continue;
        }
        let old = known
            .entry(build)
            .or_insert_with(|| old_index(media_root, store.as_deref(), build));
        let ours = match library_of(&card, &file.core) {
            Reads::Platform(p) => p.eq_ignore_ascii_case(&platform),
            Reads::Unknown => {
                build == live.build_id || old.as_ref().is_some_and(|(_, root)| *root == live_root)
            }
        };
        if !ours {
            continue;
        }
        let old_keys = old.as_ref().map(|(keys, _)| keys.as_slice());
        let outcome = match rebase(&file.data, old_keys, &new_keys, live.build_id) {
            Rebase::Nothing => continue,
            Rebase::Refused(why) => Outcome::Refused(why),
            Rebase::Write { moved, .. } if !write => Outcome::Moved(moved),
            Rebase::Write {
                bank,
                generation,
                moved,
            } => {
                let done = match (&store, &lock) {
                    (Some(dir), Some(Ok(_))) => keep_file(dir, &file)
                        .and_then(|()| write_generation(&file.path, &file.data, bank, &generation)),
                    (_, Some(Err(e))) => Err(TauError::e(e.code(), e.message.clone())),
                    _ => Err(cannot_copy("There is no folder set for the copies.")),
                };
                match done {
                    Ok(()) => Outcome::Moved(moved),
                    Err(e) => Outcome::Failed(e.message),
                }
            }
        };
        seen.push_str(&format!(
            "{}/{} {} {outcome:?}\n",
            file.platform,
            file.core,
            short_sha(&file.data)
        ));
        settled.cores.push((file.core, outcome));
    }
    (settled, seen)
}

/// The keys and the root of the index with this build id, from the card or the copies. `None` when it is not known, or when two
/// that differ carry the same id.
fn old_index(media_root: &Path, store: Option<&Path>, build: u32) -> Option<(Vec<u64>, String)> {
    let mut candidates: Vec<Index> = indexes_on_card(media_root)
        .into_iter()
        .map(|(_, ix)| ix)
        .collect();
    if let Some(dir) = store.map(|s| s.join("indexes")) {
        let prefix = format!("{build:08x}-");
        candidates.extend(
            names(&dir)
                .iter()
                .filter(|n| n.starts_with(&prefix))
                .filter_map(|n| fs::read(dir.join(n)).ok())
                .filter_map(|b| parse(&b).ok()),
        );
    }
    let mut out: Option<(Vec<u64>, String)> = None;
    for ix in candidates.iter().filter(|ix| ix.build_id == build) {
        let this = (index_keys(ix).ok()?, string_at(ix, ix.root).ok()?);
        match &out {
            Some(have) if *have != this => return None,
            _ => out = Some(this),
        }
    }
    out
}

/// The writes that put a generation in one half of the file, in order: its magic word is cleared first and written last, so a card
/// pulled at any point leaves the other half as the newest complete state.
fn steps(bank: usize, generation: &[u8]) -> Vec<(u64, &[u8])> {
    let base = (bank * BANK) as u64;
    let mut out: Vec<(u64, &[u8])> = vec![(base, &[0; 4])];
    let mut at = base + 4;
    for chunk in generation[4..].chunks(8192) {
        out.push((at, chunk));
        at += chunk.len() as u64;
    }
    out.push((base, &generation[..4]));
    out
}

fn write_generation(
    path: &Path,
    before: &[u8],
    bank: usize,
    generation: &[u8],
) -> Result<(), TauError> {
    if sync::read_back_bytes(path)? != before {
        return Err(TauError::e(
            ErrorCode::SourceChangedSincePlan,
            "the file changed while Omega was working",
        ));
    }
    let mut after = before.to_vec();
    after[bank * BANK..(bank + 1) * BANK].copy_from_slice(generation);
    debug_assert_eq!(after.len(), FILE_SIZE);
    let mut file = fs::OpenOptions::new().write(true).open(path)?;
    let steps = steps(bank, generation);
    let last = steps.len() - 1;
    for (i, (at, bytes)) in steps.into_iter().enumerate() {
        #[cfg(test)]
        if STOP_AT.get() == Some(i) {
            return Err(TauError::e(ErrorCode::Io, "the card was pulled"));
        }
        // On the card before the next step depends on it: the cleared word before the content, the content before the magic word.
        if i == last {
            file.sync_all()?;
        }
        file.seek(SeekFrom::Start(at))?;
        file.write_all(bytes)?;
        if i == 0 || i == last {
            file.sync_all()?;
        }
    }
    if sync::read_back_bytes(path)? != after {
        // Make sure the half just written does not count.
        file.seek(SeekFrom::Start((bank * BANK) as u64))?;
        file.write_all(&[0; 4])?;
        file.sync_all()?;
        return Err(TauError::e(
            ErrorCode::VerificationFailed,
            "what was written did not read back the same",
        ));
    }
    Ok(())
}

/// Whether removing or replacing this file or folder (relative to the card) takes a library index with it; returns the media folders.
pub(crate) fn media_roots_under(card: &Path, rel: &str) -> Vec<PathBuf> {
    let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
    let is = |i: usize, name: &str| parts.get(i).is_none_or(|p| p.eq_ignore_ascii_case(name));
    if parts.is_empty() || !is(0, "Assets") || !is(2, "common") || !is(3, sync::LIVE_INDEX) {
        return Vec::new();
    }
    let assets = card.join("Assets");
    match parts.get(1) {
        Some(platform) => vec![assets.join(platform).join("common")],
        None => folders(&assets)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, dir)| dir.join("common"))
            .collect(),
    }
}

/// The core of a `Saves/<platform>/<core>/tau-user.bin` path.
fn core_of(rel: &str) -> Option<&str> {
    let parts: Vec<&str> = rel.split('/').collect();
    let [saves, _platform, core, name] = parts[..] else {
        return None;
    };
    (saves.eq_ignore_ascii_case("Saves") && name.eq_ignore_ascii_case(FILE_NAME)).then_some(core)
}

fn media_root_of(card: &Path, core: &str) -> Option<PathBuf> {
    match library_of(card, core) {
        Reads::Platform(p) => Some(card.join("Assets").join(p).join("common")),
        Reads::Unknown => None,
    }
}

/// The library index that the player's file at `rel` belongs to, to be kept with a copy of that file. `None` for any other file,
/// and when that library is nowhere to be found.
pub(crate) fn index_for_copy(card: &Path, rel: &str) -> Option<Vec<u8>> {
    let media_root = media_root_of(card, core_of(rel)?)?;
    let build = build_of(&fs::read(card.join(rel)).ok()?);
    let on_card = indexes_on_card(&media_root)
        .into_iter()
        .find(|(_, ix)| ix.build_id == build)
        .map(|(data, _)| data);
    on_card.or_else(|| {
        let dir = store()?.join("indexes");
        let prefix = format!("{build:08x}-");
        let name = names(&dir).into_iter().find(|n| n.starts_with(&prefix))?;
        fs::read(dir.join(name)).ok()
    })
}

/// After an older copy of the player's file was put back at `rel`: moves it to the library on the card now. `index` is what
/// [`index_for_copy`] gave when the copy was made.
pub(crate) fn after_restore(card: &Path, rel: &str, index: Option<&[u8]>) {
    let Some(media_root) = core_of(rel).and_then(|core| media_root_of(card, core)) else {
        return;
    };
    if let (Some(dir), Some((data, ix))) = (store(), index.and_then(|d| Some((d, parse(d).ok()?))))
        && let Ok(_lock) = lock(&dir)
    {
        // Without it the file stays as it is and the user is told why.
        let _ = keep_index(&dir, data, ix.build_id);
    }
    settle(&media_root);
}

/// Puts `data` in place as the library index of `media_root` (the command line's `index --out` on a card).
pub fn replace_index(media_root: &Path, data: &[u8]) -> Result<(), TauError> {
    begin(media_root)?;
    let temp = media_root.join(".tau-library-written.tmp");
    sync::write_durable(&temp, data)?;
    if sync::read_back_bytes(&temp)? != data {
        let _ = fs::remove_file(&temp);
        return Err(TauError::e(
            ErrorCode::VerificationFailed,
            "the new library did not read back the same",
        ));
    }
    sync::swap_in_index(&temp, &media_root.join(sync::LIVE_INDEX))?;
    settle(media_root);
    Ok(())
}

/// Whether a path names a library index (`tau-library.tdb` in a card's media folder).
pub fn is_live_index(path: &Path) -> bool {
    path.file_name() == Some(OsStr::new(sync::LIVE_INDEX))
        && path.parent().and_then(card_of).is_some()
}

#[cfg(test)]
mod tests;

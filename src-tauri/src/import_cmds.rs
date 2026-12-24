//! Taking in mixed folders (D-042): look, plan, carry out, undo. Looking and planning only read. Carrying out needs the
//! plan's token (D-004), never replaces a file, and keeps a record as it goes (D-006) so it can be undone.

use crate::{
    ErrorCode, TauError, filetype_cmds,
    gamedb_cmds::{self, DatabasePlan, DatabaseReport, Subject},
    host_cmds::HostState,
};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tau_engine::{
    enricher::DatabaseConsent,
    filetypes,
    gamedb::{DbFile, Recorded},
    intake::{Decision, Destination, Found, Group, Handling, ImportPlan, Why},
    library_source::{
        LibrarySourceCapabilities, LibrarySourceConfig, LibrarySourceKind, VaultItemRecord,
    },
    offline_intent::sha256_file_if_exists,
    platforms,
};
use tau_providers::{
    evaluate,
    intake::{self, IntakeRules, Owned},
    modified_unix, transfer,
};
use tauri::Emitter;

/// Where the systems the user gave files in imports are remembered, by full path.
const ANSWERS: &str = "import.answers";

fn io(e: impl std::fmt::Display) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    }
}

fn refuse(message: impl Into<String>) -> TauError {
    TauError {
        code: ErrorCode::InvalidPathReference,
        message: message.into(),
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn unique() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// What one look through chosen files found.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ImportScan {
    pub session: String,
    pub found: Vec<Found>,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct ImportReport {
    pub job: String,
    pub copied: u32,
    pub moved: u32,
    pub linked: u32,
    /// The library held the same contents already.
    pub already: u32,
    pub failed: Vec<String>,
    /// The library folders touched, by id.
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct UndoReport {
    pub removed: u32,
    pub restored: u32,
    pub unlinked: u32,
    /// What was left as it is, and why.
    pub left: Vec<String>,
}

/// An import made earlier, as the list of past imports shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PastImport {
    pub job: String,
    pub created_at: i64,
    pub copied: u32,
    pub moved: u32,
    pub linked: u32,
    /// The library folders it filled that still exist, by name.
    pub libraries: Vec<String>,
    /// Files an undo has not taken back yet; 0 once it is undone.
    pub remaining: u32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Entry {
    handling: Handling,
    from: String,
    source_id: String,
    rel: String,
    sha256: String,
    /// A file was written into the library.
    wrote: bool,
    record: bool,
    choice: bool,
    #[serde(default)]
    undone: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Job {
    /// Library folders this import added, by id.
    created: Vec<String>,
    /// Folders on disk it made.
    folders: Vec<String>,
    entries: Vec<Entry>,
    kept_out: Vec<(String, String)>,
}

fn save(state: &HostState, id: &str, job: &Job) -> Result<(), TauError> {
    let json = serde_json::to_string(job).map_err(io)?;
    state.store.import_job_save(id, &json).map_err(io)
}

fn sources(state: &HostState) -> Result<Vec<LibrarySourceConfig>, TauError> {
    Ok(state
        .store
        .library_source_list()
        .map_err(io)?
        .into_iter()
        .filter(|s| s.kind == LibrarySourceKind::LocalVault)
        .collect())
}

fn rules(state: &HostState) -> Result<IntakeRules, TauError> {
    let answers = state
        .store
        .kv_list(ANSWERS)
        .map_err(io)?
        .into_iter()
        .filter_map(|(path, json)| Some((path, serde_json::from_str(&json).ok()?)))
        .collect();
    Ok(IntakeRules {
        catalog: filetype_cmds::catalog(state)?,
        answers,
    })
}

/// The games the library folders hold.
fn owned(state: &HostState) -> Result<Vec<Owned>, TauError> {
    let folders: BTreeMap<String, LibrarySourceConfig> = sources(state)?
        .into_iter()
        .map(|s| (s.id.clone(), s))
        .collect();
    Ok(state
        .store
        .vault_list_items(None, None)
        .map_err(io)?
        .into_iter()
        .filter_map(|item| {
            let source = folders.get(&item.source_id)?;
            Some(Owned {
                path: Path::new(&source.location).join(&item.rel_path),
                bytes: item.bytes,
                sha256: item.raw_sha256,
                label: format!("{}: {}", source.name, item.rel_path),
            })
        })
        .filter(|o| o.path.is_file())
        .collect())
}

pub fn look(
    state: &HostState,
    paths: &[String],
    go_on: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<Found>, TauError> {
    let chosen: Vec<PathBuf> = paths
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect();
    if chosen.is_empty() {
        return Err(refuse("Choose files or a folder to import."));
    }
    intake::scan(&rules(state)?, &chosen, &owned(state)?, go_on, progress).map_err(|message| {
        if message == intake::CANCELLED {
            TauError {
                code: ErrorCode::Cancelled,
                message,
            }
        } else {
            io(message)
        }
    })
}

/// True when one folder is the other or holds it.
fn overlap(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (real(a), real(b));
    a.starts_with(&b) || b.starts_with(&a)
}

fn is_empty_or_new(folder: &Path) -> bool {
    match fs::read_dir(folder) {
        Ok(entries) => entries
            .flatten()
            .all(|e| e.file_name().to_string_lossy().starts_with('.')),
        Err(_) => !folder.exists(),
    }
}

/// The folder the destination names, refusing one an import must not use.
fn destination_folder(state: &HostState, destination: &Destination) -> Result<PathBuf, TauError> {
    match destination {
        Destination::Library(id) => {
            let source = sources(state)?
                .into_iter()
                .find(|s| &s.id == id)
                .ok_or_else(|| refuse("Choose a library folder on this computer."))?;
            let folder = PathBuf::from(source.location);
            if !folder.is_dir() {
                return Err(refuse("That library folder cannot be reached."));
            }
            Ok(folder)
        }
        Destination::NewFolder(path) => {
            let folder = PathBuf::from(path.trim());
            if !folder.is_absolute() {
                return Err(refuse("Choose a folder for the new library."));
            }
            if !is_empty_or_new(&folder) {
                return Err(refuse(
                    "A new library needs an empty folder. To use a folder that has files, leave them in place instead.",
                ));
            }
            if sources(state)?
                .iter()
                .any(|s| overlap(&folder, Path::new(&s.location)))
            {
                return Err(refuse("That folder is already part of your library."));
            }
            Ok(folder)
        }
    }
}

pub fn make_plan(
    state: &HostState,
    found: &[Found],
    decisions: &[Decision],
    destination: Option<&Destination>,
) -> Result<ImportPlan, TauError> {
    let writes = decisions.iter().any(|d| d.handling != Handling::Link);
    let folder = match destination.filter(|_| writes) {
        Some(d) => Some((d, destination_folder(state, d)?)),
        None => None,
    };
    let plan = intake::plan(
        &rules(state)?,
        found,
        decisions,
        folder.as_ref().map(|(d, path)| (*d, path.as_path())),
    )
    .map_err(refuse)?;
    let existing = sources(state)?;
    let mut roots: Vec<&str> = plan
        .steps
        .iter()
        .filter_map(|s| s.root.as_deref())
        .collect();
    roots.sort_unstable();
    roots.dedup();
    for (i, root) in roots.iter().enumerate() {
        if existing
            .iter()
            .any(|s| overlap(Path::new(root), Path::new(&s.location)))
        {
            return Err(refuse(format!(
                "{root} is, holds or sits inside a library folder, so it cannot be linked. Copy its games instead."
            )));
        }
        if folder
            .as_ref()
            .is_some_and(|(_, f)| overlap(Path::new(root), f))
            || roots[..i]
                .iter()
                .any(|other| overlap(Path::new(root), Path::new(other)))
        {
            return Err(refuse(
                "The folders to link and the library folder must be apart from each other.",
            ));
        }
    }
    Ok(plan)
}

fn new_source(state: &HostState, folder: &Path) -> Result<LibrarySourceConfig, TauError> {
    let name = folder
        .file_name()
        .map_or_else(|| "Library".into(), |n| n.to_string_lossy().into_owned());
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let source = LibrarySourceConfig {
        id: format!("local-{slug}-{:x}", unique()),
        kind: LibrarySourceKind::LocalVault,
        name,
        location: folder.to_string_lossy().into_owned(),
        enabled: true,
        capabilities: LibrarySourceCapabilities {
            offline_available: true,
            supports_collections: true,
            supports_saves_sync: true,
            requires_auth: false,
        },
    };
    state.store.library_source_upsert(&source).map_err(io)?;
    Ok(source)
}

fn record(
    rules: &IntakeRules,
    source_id: &str,
    rel: &str,
    path: &Path,
    system: Option<&str>,
    sha256: &str,
) -> VaultItemRecord {
    let bytes = fs::metadata(path).map_or(0, |m| m.len());
    let scan = tau_providers::ScanRules {
        catalog: rules.catalog.clone(),
        ..Default::default()
    };
    let header = evaluate(&scan, rel, path, bytes).header;
    let title = Path::new(rel)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel.to_string());
    VaultItemRecord {
        source_id: source_id.to_string(),
        system_file: filetypes::is_system_file(rel),
        rel_path: rel.to_string(),
        platform_id: system.map(platforms::canonical_id),
        title,
        canonical_title: None,
        region: header.as_ref().and_then(|h| h.region_hint.clone()),
        bytes,
        hash_method: None,
        raw_crc32: None,
        raw_sha256: Some(sha256.to_string()),
        normalized_crc32: None,
        normalized_sha256: None,
        dat_verified: false,
        updated_at_unix: unix_now(),
        internal_id: header.as_ref().and_then(|h| h.internal_id.clone()),
        internal_title: header.and_then(|h| h.internal_title),
        parent_rel_path: None,
        mod_label: None,
        is_recognized: system.is_some(),
    }
}

/// The files of a review a game database could place or name, with their places in it.
fn subjects(state: &HostState, found: &[Found]) -> Result<(Vec<(u32, Subject)>, u32), TauError> {
    let rules = filetype_cmds::rules(state, "")?;
    let mut out = Vec::new();
    let mut without = 0;
    for f in found.iter().filter(|f| {
        matches!(f.group, Group::Certain | Group::Likely | Group::NeedsYou)
            // What the user said, or a database already did, stays.
            && !matches!(f.why, Why::Chosen | Why::Database)
    }) {
        let path = PathBuf::from(&f.path);
        if !path.is_file() {
            continue;
        }
        let systems = gamedb_cmds::could_be(&rules, &f.rel, f.system.as_deref(), &path);
        if systems.is_empty() {
            without += 1;
        } else {
            let current = f.system.clone();
            out.push((
                f.id,
                Subject {
                    path,
                    prints: None,
                    systems,
                    current,
                },
            ));
        }
    }
    Ok((out, without))
}

pub fn database_plan(
    state: &HostState,
    cache: &Path,
    found: &[Found],
) -> Result<DatabasePlan, TauError> {
    let (subjects, without) = subjects(state, found)?;
    Ok(gamedb_cmds::needs(
        state,
        cache,
        subjects.iter().map(|(_, s)| s),
        without,
    ))
}

/// Matches the files of a review and puts each match in the Certain group. Gives what was matched, by file.
pub fn database_check(
    state: &HostState,
    cache: &Path,
    found: &mut [Found],
    refresh: bool,
    fetch: impl Fn(DatabaseConsent, &Path, &DbFile) -> Result<PathBuf, TauError>,
) -> Result<(DatabaseReport, BTreeMap<u32, Recorded>), TauError> {
    let (subjects, _) = subjects(state, found)?;
    let mut report = DatabaseReport::default();
    let only: Vec<&Subject> = subjects.iter().map(|(_, s)| s).collect();
    let results = gamedb_cmds::check(state, cache, &only, refresh, fetch, &mut report)?;
    let mut matched = BTreeMap::new();
    for ((id, _), result) in subjects.iter().zip(results) {
        let (Some(result), Some(f)) = (result, found.iter_mut().find(|f| f.id == *id)) else {
            continue;
        };
        if f.system.as_deref() != Some(result.system.as_str()) {
            report.refiled += 1;
        }
        f.system = Some(result.system.clone());
        f.group = Group::Certain;
        f.why = Why::Database;
        f.detail = Some(result.title.clone());
        report.matched += 1;
        report.matches.push(gamedb_cmds::DatabaseMatch {
            rel_path: f.rel.clone(),
            title: result.title.clone(),
            platform_id: result.system.clone(),
            set: result.set.clone(),
        });
        matched.insert(*id, result);
    }
    Ok((report, matched))
}

/// Keeps a database's word with the file where it now lies.
fn keep_match(
    state: &HostState,
    source_id: &str,
    rel: &str,
    path: &Path,
    mut found: Recorded,
) -> Result<(), TauError> {
    if let Ok(meta) = fs::metadata(path) {
        found.bytes = meta.len();
        found.modified = modified_unix(&meta);
    }
    state
        .store
        .database_match_set(source_id, rel, &found)
        .map_err(io)?;
    state
        .store
        .vault_update_internal_meta(source_id, rel, None, None, Some(&found.title), None, true)
        .map_err(io)
}

fn has_item(state: &HostState, source_id: &str, rel: &str) -> Result<bool, TauError> {
    Ok(state
        .store
        .vault_list_items(None, None)
        .map_err(io)?
        .iter()
        .any(|i| i.source_id == source_id && i.rel_path == rel))
}

/// Carries out the plan these decisions give, if it is still the one the user saw.
pub fn execute(
    state: &HostState,
    found: &[Found],
    decisions: &[Decision],
    destination: Option<&Destination>,
    token: &str,
    matched: &BTreeMap<u32, Recorded>,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<ImportReport, TauError> {
    let plan = make_plan(state, found, decisions, destination)?;
    if plan.token != token {
        return Err(TauError {
            code: ErrorCode::SourceChangedSincePlan,
            message: "Something changed since you looked. Check the plan again.".into(),
        });
    }
    let by_id: BTreeMap<u32, &Found> = found.iter().map(|f| (f.id, f)).collect();
    for step in &plan.steps {
        let f = by_id[&step.id];
        let now = fs::metadata(&step.from).ok();
        if !now.is_some_and(|m| m.len() == f.bytes && modified_unix(&m) == f.modified) {
            return Err(TauError {
                code: ErrorCode::SourceChangedSincePlan,
                message: format!("{} changed since you looked. Look again.", step.from),
            });
        }
    }
    let rules = rules(state)?;
    let id = format!("import-{:x}", unique());
    let mut job = Job::default();
    let mut report = ImportReport {
        job: id.clone(),
        ..ImportReport::default()
    };
    save(state, &id, &job)?;

    let library = match (&plan.destination, &plan.folder) {
        (Some(Destination::Library(source)), Some(folder)) => {
            Some((source.clone(), PathBuf::from(folder)))
        }
        (Some(Destination::NewFolder(_)), Some(folder)) => {
            let folder = PathBuf::from(folder);
            if !folder.exists() {
                fs::create_dir_all(&folder).map_err(io)?;
                job.folders.push(slashed(&folder));
            }
            let source = new_source(state, &folder)?;
            job.created.push(source.id.clone());
            save(state, &id, &job)?;
            Some((source.id, folder))
        }
        _ => None,
    };
    let mut linked: BTreeMap<String, String> = BTreeMap::new();
    for root in plan.steps.iter().filter_map(|s| s.root.as_ref()) {
        if !linked.contains_key(root) {
            let source = new_source(state, Path::new(root))?;
            job.created.push(source.id.clone());
            linked.insert(root.clone(), source.id);
            save(state, &id, &job)?;
        }
    }
    // Kept out before anything is listed, so a scan in between cannot take in what the user left.
    for out in &plan.kept_out {
        if let Some(source) = linked.get(&out.root) {
            state
                .store
                .kept_out_set(source, &out.rel_path, true)
                .map_err(io)?;
            job.kept_out.push((source.clone(), out.rel_path.clone()));
        }
    }
    save(state, &id, &job)?;

    let total = plan.steps.len();
    for (done, step) in plan.steps.iter().enumerate() {
        progress(done, total);
        let f = by_id[&step.id];
        let source = Path::new(&step.from);
        let place = match step.handling {
            Handling::Link => {
                let Some(source_id) = step.root.as_ref().and_then(|r| linked.get(r)) else {
                    continue;
                };
                let sha = sha256_file_if_exists(source).2.unwrap_or_default();
                Some((
                    source_id.clone(),
                    step.to.clone(),
                    source.to_path_buf(),
                    sha,
                    false,
                ))
            }
            handling => {
                let Some((source_id, folder)) = &library else {
                    continue;
                };
                let (sub, name) = step.to.rsplit_once('/').unwrap_or(("", &step.to));
                let target = folder.join(sub);
                // On record before the file lands, so an interrupted import can still be taken back.
                job.entries.push(Entry {
                    handling,
                    from: step.from.clone(),
                    source_id: source_id.clone(),
                    rel: step.to.clone(),
                    sha256: sha256_file_if_exists(source).2.unwrap_or_default(),
                    wrote: !step.already,
                    record: false,
                    choice: false,
                    undone: false,
                });
                save(state, &id, &job)?;
                let placed = if handling == Handling::Move {
                    transfer::move_into(source, &target, name)
                } else {
                    transfer::copy_into(source, &target, name)
                };
                job.entries.pop();
                match placed {
                    Ok(p) => {
                        let rel = if sub.is_empty() {
                            p.name.clone()
                        } else {
                            format!("{sub}/{}", p.name)
                        };
                        let path = folder.join(&rel);
                        Some((source_id.clone(), rel, path, p.sha256, p.written))
                    }
                    Err(e) => {
                        report.failed.push(format!("{}: {e}", step.from));
                        save(state, &id, &job)?;
                        None
                    }
                }
            }
        };
        let Some((source_id, rel, path, sha, wrote)) = place else {
            continue;
        };
        let mut entry = Entry {
            handling: step.handling,
            from: step.from.clone(),
            source_id: source_id.clone(),
            rel: rel.clone(),
            sha256: sha.clone(),
            wrote,
            record: false,
            choice: false,
            undone: false,
        };
        // Saves and pictures travel with a game but are not games themselves.
        if f.why != Why::Companion && !has_item(state, &source_id, &rel)? {
            // A database's word is kept as that, not as something the user said.
            let database = matched
                .get(&step.id)
                .filter(|m| step.system.as_deref() == Some(m.system.as_str()));
            if step.remember
                && database.is_none()
                && let Some(system) = &step.system
            {
                state
                    .store
                    .file_system_choice_set(&source_id, &rel, Some(system))
                    .map_err(io)?;
                entry.choice = true;
            }
            state
                .store
                .vault_upsert_item(&record(
                    &rules,
                    &source_id,
                    &rel,
                    &path,
                    step.system.as_deref(),
                    &sha,
                ))
                .map_err(io)?;
            entry.record = true;
            if let Some(found) = database {
                keep_match(state, &source_id, &rel, &path, found.clone())?;
            }
        }
        match step.handling {
            Handling::Link => report.linked += 1,
            _ if !wrote => report.already += 1,
            Handling::Copy => report.copied += 1,
            Handling::Move => report.moved += 1,
        }
        if !report.sources.contains(&source_id) {
            report.sources.push(source_id);
        }
        job.entries.push(entry);
        save(state, &id, &job)?;
    }
    // What the user said about a file holds if they look at it again.
    for d in decisions {
        if let (Some(system), Some(f)) = (&d.system, by_id.get(&d.id)) {
            let json = serde_json::to_string(&platforms::canonical_id(system)).map_err(io)?;
            state.store.kv_set(ANSWERS, &f.path, &json).map_err(io)?;
        }
    }
    for source in sources(state)?.iter().filter(|s| report.sources.contains(&s.id)) {
        filetype_cmds::discs_refresh(state, source)?;
    }
    progress(total, total);
    Ok(report)
}

/// Takes an import back where that is still safe: only unchanged files, and only into free places.
pub fn undo(state: &HostState, id: &str) -> Result<UndoReport, TauError> {
    let json = state
        .store
        .import_job(id)
        .map_err(io)?
        .ok_or_else(|| refuse("That import is no longer known."))?;
    let mut job: Job = serde_json::from_str(&json).map_err(io)?;
    let folders: BTreeMap<String, PathBuf> = sources(state)?
        .into_iter()
        .map(|s| (s.id, PathBuf::from(s.location)))
        .collect();
    let mut report = UndoReport::default();
    for i in (0..job.entries.len()).rev() {
        let entry = job.entries[i].clone();
        if entry.undone {
            continue;
        }
        let Some(folder) = folders.get(&entry.source_id) else {
            job.entries[i].undone = true;
            continue;
        };
        let path = folder.join(&entry.rel);
        if entry.handling == Handling::Link {
            report.unlinked += 1;
        } else if entry.wrote {
            if sha256_file_if_exists(&path).2.as_deref() != Some(&entry.sha256) {
                report
                    .left
                    .push(format!("{}: changed or gone since the import", entry.rel));
                continue;
            }
            if entry.handling == Handling::Move {
                let from = Path::new(&entry.from);
                let (Some(dir), Some(name)) = (from.parent(), from.file_name()) else {
                    continue;
                };
                if fs::symlink_metadata(from).is_ok() {
                    report.left.push(format!(
                        "{}: something else is at {} now",
                        entry.rel, entry.from
                    ));
                    continue;
                }
                if let Err(e) = transfer::move_into(&path, dir, &name.to_string_lossy()) {
                    report.left.push(format!("{}: {e}", entry.rel));
                    continue;
                }
                report.restored += 1;
            } else {
                // An import can be undone long afterwards, when the file it copied may be gone.
                if sha256_file_if_exists(Path::new(&entry.from)).2.as_deref() != Some(&entry.sha256) {
                    report.left.push(format!(
                        "{}: the original is gone or changed, so this copy stays",
                        entry.rel
                    ));
                    continue;
                }
                if let Err(e) = fs::remove_file(&path) {
                    report.left.push(format!("{}: {e}", entry.rel));
                    continue;
                }
                report.removed += 1;
            }
            // Folders the import made and left empty go too.
            let mut dir = path.parent();
            while let Some(d) = dir.filter(|d| *d != folder.as_path()) {
                if fs::remove_dir(d).is_err() {
                    break;
                }
                dir = d.parent();
            }
        }
        if entry.record {
            state
                .store
                .vault_delete_item_and_unlink_children(&entry.source_id, &entry.rel)
                .map_err(io)?;
        }
        if entry.choice {
            state
                .store
                .file_system_choice_set(&entry.source_id, &entry.rel, None)
                .map_err(io)?;
        }
        job.entries[i].undone = true;
        save(state, id, &job)?;
    }
    if report.left.is_empty() {
        for (source, rel) in std::mem::take(&mut job.kept_out) {
            state.store.kept_out_set(&source, &rel, false).map_err(io)?;
        }
        let items = state.store.vault_list_items(None, None).map_err(io)?;
        for source in std::mem::take(&mut job.created) {
            let linked = job
                .entries
                .iter()
                .any(|e| e.source_id == source && e.handling == Handling::Link);
            if linked || !items.iter().any(|i| i.source_id == source) {
                state.store.library_source_delete(&source).map_err(io)?;
            }
        }
        for folder in std::mem::take(&mut job.folders) {
            let _ = fs::remove_dir(folder);
        }
    }
    save(state, id, &job)?;
    Ok(report)
}

/// The newest imports, without those that took in nothing.
pub fn past(state: &HostState) -> Result<Vec<PastImport>, TauError> {
    const SHOWN: u32 = 50;
    let names: BTreeMap<String, String> = sources(state)?
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();
    let mut out = Vec::new();
    for (id, created_at, json) in state.store.import_jobs(SHOWN).map_err(io)? {
        let Ok(job) = serde_json::from_str::<Job>(&json) else {
            continue;
        };
        let of = |handling| {
            job.entries
                .iter()
                .filter(|e| e.handling == handling && (e.wrote || e.record))
                .count() as u32
        };
        let import = PastImport {
            job: id,
            created_at,
            copied: of(Handling::Copy),
            moved: of(Handling::Move),
            linked: of(Handling::Link),
            libraries: job
                .entries
                .iter()
                .map(|e| e.source_id.as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .filter_map(|id| names.get(id).cloned())
                .collect(),
            remaining: job.entries.iter().filter(|e| !e.undone).count() as u32,
        };
        if import.copied + import.moved + import.linked > 0 {
            out.push(import);
        }
    }
    Ok(out)
}

/// One review: what was found, and what game databases said about it.
#[derive(Clone, Default)]
struct Look {
    found: Arc<Vec<Found>>,
    matched: Arc<BTreeMap<u32, Recorded>>,
}

type Looks = Mutex<HashMap<String, Look>>;

fn looks() -> &'static Looks {
    static LOOKS: OnceLock<Looks> = OnceLock::new();
    LOOKS.get_or_init(Looks::default)
}

fn cancels() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static CANCELS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    CANCELS.get_or_init(Default::default)
}

fn look_of(session: &str) -> Result<Look, TauError> {
    looks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(session)
        .cloned()
        .ok_or_else(|| refuse("Look through the files again."))
}

#[derive(Clone, serde::Serialize)]
struct Progress<'a> {
    session: &'a str,
    done: usize,
    total: usize,
}

fn reporter<'a>(app: &'a tauri::AppHandle, session: &'a str) -> impl FnMut(usize, usize) + 'a {
    let mut last: Option<Instant> = None;
    move |done, total| {
        if done == total || last.is_none_or(|t| t.elapsed().as_millis() >= 100) {
            last = Some(Instant::now());
            let _ = app.emit(
                "tau://import-progress",
                Progress {
                    session,
                    done,
                    total,
                },
            );
        }
    }
}

#[tauri::command(async)]
pub fn import_scan(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    session: String,
    paths: Vec<String>,
) -> Result<ImportScan, TauError> {
    let cancel = Arc::new(AtomicBool::new(false));
    cancels()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(session.clone(), Arc::clone(&cancel));
    let result = look(
        &state,
        &paths,
        &|| !cancel.load(Ordering::Relaxed),
        &mut reporter(&app, &session),
    );
    cancels()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&session);
    let found = result?;
    let mut kept = looks().lock().unwrap_or_else(|e| e.into_inner());
    // One review is open at a time.
    kept.clear();
    let look = Look {
        found: Arc::new(found.clone()),
        ..Look::default()
    };
    kept.insert(session.clone(), look);
    Ok(ImportScan { session, found })
}

#[tauri::command]
pub fn import_cancel(session: String) {
    if let Some(cancel) = cancels()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&session)
    {
        cancel.store(true, Ordering::Relaxed);
    }
}

#[tauri::command(async)]
pub fn import_plan(
    state: tauri::State<'_, HostState>,
    session: String,
    decisions: Vec<Decision>,
    destination: Option<Destination>,
) -> Result<ImportPlan, TauError> {
    make_plan(
        &state,
        &look_of(&session)?.found,
        &decisions,
        destination.as_ref(),
    )
}

#[tauri::command(async)]
pub fn import_execute(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    session: String,
    decisions: Vec<Decision>,
    destination: Option<Destination>,
    token: String,
) -> Result<ImportReport, TauError> {
    let look = look_of(&session)?;
    execute(
        &state,
        &look.found,
        &decisions,
        destination.as_ref(),
        &token,
        &look.matched,
        &mut reporter(&app, &session),
    )
}

#[tauri::command(async)]
pub fn import_database_plan(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    session: String,
) -> Result<DatabasePlan, TauError> {
    database_plan(
        &state,
        &gamedb_cmds::cache_root(&app)?,
        &look_of(&session)?.found,
    )
}

#[derive(serde::Serialize)]
pub struct ImportCheck {
    pub report: DatabaseReport,
    pub found: Vec<Found>,
}

#[tauri::command(async)]
pub fn import_database_check(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    session: String,
    refresh: bool,
) -> Result<ImportCheck, TauError> {
    let look = look_of(&session)?;
    let mut found = look.found.to_vec();
    let (report, matched) = database_check(
        &state,
        &gamedb_cmds::cache_root(&app)?,
        &mut found,
        refresh,
        tau_net::gamedb::download,
    )?;
    let mut all = (*look.matched).clone();
    all.extend(matched);
    let next = Look {
        found: Arc::new(found.clone()),
        matched: Arc::new(all),
    };
    looks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(session, next);
    Ok(ImportCheck { report, found })
}

#[tauri::command(async)]
pub fn import_past(state: tauri::State<'_, HostState>) -> Result<Vec<PastImport>, TauError> {
    past(&state)
}

#[tauri::command(async)]
pub fn import_undo(
    state: tauri::State<'_, HostState>,
    job: String,
) -> Result<UndoReport, TauError> {
    undo(&state, &job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::{intake::Group, staging::ApprovedTempRoot};
    use tau_host::HostStore;
    use tau_providers::LocalVaultAdapter;

    fn put(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn state() -> HostState {
        HostState::new(HostStore::open_in_memory().unwrap())
    }

    fn scan(state: &HostState, paths: &[&Path]) -> Vec<Found> {
        let paths: Vec<String> = paths.iter().map(|p| slashed(p)).collect();
        look(state, &paths, &|| true, &mut |_, _| {}).unwrap()
    }

    fn take(found: &[Found], end: &str, handling: Handling, system: Option<&str>) -> Decision {
        Decision {
            id: found.iter().find(|f| f.path.ends_with(end)).unwrap().id,
            handling,
            system: system.map(str::to_string),
        }
    }

    fn carry_out(
        state: &HostState,
        found: &[Found],
        decisions: &[Decision],
        destination: Option<&Destination>,
    ) -> ImportReport {
        let plan = make_plan(state, found, decisions, destination).unwrap();
        assert!(plan.refused.is_empty(), "{:?}", plan.refused);
        execute(
            state,
            found,
            decisions,
            destination,
            &plan.token,
            &BTreeMap::new(),
            &mut |_, _| {},
        )
        .unwrap()
    }

    fn items(state: &HostState) -> Vec<(String, Option<String>)> {
        let mut out: Vec<_> = state
            .store
            .vault_list_items(None, None)
            .unwrap()
            .into_iter()
            .map(|i| (i.rel_path, i.platform_id))
            .collect();
        out.sort();
        out
    }

    fn files(root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for e in fs::read_dir(folder).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    folders.push(e.path());
                } else {
                    out.push(slashed(e.path().strip_prefix(root).unwrap()));
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn past_imports_are_listed_and_undoing_one_later_never_removes_the_only_copy() {
        let root = ApprovedTempRoot::new_in_system_temp("import-past").unwrap();
        let (inbox, library) = (root.path().join("inbox"), root.path().join("My Games"));
        put(&inbox, "Mario.gb", "mario");
        put(&inbox, "Zelda.gb", "zelda");
        let state = state();
        let found = scan(&state, &[&inbox]);
        let decisions = [
            take(&found, "Mario.gb", Handling::Copy, None),
            take(&found, "Zelda.gb", Handling::Copy, None),
        ];
        let destination = Destination::NewFolder(slashed(&library));
        let report = carry_out(&state, &found, &decisions, Some(&destination));
        let listed = past(&state).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].job.as_str(), listed[0].copied, listed[0].remaining),
            (report.job.as_str(), 2, 2)
        );
        assert_eq!(listed[0].libraries.len(), 1);

        // Long after, one original was thrown away.
        fs::remove_file(inbox.join("Mario.gb")).unwrap();
        let undone = undo(&state, &report.job).unwrap();
        assert_eq!((undone.removed, undone.left.len()), (1, 1));
        assert_eq!(files(&library), ["gb/Mario.gb"]);
        assert_eq!(items(&state).len(), 1, "it stays in the library");
        assert_eq!(past(&state).unwrap()[0].remaining, 1);
        // With the original back, the rest can be undone.
        put(&inbox, "Mario.gb", "mario");
        undo(&state, &report.job).unwrap();
        assert_eq!(past(&state).unwrap()[0].remaining, 0);
    }

    #[test]
    fn a_new_library_takes_copies_and_moves_and_can_be_undone() {
        let root = ApprovedTempRoot::new_in_system_temp("import-new").unwrap();
        let (inbox, library) = (root.path().join("inbox"), root.path().join("My Games"));
        put(&inbox, "a/Mario.gb", "mario");
        put(&inbox, "a/Mario.sav", "save");
        put(&inbox, "b/Mario.gb", "another");
        put(&inbox, "notes.docx", "notes");
        let before = files(&inbox);
        let state = state();
        let found = scan(&state, &[&inbox]);
        let decisions = [
            take(&found, "a/Mario.gb", Handling::Copy, None),
            take(&found, "b/Mario.gb", Handling::Move, None),
        ];
        let destination = Destination::NewFolder(slashed(&library));
        let report = carry_out(&state, &found, &decisions, Some(&destination));
        assert_eq!(
            (report.copied, report.moved, report.failed.len()),
            (2, 1, 0)
        );
        assert_eq!(
            files(&library),
            ["gb/Mario (2).gb", "gb/Mario.gb", "gb/Mario.sav"]
        );
        assert_eq!(
            items(&state),
            [
                ("gb/Mario (2).gb".into(), Some("gb".into())),
                ("gb/Mario.gb".into(), Some("gb".into()))
            ],
            "a save travels along but is no game"
        );
        assert_eq!(files(&inbox), ["a/Mario.gb", "a/Mario.sav", "notes.docx"]);
        let again = scan(&state, &[&inbox]);
        assert!(
            again
                .iter()
                .any(|f| f.path.ends_with("a/Mario.gb") && f.group == Group::AlreadyHave)
        );

        let undone = undo(&state, &report.job).unwrap();
        assert_eq!(
            (undone.removed, undone.restored, undone.left.len()),
            (2, 1, 0)
        );
        assert_eq!(files(&inbox), before);
        assert!(items(&state).is_empty());
        assert!(sources(&state).unwrap().is_empty());
        assert!(!library.exists(), "the folder the import made is gone");
    }

    #[test]
    fn a_folder_linked_in_place_lists_only_what_was_taken_even_after_a_rescan() {
        let root = ApprovedTempRoot::new_in_system_temp("import-link").unwrap();
        let (inbox, library) = (root.path().join("inbox"), root.path().join("library"));
        put(&inbox, "Zelda.nes", "zelda");
        put(&inbox, "Tetris.gb", "tetris");
        put(&inbox, "Skip.gb", "skip");
        put(&inbox, "odd/dump.bin", "dump");
        fs::create_dir_all(&library).unwrap();
        let state = state();
        let found = scan(&state, &[&inbox]);
        let decisions = [
            take(&found, "Zelda.nes", Handling::Link, None),
            take(&found, "dump.bin", Handling::Link, Some("genesis")),
            take(&found, "Tetris.gb", Handling::Copy, None),
        ];
        let destination = Destination::NewFolder(slashed(&library));
        let before = files(&inbox);
        let report = carry_out(&state, &found, &decisions, Some(&destination));
        assert_eq!((report.linked, report.copied), (2, 1));
        assert_eq!(
            files(&inbox),
            before,
            "linking and copying change nothing there"
        );
        let linked = sources(&state)
            .unwrap()
            .into_iter()
            .find(|s| s.name == "inbox")
            .unwrap();
        let rules = filetype_cmds::rules(&state, &linked.id).unwrap();
        let mut rescanned: Vec<(String, Option<String>)> = LocalVaultAdapter
            .list_items_with_progress(&linked, None, &rules, |_| {})
            .unwrap()
            .into_iter()
            .map(|i| (i.rel_path, i.platform_id))
            .collect();
        rescanned.sort();
        assert_eq!(
            rescanned,
            [
                ("Zelda.nes".into(), Some("nes".into())),
                ("odd/dump.bin".into(), Some("genesis".into()))
            ]
        );
        // Linking it again is refused: it is part of the library now.
        let again = scan(&state, &[&inbox]);
        let skip = [take(&again, "Skip.gb", Handling::Link, None)];
        assert!(make_plan(&state, &again, &skip, None).is_err());

        let undone = undo(&state, &report.job).unwrap();
        assert_eq!((undone.unlinked, undone.removed), (2, 1));
        assert!(sources(&state).unwrap().is_empty());
        assert_eq!(files(&inbox), before);
    }

    #[test]
    fn nothing_happens_if_a_file_changed_and_undo_leaves_what_the_user_changed() {
        let root = ApprovedTempRoot::new_in_system_temp("import-changed").unwrap();
        let (inbox, library) = (root.path().join("inbox"), root.path().join("library"));
        put(&inbox, "Mario.gb", "mario");
        let state = state();
        let found = scan(&state, &[&inbox]);
        let decisions = [take(&found, "Mario.gb", Handling::Move, None)];
        let destination = Destination::NewFolder(slashed(&library));
        let plan = make_plan(&state, &found, &decisions, Some(&destination)).unwrap();
        put(&inbox, "Mario.gb", "changed since");
        let refused = execute(
            &state,
            &found,
            &decisions,
            Some(&destination),
            &plan.token,
            &BTreeMap::new(),
            &mut |_, _| {},
        );
        assert!(refused.is_err());
        assert!(!library.exists() && sources(&state).unwrap().is_empty());

        let found = scan(&state, &[&inbox]);
        let decisions = [take(&found, "Mario.gb", Handling::Move, None)];
        let report = carry_out(&state, &found, &decisions, Some(&destination));
        put(&library, "gb/Mario.gb", "edited in the library");
        let undone = undo(&state, &report.job).unwrap();
        assert_eq!((undone.restored, undone.left.len()), (0, 1));
        assert_eq!(files(&library), ["gb/Mario.gb"]);
        assert_eq!(items(&state).len(), 1);
    }

    #[test]
    fn a_new_library_needs_an_empty_folder_of_its_own() {
        let root = ApprovedTempRoot::new_in_system_temp("import-dest").unwrap();
        put(root.path(), "inbox/Mario.gb", "mario");
        put(root.path(), "full/x.txt", "x");
        let state = state();
        let found = scan(&state, &[&root.path().join("inbox")]);
        let copy = [take(&found, "Mario.gb", Handling::Copy, None)];
        let full = Destination::NewFolder(slashed(&root.path().join("full")));
        assert!(make_plan(&state, &found, &copy, Some(&full)).is_err());
        assert!(make_plan(&state, &found, &copy, None).is_err());
    }

    #[test]
    fn a_database_match_in_a_review_files_and_names_the_import_without_becoming_a_choice() {
        let root = ApprovedTempRoot::new_in_system_temp("import-database").unwrap();
        let (inbox, library) = (root.path().join("inbox"), root.path().join("library"));
        let cache = root.path().join("cache");
        put(&inbox, "loose/a.dsk", "first game");
        let state = state();
        let config = tau_engine::enricher::EnricherConfig {
            use_game_databases: true,
            ..Default::default()
        };
        let config = serde_json::to_string(&config).unwrap();
        state
            .store
            .kv_set("library", "enricher_config", &config)
            .unwrap();
        let mut found = scan(&state, &[&inbox]);
        assert_eq!(found[0].group, Group::NeedsYou);
        assert_eq!(database_plan(&state, &cache, &found).unwrap().files, 1);
        let print = tau_engine::identity::fingerprints("first game".as_bytes()).unwrap()[0];
        let list = format!(
            "clrmamepro (\n)\ngame (\n name \"First\"\n rom ( name \"First.dsk\" size {} crc {:08X} )\n)\n",
            print.bytes, print.crc32
        );
        let fetch = |_: DatabaseConsent, dir: &Path, file: &DbFile| {
            let text = if file.name == "Amstrad - CPC" {
                list.as_str()
            } else {
                "clrmamepro (\n)\n"
            };
            tau_net::gamedb::keep(dir, file, text.as_bytes())
        };
        let (report, matched) = database_check(&state, &cache, &mut found, false, fetch).unwrap();
        assert_eq!((report.matched, report.refiled), (1, 1));
        assert_eq!(
            (found[0].group, found[0].why),
            (Group::Certain, Why::Database)
        );
        let decisions = [take(&found, "a.dsk", Handling::Copy, None)];
        let destination = Destination::NewFolder(slashed(&library));
        let plan = make_plan(&state, &found, &decisions, Some(&destination)).unwrap();
        let report = execute(
            &state,
            &found,
            &decisions,
            Some(&destination),
            &plan.token,
            &matched,
            &mut |_, _| {},
        )
        .unwrap();
        let source = &report.sources[0];
        let item = state.store.vault_list_items(None, None).unwrap().remove(0);
        assert_eq!(item.platform_id.as_deref(), Some("amstrad"));
        assert_eq!(item.canonical_title.as_deref(), Some("First"));
        assert!(state.store.file_system_choices(source).unwrap().is_empty());
        assert_eq!(state.store.database_matches(source).unwrap().len(), 1);
    }
}

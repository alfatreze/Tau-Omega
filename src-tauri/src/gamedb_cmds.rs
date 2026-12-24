//! Checking library files against game databases (D-041). The user turns it on, sees which lists would be downloaded,
//! and starts it. Files are matched on this computer; nothing about them is sent.

use crate::{ErrorCode, TauError, filetype_cmds, host_cmds::HostState, library_scan, vault_cmds};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use tau_engine::{
    archive,
    enricher::DatabaseConsent,
    filetypes,
    gamedb::{self, DbFile, Fingerprint, Recorded},
    identity,
    library_source::{LibrarySourceConfig, LibrarySourceKind, VaultItemRecord},
    platforms,
};
use tau_net::gamedb::cache_path;
use tau_providers::{ScanRules, modified_unix};

fn io(e: impl std::fmt::Display) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    }
}

/// A list the check would use.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DatabaseNeed {
    pub platform_id: String,
    pub set: String,
    pub name: String,
    pub approx_kb: u32,
    pub downloaded: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DatabasePlan {
    pub enabled: bool,
    pub files: u32,
    /// Files with no list that could know them.
    pub without_database: u32,
    pub databases: Vec<DatabaseNeed>,
}

/// What a list said about one file.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DatabaseMatch {
    pub rel_path: String,
    pub title: String,
    pub platform_id: String,
    pub set: String,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct DatabaseReport {
    pub matches: Vec<DatabaseMatch>,
    pub checked: u32,
    pub matched: u32,
    /// Matched files whose system changed.
    pub refiled: u32,
    /// Listed under more than one system, so left as they were.
    pub unsure: u32,
    pub downloaded: u32,
    pub failed: Vec<String>,
}

/// A file to be matched, and the systems it could belong to.
pub struct Subject {
    pub path: PathBuf,
    /// What the file is known by, when that was read before.
    pub prints: Option<Vec<Fingerprint>>,
    pub systems: BTreeSet<String>,
    /// The system it is filed under now.
    pub current: Option<String>,
}

struct Candidate {
    item: VaultItemRecord,
    subject: Subject,
}

struct Work {
    source: LibrarySourceConfig,
    rules: ScanRules,
    candidates: Vec<Candidate>,
    without_database: u32,
}

impl Work {
    fn subjects(&self) -> impl Iterator<Item = &Subject> + Clone {
        self.candidates.iter().map(|c| &c.subject)
    }
}

fn lists<'a>(subjects: impl Iterator<Item = &'a Subject>) -> BTreeSet<&'static DbFile> {
    subjects
        .flat_map(|c| &c.systems)
        .flat_map(|s| gamedb::files_for(s))
        .collect()
}

/// The systems a file could belong to: the one it is filed under and those that claim its type (for a ZIP, the types
/// inside it).
pub fn could_be(
    rules: &ScanRules,
    rel: &str,
    current: Option<&str>,
    path: &Path,
) -> BTreeSet<String> {
    let names = rules.inside(rel, path).unwrap_or_else(|| vec![rel.to_string()]);
    names
        .iter()
        .flat_map(|name| rules.catalog.claimants(&filetypes::extension_of(name)))
        .map(str::to_string)
        .chain(current.map(platforms::canonical_id))
        .filter(|s| gamedb::files_for(s).next().is_some())
        .collect()
}

/// The files of a source that have not been matched as they are now.
fn gather(state: &HostState, source_id: &str) -> Result<Work, TauError> {
    let source = state
        .store
        .library_source_list()
        .map_err(io)?
        .into_iter()
        .find(|s| s.id == source_id && s.kind == LibrarySourceKind::LocalVault)
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: "Choose a folder on this computer.".into(),
        })?;
    let mut rules = filetype_cmds::rules(state, &source.id)?;
    rules.facts = state.store.file_facts(&source.id).map_err(io)?;
    let mut candidates = Vec::new();
    let mut without_database = 0;
    for item in state.store.vault_list_items(None, None).map_err(io)? {
        if item.source_id != source.id {
            continue;
        }
        let path = Path::new(&source.location).join(&item.rel_path);
        if !path.is_file() || rules.known(&item.rel_path, &path).is_some() {
            continue;
        }
        let current = item.platform_id.clone();
        let systems = could_be(&rules, &item.rel_path, current.as_deref(), &path);
        if systems.is_empty() {
            without_database += 1;
        } else {
            let prints = rules
                .facts_for(&item.rel_path, &path)
                .and_then(|f| f.prints.clone());
            let subject = Subject {
                path,
                prints,
                systems,
                current,
            };
            candidates.push(Candidate { item, subject });
        }
    }
    Ok(Work {
        source,
        rules,
        candidates,
        without_database,
    })
}

/// What checking these files would use.
pub fn needs<'a>(
    state: &HostState,
    cache: &Path,
    subjects: impl Iterator<Item = &'a Subject> + Clone,
    without_database: u32,
) -> DatabasePlan {
    DatabasePlan {
        enabled: database_consent(state).is_some(),
        files: subjects.clone().count() as u32,
        without_database,
        databases: lists(subjects)
            .into_iter()
            .map(|f| DatabaseNeed {
                platform_id: f.system.into(),
                set: f.set.label().into(),
                name: f.name.into(),
                approx_kb: f.approx_kb,
                downloaded: cache_path(cache, f).is_file(),
            })
            .collect(),
    }
}

pub fn plan(state: &HostState, cache: &Path, source_id: &str) -> Result<DatabasePlan, TauError> {
    let work = gather(state, source_id)?;
    Ok(needs(state, cache, work.subjects(), work.without_database))
}

fn database_consent(state: &HostState) -> Option<DatabaseConsent> {
    vault_cmds::enricher_config(state).ok()?.database_consent()
}

/// What a file is known by: itself, or for a ZIP what its table says about the files inside.
fn prints(path: &Path) -> Vec<Fingerprint> {
    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    if filetypes::extension_of(&path.to_string_lossy()) == "zip" {
        return archive::zip_entries(file)
            .unwrap_or_default()
            .into_iter()
            .map(|e| Fingerprint {
                bytes: e.bytes,
                crc32: e.crc32,
            })
            .collect();
    }
    identity::fingerprints(file).unwrap_or_default()
}

fn turned_off() -> TauError {
    TauError {
        code: ErrorCode::InvalidPathReference,
        message: "Turn on game databases first.".into(),
    }
}

/// Downloads the lists that are missing (all of them again with `refresh`) and matches the files against them on this
/// computer. Gives, for each file, what the lists said; the counts go into `report`.
pub fn check(
    state: &HostState,
    cache: &Path,
    subjects: &[&Subject],
    refresh: bool,
    fetch: impl Fn(DatabaseConsent, &Path, &DbFile) -> Result<PathBuf, TauError>,
    report: &mut DatabaseReport,
) -> Result<Vec<Option<Recorded>>, TauError> {
    let consent = database_consent(state).ok_or_else(turned_off)?;
    let hashed: Vec<(Vec<Fingerprint>, (u64, i64))> = subjects
        .iter()
        .map(|c| {
            let seen = fs::metadata(&c.path)
                .map(|m| (m.len(), modified_unix(&m)))
                .unwrap_or_default();
            (c.prints.clone().unwrap_or_else(|| prints(&c.path)), seen)
        })
        .collect();
    report.checked = hashed.iter().filter(|(p, _)| !p.is_empty()).count() as u32;
    let wanted: BTreeSet<Fingerprint> = hashed.iter().flat_map(|(p, _)| p).copied().collect();

    // The hits of every list, with the list they came from. No-Intro sorts first, so its titles win.
    let mut hits: BTreeMap<Fingerprint, Vec<(&'static DbFile, gamedb::Hit)>> = BTreeMap::new();
    let mut files: Vec<&DbFile> = lists(subjects.iter().copied()).into_iter().collect();
    files.sort_by_key(|f| (f.set, f.name));
    for file in files {
        let mut path = cache_path(cache, file);
        if refresh || !path.is_file() {
            match fetch(consent, cache, file) {
                Ok(new) => {
                    path = new;
                    report.downloaded += 1;
                }
                Err(e) => {
                    report.failed.push(e.message);
                    if !path.is_file() {
                        continue;
                    }
                }
            }
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        for hit in gamedb::find(&String::from_utf8_lossy(&bytes), &wanted) {
            hits.entry(hit.fingerprint).or_default().push((file, hit));
        }
    }

    Ok(subjects
        .iter()
        .zip(hashed)
        .map(|(subject, (prints, (bytes, modified)))| {
            let found: Vec<&(&DbFile, gamedb::Hit)> = prints
                .iter()
                .filter_map(|p| hits.get(p))
                .flatten()
                .filter(|(f, _)| subject.systems.contains(f.system))
                .collect();
            if found.is_empty() {
                return None;
            }
            let systems: BTreeSet<&str> = found.iter().map(|(f, _)| f.system).collect();
            let Some(system) = gamedb::decide(&systems, subject.current.as_deref()) else {
                report.unsure += 1;
                return None;
            };
            let (file, hit) = found.iter().find(|(f, _)| f.system == system)?;
            Some(Recorded {
                system: system.to_string(),
                title: hit.title.clone(),
                rom_name: hit.rom_name.clone(),
                set: file.set.label().to_string(),
                bytes,
                modified,
            })
        })
        .collect())
}

/// Checks the files of a library folder and files and names those found.
pub fn run(
    state: &HostState,
    cache: &Path,
    source_id: &str,
    refresh: bool,
    fetch: impl Fn(DatabaseConsent, &Path, &DbFile) -> Result<PathBuf, TauError>,
) -> Result<DatabaseReport, TauError> {
    let mut work = gather(state, source_id)?;
    // Nothing is read before the user has turned this on.
    if database_consent(state).is_none() {
        return Err(turned_off());
    }
    let mut facts = std::mem::take(&mut work.rules.facts);
    let mut new = Vec::new();
    for c in work.candidates.iter_mut().filter(|c| c.subject.prints.is_none()) {
        let taken = prints(&c.subject.path);
        if !taken.is_empty() {
            let (rel, path) = (&c.item.rel_path, &c.subject.path);
            if library_scan::note_only(&mut facts, rel, path, |f| {
                f.prints = Some(taken.clone());
            }) {
                new.push(rel.clone());
            }
        }
        c.subject.prints = Some(taken);
    }
    let new = new.iter().filter_map(|rel| facts.get_key_value(rel));
    state
        .store
        .file_facts_save(&work.source.id, new, false)
        .map_err(io)?;
    let mut report = DatabaseReport::default();
    let subjects: Vec<&Subject> = work.subjects().collect();
    let results = check(state, cache, &subjects, refresh, fetch, &mut report)?;
    for (candidate, found) in work.candidates.into_iter().zip(results) {
        if let Some(found) = found {
            record(
                state,
                &work.source,
                &work.rules,
                candidate.item,
                found,
                &mut report,
            )?;
        }
    }
    Ok(report)
}

fn record(
    state: &HostState,
    source: &LibrarySourceConfig,
    rules: &ScanRules,
    mut item: VaultItemRecord,
    found: Recorded,
    report: &mut DatabaseReport,
) -> Result<(), TauError> {
    state
        .store
        .database_match_set(&source.id, &item.rel_path, &found)
        .map_err(io)?;
    report.matched += 1;
    report.matches.push(DatabaseMatch {
        rel_path: item.rel_path.clone(),
        title: found.title.clone(),
        platform_id: found.system.clone(),
        set: found.set.clone(),
    });
    let mut rules = rules.clone();
    rules.matches.insert(item.rel_path.clone(), found.clone());
    let before = item.platform_id.clone();
    filetype_cmds::settle(state, &rules, source, &mut item)?;
    if item.platform_id != before {
        report.refiled += 1;
    }
    // Where the user filed the file somewhere else, the database's name for it does not apply.
    if item.platform_id.as_deref() == Some(found.system.as_str()) {
        state
            .store
            .vault_update_internal_meta(
                &source.id,
                &item.rel_path,
                None,
                None,
                Some(&found.title),
                None,
                true,
            )
            .map_err(io)?;
    }
    Ok(())
}

pub fn cache_root(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    use tauri::Manager as _;
    app.path().app_cache_dir().map_err(io)
}

#[tauri::command(async)]
pub fn game_database_plan(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    source_id: String,
) -> Result<DatabasePlan, TauError> {
    plan(&state, &cache_root(&app)?, &source_id)
}

#[tauri::command(async)]
pub fn game_database_check(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    source_id: String,
    refresh: bool,
) -> Result<DatabaseReport, TauError> {
    run(
        &state,
        &cache_root(&app)?,
        &source_id,
        refresh,
        tau_net::gamedb::download,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::{enricher::EnricherConfig, staging::ApprovedTempRoot};
    use tau_host::HostStore;

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn library(root: &Path, files: &[(&str, &[u8])]) -> HostState {
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v",
            "location": root.to_string_lossy(), "enabled": true,
            "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        state.store.library_source_upsert(&source).unwrap();
        for (rel, bytes) in files {
            put(root, rel, bytes);
            let rules = filetype_cmds::rules(&state, "s").unwrap();
            let system = rules.catalog.resolve(rel, None, &rules.choices).system;
            let item: VaultItemRecord = serde_json::from_value(serde_json::json!({
                "source_id": "s", "rel_path": rel, "platform_id": system, "title": rel,
                "canonical_title": null, "region": null, "bytes": bytes.len(),
                "hash_method": null, "raw_crc32": null, "raw_sha256": null,
                "normalized_crc32": null, "normalized_sha256": null,
                "dat_verified": false, "updated_at_unix": 0
            }))
            .unwrap();
            state.store.vault_upsert_item(&item).unwrap();
        }
        state
    }

    fn turn_on(state: &HostState) {
        let config = EnricherConfig {
            use_game_databases: true,
            ..EnricherConfig::default()
        };
        state
            .store
            .kv_set(
                "library",
                "enricher_config",
                &serde_json::to_string(&config).unwrap(),
            )
            .unwrap();
    }

    fn list(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut text = String::from("clrmamepro (\n)\n");
        for (name, bytes) in entries {
            let print = identity::fingerprints(*bytes).unwrap()[0];
            text += &format!(
                "game (\n name \"{name}\"\n rom ( name \"{name}.dsk\" size {} crc {:08X} )\n)\n",
                print.bytes, print.crc32
            );
        }
        text.into_bytes()
    }

    fn item(state: &HostState, rel: &str) -> VaultItemRecord {
        state
            .store
            .vault_list_items(None, None)
            .unwrap()
            .into_iter()
            .find(|i| i.rel_path == rel)
            .unwrap()
    }

    #[test]
    fn nothing_is_downloaded_until_turned_on_and_then_only_what_the_files_could_need() {
        let root = ApprovedTempRoot::new_in_system_temp("gamedb-plan").unwrap();
        let state = library(
            root.path(),
            &[("loose/a.dsk", b"one"), ("notes/b.qqq", b"two")],
        );
        let cache = root.path().join("cache");
        let before = plan(&state, &cache, "s").unwrap();
        assert!(!before.enabled);
        assert_eq!((before.files, before.without_database), (1, 1));
        assert!(before.databases.iter().any(|d| d.name == "Amstrad - CPC"));
        assert!(!before.databases.iter().any(|d| d.platform_id == "gba"));
        let refused = run(&state, &cache, "s", false, |_, _, _| panic!("downloaded"));
        assert!(refused.is_err());
    }

    #[test]
    fn a_match_files_and_names_a_file_but_the_users_choice_still_wins() {
        let root = ApprovedTempRoot::new_in_system_temp("gamedb-run").unwrap();
        let files: [(&str, &[u8]); 3] = [
            ("loose/a.dsk", b"first game"),
            ("loose/b.dsk", b"second game"),
            ("loose/c.dsk", b"not listed"),
        ];
        let state = library(root.path(), &files);
        turn_on(&state);
        filetype_cmds::set_system(&state, "s", "loose/b.dsk", Some("msx")).unwrap();
        assert_eq!(item(&state, "loose/a.dsk").platform_id, None);
        let cache = root.path().join("cache");
        let entries: [(&str, &[u8]); 2] = [("First", files[0].1), ("Second", files[1].1)];
        let text = list(&entries);
        let fetch = |_: DatabaseConsent, dir: &Path, file: &DbFile| {
            let bytes = if file.name == "Amstrad - CPC" {
                text.clone()
            } else {
                list(&[])
            };
            tau_net::gamedb::keep(dir, file, &bytes)
        };
        let report = run(&state, &cache, "s", false, fetch).unwrap();
        assert_eq!((report.checked, report.matched, report.refiled), (3, 2, 1));
        assert_eq!(report.matches[0].set, "TOSEC");
        let first = item(&state, "loose/a.dsk");
        assert_eq!(first.platform_id.as_deref(), Some("amstrad"));
        assert_eq!(first.canonical_title.as_deref(), Some("First"));
        assert!(first.dat_verified);
        let second = item(&state, "loose/b.dsk");
        assert_eq!(second.platform_id.as_deref(), Some("msx"));
        assert_eq!(second.canonical_title, None);
        // Handing the choice back lets the database speak.
        filetype_cmds::set_system(&state, "s", "loose/b.dsk", None).unwrap();
        assert_eq!(
            item(&state, "loose/b.dsk").platform_id.as_deref(),
            Some("amstrad")
        );
        // Matched files are not checked again; saved lists are not downloaded again.
        let again = run(&state, &cache, "s", false, |_, _, _| panic!("downloaded")).unwrap();
        assert_eq!((again.checked, again.matched), (1, 0));
        // A changed file loses the database's word.
        put(root.path(), "loose/a.dsk", b"changed contents");
        filetype_cmds::set_system(&state, "s", "loose/a.dsk", None).unwrap();
        assert_eq!(plan(&state, &cache, "s").unwrap().files, 2);
    }
}

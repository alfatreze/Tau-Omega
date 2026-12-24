//! Where the app gathers what `tau_engine::filetypes` answers from (D-040): plugin manifests, cores seen on the user's
//! cards and the user's own choices.

use crate::{ErrorCode, TauError, host_cmds::HostState};
use std::{fs, io::Read, path::Path};
use tau_core::corehub::{CoreDetail, PlatformNode};
use tau_engine::{
    device::DeviceKind,
    filetypes::{self, Catalog, Choices, Observed, Suggestion},
    library_source::{LibrarySourceConfig, VaultItemRecord},
    platforms,
    plugin::MatchSubject,
    rom_header::{self, RomHeaderInfo},
};
use tau_providers::{ScanRules, Unlisted};

/// Cores seen on any card, by core id, so filing does not depend on which card is in.
const CORES: &str = "filetypes.cores";

/// What the last scan of each library folder saw and did not list.
const UNLISTED: &str = "vault.unlisted";
/// Most names kept per folder; the count is of all of them.
const MAX_UNLISTED: usize = 5_000;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UnlistedFile {
    pub rel_path: String,
    /// `kept_out`, `document`, `audio`, `unused` or `zip_no_game`.
    pub why: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct UnlistedFiles {
    #[serde(default)]
    pub source_id: String,
    pub total: u32,
    pub files: Vec<UnlistedFile>,
}

/// Where the last scan of each source keeps which files belong to one disc.
const DISCS: &str = "vault.discs";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiscFile {
    pub rel_path: String,
    pub bytes: u64,
}

/// A disc: the file that names its parts, and the parts it cannot do without.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiscSet {
    pub source_id: String,
    pub rel_path: String,
    pub parts: Vec<DiscFile>,
}

fn io(e: impl std::fmt::Display) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    }
}

/// The system a core's files belong to: that of its plugin library when it has one, else its main platform.
fn system_of(detail: &CoreDetail) -> String {
    let listed: Vec<&str> = detail.platforms.iter().map(|p| p.id.as_str()).collect();
    let subject = MatchSubject {
        device: DeviceKind::AnaloguePocket,
        core_id: &detail.id,
        listed_platforms: &listed,
        core: None,
    };
    tau_modules::matching_plugins(&subject)
        .into_iter()
        .find_map(|p| p.library.map(|l| l.platform))
        .unwrap_or_else(|| platforms::canonical_id(listed.first().copied().unwrap_or_default()))
}

/// Remembers what the cores on a card load. A core that cannot be read is left as it was last seen.
pub fn learn_cores(state: &HostState, card: &Path, tree: &[PlatformNode]) {
    let Ok(known) = state.store.kv_list(CORES) else {
        return;
    };
    for row in tree.iter().flat_map(|n| &n.cores) {
        let Ok(detail) = tau_core::corehub::core_detail(card, &row.id) else {
            continue;
        };
        let seen = Observed {
            system: system_of(&detail),
            extensions: detail.loads.clone(),
        };
        let Ok(json) = serde_json::to_string(&seen) else {
            continue;
        };
        if known.get(&row.id) != Some(&json) {
            // Losing this only means an unusual file type stays unknown until the card is seen again.
            let _ = state.store.kv_set(CORES, &row.id, &json);
        }
    }
}

pub fn catalog(state: &HostState) -> Result<Catalog, TauError> {
    let mut catalog = tau_modules::catalog();
    for json in state.store.kv_list(CORES).map_err(io)?.values() {
        if let Ok(seen) = serde_json::from_str::<Observed>(json) {
            catalog.observe(&seen);
        }
    }
    Ok(catalog)
}

/// Everything that files the contents of one source.
pub fn rules(state: &HostState, source_id: &str) -> Result<ScanRules, TauError> {
    Ok(ScanRules {
        catalog: catalog(state)?,
        choices: Choices(state.store.file_system_choices(source_id).map_err(io)?),
        matches: state.store.database_matches(source_id).map_err(io)?,
        kept_out: state.store.kept_out(source_id).map_err(io)?,
        facts: Default::default(),
    })
}

/// A file's header, read as the rules say to read it.
pub fn header(rules: &ScanRules, rel_path: &str, bytes: &[u8]) -> Option<RomHeaderInfo> {
    rom_header::inspect_rom_header(bytes, rules.catalog.header_hint(rel_path).as_deref())
}

fn head_of(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(65536)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// Files an item already in the library again.
fn refile(
    rules: &ScanRules,
    source: &LibrarySourceConfig,
    item: &VaultItemRecord,
) -> Option<String> {
    let path = Path::new(&source.location).join(&item.rel_path);
    let found = head_of(&path).and_then(|b| header(rules, &item.rel_path, &b));
    let inside = rules.inside(&item.rel_path, &path);
    let system = rules
        .catalog
        .resolve_with(
            &item.rel_path,
            &filetypes::Evidence {
                database: rules
                    .known(&item.rel_path, &path)
                    .map(|m| m.system.as_str()),
                header: found.as_ref().and_then(|h| h.platform_id.as_deref()),
                inside: inside.as_deref(),
            },
            &rules.choices,
        )
        .system;
    // A patched file that says nothing for itself stays with its game.
    system.or_else(|| item.parent_rel_path.as_ref().and(item.platform_id.clone()))
}

/// Files an item whose contents have just been read. Reading more about a file may give it a system or correct it,
/// never take one away.
pub fn settle(
    state: &HostState,
    rules: &ScanRules,
    source: &LibrarySourceConfig,
    item: &mut VaultItemRecord,
) -> Result<(), TauError> {
    let Some(system) = refile(rules, source, item) else {
        return Ok(());
    };
    if item.platform_id.as_ref() != Some(&system) {
        state
            .store
            .vault_set_item_system(&source.id, &item.rel_path, Some(&system))
            .map_err(io)?;
        item.platform_id = Some(system);
    }
    item.is_recognized = true;
    Ok(())
}

/// A path a choice can be about: a file, a folder ending in `/`, or empty for the whole source.
fn choice_path(raw: &str) -> Result<String, TauError> {
    let clean = raw.trim().replace('\\', "/");
    if clean.starts_with('/') || clean.split('/').any(|part| part == "..") {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "That path is not inside the folder.".into(),
        });
    }
    Ok(clean)
}

fn covers(choice: &str, rel_path: &str) -> bool {
    choice.is_empty()
        || rel_path == choice
        || (choice.ends_with('/') && rel_path.starts_with(choice))
}

/// Records the user's say about a file or folder (or takes it back) and files what it covers again. Returns those
/// items as they are now.
#[tauri::command(async)]
pub fn vault_set_system(
    state: tauri::State<'_, HostState>,
    source_id: String,
    path: String,
    platform_id: Option<String>,
) -> Result<Vec<VaultItemRecord>, TauError> {
    set_system(&state, &source_id, &path, platform_id.as_deref())
}

pub fn set_system(
    state: &HostState,
    source_id: &str,
    path: &str,
    platform_id: Option<&str>,
) -> Result<Vec<VaultItemRecord>, TauError> {
    let source = state
        .store
        .library_source_list()
        .map_err(io)?
        .into_iter()
        .find(|s| s.id == source_id)
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("unknown library source: {source_id}"),
        })?;
    let path = choice_path(path)?;
    let system = platform_id
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(platforms::canonical_id);
    state
        .store
        .file_system_choice_set(&source.id, &path, system.as_deref())
        .map_err(io)?;
    let rules = rules(state, &source.id)?;
    let mut changed = Vec::new();
    for mut item in state.store.vault_list_items(None, None).map_err(io)? {
        if item.source_id != source.id || !covers(&path, &item.rel_path) {
            continue;
        }
        item.platform_id = refile(&rules, &source, &item);
        item.is_recognized = item.platform_id.is_some();
        state
            .store
            .vault_set_item_system(&source.id, &item.rel_path, item.platform_id.as_deref())
            .map_err(io)?;
        changed.push(item);
    }
    Ok(changed)
}

/// Folders whose unfiled files the filed ones beside them would explain. Nothing is filed by asking.
#[tauri::command(async)]
pub fn vault_suggest_systems(
    state: tauri::State<'_, HostState>,
    source_id: String,
) -> Result<Vec<Suggestion>, TauError> {
    suggest(&state, &source_id)
}

pub fn suggest(state: &HostState, source_id: &str) -> Result<Vec<Suggestion>, TauError> {
    let rules = rules(state, source_id)?;
    let files: Vec<(String, Option<String>)> = state
        .store
        .vault_list_items(None, None)
        .map_err(io)?
        .into_iter()
        .filter(|i| i.source_id == source_id)
        .map(|i| (i.rel_path, i.platform_id))
        .collect();
    Ok(filetypes::suggest_folders(
        &rules.catalog,
        &files,
        &rules.choices,
    ))
}

pub fn unlisted_save(
    state: &HostState,
    source_id: &str,
    unlisted: &[Unlisted],
) -> Result<(), TauError> {
    let mut files: Vec<UnlistedFile> = unlisted
        .iter()
        .map(|u| UnlistedFile {
            rel_path: u.rel_path.clone(),
            why: match u.left_out {
                None => "kept_out",
                Some(filetypes::LeftOut::Document) => "document",
                Some(filetypes::LeftOut::Audio) => "audio",
                Some(filetypes::LeftOut::Unused) => "unused",
                Some(filetypes::LeftOut::NoGameInZip) => "zip_no_game",
            }
            .into(),
        })
        .collect();
    // What the user left out comes first, so a long list never hides it.
    files.sort_by_key(|f| f.why != "kept_out");
    let total = files.len() as u32;
    files.truncate(MAX_UNLISTED);
    let kept = UnlistedFiles {
        source_id: source_id.to_string(),
        total,
        files,
    };
    let json = serde_json::to_string(&kept).map_err(io)?;
    state.store.kv_set(UNLISTED, source_id, &json).map_err(io)
}

pub fn discs_save<'a>(
    state: &HostState,
    source: &LibrarySourceConfig,
    rels: impl Iterator<Item = &'a str>,
) -> Result<(), TauError> {
    let sets: Vec<DiscSet> = tau_providers::discs::sets(Path::new(&source.location), rels)
        .into_iter()
        .map(|(rel_path, parts)| DiscSet {
            source_id: source.id.clone(),
            rel_path,
            parts: parts
                .into_iter()
                .map(|p| DiscFile {
                    rel_path: p.rel_path,
                    bytes: p.bytes,
                })
                .collect(),
        })
        .collect();
    let json = serde_json::to_string(&sets).map_err(io)?;
    state.store.kv_set(DISCS, &source.id, &json).map_err(io)
}

/// Works the discs of one source out again from what the library lists, after files were added or renamed without a scan.
pub fn discs_refresh(state: &HostState, source: &LibrarySourceConfig) -> Result<(), TauError> {
    let items = state.store.vault_list_items(None, None).map_err(io)?;
    let mine = items.iter().filter(|i| i.source_id == source.id);
    discs_save(state, source, mine.map(|i| i.rel_path.as_str()))
}

/// The discs the last scan of each library folder found.
pub fn discs(state: &HostState) -> Result<Vec<DiscSet>, TauError> {
    let mut out = Vec::new();
    for source in state.store.library_source_list().map_err(io)? {
        if let Some(json) = state.store.kv_get(DISCS, &source.id).map_err(io)? {
            out.extend(serde_json::from_str::<Vec<DiscSet>>(&json).unwrap_or_default());
        }
    }
    Ok(out)
}

/// Whether this file is a track of a disc, so of no use without the file that names it.
pub fn is_track(discs: &[DiscSet], source_id: &str, rel_path: &str) -> bool {
    discs
        .iter()
        .any(|d| d.source_id == source_id && d.parts.iter().any(|p| p.rel_path == rel_path))
}

/// The disc this file names, if it is the `.cue` or `.gdi` of one.
pub fn disc_named_by<'a>(
    discs: &'a [DiscSet],
    source_id: &str,
    rel_path: &str,
) -> Option<&'a DiscSet> {
    discs
        .iter()
        .find(|d| d.source_id == source_id && d.rel_path == rel_path)
}

/// Why a file of a disc cannot be moved or renamed by itself, if that would break the disc.
pub fn disc_block(discs: &[DiscSet], source_id: &str, rel_path: &str, renaming: bool) -> Option<String> {
    let name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    if is_track(discs, source_id, rel_path) {
        Some(format!("{name} is part of a disc. Its disc file looks for it by this name and in this folder."))
    } else if !renaming && disc_named_by(discs, source_id, rel_path).is_some() {
        Some(format!("{name} needs the other files of its disc beside it. Choose its system without moving it."))
    } else {
        None
    }
}

#[tauri::command(async)]
pub fn vault_disc_sets(state: tauri::State<'_, HostState>) -> Result<Vec<DiscSet>, TauError> {
    discs(&state)
}

/// What the last scan of each library folder on this computer did not list.
pub fn unlisted(state: &HostState) -> Result<Vec<UnlistedFiles>, TauError> {
    let sources = state.store.library_source_list().map_err(io)?;
    let mut out = Vec::new();
    for source in sources {
        let Some(json) = state.store.kv_get(UNLISTED, &source.id).map_err(io)? else {
            continue;
        };
        if let Ok(kept) = serde_json::from_str::<UnlistedFiles>(&json)
            && kept.total > 0
        {
            out.push(kept);
        }
    }
    Ok(out)
}

/// Lets a file an import left out be listed again from the next scan.
pub fn bring_back(state: &HostState, source_id: &str, rel_path: &str) -> Result<(), TauError> {
    state
        .store
        .kept_out_set(source_id, rel_path, false)
        .map_err(io)
}

#[tauri::command(async)]
pub fn vault_unlisted(state: tauri::State<'_, HostState>) -> Result<Vec<UnlistedFiles>, TauError> {
    unlisted(&state)
}

#[tauri::command(async)]
pub fn vault_bring_back(
    state: tauri::State<'_, HostState>,
    source_id: String,
    rel_path: String,
) -> Result<(), TauError> {
    bring_back(&state, &source_id, &rel_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::staging::ApprovedTempRoot;
    use tau_host::HostStore;

    fn put(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn a_disc_is_known_by_its_file_and_its_tracks_stay_put() {
        let root = ApprovedTempRoot::new_in_system_temp("disc-sets").unwrap();
        put(root.path(), "psx/Game (Disc 1).cue", "FILE \"Game (Disc 1).bin\" BINARY\n");
        put(root.path(), "psx/Game (Disc 1).bin", "data");
        put(root.path(), "psx/Other.chd", "data");
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v",
            "location": root.path().to_string_lossy(), "enabled": true,
            "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        state.store.library_source_upsert(&source).unwrap();
        discs_save(&state, &source, ["psx/Game (Disc 1).cue", "psx/Other.chd"].into_iter()).unwrap();
        let sets = discs(&state).unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].parts, [DiscFile { rel_path: "psx/Game (Disc 1).bin".into(), bytes: 4 }]);
        assert!(is_track(&sets, "s", "psx/Game (Disc 1).bin"));
        assert!(!is_track(&sets, "other", "psx/Game (Disc 1).bin"));
        let blocked = |rel, renaming| disc_block(&sets, "s", rel, renaming).is_some();
        assert!(blocked("psx/Game (Disc 1).bin", true) && blocked("psx/Game (Disc 1).bin", false));
        assert!(blocked("psx/Game (Disc 1).cue", false) && !blocked("psx/Game (Disc 1).cue", true));
        assert!(!blocked("psx/Other.chd", false));

        // Nothing listed any more: the disc is gone too.
        discs_refresh(&state, &source).unwrap();
        assert!(discs(&state).unwrap().is_empty());
    }

    #[test]
    fn a_choice_files_a_folder_at_once_and_can_be_taken_back() {
        let root = ApprovedTempRoot::new_in_system_temp("set-system").unwrap();
        put(root.path(), "loose/a.zip", "x");
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v",
            "location": root.path().to_string_lossy(), "enabled": true,
            "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        state.store.library_source_upsert(&source).unwrap();
        let item: VaultItemRecord = serde_json::from_value(serde_json::json!({
            "source_id": "s", "rel_path": "loose/a.zip", "platform_id": null, "title": "a",
            "canonical_title": null, "region": null, "bytes": 1, "hash_method": null,
            "raw_crc32": null, "raw_sha256": null, "normalized_crc32": null,
            "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
        }))
        .unwrap();
        state.store.vault_upsert_item(&item).unwrap();
        let system = |changed: Vec<VaultItemRecord>| changed[0].platform_id.clone();
        let chosen = set_system(&state, "s", "loose/", Some("msx")).unwrap();
        assert_eq!(system(chosen).as_deref(), Some("msx"));
        let back = set_system(&state, "s", "loose/", None).unwrap();
        assert_eq!(system(back), None);
        assert_eq!(
            state.store.vault_list_items(None, None).unwrap()[0].platform_id,
            None
        );
        assert!(set_system(&state, "s", "../out", Some("msx")).is_err());
    }

    #[test]
    fn unfiled_files_get_a_folder_suggestion_that_files_nothing() {
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        let item = |rel: &str, system: Option<&str>| -> VaultItemRecord {
            serde_json::from_value(serde_json::json!({
                "source_id": "s", "rel_path": rel, "platform_id": system, "title": rel,
                "canonical_title": null, "region": null, "bytes": 1, "hash_method": null,
                "raw_crc32": null, "raw_sha256": null, "normalized_crc32": null,
                "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
            }))
            .unwrap()
        };
        for (rel, system) in [
            ("tapes/a.tap", Some("zxspectrum")),
            ("tapes/b.tap", Some("zxspectrum")),
            ("tapes/c.zip", None),
        ] {
            state.store.vault_upsert_item(&item(rel, system)).unwrap();
        }
        let got = suggest(&state, "s").unwrap();
        assert_eq!(
            (
                got[0].path.as_str(),
                got[0].platform_id.as_str(),
                got[0].files
            ),
            ("tapes/", "zxspectrum", 1)
        );
        assert_eq!(state.store.file_system_choices("s").unwrap().len(), 0);
        assert_eq!(
            state
                .store
                .vault_list_items(None, None)
                .unwrap()
                .iter()
                .filter(|i| i.platform_id.is_none())
                .count(),
            1
        );
    }

    #[test]
    fn a_core_on_a_card_teaches_a_type_nothing_else_declares() {
        let card = ApprovedTempRoot::new_in_system_temp("learn-core").unwrap();
        put(
            card.path(),
            "Cores/someone.Thing/core.json",
            r#"{"core":{"metadata":{"platform_ids":["gb"],"shortname":"Thing","author":"someone"}}}"#,
        );
        put(
            card.path(),
            "Cores/someone.Thing/data.json",
            r#"{"data":{"data_slots":[{"id":0,"name":"Game","extensions":["homegrown"]}]}}"#,
        );
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        let tree = tau_core::corehub::platform_tree(card.path()).unwrap();
        learn_cores(&state, card.path(), &tree);
        let rules = rules(&state, "s").unwrap();
        assert!(rules.catalog.claimants("homegrown").contains("gb"));
    }

    #[test]
    fn identifying_a_file_keeps_the_users_system_and_sends_nothing_by_default() {
        let root = ApprovedTempRoot::new_in_system_temp("identify-choice").unwrap();
        put(root.path(), "tapes/a.tap", "ZXTape!\x1a");
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v",
            "location": root.path().to_string_lossy(), "enabled": true,
            "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        state.store.library_source_upsert(&source).unwrap();
        let item: VaultItemRecord = serde_json::from_value(serde_json::json!({
            "source_id": "s", "rel_path": "tapes/a.tap", "platform_id": null, "title": "a",
            "canonical_title": null, "region": null, "bytes": 8, "hash_method": null,
            "raw_crc32": null, "raw_sha256": null, "normalized_crc32": null,
            "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
        }))
        .unwrap();
        state.store.vault_upsert_item(&item).unwrap();
        set_system(&state, "s", "tapes/a.tap", Some("msx")).unwrap();
        assert!(crate::vault_cmds::hash_lookup_consent(&state).is_none());
        let got =
            crate::vault_cmds::identify_internal(&state, Some(root.path()), "s", "tapes/a.tap")
                .unwrap();
        assert_eq!(got.item.platform_id.as_deref(), Some("msx"));
        assert_eq!(got.hasheous_title, None);
        assert!(!root.path().join("hasheous").exists());
        set_system(&state, "s", "tapes/a.tap", None).unwrap();
        let got = crate::vault_cmds::identify_internal(&state, None, "s", "tapes/a.tap").unwrap();
        assert_eq!(got.item.platform_id.as_deref(), Some("zxspectrum"));
    }

    #[test]
    fn a_scan_says_what_it_did_not_list_and_a_kept_out_file_can_come_back() {
        let root = ApprovedTempRoot::new_in_system_temp("unlisted").unwrap();
        put(root.path(), "gb/Mario.gb", "mario");
        put(root.path(), "gb/Left.gb", "left");
        put(root.path(), "gb/manual.pdf", "words");
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v",
            "location": root.path().to_string_lossy(), "enabled": true,
            "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        state.store.library_source_upsert(&source).unwrap();
        state.store.kept_out_set("s", "gb/Left.gb", true).unwrap();
        let scan = || {
            let rules = rules(&state, "s").unwrap();
            let walked = tau_providers::LocalVaultAdapter
                .walk_source(&source, None, &rules, |_| {})
                .unwrap();
            unlisted_save(&state, "s", &walked.unlisted).unwrap();
            walked.items.len()
        };
        assert_eq!(scan(), 1);
        let kept = unlisted(&state).unwrap().remove(0);
        let said: Vec<(&str, &str)> = kept
            .files
            .iter()
            .map(|f| (f.rel_path.as_str(), f.why.as_str()))
            .collect();
        assert_eq!(
            said,
            [("gb/Left.gb", "kept_out"), ("gb/manual.pdf", "document")]
        );
        bring_back(&state, "s", "gb/Left.gb").unwrap();
        assert_eq!(scan(), 2);
        assert_eq!(unlisted(&state).unwrap()[0].total, 1);

        // A type nothing knows, a loose sound and a loose .md are listed once the user says what they are.
        for name in ["odd/Game.qqq", "odd/Tape.wav", "odd/Sonic.md"] {
            put(root.path(), name, "data");
        }
        assert_eq!(scan(), 2);
        assert_eq!(unlisted(&state).unwrap()[0].total, 4);
        for name in ["odd/Game.qqq", "odd/Tape.wav", "odd/Sonic.md"] {
            set_system(&state, "s", name, Some("genesis")).unwrap();
        }
        assert_eq!(scan(), 5);
        assert_eq!(unlisted(&state).unwrap()[0].total, 1);
    }
}

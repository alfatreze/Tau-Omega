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
use tau_providers::ScanRules;

/// Cores seen on any card, by core id, so filing does not depend on which card is in.
const CORES: &str = "filetypes.cores";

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
    let inside = filetypes::archive_names(&path);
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
}

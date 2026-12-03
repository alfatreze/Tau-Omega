//! Commands for plugin libraries (D-038). A plugin's manifest says which files it takes and where its core reads them;
//! the code that understands the card files is chosen here by plugin id.

mod conversions;
mod lookup;
mod pictures;
mod publish;
mod spectrum;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use tau_engine::{
    identity,
    library_source::{LibrarySourceKind, VaultItemRecord},
    plugin::LibraryManifest,
    variants::{
        self, CardEntry, CardLibrary, ConversionSettings, GameCover, LibraryView, LookupReport,
        PublishOptions, PublishPlan, PublishReport,
    },
};
use tau_host::HostStore;

use crate::{
    ErrorCode, TauError, begin_card_write, data_dir, host_cmds::HostState, install_backup_root,
};

fn failed(message: impl ToString) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: message.to_string(),
    }
}

fn library_of(plugin_id: &str) -> Result<LibraryManifest, TauError> {
    tau_modules::plugins()
        .into_iter()
        .find(|p| p.id == plugin_id)
        .and_then(|p| p.library)
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("no plugin library: {plugin_id}"),
        })
}

/// What a card's library says, by file hash, and how it reads.
fn read_card(
    plugin_id: &str,
    manifest: &LibraryManifest,
    card: Option<&str>,
) -> (CardLibrary, BTreeMap<String, CardEntry>) {
    match (plugin_id, card.map(str::trim).filter(|c| !c.is_empty())) {
        ("spectrumdeck", Some(card)) => {
            spectrum::read_card(&Path::new(card).join(&manifest.core_dir))
        }
        _ => (CardLibrary::NoCard, BTreeMap::new()),
    }
}

fn derive_id(plugin_id: &str, sha256: &str) -> String {
    match plugin_id {
        "spectrumdeck" => spectrum::derive_id(sha256),
        _ => sha256.to_string(),
    }
}

/// Largest file Omega reads on its own to identify it; larger ones need a library scan with identification.
const IDENTIFY_LIMIT: u64 = 64 * 1024 * 1024;

/// Library scans do not always read file contents. The ones this plugin takes are identified here, and remembered.
fn identify(
    store: &HostStore,
    manifest: &LibraryManifest,
    items: &mut [VaultItemRecord],
) -> Result<(), TauError> {
    let sources: BTreeMap<String, String> = store
        .library_source_list()
        .map_err(failed)?
        .into_iter()
        .filter(|s| s.kind == LibrarySourceKind::LocalVault)
        .map(|s| (s.id, s.location))
        .collect();
    for item in items.iter_mut().filter(|i| i.raw_sha256.is_none()) {
        let extension = Path::new(&item.rel_path)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if variants::format_rank(&manifest.formats, &extension) == manifest.formats.len() {
            continue;
        }
        let Some(location) = sources.get(&item.source_id) else {
            continue;
        };
        let path = Path::new(location).join(&item.rel_path);
        let readable =
            fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= IDENTIFY_LIMIT);
        let Some(bytes) = readable.then(|| fs::read(&path).ok()).flatten() else {
            continue;
        };
        let found = identity::compute_identity(&bytes, item.platform_id.as_deref());
        item.bytes = bytes.len() as u64;
        item.hash_method = Some(found.hash_method);
        item.raw_crc32 = Some(found.raw_crc32);
        item.raw_sha256 = Some(found.raw_sha256);
        item.normalized_crc32 = Some(found.normalized_crc32);
        item.normalized_sha256 = Some(found.normalized_sha256);
        store.vault_upsert_item(item).map_err(failed)?;
    }
    Ok(())
}

/// Files new library files into games, remembers them and returns the picture. Writes nothing to a card.
fn refresh(
    store: &HostStore,
    plugin_id: &str,
    card: Option<&str>,
    converted: &Path,
    settings: &ConversionSettings,
    providers: &[String],
) -> Result<LibraryView, TauError> {
    let manifest = library_of(plugin_id)?;
    let mut items: Vec<VaultItemRecord> = store
        .vault_list_items(Some(&manifest.platform), None)
        .map_err(failed)?;
    identify(store, &manifest, &mut items)?;
    let (card_state, on_card) = read_card(plugin_id, &manifest, card);
    let mut library = store.plugin_library_load(plugin_id).map_err(failed)?;
    let changes = variants::file_items(&library, &items, &manifest.formats, &on_card, |sha| {
        derive_id(plugin_id, sha)
    });
    store
        .plugin_library_apply(plugin_id, &changes)
        .map_err(failed)?;
    library.apply(&changes);
    let conversion_problems = conversions::run(
        store,
        plugin_id,
        &manifest,
        &mut library,
        &items,
        converted,
        settings,
    )?;
    items.extend(conversions::present(&library, converted));
    lookup::overlay(store, plugin_id, providers, &mut library)?;
    let games = variants::view(&library, &items, &manifest.formats, &on_card);
    let card = match card_state {
        CardLibrary::Present {
            games: count,
            files,
            ..
        } => {
            let mut missing: BTreeMap<&str, bool> = on_card
                .values()
                .map(|e| (e.game_id.as_str(), true))
                .collect();
            for game in games
                .iter()
                .filter(|g| g.releases.iter().any(|r| r.present))
            {
                missing.remove(game.game_id.as_str());
                for release in &game.releases {
                    if let Some(entry) = on_card.get(&release.release.sha256) {
                        missing.remove(entry.game_id.as_str());
                    }
                }
            }
            CardLibrary::Present {
                games: count,
                files,
                only_on_card: missing.len() as u32,
            }
        }
        other => other,
    };
    Ok(LibraryView {
        games,
        unidentified: changes.unidentified,
        card,
        conversion_problems,
    })
}

/// Reads the user's library sources (and the card's library, if a card is open) into a plugin's library.
#[tauri::command(async)]
pub fn plugin_library_refresh(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    card: Option<String>,
    conversions: ConversionSettings,
    providers: Vec<String>,
) -> Result<LibraryView, TauError> {
    let converted = converted_dir(&app, &plugin_id)?;
    refresh(
        &state.store,
        &plugin_id,
        card.as_deref(),
        &converted,
        &conversions,
        &providers,
    )
}

/// Cover pictures for some games of the library: what the open card shows, else a box picture, else the game's own
/// loading screen.
#[tauri::command(async)]
pub fn plugin_game_covers(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    card: Option<String>,
    game_ids: Vec<String>,
) -> Result<Vec<GameCover>, TauError> {
    only_spectrum(&plugin_id)?;
    let art = publish::artwork_covers(&app)?;
    let converted = converted_dir(&app, &plugin_id)?;
    pictures::for_screen(
        &state.store,
        &plugin_id,
        card.as_deref(),
        &game_ids,
        &art,
        &converted,
    )
}

/// Asks an online provider about a few more files. The user turned it on and pressed for this.
#[tauri::command(async)]
pub fn plugin_metadata_lookup(
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    provider_id: String,
) -> Result<LookupReport, TauError> {
    let manifest = library_of(&plugin_id)?;
    let provider = lookup::provider(&plugin_id, &provider_id)?;
    lookup::round(
        &state.store,
        &plugin_id,
        &manifest.platform,
        &provider_id,
        lookup::online(&provider),
    )
}

/// Where Omega keeps the files it makes for a plugin. The user's own folders are left alone.
fn converted_dir(app: &tauri::AppHandle, plugin_id: &str) -> Result<PathBuf, TauError> {
    library_of(plugin_id)?;
    Ok(data_dir(app)?.join("conversions").join(plugin_id))
}

/// Sets the file of a game to send, or hands the choice back to Omega.
#[tauri::command(async)]
pub fn plugin_set_preferred(
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    game_id: String,
    sha256: Option<String>,
) -> Result<(), TauError> {
    state
        .store
        .plugin_set_preferred(&plugin_id, &game_id, sha256.as_deref())
        .map_err(failed)
}

fn only_spectrum(plugin_id: &str) -> Result<(), TauError> {
    if plugin_id == "spectrumdeck" {
        Ok(())
    } else {
        Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("{plugin_id} cannot send a library to a card"),
        })
    }
}

/// What sending the library to the card would do. Writes nothing to the card.
#[tauri::command(async)]
pub fn plugin_publish_plan(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    card: String,
    options: PublishOptions,
) -> Result<PublishPlan, TauError> {
    only_spectrum(&plugin_id)?;
    let covers = publish::artwork_covers(&app)?;
    let converted = converted_dir(&app, &plugin_id)?;
    publish::plan(&state.store, &card, &options, &covers, &converted)
}

/// Carries out a reviewed plan.
#[tauri::command(async)]
pub fn plugin_publish_execute(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    card: String,
    options: PublishOptions,
    confirmation: String,
) -> Result<PublishReport, TauError> {
    only_spectrum(&plugin_id)?;
    let covers = publish::artwork_covers(&app)?;
    let _write = begin_card_write(&app, &card)?;
    let backups = install_backup_root(&app)?.join("spectrumdeck");
    let converted = converted_dir(&app, &plugin_id)?;
    publish::execute(
        &state.store,
        &card,
        &options,
        &covers,
        &converted,
        &confirmation,
        &backups,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::staging::ApprovedTempRoot;

    fn look(store: &HostStore, plugin: &str, card: Option<&str>) -> Result<LibraryView, TauError> {
        let none = std::env::temp_dir().join("tau-no-conversions");
        refresh(
            store,
            plugin,
            card,
            &none,
            &ConversionSettings::default(),
            &[],
        )
    }

    const FIXTURES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../testdata/spectrumdeck/library-v1"
    );

    fn item(rel: &str, sha: &str) -> VaultItemRecord {
        serde_json::from_value(serde_json::json!({
            "source_id": "s", "rel_path": rel, "platform_id": "zxspectrum", "title": rel,
            "canonical_title": null, "region": null, "bytes": 10, "hash_method": null,
            "raw_crc32": null, "raw_sha256": sha, "normalized_crc32": null,
            "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
        }))
        .unwrap()
    }

    #[test]
    fn identifies_files_a_quick_scan_left_unread() {
        let root = ApprovedTempRoot::new_in_system_temp("plugin-identify").unwrap();
        std::fs::write(root.path().join("Jet Pac.tap"), b"tape").unwrap();
        let store = HostStore::open_in_memory().unwrap();
        store
            .library_source_upsert(
                &serde_json::from_value(serde_json::json!({
                    "id": "s", "kind": "local_vault", "name": "v",
                    "location": root.path().to_string_lossy(), "enabled": true,
                    "capabilities": {"offline_available": true, "supports_collections": false,
                        "supports_saves_sync": false, "requires_auth": false}
                }))
                .unwrap(),
            )
            .unwrap();
        for name in ["Jet Pac.tap", "Gone.tap"] {
            let mut unread = item(name, "");
            unread.raw_sha256 = None;
            store.vault_upsert_item(&unread).unwrap();
        }
        let seen = look(&store, "spectrumdeck", None).unwrap();
        assert_eq!((seen.games.len(), seen.unidentified), (1, 1));
        assert_eq!(seen.games[0].releases[0].release.bytes, 4);
    }

    #[test]
    fn files_the_library_and_reads_the_card_without_touching_it() {
        let root = ApprovedTempRoot::new_in_system_temp("plugin-library").unwrap();
        let core_dir = root
            .path()
            .join("Assets/spectrumdeck/alfatreze.SpectrumDeck");
        std::fs::create_dir_all(&core_dir).unwrap();
        let index = std::fs::read(format!("{FIXTURES}/index.bin")).unwrap();
        std::fs::write(core_dir.join("index.bin"), &index).unwrap();
        let first = tau_spectrum::catalog::decode(&index)
            .unwrap()
            .games
            .remove(0);
        let on_card: String = first.releases[0]
            .sha256
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        let store = HostStore::open_in_memory().unwrap();
        store
            .vault_upsert_item(&item("zx/Mine.tap", &on_card))
            .unwrap();
        store
            .vault_upsert_item(&item("zx/Jet Pac.tap", &"1".repeat(64)))
            .unwrap();

        let card = root.path().to_string_lossy().into_owned();
        let seen = look(&store, "spectrumdeck", Some(&card)).unwrap();
        assert_eq!(seen.games.len(), 2);
        let mine = seen.games.iter().find(|g| g.on_card).unwrap();
        assert_eq!(mine.title, first.title);
        assert_eq!(mine.game_id, tau_spectrum::ids::format_id(&first.id));
        assert!(matches!(
            seen.card,
            CardLibrary::Present {
                games: 20,
                files: 21,
                only_on_card: 19
            }
        ));
        assert_eq!(std::fs::read(core_dir.join("index.bin")).unwrap(), index);

        // The same library with the card away keeps every id.
        let again = look(&store, "spectrumdeck", None).unwrap();
        let ids = |v: &LibraryView| {
            v.games
                .iter()
                .map(|g| g.game_id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&again), ids(&seen));
        assert_eq!(again.card, CardLibrary::NoCard);

        std::fs::write(core_dir.join("index.bin"), b"not a library").unwrap();
        let broken = look(&store, "spectrumdeck", Some(&card)).unwrap();
        assert!(matches!(broken.card, CardLibrary::Unreadable { .. }));
        std::fs::remove_file(core_dir.join("index.bin")).unwrap();
        assert_eq!(
            look(&store, "spectrumdeck", Some(&card)).unwrap().card,
            CardLibrary::Empty
        );
        assert!(look(&store, "tau", None).is_err());
    }

    #[test]
    fn asks_a_provider_once_and_shows_its_names_only_while_it_is_on() {
        let root = ApprovedTempRoot::new_in_system_temp("plugin-lookup").unwrap();
        std::fs::write(root.path().join("atic.tap"), b"tape").unwrap();
        let store = HostStore::open_in_memory().unwrap();
        store
            .library_source_upsert(
                &serde_json::from_value(serde_json::json!({
                    "id": "s", "kind": "local_vault", "name": "v",
                    "location": root.path().to_string_lossy(), "enabled": true,
                    "capabilities": {"offline_available": true, "supports_collections": false,
                        "supports_saves_sync": false, "requires_auth": false}
                }))
                .unwrap(),
            )
            .unwrap();
        let mut unread = item("atic.tap", "");
        unread.raw_sha256 = None;
        store.vault_upsert_item(&unread).unwrap();
        look(&store, "spectrumdeck", None).unwrap();
        let ask = |url: &str| {
            assert!(url.starts_with("https://api.zxinfo.dk/v3/filecheck/"));
            assert_eq!(url.rsplit('/').next().unwrap().len(), 128);
            Ok((
                200,
                br#"{"title":"Atic Atac","originalYearOfRelease":1983}"#.to_vec(),
            ))
        };
        let down = |_: &str| Err("offline".to_string());
        let round = |ask: &dyn Fn(&str) -> Result<(u16, Vec<u8>), String>| {
            lookup::round(&store, "spectrumdeck", "zxspectrum", "zxinfo", ask).unwrap()
        };
        let failed = round(&down);
        assert_eq!((failed.asked, failed.remaining), (0, 1));
        assert_eq!(failed.problem.as_deref(), Some("offline"));
        let done = round(&ask);
        assert_eq!((done.asked, done.found, done.remaining), (1, 1, 0));
        assert_eq!(round(&ask).asked, 0);
        let none = std::env::temp_dir().join("tau-no-conversions");
        let on = refresh(
            &store,
            "spectrumdeck",
            None,
            &none,
            &ConversionSettings::default(),
            &["zxinfo".into()],
        )
        .unwrap();
        assert_eq!(
            (on.games[0].title.as_str(), on.games[0].details.as_str()),
            ("Atic Atac", "1983")
        );
        assert_eq!(
            look(&store, "spectrumdeck", None).unwrap().games[0].title,
            "atic"
        );
    }
}

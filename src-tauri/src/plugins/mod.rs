//! Commands for plugin libraries (D-039). A plugin's manifest says which files it takes and where its core reads them,
//! and its backend understands the card files. Nothing here knows any plugin by name.

mod conversions;
mod lookup;
#[cfg(test)]
mod other_plugin_tests;
mod pictures;
mod publish;
mod pull;

pub(crate) use pull::preferred_platform_subdir;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use tau_engine::{
    backend::{CardFiles, LibraryBackend},
    identity,
    library_source::{LibrarySourceKind, VaultItemRecord},
    plugin::LibraryManifest,
    variants::{
        self, CardEntry, CardLibrary, CardOnlyGame, ConversionSettings, GameCover, LibraryView,
        LookupReport, PublishOptions, PublishPlan, PublishReport, PullFromCardPlan,
        PullFromCardReport,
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

/// One plugin library: what it declares and the code behind it.
struct Plugin {
    id: String,
    name: String,
    library: LibraryManifest,
    backend: &'static dyn LibraryBackend,
}

fn plugin(plugin_id: &str) -> Result<Plugin, TauError> {
    tau_modules::plugin(plugin_id)
        .and_then(|(manifest, backend)| {
            Some(Plugin {
                id: manifest.id,
                name: manifest.name,
                library: manifest.library?,
                backend: backend?,
            })
        })
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("no plugin library: {plugin_id}"),
        })
}

fn unreadable(
    problem: impl ToString,
) -> (
    CardLibrary,
    BTreeMap<String, CardEntry>,
    BTreeMap<String, String>,
) {
    (
        CardLibrary::Unreadable {
            problem: problem.to_string(),
        },
        BTreeMap::new(),
        BTreeMap::new(),
    )
}

/// What a card's library says, by file hash and per-game controls, and how it reads.
fn read_card(
    plugin: &Plugin,
    card: Option<&str>,
) -> (
    CardLibrary,
    BTreeMap<String, CardEntry>,
    BTreeMap<String, String>,
) {
    let Some(card) = card.map(str::trim).filter(|c| !c.is_empty()) else {
        return (CardLibrary::NoCard, BTreeMap::new(), BTreeMap::new());
    };
    let index = Path::new(card)
        .join(&plugin.library.core_dir)
        .join(plugin.backend.index_file());
    match fs::symlink_metadata(&index) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (CardLibrary::Empty, BTreeMap::new(), BTreeMap::new());
        }
        Err(e) => return unreadable(e),
        Ok(m) if !m.is_file() || m.len() > plugin.backend.max_library_bytes() => {
            return unreadable(
                "the library file on the card is not an ordinary file of a sensible size",
            );
        }
        // A core's package may ship an empty file in its place until a library is sent.
        Ok(m) if m.len() == 0 => return (CardLibrary::Empty, BTreeMap::new(), BTreeMap::new()),
        Ok(_) => {}
    }
    let read = fs::read(&index)
        .map_err(|e| e.to_string())
        .and_then(|bytes| plugin.backend.read_index(&bytes));
    match read {
        Ok(index) => (
            CardLibrary::Present {
                games: index.games,
                files: index.files.len() as u32,
                only_on_card: 0,
            },
            index.files,
            index.controls,
        ),
        Err(problem) => unreadable(problem),
    }
}

/// The library files on a card that have something in them, for showing what is there.
fn card_files(plugin: &Plugin, card: &str) -> CardFiles {
    let folder = Path::new(card).join(&plugin.library.core_dir);
    plugin
        .backend
        .library_files()
        .iter()
        .filter_map(|name| {
            let path = folder.join(name);
            let fits = fs::metadata(&path).is_ok_and(|m| {
                m.is_file() && m.len() > 0 && m.len() <= plugin.backend.max_library_bytes()
            });
            Some((
                name.to_string(),
                fits.then(|| fs::read(path).ok()).flatten()?,
            ))
        })
        .collect()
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
    plugin: &Plugin,
    card: Option<&str>,
    converted: &Path,
    settings: &ConversionSettings,
    providers: &[String],
) -> Result<LibraryView, TauError> {
    let (plugin_id, manifest) = (plugin.id.as_str(), &plugin.library);
    let mut items: Vec<VaultItemRecord> = store
        .vault_list_items(Some(&manifest.platform), None)
        .map_err(failed)?;
    identify(store, manifest, &mut items)?;
    let (card_state, on_card, card_controls) = read_card(plugin, card);
    let mut library = store.plugin_library_load(plugin_id).map_err(failed)?;
    let changes = variants::file_items_with_title_id(
        &library,
        &items,
        &manifest.formats,
        &on_card,
        |title, sha| plugin.backend.new_game_id_for_title(title, sha),
    );
    store
        .plugin_library_apply(plugin_id, &changes)
        .map_err(failed)?;
    library.apply(&changes);
    let conversion_problems =
        conversions::run(store, plugin, &mut library, &items, converted, settings)?;
    items.extend(conversions::present(&library, converted));
    lookup::overlay(store, plugin_id, providers, &mut library)?;
    let mut games = variants::view(&library, &items, &manifest.formats, &on_card);
    variants::apply_card_controls(&mut games, &card_controls);
    for game in &mut games {
        if game.details.is_empty()
            && let Some(details) = plugin.backend.default_details(&game.title)
        {
            game.details = details;
        }
    }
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
    let plugin = plugin(&plugin_id)?;
    let converted = converted_dir(&app, &plugin)?;
    refresh(
        &state.store,
        &plugin,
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
    let plugin = plugin(&plugin_id)?;
    let art = publish::artwork_covers(&app, &state.store, &plugin)?;
    let converted = converted_dir(&app, &plugin)?;
    let overrides = crate::game_art_cmds::overrides_dir(&app).ok();
    let platform = plugin.library.platform.clone();
    pictures::for_screen_with_overrides(
        &state.store,
        &plugin,
        card.as_deref(),
        &game_ids,
        &art,
        &converted,
        &|name| {
            overrides.as_ref().is_some_and(|dir| {
                tau_core::game_art::read_override(dir, &platform, name)
                    .ok()
                    .flatten()
                    .is_some()
            })
        },
    )
}

/// Asks an online provider about a few more files. The user turned it on and pressed for this.
#[tauri::command(async)]
pub fn plugin_metadata_lookup(
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    provider_id: String,
) -> Result<LookupReport, TauError> {
    let platform = plugin(&plugin_id)?.library.platform;
    let provider = lookup::provider(&plugin_id, &provider_id)?;
    lookup::round(
        &state.store,
        &plugin_id,
        &platform,
        &provider_id,
        lookup::online(&provider),
    )
}

/// Where Omega keeps the files it makes for a plugin. The user's own folders are left alone.
fn converted_dir(app: &tauri::AppHandle, plugin: &Plugin) -> Result<PathBuf, TauError> {
    Ok(data_dir(app)?.join("conversions").join(&plugin.id))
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

/// Saves or clears a custom control mapping for one game in a plugin library.
#[tauri::command(async)]
pub fn plugin_set_controls(
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    game_id: String,
    controls_json: Option<String>,
) -> Result<(), TauError> {
    let plugin = plugin(&plugin_id)?;
    let canonical = match controls_json {
        Some(raw) => Some(plugin.backend.validate_controls(&raw).map_err(failed)?),
        None => None,
    };
    state
        .store
        .plugin_set_controls(&plugin_id, &game_id, canonical.as_deref())
        .map_err(failed)
}

/// The controls the plugin itself has for a game of this title, or nothing.
#[tauri::command(async)]
pub fn plugin_known_controls(plugin_id: String, title: String) -> Result<Option<String>, TauError> {
    Ok(plugin(&plugin_id)?.backend.known_controls(&title))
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
    let plugin = plugin(&plugin_id)?;
    let covers = publish::artwork_covers(&app, &state.store, &plugin)?;
    let converted = converted_dir(&app, &plugin)?;
    publish::plan(&state.store, &plugin, &card, &options, &covers, &converted)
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
    let plugin = plugin(&plugin_id)?;
    let covers = publish::artwork_covers(&app, &state.store, &plugin)?;
    let _write = begin_card_write(&app, &card)?;
    let backups = install_backup_root(&app)?.join(&plugin.id);
    let converted = converted_dir(&app, &plugin)?;
    publish::execute(
        &state.store,
        &plugin,
        &card,
        &options,
        &covers,
        &converted,
        &confirmation,
        &backups,
    )
}

/// Games present on the open card that are not yet in the user's local library.
#[tauri::command(async)]
pub fn plugin_card_only_games(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    card: String,
) -> Result<Vec<CardOnlyGame>, TauError> {
    let plugin = plugin(&plugin_id)?;
    let converted = converted_dir(&app, &plugin)?;
    pull::card_only_games(&state.store, &plugin, &card, &converted)
}

/// Plans copying selected card-only games/releases into a chosen local library source.
#[tauri::command(async)]
pub fn plugin_pull_from_card_plan(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    card: String,
    source_id: String,
    release_sha256s: Vec<String>,
) -> Result<PullFromCardPlan, TauError> {
    let plugin = plugin(&plugin_id)?;
    let converted = converted_dir(&app, &plugin)?;
    pull::plan(
        &state.store,
        &plugin,
        &card,
        &source_id,
        &release_sha256s,
        &converted,
    )
}

/// Carries out a reviewed card-to-library sync plan. Never modifies or removes files on the card.
#[tauri::command(async)]
pub fn plugin_pull_from_card_execute(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    plugin_id: String,
    card: String,
    source_id: String,
    release_sha256s: Vec<String>,
    confirmation: String,
) -> Result<PullFromCardReport, TauError> {
    let plugin = plugin(&plugin_id)?;
    let converted = converted_dir(&app, &plugin)?;
    pull::execute(
        &state.store,
        &plugin,
        &card,
        &source_id,
        &release_sha256s,
        &confirmation,
        &converted,
    )
}

#[cfg(test)]
mod tests;

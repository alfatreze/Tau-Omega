use crate::{data_dir, host_cmds::HostState};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tau_core::{
    ErrorCode, TauError,
    cover_enhance::{self, CoverEnhanceConfig, CoverReport},
    game_art::{
        self, GameArtCandidate, GameArtKind, GameArtResult, GameArtSourceKind, GameDetailsView,
        GameMeta,
    },
};
use tau_net::libretro_thumbs::{self, ArtHint};
use tauri::Manager;

const MAX_BATCH_ROMS: usize = 48;
const MAX_META_ROMS: usize = 2000;
const ENHANCE_KV_NS: &str = "artwork";
const ENHANCE_KV_KEY: &str = "cover_enhance_config";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GameArtEnhancePreview {
    pub original_data_url: String,
    pub enhanced_data_url: String,
    pub modified: bool,
    pub report: CoverReport,
}

pub(crate) fn read_enhance_config(store: &tau_host::HostStore) -> CoverEnhanceConfig {
    let Ok(Some(json)) = store.kv_get(ENHANCE_KV_NS, ENHANCE_KV_KEY) else {
        return CoverEnhanceConfig::default();
    };
    serde_json::from_str::<CoverEnhanceConfig>(&json)
        .map(CoverEnhanceConfig::sanitized)
        .unwrap_or_default()
}

pub(crate) fn build_art_hints(
    state: &HostState,
    platform_id: &str,
    rom_names: &[String],
) -> HashMap<String, ArtHint> {
    let hash_lookup = crate::vault_cmds::hash_lookup_consent(state);
    build_art_hints_from_store(&state.store, hash_lookup, platform_id, rom_names)
}

pub(crate) fn build_art_hints_from_store(
    store: &tau_host::HostStore,
    hash_lookup: Option<tau_engine::enricher::HashLookupConsent>,
    platform_id: &str,
    rom_names: &[String],
) -> HashMap<String, ArtHint> {
    let mut map = HashMap::new();
    let canon_plat = game_art::canonical_platform_id(platform_id);
    let items = match store.vault_list_items(Some(&canon_plat), None) {
        Ok(list) if !list.is_empty() => list,
        _ => match store.vault_list_items(None, None) {
            Ok(all) => all
                .into_iter()
                .filter(|it| {
                    it.platform_id
                        .as_deref()
                        .is_some_and(|p| game_art::canonical_platform_id(p) == canon_plat)
                })
                .collect(),
            Err(_) => return map,
        },
    };
    let sources = store.library_source_list().unwrap_or_default();
    let src_map: HashMap<String, String> = sources
        .into_iter()
        .map(|s| (s.id, s.location))
        .collect();
    let by_rel: HashMap<&str, &tau_engine::library_source::VaultItemRecord> =
        items.iter().map(|it| (it.rel_path.as_str(), it)).collect();

    for it in &items {
        let fname = it
            .rel_path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&it.rel_path)
            .to_string();
        let norm_rel = it.rel_path.replace('\\', "/");
        let item_key = game_art::canonical_game_key(&canon_plat, &fname);
        let matched_aliases: Vec<String> = if rom_names.is_empty() {
            Vec::new()
        } else {
            rom_names
                .iter()
                .filter(|r| {
                    let rn = r.replace('\\', "/");
                    rn == norm_rel
                        || *r == &fname
                        || game_art::canonical_game_key(&canon_plat, r) == item_key
                })
                .cloned()
                .collect()
        };
        if !rom_names.is_empty() && matched_aliases.is_empty() {
            continue;
        }
        let parent = it
            .parent_rel_path
            .as_deref()
            .and_then(|rel| by_rel.get(rel).copied());
        let mut internal_id = it
            .internal_id
            .clone()
            .or_else(|| parent.and_then(|p| p.internal_id.clone()));
        let mut internal_title = it
            .internal_title
            .clone()
            .or_else(|| parent.and_then(|p| p.internal_title.clone()));
        let mut sidecar_path = None;
        if let Some(root) = src_map.get(&it.source_id) {
            let full = Path::new(root).join(&it.rel_path);
            sidecar_path = game_art::find_sidecar_image(&full);
            if (internal_id.is_none() || internal_title.is_none())
                && let Ok(mut f) = fs::File::open(&full)
            {
                let mut buf = vec![0u8; 65536];
                if let Ok(n) = f.read(&mut buf)
                    && let Some(hdr) =
                        tau_engine::rom_header::inspect_rom_header(&buf[..n], Some(&canon_plat))
                {
                    if internal_id.is_none() {
                        internal_id = hdr.internal_id;
                    }
                    if internal_title.is_none() {
                        internal_title = hdr.internal_title;
                    }
                }
            }
        }
        let fallback_rom_name = parent.map(|p| {
            p.rel_path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&p.rel_path)
                .to_string()
        });
        let hint = ArtHint {
            canonical_title: it
                .canonical_title
                .clone()
                .or_else(|| parent.and_then(|p| p.canonical_title.clone())),
            internal_id,
            internal_title,
            crc32: it
                .normalized_crc32
                .clone()
                .or_else(|| it.raw_crc32.clone())
                .or_else(|| {
                    parent.and_then(|p| p.normalized_crc32.clone().or_else(|| p.raw_crc32.clone()))
                }),
            sha256: it
                .normalized_sha256
                .clone()
                .or_else(|| it.raw_sha256.clone())
                .or_else(|| {
                    parent.and_then(|p| p.normalized_sha256.clone().or_else(|| p.raw_sha256.clone()))
                }),
            hash_lookup,
            fallback_rom_name,
            sidecar_path,
        };
        for alias in matched_aliases {
            map.entry(alias).or_insert_with(|| hint.clone());
        }
        map.entry(fname).or_insert(hint);
    }
    map
}

fn find_library_rom_path(
    store: &tau_host::HostStore,
    platform_id: &str,
    rom_name: &str,
) -> Option<PathBuf> {
    let canon_plat = game_art::canonical_platform_id(platform_id);
    let wanted_rel = rom_name.trim().replace('\\', "/");
    let wanted_fname = wanted_rel.rsplit('/').next().unwrap_or(&wanted_rel);
    let wanted_key = game_art::canonical_game_key(&canon_plat, wanted_fname);
    if wanted_fname.is_empty() {
        return None;
    }

    let sources: HashMap<String, String> = store
        .library_source_list()
        .ok()?
        .into_iter()
        .map(|s| (s.id, s.location))
        .collect();
    let items = match store.vault_list_items(Some(&canon_plat), None) {
        Ok(list) if !list.is_empty() => list,
        _ => store
            .vault_list_items(None, None)
            .ok()?
            .into_iter()
            .filter(|it| {
                it.platform_id
                    .as_deref()
                    .is_some_and(|p| game_art::canonical_platform_id(p) == canon_plat)
            })
            .collect(),
    };

    let candidate_of = |rank_fn: &dyn Fn(&tau_engine::library_source::VaultItemRecord) -> bool| {
        items.iter().find_map(|it| {
            if !rank_fn(it) {
                return None;
            }
            let root = sources.get(&it.source_id)?;
            let rel = it.rel_path.replace('\\', "/");
            if rel.split('/').any(|seg| seg == "..") {
                return None;
            }
            let full = Path::new(root).join(&it.rel_path);
            let parent = full.parent()?;
            parent.is_dir().then_some(full)
        })
    };

    candidate_of(&|it| it.rel_path.replace('\\', "/") == wanted_rel)
        .or_else(|| {
            candidate_of(&|it| {
                it.rel_path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(&it.rel_path)
                    == wanted_fname
            })
        })
        .or_else(|| {
            candidate_of(&|it| {
                it.rel_path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(&it.rel_path)
                    .eq_ignore_ascii_case(wanted_fname)
            })
        })
        .or_else(|| {
            candidate_of(&|it| game_art::canonical_game_key(&canon_plat, &it.rel_path) == wanted_key)
        })
}

pub(crate) fn cache_dir(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?
        .join("game-art-v2"))
}

pub(crate) fn overrides_dir(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(data_dir(app)?.join("game-art-overrides"))
}

/// Resolves automatic artwork (override -> local cache -> Libretro Thumbnails / CDN / GameTDB / Hasheous / Homebrew Hub)
/// for a batch of ROMs. Never reads or writes SD cards.
#[tauri::command(async)]
pub fn game_art_resolve_batch(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    platform_id: String,
    rom_names: Vec<String>,
    kind: Option<GameArtKind>,
    force: Option<bool>,
) -> Result<Vec<GameArtResult>, TauError> {
    let cache = cache_dir(&app)?;
    let overrides = overrides_dir(&app)?;
    let trimmed: Vec<String> = rom_names
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .take(MAX_BATCH_ROMS)
        .collect();
    if trimmed.is_empty() || platform_id.trim().is_empty() {
        return Ok(Vec::new());
    }
    let hints = build_art_hints(&state, platform_id.trim(), &trimmed);
    let enhance = read_enhance_config(&state.store);
    Ok(libretro_thumbs::resolve_batch_with_hints_config(
        &cache,
        &overrides,
        platform_id.trim(),
        &trimmed,
        kind.unwrap_or_default(),
        force.unwrap_or(false),
        &hints,
        enhance,
    ))
}

#[tauri::command(async)]
pub fn game_art_enhance_config_get(state: tauri::State<'_, HostState>) -> CoverEnhanceConfig {
    read_enhance_config(&state.store)
}

#[tauri::command(async)]
pub fn game_art_enhance_config_set(
    state: tauri::State<'_, HostState>,
    config: CoverEnhanceConfig,
) -> Result<CoverEnhanceConfig, TauError> {
    let clean = config.sanitized();
    let json = serde_json::to_string(&clean)
        .map_err(|e| TauError { code: ErrorCode::Json, message: e.to_string() })?;
    state
        .store
        .kv_set(ENHANCE_KV_NS, ENHANCE_KV_KEY, &json)
        .map_err(|e| TauError { code: ErrorCode::Io, message: e.to_string() })?;
    Ok(clean)
}

struct RawCoverSource {
    bytes: Vec<u8>,
    kind: GameArtKind,
    source: GameArtSourceKind,
    matched_name: Option<String>,
    libretro_system: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn load_raw_source_for_action(
    app: &tauri::AppHandle,
    state: &HostState,
    platform_id: &str,
    rom_name: &str,
    libretro_system: Option<&str>,
    libretro_kind: Option<GameArtKind>,
    libretro_name: Option<&str>,
    source_path: Option<&str>,
    source_url: Option<&str>,
    use_current: bool,
) -> Result<RawCoverSource, TauError> {
    let cache = cache_dir(app)?;
    let overrides = overrides_dir(app)?;
    let plat = platform_id.trim();
    let rom = rom_name.trim();

    if let Some(url) = source_url.map(str::trim).filter(|s| !s.is_empty()) {
        let bytes = tau_net::art_sources::fetch_user_image_url(&cache, url)?;
        return Ok(RawCoverSource {
            bytes,
            kind: GameArtKind::Boxart,
            source: GameArtSourceKind::OverrideLocal,
            matched_name: Some(url.to_string()),
            libretro_system: None,
        });
    }

    if let Some(path) = source_path.map(str::trim).filter(|s| !s.is_empty()) {
        let bytes = game_art::read_local_image_bytes(Path::new(path))?;
        let label = Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .map(ToString::to_string);
        return Ok(RawCoverSource {
            bytes,
            kind: GameArtKind::Boxart,
            source: GameArtSourceKind::OverrideLocal,
            matched_name: label,
            libretro_system: None,
        });
    }

    if let (Some(sys), Some(name)) = (
        libretro_system.map(str::trim).filter(|s| !s.is_empty()),
        libretro_name.map(str::trim).filter(|s| !s.is_empty()),
    ) {
        let kind = libretro_kind.unwrap_or_default();
        let bytes = libretro_thumbs::fetch_thumbnail_bytes(&cache, sys, kind, name)?
            .ok_or_else(|| TauError {
                code: ErrorCode::NotFound,
                message: format!("Could not download “{name}” from Libretro Thumbnails."),
            })?;
        return Ok(RawCoverSource {
            bytes,
            kind,
            source: GameArtSourceKind::OverrideLibretro,
            matched_name: Some(name.to_string()),
            libretro_system: Some(sys.to_string()),
        });
    }

    if use_current {
        if let Some((raw, ovr)) = game_art::read_override_source_bytes(&overrides, plat, rom)? {
            return Ok(RawCoverSource {
                bytes: raw,
                kind: ovr.kind,
                source: ovr.source,
                matched_name: ovr.matched_name,
                libretro_system: ovr.libretro_system,
            });
        }
        if let Some(rom_path) = find_library_rom_path(&state.store, plat, rom)
            && let Some(sidecar) = game_art::find_sidecar_image(&rom_path)
            && let Ok(bytes) = game_art::read_local_image_bytes(&sidecar)
        {
            let label = sidecar
                .file_name()
                .and_then(|s| s.to_str())
                .map(ToString::to_string);
            return Ok(RawCoverSource {
                bytes,
                kind: GameArtKind::Boxart,
                source: GameArtSourceKind::OverrideLocal,
                matched_name: label,
                libretro_system: None,
            });
        }
        let hints = build_art_hints(state, plat, &[rom.to_string()]);
        if let Some((kind, sys, matched, bytes)) = libretro_thumbs::resolve_raw_source_with_hint(
            &cache,
            plat,
            rom,
            GameArtKind::Boxart,
            hints.get(rom),
        ) {
            let is_sidecar = sys.is_empty();
            return Ok(RawCoverSource {
                bytes,
                kind,
                source: if is_sidecar {
                    GameArtSourceKind::OverrideLocal
                } else {
                    GameArtSourceKind::OverrideLibretro
                },
                matched_name: Some(matched),
                libretro_system: (!is_sidecar).then_some(sys),
            });
        }
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: "No existing artwork found for this game yet.".into(),
        });
    }

    Err(TauError {
        code: ErrorCode::InvalidPathReference,
        message: "Choose a Libretro thumbnail, image URL, or local image file first.".into(),
    })
}

/// Computes a live before/after framing & quality preview without modifying saved overrides.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn game_art_preview_enhanced(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    platform_id: String,
    rom_name: String,
    libretro_system: Option<String>,
    libretro_kind: Option<GameArtKind>,
    libretro_name: Option<String>,
    source_path: Option<String>,
    source_url: Option<String>,
    use_current: Option<bool>,
    auto_frame: bool,
    auto_optimize: bool,
    crop_rect: Option<[f32; 4]>,
) -> Result<GameArtEnhancePreview, TauError> {
    let loaded = load_raw_source_for_action(
        &app,
        &state,
        &platform_id,
        &rom_name,
        libretro_system.as_deref(),
        libretro_kind,
        libretro_name.as_deref(),
        source_path.as_deref(),
        source_url.as_deref(),
        use_current.unwrap_or(false),
    )?;
    let original_data_url = game_art::image_data_url(&loaded.bytes)?;
    let mut cfg = read_enhance_config(&state.store);
    cfg.auto_frame = auto_frame;
    cfg.auto_optimize = auto_optimize;
    let (enhanced, report, modified) =
        cover_enhance::enhance_image_bytes_with_crop(&loaded.bytes, loaded.kind, cfg, crop_rect)?;
    let enhanced_data_url = if modified {
        game_art::image_data_url(&enhanced)?
    } else {
        original_data_url.clone()
    };
    Ok(GameArtEnhancePreview {
        original_data_url,
        enhanced_data_url,
        modified,
        report,
    })
}

/// Searches Libretro Thumbnails for interactive picker candidates matching a query.
#[tauri::command(async)]
pub fn game_art_search(
    app: tauri::AppHandle,
    platform_id: String,
    query: String,
    kind: Option<GameArtKind>,
    limit: Option<usize>,
) -> Result<Vec<GameArtCandidate>, TauError> {
    let cache = cache_dir(&app)?;
    libretro_thumbs::search_candidates(
        &cache,
        platform_id.trim(),
        query.trim(),
        kind.unwrap_or_default(),
        limit.unwrap_or(18),
    )
}

/// Reads and validates a user-picked local image file for preview inside the game artwork picker.
#[tauri::command(async)]
pub fn game_art_preview_local(source_path: String) -> Result<String, TauError> {
    game_art::read_local_preview_data_url(Path::new(&source_path))
}

/// Saves an app-local per-game artwork override from a Libretro pick, current cover, or a local image file.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn game_art_set_override(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    platform_id: String,
    rom_name: String,
    libretro_system: Option<String>,
    libretro_kind: Option<GameArtKind>,
    libretro_name: Option<String>,
    source_path: Option<String>,
    source_url: Option<String>,
    use_current: Option<bool>,
    auto_frame: Option<bool>,
    auto_optimize: Option<bool>,
    crop_rect: Option<[f32; 4]>,
    save_next_to_rom: Option<bool>,
) -> Result<GameArtResult, TauError> {
    let cache = cache_dir(&app)?;
    let overrides = overrides_dir(&app)?;
    let plat = platform_id.trim();
    let rom = rom_name.trim();
    if rom.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Choose a game first.".into(),
        });
    }

    let loaded = load_raw_source_for_action(
        &app,
        &state,
        plat,
        rom,
        libretro_system.as_deref(),
        libretro_kind,
        libretro_name.as_deref(),
        source_path.as_deref(),
        source_url.as_deref(),
        use_current.unwrap_or(false),
    )?;
    let mut cfg = read_enhance_config(&state.store);
    if let Some(v) = auto_frame {
        cfg.auto_frame = v;
    }
    if let Some(v) = auto_optimize {
        cfg.auto_optimize = v;
    }
    let (final_bytes, _, _) =
        cover_enhance::enhance_image_bytes_with_crop(&loaded.bytes, loaded.kind, cfg, crop_rect)?;
    let mut result = game_art::write_override_bytes_with_raw(
        &overrides,
        plat,
        rom,
        &final_bytes,
        Some(&loaded.bytes),
        loaded.kind,
        loaded.source,
        loaded.matched_name.as_deref(),
        loaded.libretro_system.as_deref(),
    )?;

    let should_write_sidecar = save_next_to_rom
        .unwrap_or_else(|| source_url.as_deref().is_some_and(|s| !s.trim().is_empty()));
    if should_write_sidecar && let Some(rom_path) = find_library_rom_path(&state.store, plat, rom) {
        let sidecar = game_art::write_sidecar_next_to_rom(&rom_path, &final_bytes)?;
        result.saved_sidecar_path = Some(sidecar.to_string_lossy().into_owned());
    }

    libretro_thumbs::clear_miss_marker(&cache, plat, rom);
    Ok(result)
}

/// Clears a saved per-game artwork override (and any negative miss marker so auto lookup can run).
#[tauri::command(async)]
pub fn game_art_clear_override(
    app: tauri::AppHandle,
    platform_id: String,
    rom_name: String,
) -> Result<bool, TauError> {
    let cache = cache_dir(&app)?;
    let overrides = overrides_dir(&app)?;
    libretro_thumbs::clear_miss_marker(&cache, platform_id.trim(), rom_name.trim());
    game_art::clear_override(&overrides, platform_id.trim(), rom_name.trim())
}

/// Resolves game genres and display regions from cached `libretro-database` metadata.
#[tauri::command(async)]
pub fn game_meta_resolve_batch(
    app: tauri::AppHandle,
    platform_id: String,
    rom_names: Vec<String>,
) -> Result<Vec<GameMeta>, TauError> {
    let cache = cache_dir(&app)?;
    let trimmed: Vec<String> = rom_names
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .take(MAX_META_ROMS)
        .collect();
    if trimmed.is_empty() || platform_id.trim().is_empty() {
        return Ok(Vec::new());
    }
    Ok(libretro_thumbs::resolve_genres_batch(
        &cache,
        platform_id.trim(),
        &trimmed,
    ))
}

/// Resolves detailed game metadata and available images (Boxart, Title screen, Screenshot) for one game.
#[tauri::command(async)]
pub fn game_details_read(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    platform_id: String,
    rom_name: String,
) -> Result<GameDetailsView, TauError> {
    let cache = cache_dir(&app)?;
    let overrides = overrides_dir(&app)?;
    let hints = build_art_hints(&state, platform_id.trim(), std::slice::from_ref(&rom_name));
    let enhance = read_enhance_config(&state.store);
    libretro_thumbs::resolve_game_details_with_hint_config(
        &cache,
        &overrides,
        platform_id.trim(),
        rom_name.trim(),
        hints.get(rom_name.trim()),
        enhance,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::library_source::{LibrarySourceConfig, LibrarySourceKind, VaultItemRecord};

    #[test]
    fn finds_library_rom_writes_sidecar_and_discovers_it_in_hints() {
        let dir = std::env::temp_dir().join(format!("tau_game_art_cmds_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let roms = dir.join("roms").join("zx");
        fs::create_dir_all(&roms).unwrap();
        let rom_file = roms.join("Manic Miner.tzx");
        fs::write(&rom_file, b"tape").unwrap();

        let store = tau_host::HostStore::open(&dir.join("host.sqlite")).unwrap();
        store
            .library_source_upsert(&LibrarySourceConfig {
                id: "s1".into(),
                name: "Local".into(),
                kind: LibrarySourceKind::LocalVault,
                location: dir.join("roms").to_string_lossy().into_owned(),
                enabled: true,
                capabilities: Default::default(),
            })
            .unwrap();
        store
            .vault_replace_source_items(
                "s1",
                &[VaultItemRecord {
                    source_id: "s1".into(),
                    rel_path: "zx/Manic Miner.tzx".into(),
                    platform_id: Some("zxspectrum".into()),
                    title: "Manic Miner".into(),
                    canonical_title: None,
                    region: None,
                    bytes: 4,
                    hash_method: None,
                    raw_crc32: None,
                    raw_sha256: None,
                    normalized_crc32: None,
                    normalized_sha256: None,
                    dat_verified: false,
                    updated_at_unix: 0,
                    internal_id: None,
                    internal_title: None,
                    parent_rel_path: None,
                    mod_label: None,
                    is_recognized: true,
                    system_file: false,
                }],
            )
            .unwrap();

        let found =
            find_library_rom_path(&store, "zxspectrum", "zx/Manic Miner.tzx").unwrap();
        assert_eq!(found, rom_file);

        let sidecar =
            game_art::write_sidecar_next_to_rom(&found, b"\x89PNG\r\n\x1a\nfakepng").unwrap();
        assert_eq!(sidecar, roms.join("Manic Miner.png"));

        let hints =
            build_art_hints_from_store(&store, None, "zxspectrum", &["zx/Manic Miner.tzx".into()]);
        assert_eq!(
            hints.get("zx/Manic Miner.tzx").and_then(|h| h.sidecar_path.as_deref()),
            Some(sidecar.as_path())
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

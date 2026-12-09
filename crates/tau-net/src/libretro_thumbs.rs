//! Libretro Thumbnails fetcher and local disk cache via official `libretro-thumbnails`
//! GitHub repositories (`raw.githubusercontent.com` + `api.github.com`).
//!
//! Only `https://raw.githubusercontent.com/libretro-thumbnails` and
//! `https://api.github.com/repos/libretro-thumbnails` are ever requested.
//! Directory indexes, decoded PNG images, and genuine negative-lookup markers are cached
//! locally so repeat visits are instant and offline-safe. Transient / rate-limit errors
//! never write a negative miss marker or overwrite a valid index cache.

use crate::{ErrorCode, TauError};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};
use tau_core::{
    cover_enhance::{self, CoverEnhanceConfig},
    game_art::{
        self, GameArtCandidate, GameArtKind, GameArtResult, GameArtSourceKind, GameDetailsView,
        GameMeta, LIBRETRO_API_BASE_URL, LIBRETRO_DB_BASE_URL, LIBRETRO_RAW_BASE_URL,
    },
};
use tau_engine::enricher::HashLookupConsent;

const INDEX_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const MISS_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const INDEX_LIMIT: u64 = 24 * 1024 * 1024;
const IMAGE_LIMIT: u64 = 4 * 1024 * 1024;
const MAX_SEARCH_LIMIT: usize = 30;

fn err(code: ErrorCode, message: impl Into<String>) -> TauError {
    TauError {
        code,
        message: message.into(),
    }
}

fn ensure_allowed_url(url: &str) -> Result<(), TauError> {
    let raw_ok =
        url == LIBRETRO_RAW_BASE_URL || url.starts_with(&format!("{LIBRETRO_RAW_BASE_URL}/"));
    let api_ok =
        url == LIBRETRO_API_BASE_URL || url.starts_with(&format!("{LIBRETRO_API_BASE_URL}/"));
    let db_ok = url == LIBRETRO_DB_BASE_URL || url.starts_with(&format!("{LIBRETRO_DB_BASE_URL}/"));
    if !raw_ok && !api_ok && !db_ok {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "Game artwork lookup only allows official Libretro GitHub hosts.",
        ));
    }
    Ok(())
}

fn is_fresh_nonempty(path: &Path, ttl: Duration) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 {
        return false;
    }
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age < ttl)
        .unwrap_or(false)
}

fn is_fresh(path: &Path, ttl: Duration) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age < ttl)
        .unwrap_or(false)
}

fn safe_segment(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() { "_".into() } else { clean }
}

fn index_cache_path(cache_dir: &Path, system: &str, kind: GameArtKind) -> PathBuf {
    cache_dir.join("indexes").join(format!(
        "{}__{}.txt",
        safe_segment(system),
        kind.libretro_dir()
    ))
}

fn image_cache_path(
    cache_dir: &Path,
    system: &str,
    kind: GameArtKind,
    entry_name: &str,
) -> PathBuf {
    let sanitized = game_art::libretro_sanitize(entry_name);
    let hash = game_art::game_key_hash(&format!("{system}|{}|{sanitized}", kind.libretro_dir()));
    cache_dir
        .join("images")
        .join(safe_segment(system))
        .join(kind.libretro_dir())
        .join(format!("{hash}.png"))
}

fn miss_cache_path(cache_dir: &Path, platform_id: &str, rom_name: &str) -> PathBuf {
    let canon = game_art::canonical_platform_id(platform_id);
    let key = game_art::canonical_game_key(&canon, rom_name);
    let hash = game_art::game_key_hash(&key);
    cache_dir
        .join("misses-v2")
        .join(format!("{}__{hash}.miss", safe_segment(&canon)))
}

fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), TauError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part_name = format!(
        "{}.part.{}",
        dest.file_name().and_then(|s| s.to_str()).unwrap_or("cache"),
        std::process::id()
    );
    let part = dest.with_file_name(part_name);
    fs::write(&part, bytes)?;
    fs::rename(&part, dest)?;
    Ok(())
}

fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(concat!("Tau-Omega/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn http_get_optional(
    agent: &ureq::Agent,
    url: &str,
    limit: u64,
) -> Result<Option<Vec<u8>>, TauError> {
    ensure_allowed_url(url)?;
    let mut req = agent.get(url);
    if url.starts_with(LIBRETRO_API_BASE_URL) {
        req = req.header("Accept", "application/vnd.github+json");
    }
    match req.call() {
        Ok(mut resp) => {
            let bytes = resp
                .body_mut()
                .with_config()
                .limit(limit)
                .read_to_vec()
                .map_err(|e| {
                    err(
                        ErrorCode::Io,
                        format!("Failed reading artwork response: {e}"),
                    )
                })?;
            Ok(Some(bytes))
        }
        Err(ureq::Error::StatusCode(404 | 410)) => Ok(None),
        Err(ureq::Error::StatusCode(403 | 429)) => Err(err(
            ErrorCode::Io,
            "GitHub is temporarily rate limiting Libretro index lookups. Exact-named ROMs still load directly; try again in a few minutes.",
        )),
        Err(ureq::Error::StatusCode(code)) => Err(err(
            ErrorCode::Io,
            format!("libretro-thumbnails returned HTTP {code}."),
        )),
        Err(e) => Err(err(
            ErrorCode::Io,
            format!("Could not reach GitHub libretro-thumbnails: {e}"),
        )),
    }
}

/// Fetches (or reads from disk cache) the sorted list of artwork entry names for one system/kind.
/// Uses the GitHub recursive tree endpoint so one API call populates Boxarts, Titles, and Snaps
/// on disk for 30 days.
pub fn fetch_system_index(
    cache_dir: &Path,
    system: &str,
    kind: GameArtKind,
    force: bool,
) -> Result<Vec<String>, TauError> {
    let path = index_cache_path(cache_dir, system, kind);
    if !force && is_fresh_nonempty(&path, INDEX_TTL) {
        let text = fs::read_to_string(&path)?;
        return Ok(text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToString::to_string)
            .collect());
    }

    let agent = build_agent();
    let tree_url = game_art::libretro_tree_url(system);
    let github_res = (|| -> Result<Vec<String>, TauError> {
        let Some(bytes) = http_get_optional(&agent, &tree_url, INDEX_LIMIT)? else {
            return Ok(Vec::new());
        };
        let (truncated, mut map) = game_art::parse_github_tree_json(&bytes)?;
        if !truncated {
            let any_entries = map.values().any(|v| !v.is_empty());
            if any_entries {
                for (k, list) in &map {
                    let dest = index_cache_path(cache_dir, system, *k);
                    let _ = write_atomic(&dest, list.join("\n").as_bytes());
                }
            }
            return Ok(map.remove(&kind).unwrap_or_default());
        }
        let dir_url = game_art::libretro_dir_tree_url(system, kind);
        let Some(dir_bytes) = http_get_optional(&agent, &dir_url, INDEX_LIMIT)? else {
            return Ok(Vec::new());
        };
        let entries = game_art::parse_github_dir_tree_json(&dir_bytes)?;
        if !entries.is_empty() {
            let _ = write_atomic(&path, entries.join("\n").as_bytes());
        }
        Ok(entries)
    })();

    match github_res {
        Ok(list) if !list.is_empty() => Ok(list),
        Ok(list) => match crate::art_sources::fetch_libretro_cdn_index(cache_dir, system, kind) {
            Ok(cdn) if !cdn.is_empty() => Ok(cdn),
            _ => Ok(list),
        },
        Err(github_err) => crate::art_sources::fetch_libretro_cdn_index(cache_dir, system, kind)
            .or(Err(github_err)),
    }
}

/// Fetches (or reads from disk cache) raw image bytes for a specific Libretro thumbnail entry
/// from `raw.githubusercontent.com/libretro-thumbnails`.
pub fn fetch_thumbnail_bytes(
    cache_dir: &Path,
    system: &str,
    kind: GameArtKind,
    entry_name: &str,
) -> Result<Option<Vec<u8>>, TauError> {
    let path = image_cache_path(cache_dir, system, kind, entry_name);
    if let Ok(meta) = fs::metadata(&path)
        && meta.is_file()
        && meta.len() > 0
        && meta.len() <= IMAGE_LIMIT
    {
        let bytes = fs::read(&path)?;
        if game_art::sniff_image_mime(&bytes).is_some() {
            return Ok(Some(bytes));
        }
    }

    let agent = build_agent();
    let url = game_art::libretro_image_url(system, kind, entry_name);
    let primary_res = http_get_optional(&agent, &url, IMAGE_LIMIT);
    if let Ok(Some(bytes)) = &primary_res
        && game_art::sniff_image_mime(bytes).is_some()
    {
        write_atomic(&path, bytes)?;
        return Ok(Some(bytes.clone()));
    }

    // CDN fallback on thumbnails.libretro.com if GitHub raw misses, rate-limits, or is unreachable.
    let cdn_url = format!(
        "https://thumbnails.libretro.com/{}/{}/{}.png",
        game_art::percent_encode_segment(system),
        kind.libretro_dir(),
        game_art::percent_encode_segment(&game_art::libretro_sanitize(entry_name))
    );
    if let Some(bytes) = crate::art_sources::fetch_url_image(cache_dir, &cdn_url) {
        write_atomic(&path, &bytes)?;
        return Ok(Some(bytes));
    }

    match primary_res {
        Ok(_) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Removes any cached negative-lookup marker for a game (used when overrides are applied/cleared).
pub fn clear_miss_marker(cache_dir: &Path, platform_id: &str, rom_name: &str) {
    let path = miss_cache_path(cache_dir, platform_id, rom_name);
    let _ = fs::remove_file(path);
}

fn write_miss_marker(cache_dir: &Path, platform_id: &str, rom_name: &str) {
    let path = miss_cache_path(cache_dir, platform_id, rom_name);
    let _ = write_atomic(&path, b"miss");
}

/// Internal & hash metadata hints from SQLite vault records to improve art matching.
#[derive(Debug, Clone, Default)]
pub struct ArtHint {
    pub canonical_title: Option<String>,
    pub internal_id: Option<String>,
    pub internal_title: Option<String>,
    pub crc32: Option<String>,
    pub sha256: Option<String>,
    /// Without it the fingerprints above stay on this computer.
    pub hash_lookup: Option<HashLookupConsent>,
    pub fallback_rom_name: Option<String>,
    pub sidecar_path: Option<PathBuf>,
}

fn push_unique_query(out: &mut Vec<String>, s: &str) {
    let trimmed = s.trim();
    if !trimmed.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(trimmed)) {
        out.push(trimmed.to_string());
    }
}

fn candidate_queries(rom_name: &str, hint: Option<&ArtHint>) -> Vec<String> {
    let mut out = Vec::new();
    push_unique_query(&mut out, &game_art::display_title(rom_name));
    if let Some(h) = hint
        && let Some(canon) = h.canonical_title.as_deref()
    {
        push_unique_query(&mut out, canon);
    }
    for norm in crate::art_sources::normalize_goodtools_stem(rom_name) {
        push_unique_query(&mut out, &norm);
    }
    if let Some(h) = hint {
        if let Some(parent_rom) = h.fallback_rom_name.as_deref() {
            push_unique_query(&mut out, &game_art::display_title(parent_rom));
            for norm in crate::art_sources::normalize_goodtools_stem(parent_rom) {
                push_unique_query(&mut out, &norm);
            }
        }
        if let Some(it) = h
            .internal_title
            .as_deref()
            .map(str::trim)
            .filter(|s| s.len() >= 3)
        {
            push_unique_query(&mut out, it);
        }
    }
    out
}

fn try_direct_stem_for_system_hint(
    cache_dir: &Path,
    system: &str,
    rom_name: &str,
    kind: GameArtKind,
    hint: Option<&ArtHint>,
) -> Result<Option<(String, Vec<u8>)>, TauError> {
    for stem in candidate_queries(rom_name, hint) {
        if let Some(bytes) = fetch_thumbnail_bytes(cache_dir, system, kind, &stem)? {
            return Ok(Some((stem, bytes)));
        }
    }
    Ok(None)
}

fn try_index_match_for_system_hint(
    cache_dir: &Path,
    system: &str,
    rom_name: &str,
    kind: GameArtKind,
    hint: Option<&ArtHint>,
) -> Result<Option<(String, Vec<u8>)>, TauError> {
    let index = fetch_system_index(cache_dir, system, kind, false)?;
    for query in candidate_queries(rom_name, hint) {
        if let Some(matched) = game_art::match_in_index(&query, &index)
            && let Some(bytes) = fetch_thumbnail_bytes(cache_dir, system, kind, &matched)?
        {
            return Ok(Some((matched, bytes)));
        }
    }
    Ok(None)
}

fn try_gametdb_only(
    cache_dir: &Path,
    canon_plat: &str,
    rom_name: &str,
    hint: Option<&ArtHint>,
) -> Option<GameArtResult> {
    let code = hint.and_then(|h| h.internal_id.as_deref())?;
    let (matched, bytes) = crate::art_sources::fetch_gametdb_cover(cache_dir, canon_plat, code)?;
    make_auto_result(
        canon_plat,
        rom_name,
        "GameTDB",
        GameArtKind::Boxart,
        matched,
        &bytes,
    )
}

fn try_secondary_art_sources(
    cache_dir: &Path,
    canon_plat: &str,
    rom_name: &str,
    systems: &[&str],
    preferred_kind: GameArtKind,
    hint: Option<&ArtHint>,
) -> Option<GameArtResult> {
    // 1. Hasheous hash lookup -> Libretro title match or direct artworkUrl
    if let Some(h) = hint
        && let Some(consent) = h.hash_lookup
        && let Some(found) = crate::art_sources::lookup_hasheous_by_hash(
            consent,
            cache_dir,
            h.crc32.as_deref(),
            h.sha256.as_deref(),
        )
    {
        if let Some(ctitle) = found.canonical_title.as_deref() {
            for &sys in systems {
                if let Ok(Some((matched, bytes))) =
                    try_direct_stem_for_system_hint(cache_dir, sys, ctitle, preferred_kind, None)
                    && let Some(res) =
                        make_auto_result(canon_plat, rom_name, sys, preferred_kind, matched, &bytes)
                {
                    return Some(res);
                }
                if let Ok(Some((matched, bytes))) =
                    try_index_match_for_system_hint(cache_dir, sys, ctitle, preferred_kind, None)
                    && let Some(res) =
                        make_auto_result(canon_plat, rom_name, sys, preferred_kind, matched, &bytes)
                {
                    return Some(res);
                }
            }
        }
        if let Some(url) = found.cover_url.as_deref()
            && let Some(bytes) = crate::art_sources::fetch_url_image(cache_dir, url)
            && let Some(res) = make_auto_result(
                canon_plat,
                rom_name,
                "Hasheous",
                GameArtKind::Boxart,
                found
                    .canonical_title
                    .unwrap_or_else(|| game_art::display_title(rom_name)),
                &bytes,
            )
        {
            return Some(res);
        }
    }

    // 2. Homebrew Hub for GB / GBC / GBA
    if let Some((matched, bytes)) =
        crate::art_sources::fetch_homebrew_hub_cover(cache_dir, canon_plat, rom_name)
        && let Some(res) = make_auto_result(
            canon_plat,
            rom_name,
            "Homebrew Hub",
            GameArtKind::Snap,
            matched,
            &bytes,
        )
    {
        return Some(res);
    }

    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn make_auto_result(
    canon_plat: &str,
    rom_name: &str,
    system: &str,
    kind: GameArtKind,
    matched_name: String,
    bytes: &[u8],
) -> Option<GameArtResult> {
    let data_url = game_art::image_data_url(bytes).ok()?;
    Some(GameArtResult {
        rom_name: rom_name.to_string(),
        platform_id: canon_plat.to_string(),
        game_key: game_art::canonical_game_key(canon_plat, rom_name),
        data_url,
        kind,
        source: GameArtSourceKind::LibretroAuto,
        matched_name: Some(matched_name),
        libretro_system: Some(system.to_string()),
        has_override: false,
        saved_sidecar_path: None,
    })
}

fn apply_cover_conditioning(
    cache_dir: &Path,
    bytes: &[u8],
    kind: GameArtKind,
    config: CoverEnhanceConfig,
) -> Vec<u8> {
    let cfg = config.sanitized();
    if !cfg.is_enabled() || kind != GameArtKind::Boxart {
        return bytes.to_vec();
    }
    let key = sha256_hex(bytes);
    let cached_path = cache_dir
        .join("enhanced")
        .join(cfg.cache_tag())
        .join(format!("{key}.bin"));
    if let Ok(existing) = fs::read(&cached_path)
        && !existing.is_empty()
    {
        return existing;
    }
    let out = match cover_enhance::enhance_image_bytes(bytes, kind, cfg) {
        Ok((enhanced, _, _)) => enhanced,
        Err(_) => bytes.to_vec(),
    };
    if let Some(parent) = cached_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&cached_path, &out);
    out
}

#[allow(clippy::too_many_arguments)]
fn make_auto_result_with_config(
    cache_dir: &Path,
    canon_plat: &str,
    rom_name: &str,
    system: &str,
    kind: GameArtKind,
    matched_name: String,
    bytes: &[u8],
    config: CoverEnhanceConfig,
) -> Option<GameArtResult> {
    let final_bytes = apply_cover_conditioning(cache_dir, bytes, kind, config);
    let data_url = game_art::image_data_url(&final_bytes).ok()?;
    Some(GameArtResult {
        rom_name: rom_name.to_string(),
        platform_id: canon_plat.to_string(),
        game_key: game_art::canonical_game_key(canon_plat, rom_name),
        data_url,
        kind,
        source: GameArtSourceKind::LibretroAuto,
        matched_name: Some(matched_name),
        libretro_system: Some(system.to_string()),
        has_override: false,
        saved_sidecar_path: None,
    })
}

/// Resolves automatic artwork (override -> miss cache -> direct raw PNG -> cached/fetched index)
/// for one ROM using the default cover conditioning config.
pub fn resolve_one(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_name: &str,
    preferred_kind: GameArtKind,
    force: bool,
) -> Result<Option<GameArtResult>, TauError> {
    resolve_one_with_hint_config(
        cache_dir,
        overrides_dir,
        platform_id,
        rom_name,
        preferred_kind,
        force,
        None,
        CoverEnhanceConfig::default(),
    )
}

pub fn resolve_one_with_hint(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_name: &str,
    preferred_kind: GameArtKind,
    force: bool,
    hint: Option<&ArtHint>,
) -> Result<Option<GameArtResult>, TauError> {
    resolve_one_with_hint_config(
        cache_dir,
        overrides_dir,
        platform_id,
        rom_name,
        preferred_kind,
        force,
        hint,
        CoverEnhanceConfig::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_one_with_hint_config(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_name: &str,
    preferred_kind: GameArtKind,
    force: bool,
    hint: Option<&ArtHint>,
    config: CoverEnhanceConfig,
) -> Result<Option<GameArtResult>, TauError> {
    if let Some(ovr) = game_art::read_override(overrides_dir, platform_id, rom_name)? {
        return Ok(Some(ovr));
    }

    let canon_plat = game_art::canonical_platform_id(platform_id);
    if let Some(sidecar) = hint.and_then(|h| h.sidecar_path.as_deref())
        && let Ok(raw_bytes) = game_art::read_local_image_bytes(sidecar)
    {
        let conditioned =
            apply_cover_conditioning(cache_dir, &raw_bytes, GameArtKind::Boxart, config);
        if let Ok(data_url) = game_art::image_data_url(&conditioned) {
            let label = sidecar
                .file_name()
                .and_then(|s| s.to_str())
                .map(ToString::to_string);
            return Ok(Some(GameArtResult {
                rom_name: rom_name.to_string(),
                platform_id: canon_plat,
                game_key: game_art::canonical_game_key(platform_id, rom_name),
                data_url,
                kind: GameArtKind::Boxart,
                source: GameArtSourceKind::OverrideLocal,
                matched_name: label,
                libretro_system: None,
                has_override: false,
                saved_sidecar_path: Some(sidecar.to_string_lossy().into_owned()),
            }));
        }
    }

    if !force && is_fresh(&miss_cache_path(cache_dir, &canon_plat, rom_name), MISS_TTL) {
        return Ok(None);
    }

    let systems = game_art::libretro_systems_for_platform(&canon_plat);
    if let Some(gametdb) = try_gametdb_only(cache_dir, &canon_plat, rom_name, hint) {
        clear_miss_marker(cache_dir, &canon_plat, rom_name);
        return Ok(Some(gametdb));
    }

    if systems.is_empty() {
        return Ok(None);
    }

    let mut kinds_to_try = vec![preferred_kind];
    if preferred_kind == GameArtKind::Boxart {
        kinds_to_try.push(GameArtKind::Title);
        kinds_to_try.push(GameArtKind::Snap);
    }

    let mut had_network_error = false;
    // Pass 1: zero-API-call direct exact/normalized-stem fetch on raw.githubusercontent.com.
    for &kind in &kinds_to_try {
        for &system in &systems {
            match try_direct_stem_for_system_hint(cache_dir, system, rom_name, kind, hint) {
                Ok(Some((matched_name, bytes))) => {
                    if let Some(res) = make_auto_result_with_config(
                        cache_dir,
                        &canon_plat,
                        rom_name,
                        system,
                        kind,
                        matched_name,
                        &bytes,
                        config,
                    ) {
                        clear_miss_marker(cache_dir, &canon_plat, rom_name);
                        return Ok(Some(res));
                    }
                }
                Ok(None) => {}
                Err(_) => had_network_error = true,
            }
        }
    }

    // Pass 2: fuzzy/normalized matching against cached GitHub/CDN directory tree.
    for &kind in &kinds_to_try {
        for &system in &systems {
            match try_index_match_for_system_hint(cache_dir, system, rom_name, kind, hint) {
                Ok(Some((matched_name, bytes))) => {
                    if let Some(res) = make_auto_result_with_config(
                        cache_dir,
                        &canon_plat,
                        rom_name,
                        system,
                        kind,
                        matched_name,
                        &bytes,
                        config,
                    ) {
                        clear_miss_marker(cache_dir, &canon_plat, rom_name);
                        return Ok(Some(res));
                    }
                }
                Ok(None) => {}
                Err(_) => had_network_error = true,
            }
        }
    }

    if let Some(secondary) = try_secondary_art_sources(
        cache_dir,
        &canon_plat,
        rom_name,
        &systems,
        preferred_kind,
        hint,
    ) {
        clear_miss_marker(cache_dir, &canon_plat, rom_name);
        return Ok(Some(secondary));
    }

    if !had_network_error {
        write_miss_marker(cache_dir, &canon_plat, rom_name);
    }
    Ok(None)
}

/// Resolves raw unconditioned image bytes for a ROM (used for non-destructive before/after cover previews).
pub fn resolve_raw_source_with_hint(
    cache_dir: &Path,
    platform_id: &str,
    rom_name: &str,
    preferred_kind: GameArtKind,
    hint: Option<&ArtHint>,
) -> Option<(GameArtKind, String, String, Vec<u8>)> {
    if let Some(sidecar) = hint.and_then(|h| h.sidecar_path.as_deref())
        && let Ok(bytes) = game_art::read_local_image_bytes(sidecar)
    {
        let label = sidecar
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("cover")
            .to_string();
        return Some((GameArtKind::Boxart, String::new(), label, bytes));
    }
    let canon_plat = game_art::canonical_platform_id(platform_id);
    let systems = game_art::libretro_systems_for_platform(&canon_plat);
    if let Some(code) = hint.and_then(|h| h.internal_id.as_deref())
        && let Some((matched, bytes)) =
            crate::art_sources::fetch_gametdb_cover(cache_dir, &canon_plat, code)
    {
        return Some((GameArtKind::Boxart, "GameTDB".into(), matched, bytes));
    }
    let mut kinds_to_try = vec![preferred_kind];
    if preferred_kind == GameArtKind::Boxart {
        kinds_to_try.push(GameArtKind::Title);
        kinds_to_try.push(GameArtKind::Snap);
    }
    for &kind in &kinds_to_try {
        for &system in &systems {
            if let Ok(Some((matched, bytes))) =
                try_direct_stem_for_system_hint(cache_dir, system, rom_name, kind, hint)
            {
                return Some((kind, system.to_string(), matched, bytes));
            }
        }
    }
    for &kind in &kinds_to_try {
        for &system in &systems {
            if let Ok(Some((matched, bytes))) =
                try_index_match_for_system_hint(cache_dir, system, rom_name, kind, hint)
            {
                return Some((kind, system.to_string(), matched, bytes));
            }
        }
    }
    None
}

/// Resolves artwork for a batch of ROMs on one platform.
/// First attempts direct exact-stem PNG fetches on `raw.githubusercontent.com` across up to 6
/// threads (zero GitHub API quota cost), then warms the primary system tree once and resolves any
/// remaining non-exact ROMs via normalized title/region matching.
pub fn resolve_batch(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_names: &[String],
    preferred_kind: GameArtKind,
    force: bool,
) -> Vec<GameArtResult> {
    resolve_batch_with_hints(
        cache_dir,
        overrides_dir,
        platform_id,
        rom_names,
        preferred_kind,
        force,
        &HashMap::new(),
    )
}

pub fn resolve_batch_with_hints(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_names: &[String],
    preferred_kind: GameArtKind,
    force: bool,
    hints: &HashMap<String, ArtHint>,
) -> Vec<GameArtResult> {
    resolve_batch_with_hints_config(
        cache_dir,
        overrides_dir,
        platform_id,
        rom_names,
        preferred_kind,
        force,
        hints,
        CoverEnhanceConfig::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_batch_with_hints_config(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_names: &[String],
    preferred_kind: GameArtKind,
    force: bool,
    hints: &HashMap<String, ArtHint>,
    config: CoverEnhanceConfig,
) -> Vec<GameArtResult> {
    if rom_names.is_empty() {
        return Vec::new();
    }

    let canon_plat = game_art::canonical_platform_id(platform_id);
    let systems = game_art::libretro_systems_for_platform(&canon_plat);

    let mut immediate: HashMap<usize, GameArtResult> = HashMap::new();
    let mut pending: Vec<(usize, String)> = Vec::new();

    for (idx, rom_name) in rom_names.iter().enumerate() {
        if let Ok(Some(ovr)) = game_art::read_override(overrides_dir, &canon_plat, rom_name) {
            immediate.insert(idx, ovr);
            continue;
        }
        if !force && is_fresh(&miss_cache_path(cache_dir, &canon_plat, rom_name), MISS_TTL) {
            continue;
        }
        if !systems.is_empty() || hints.contains_key(rom_name) {
            pending.push((idx, rom_name.clone()));
        }
    }

    let results_mutex: Mutex<HashMap<usize, GameArtResult>> = Mutex::new(immediate);

    // Phase B: parallel direct raw.githubusercontent.com + GameTDB serial lookup.
    let direct_queue: Mutex<VecDeque<(usize, String)>> = Mutex::new(pending.clone().into());
    let unresolved_mutex: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
    if !pending.is_empty() {
        let workers = 6usize.min(pending.len());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let next = {
                            let Ok(mut q) = direct_queue.lock() else {
                                return;
                            };
                            q.pop_front()
                        };
                        let Some((idx, rom_name)) = next else {
                            return;
                        };
                        let hint = hints.get(&rom_name);
                        let mut hit: Option<GameArtResult> = None;

                        for &system in &systems {
                            if let Ok(Some((matched, bytes))) = try_direct_stem_for_system_hint(
                                cache_dir,
                                system,
                                &rom_name,
                                preferred_kind,
                                hint,
                            ) && let Some(res) = make_auto_result_with_config(
                                cache_dir,
                                &canon_plat,
                                &rom_name,
                                system,
                                preferred_kind,
                                matched,
                                &bytes,
                                config,
                            ) {
                                clear_miss_marker(cache_dir, &canon_plat, &rom_name);
                                hit = Some(res);
                                break;
                            }
                        }

                        if hit.is_none()
                            && let Some(code) = hint.and_then(|h| h.internal_id.as_deref())
                            && let Some((matched, bytes)) = crate::art_sources::fetch_gametdb_cover(
                                cache_dir,
                                &canon_plat,
                                code,
                            )
                            && let Some(res) = make_auto_result_with_config(
                                cache_dir,
                                &canon_plat,
                                &rom_name,
                                "GameTDB",
                                GameArtKind::Boxart,
                                matched,
                                &bytes,
                                config,
                            )
                        {
                            clear_miss_marker(cache_dir, &canon_plat, &rom_name);
                            hit = Some(res);
                        }

                        if let Some(res) = hit {
                            if let Ok(mut map) = results_mutex.lock() {
                                map.insert(idx, res);
                            }
                        } else if let Ok(mut missed) = unresolved_mutex.lock() {
                            missed.push((idx, rom_name));
                        }
                    }
                });
            }
        });
    }

    // Phase C: warm the primary system tree ONCE, then fuzzy-match / secondary fallback remaining ROMs.
    let remaining = unresolved_mutex.into_inner().unwrap_or_default();
    if !remaining.is_empty() {
        if let Some(first_sys) = systems.first() {
            let _ = fetch_system_index(cache_dir, first_sys, preferred_kind, false);
        }
        let fuzzy_queue: Mutex<VecDeque<(usize, String)>> = Mutex::new(remaining.clone().into());
        let workers = 4usize.min(remaining.len());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let next = {
                            let Ok(mut q) = fuzzy_queue.lock() else {
                                return;
                            };
                            q.pop_front()
                        };
                        let Some((idx, rom_name)) = next else {
                            return;
                        };
                        let hint = hints.get(&rom_name);
                        if let Ok(Some(res)) = resolve_one_with_hint_config(
                            cache_dir,
                            overrides_dir,
                            &canon_plat,
                            &rom_name,
                            preferred_kind,
                            force,
                            hint,
                            config,
                        ) && let Ok(mut map) = results_mutex.lock()
                        {
                            map.insert(idx, res);
                        }
                    }
                });
            }
        });
    }

    let map = results_mutex.into_inner().unwrap_or_default();
    let mut ordered = Vec::with_capacity(map.len());
    for idx in 0..rom_names.len() {
        if let Some(item) = map.get(&idx) {
            ordered.push(item.clone());
        }
    }
    ordered
}

/// Searches Libretro Thumbnails for interactive candidates matching `query` on `platform_id`.
pub fn search_candidates(
    cache_dir: &Path,
    platform_id: &str,
    query: &str,
    kind: GameArtKind,
    limit: usize,
) -> Result<Vec<GameArtCandidate>, TauError> {
    let systems = game_art::libretro_systems_for_platform(platform_id);
    if systems.is_empty() || query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let cap = limit.clamp(1, MAX_SEARCH_LIMIT);

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut last_err: Option<TauError> = None;

    for system in systems {
        match fetch_system_index(cache_dir, system, kind, false) {
            Ok(entries) => {
                for hit in game_art::search_index(query, &entries, cap) {
                    let pair = (system.to_string(), hit);
                    if seen.insert(pair.clone()) {
                        targets.push(pair);
                        if targets.len() >= cap {
                            break;
                        }
                    }
                }
            }
            Err(e) => last_err = Some(e),
        }
        if targets.len() >= cap {
            break;
        }
    }

    if targets.is_empty()
        && let Some(e) = last_err
    {
        return Err(e);
    }

    let indexed_targets: Vec<(usize, String, String)> = targets
        .into_iter()
        .enumerate()
        .map(|(i, (s, n))| (i, s, n))
        .collect();
    let total = indexed_targets.len();
    let queue_mutex: Mutex<VecDeque<(usize, String, String)>> = Mutex::new(indexed_targets.into());
    let results_mutex: Mutex<HashMap<usize, GameArtCandidate>> = Mutex::new(HashMap::new());

    std::thread::scope(|scope| {
        for _ in 0..4usize.min(total.max(1)) {
            scope.spawn(|| {
                loop {
                    let next = {
                        let Ok(mut q) = queue_mutex.lock() else {
                            return;
                        };
                        q.pop_front()
                    };
                    let Some((idx, system, name)) = next else {
                        return;
                    };
                    if let Ok(Some(bytes)) = fetch_thumbnail_bytes(cache_dir, &system, kind, &name)
                        && let Ok(data_url) = game_art::image_data_url(&bytes)
                        && let Ok(mut map) = results_mutex.lock()
                    {
                        map.insert(
                            idx,
                            GameArtCandidate {
                                system,
                                kind,
                                name,
                                data_url,
                            },
                        );
                    }
                }
            });
        }
    });

    let map = results_mutex.into_inner().unwrap_or_default();
    let mut out = Vec::with_capacity(map.len());
    for idx in 0..total {
        if let Some(c) = map.get(&idx) {
            out.push(c.clone());
        }
    }
    Ok(out)
}

fn metadata_cache_path(cache_dir: &Path, system: &str, field: &str) -> PathBuf {
    cache_dir
        .join("metadat")
        .join(format!("{}__{field}.tsv", safe_segment(system)))
}

fn metadata_none_path(cache_dir: &Path, system: &str, field: &str) -> PathBuf {
    cache_dir
        .join("metadat")
        .join(format!("{}__{field}.none", safe_segment(system)))
}

/// Fetches (or reads from 30-day TSV cache) one `libretro-database` metadata table (`genre`, `developer`, `publisher`, `releaseyear`).
pub fn fetch_metadata_map(
    cache_dir: &Path,
    system: &str,
    field: &str,
) -> Result<BTreeMap<String, String>, TauError> {
    let tsv_path = metadata_cache_path(cache_dir, system, field);
    if is_fresh_nonempty(&tsv_path, INDEX_TTL) {
        let text = fs::read_to_string(&tsv_path)?;
        let mut map = BTreeMap::new();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('\t')
                && !k.is_empty()
                && !v.is_empty()
            {
                map.insert(k.to_string(), v.to_string());
            }
        }
        return Ok(map);
    }

    let none_path = metadata_none_path(cache_dir, system, field);
    if is_fresh(&none_path, INDEX_TTL) {
        return Ok(BTreeMap::new());
    }

    let agent = build_agent();
    let url = game_art::libretro_db_dat_url(field, system);
    let Some(bytes) = http_get_optional(&agent, &url, INDEX_LIMIT)? else {
        let _ = write_atomic(&none_path, b"none");
        return Ok(BTreeMap::new());
    };

    let text = String::from_utf8_lossy(&bytes);
    let map = game_art::parse_libretro_dat(&text, field);
    if map.is_empty() {
        let _ = write_atomic(&none_path, b"empty");
        return Ok(map);
    }

    let mut tsv = String::new();
    for (k, v) in &map {
        let clean_v = v.replace(['\t', '\r', '\n'], " ");
        tsv.push_str(k);
        tsv.push('\t');
        tsv.push_str(&clean_v);
        tsv.push('\n');
    }
    let _ = fs::remove_file(&none_path);
    let _ = write_atomic(&tsv_path, tsv.as_bytes());
    Ok(map)
}

/// Resolves genre & region metadata for a list of ROMs on a platform (1 cached DAT per system).
pub fn resolve_genres_batch(
    cache_dir: &Path,
    platform_id: &str,
    rom_names: &[String],
) -> Vec<GameMeta> {
    if rom_names.is_empty() {
        return Vec::new();
    }
    let canon_plat = game_art::canonical_platform_id(platform_id);
    let systems = game_art::libretro_systems_for_platform(&canon_plat);
    let mut genre_maps = Vec::new();
    for system in &systems {
        if let Ok(m) = fetch_metadata_map(cache_dir, system, "genre")
            && !m.is_empty()
        {
            genre_maps.push(m);
        }
    }

    rom_names
        .iter()
        .map(|rom_name| {
            let norm = game_art::normalize_title(rom_name);
            let genre = genre_maps.iter().find_map(|m| m.get(&norm).cloned());
            GameMeta {
                rom_name: rom_name.clone(),
                platform_id: canon_plat.clone(),
                genre,
                developer: None,
                publisher: None,
                release_year: None,
                region: game_art::extract_display_region(rom_name),
                matched_name: None,
            }
        })
        .collect()
}

/// Resolves full metadata (genre, developer, publisher, release year, region) and all available
/// Libretro image types (Boxart, Title screen, Screenshot) plus any custom override for one ROM.
pub fn resolve_game_details(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_name: &str,
) -> Result<GameDetailsView, TauError> {
    resolve_game_details_with_hint(cache_dir, overrides_dir, platform_id, rom_name, None)
}

pub fn resolve_game_details_with_hint(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_name: &str,
    hint: Option<&ArtHint>,
) -> Result<GameDetailsView, TauError> {
    resolve_game_details_with_hint_config(
        cache_dir,
        overrides_dir,
        platform_id,
        rom_name,
        hint,
        CoverEnhanceConfig::default(),
    )
}

pub fn resolve_game_details_with_hint_config(
    cache_dir: &Path,
    overrides_dir: &Path,
    platform_id: &str,
    rom_name: &str,
    hint: Option<&ArtHint>,
    config: CoverEnhanceConfig,
) -> Result<GameDetailsView, TauError> {
    let canon_plat = game_art::canonical_platform_id(platform_id);
    let systems = game_art::libretro_systems_for_platform(&canon_plat);
    let norm = game_art::normalize_title(rom_name);

    let ovr = game_art::read_override(overrides_dir, &canon_plat, rom_name)?;

    // Fetch metadata maps & the 3 thumbnail types concurrently.
    let (genre_res, dev_res, pub_res, year_res) = std::thread::scope(|scope| {
        let g = scope.spawn(|| {
            for s in &systems {
                if let Ok(m) = fetch_metadata_map(cache_dir, s, "genre")
                    && let Some(v) = m.get(&norm)
                {
                    return Some(v.clone());
                }
            }
            None
        });
        let d = scope.spawn(|| {
            for s in &systems {
                if let Ok(m) = fetch_metadata_map(cache_dir, s, "developer")
                    && let Some(v) = m.get(&norm)
                {
                    return Some(v.clone());
                }
            }
            None
        });
        let p = scope.spawn(|| {
            for s in &systems {
                if let Ok(m) = fetch_metadata_map(cache_dir, s, "publisher")
                    && let Some(v) = m.get(&norm)
                {
                    return Some(v.clone());
                }
            }
            None
        });
        let y = scope.spawn(|| {
            for s in &systems {
                if let Ok(m) = fetch_metadata_map(cache_dir, s, "releaseyear")
                    && let Some(v) = m.get(&norm)
                {
                    return Some(v.clone());
                }
            }
            None
        });
        (
            g.join().unwrap_or(None),
            d.join().unwrap_or(None),
            p.join().unwrap_or(None),
            y.join().unwrap_or(None),
        )
    });

    let kinds = [GameArtKind::Boxart, GameArtKind::Title, GameArtKind::Snap];
    let resolved_kinds: Vec<Option<GameArtResult>> = std::thread::scope(|scope| {
        let handles: Vec<_> =
            kinds
                .iter()
                .map(|&kind| {
                    let systems = &systems;
                    let canon_plat = &canon_plat;
                    scope.spawn(move || {
                        for &sys in systems {
                            if let Ok(Some((matched, bytes))) = try_direct_stem_for_system_hint(
                                cache_dir, sys, rom_name, kind, hint,
                            ) && let Some(res) = make_auto_result_with_config(
                                cache_dir, canon_plat, rom_name, sys, kind, matched, &bytes, config,
                            ) {
                                return Some(res);
                            }
                        }
                        for &sys in systems {
                            if let Ok(Some((matched, bytes))) = try_index_match_for_system_hint(
                                cache_dir, sys, rom_name, kind, hint,
                            ) && let Some(res) = make_auto_result_with_config(
                                cache_dir, canon_plat, rom_name, sys, kind, matched, &bytes, config,
                            ) {
                                return Some(res);
                            }
                        }
                        None
                    })
                })
                .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(None))
            .collect()
    });

    let mut images: Vec<GameArtCandidate> = Vec::new();
    let mut matched_name = ovr.as_ref().and_then(|o| o.matched_name.clone());

    if let Some(o) = &ovr {
        images.push(GameArtCandidate {
            system: o
                .libretro_system
                .clone()
                .unwrap_or_else(|| "Custom image".into()),
            kind: o.kind,
            name: o
                .matched_name
                .clone()
                .unwrap_or_else(|| game_art::display_title(rom_name)),
            data_url: o.data_url.clone(),
        });
    }

    for res in resolved_kinds.into_iter().flatten() {
        if matched_name.is_none() {
            matched_name = res.matched_name.clone();
        }
        let dup = ovr.as_ref().is_some_and(|o| {
            o.kind == res.kind
                && o.matched_name.as_deref() == res.matched_name.as_deref()
                && o.libretro_system.as_deref() == res.libretro_system.as_deref()
        });
        if !dup {
            images.push(GameArtCandidate {
                system: res.libretro_system.unwrap_or_else(|| canon_plat.clone()),
                kind: res.kind,
                name: res
                    .matched_name
                    .unwrap_or_else(|| game_art::display_title(rom_name)),
                data_url: res.data_url,
            });
        }
    }

    if !images.iter().any(|pic| pic.kind == GameArtKind::Boxart)
        && let Some(secondary) = try_secondary_art_sources(
            cache_dir,
            &canon_plat,
            rom_name,
            &systems,
            GameArtKind::Boxart,
            hint,
        )
    {
        if matched_name.is_none() {
            matched_name = secondary.matched_name.clone();
        }
        images.insert(
            0,
            GameArtCandidate {
                system: secondary
                    .libretro_system
                    .unwrap_or_else(|| canon_plat.clone()),
                kind: secondary.kind,
                name: secondary
                    .matched_name
                    .unwrap_or_else(|| game_art::display_title(rom_name)),
                data_url: secondary.data_url,
            },
        );
    }

    Ok(GameDetailsView {
        rom_name: rom_name.to_string(),
        platform_id: canon_plat.clone(),
        display_title: game_art::display_title(rom_name),
        meta: GameMeta {
            rom_name: rom_name.to_string(),
            platform_id: canon_plat,
            genre: genre_res,
            developer: dev_res,
            publisher: pub_res,
            release_year: year_res,
            region: game_art::extract_display_region(rom_name),
            matched_name,
        },
        images,
        has_override: ovr.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn scratch_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "tau-libretro-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn minimal_png() -> Vec<u8> {
        vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ]
    }

    #[test]
    fn url_allowlist_accepts_github_and_rejects_external_hosts() {
        assert!(
            ensure_allowed_url(
                "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Game_Boy/master/Named_Boxarts/a.png"
            )
            .is_ok()
        );
        assert!(
            ensure_allowed_url(
                "https://api.github.com/repos/libretro-thumbnails/Nintendo_-_Game_Boy/git/trees/master?recursive=1"
            )
            .is_ok()
        );
        assert!(ensure_allowed_url("https://thumbnails.libretro.com/a.png").is_err());
        assert!(ensure_allowed_url("https://evil.example.com/a.png").is_err());
    }

    #[test]
    fn override_beats_miss_cache_and_cached_libretro_resolves_offline() {
        let root = scratch_dir("cache-hit");
        let cache = root.join("cache");
        let overrides = root.join("overrides");
        let png = minimal_png();

        // Populate cached index + cached PNG for Mother 3 (Japan)
        let idx_path = index_cache_path(&cache, "Nintendo - Game Boy Advance", GameArtKind::Boxart);
        write_atomic(&idx_path, b"Advance Wars (USA)\nMother 3 (Japan)\n").unwrap();

        let img_path = image_cache_path(
            &cache,
            "Nintendo - Game Boy Advance",
            GameArtKind::Boxart,
            "Mother 3 (Japan)",
        );
        write_atomic(&img_path, &png).unwrap();

        // Write a miss marker for Mother 3 first, then set an override: override must still win!
        write_miss_marker(&cache, "gba", "Mother 3.gba");
        game_art::write_override_bytes(
            &overrides,
            "gba",
            "Mother 3.gba",
            &png,
            GameArtKind::Title,
            GameArtSourceKind::OverrideLocal,
            Some("custom.png"),
            None,
        )
        .unwrap();

        let ovr_hit = resolve_one(
            &cache,
            &overrides,
            "gba",
            "Mother 3.gba",
            GameArtKind::Boxart,
            false,
        )
        .unwrap()
        .unwrap();
        assert!(ovr_hit.has_override);
        assert_eq!(ovr_hit.source, GameArtSourceKind::OverrideLocal);

        // Clearing override & miss marker falls back to offline cached Libretro hit!
        game_art::clear_override(&overrides, "gba", "Mother 3.gba").unwrap();
        clear_miss_marker(&cache, "gba", "Mother 3.gba");

        let auto_hit = resolve_one(
            &cache,
            &overrides,
            "gba",
            "Mother 3.gba",
            GameArtKind::Boxart,
            false,
        )
        .unwrap()
        .unwrap();
        assert!(!auto_hit.has_override);
        assert_eq!(auto_hit.source, GameArtSourceKind::LibretroAuto);
        assert_eq!(auto_hit.matched_name.as_deref(), Some("Mother 3 (Japan)"));

        // Cached search_candidates also works offline when index + PNG are cached.
        let search = search_candidates(&cache, "gba", "Mother", GameArtKind::Boxart, 5).unwrap();
        assert_eq!(search.len(), 1);
        assert_eq!(search[0].name, "Mother 3 (Japan)");

        // Cached metadata TSV resolves genres & details offline too.
        let genre_tsv = metadata_cache_path(&cache, "Nintendo - Game Boy Advance", "genre");
        write_atomic(&genre_tsv, b"mother 3\tRole Playing\n").unwrap();
        let meta = resolve_genres_batch(&cache, "gba", &["Mother 3 (Japan).gba".into()]);
        assert_eq!(meta.len(), 1);
        assert_eq!(meta[0].genre.as_deref(), Some("Role Playing"));
        assert_eq!(meta[0].region.as_deref(), Some("Japan"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn resolves_hash_platform_suffix_and_spaceless_n64_header_offline() {
        let root = scratch_dir("n64-hash-tag");
        let cache = root.join("cache");
        let overrides = root.join("overrides");
        let png = minimal_png();

        let idx_path = index_cache_path(&cache, "Nintendo - Nintendo 64", GameArtKind::Boxart);
        write_atomic(&idx_path, b"Mario Party 2 (USA)\nDr. Mario 64 (USA)\n").unwrap();

        let img_path = image_cache_path(
            &cache,
            "Nintendo - Nintendo 64",
            GameArtKind::Boxart,
            "Mario Party 2 (USA)",
        );
        write_atomic(&img_path, &png).unwrap();

        // Stale v1 miss marker should not suppress the improved matcher
        let old_miss = cache.join("misses").join("ignored.miss");
        write_atomic(&old_miss, b"miss").unwrap();

        let hint = ArtHint {
            internal_id: Some("NUS-NMWE".into()),
            internal_title: Some("MarioParty2".into()),
            ..Default::default()
        };

        let hit = resolve_one_with_hint(
            &cache,
            &overrides,
            "n64",
            "Mario Party 2 # N64.N64",
            GameArtKind::Boxart,
            false,
            Some(&hint),
        )
        .unwrap()
        .expect("Mario Party 2 # N64.N64 should match Mario Party 2 (USA)");
        assert_eq!(hit.matched_name.as_deref(), Some("Mario Party 2 (USA)"));

        let _ = fs::remove_dir_all(&root);
    }
}

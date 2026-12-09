//! Additional zero-key cover artwork and hash identification sources (`thumbnails.libretro.com` CDN,
//! GameTDB serial boxart, Hasheous hash lookup, GoodTools/No-Intro stem normalization, and Homebrew Hub).

use crate::{ErrorCode, TauError};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tau_core::game_art::{self, GameArtKind};
use tau_engine::enricher::HashLookupConsent;

const MAX_INDEX_BYTES: u64 = 24 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct HasheousLookup {
    pub canonical_title: Option<String>,
    pub platform_hint: Option<String>,
    pub cover_url: Option<String>,
}

fn agent_with_timeout(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_global(Some(Duration::from_secs(secs)))
        .user_agent(concat!("Tau-Omega/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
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

fn is_allowed_image_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        host.as_str(),
        "art.gametdb.com"
            | "thumbnails.libretro.com"
            | "hasheous.org"
            | "images.igdb.com"
            | "cdn.thegamesdb.net"
            | "hh.gbdev.io"
            | "raw.githubusercontent.com"
    )
}

/// Safely fetches & caches an image over HTTPS from allowed game-art CDNs (4 MiB cap).
pub fn fetch_url_image(cache_dir: &Path, url: &str) -> Option<Vec<u8>> {
    if !is_allowed_image_host(url) {
        return None;
    }
    let hash = game_art::game_key_hash(url);
    let cache_path = cache_dir.join("remote-art").join(format!("{hash}.bin"));
    if let Ok(bytes) = fs::read(&cache_path)
        && !bytes.is_empty()
        && game_art::sniff_image_mime(&bytes).is_some()
    {
        return Some(bytes);
    }

    let agent = agent_with_timeout(8);
    let mut resp = agent.get(url).call().ok()?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_IMAGE_BYTES)
        .read_to_vec()
        .ok()?;
    game_art::sniff_image_mime(&bytes)?;
    let _ = write_atomic(&cache_path, &bytes);
    Some(bytes)
}

fn validate_user_image_url(raw: &str) -> Result<String, TauError> {
    let url = raw.trim();
    if url.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Enter an image URL first.".into(),
        });
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Image URL must not contain spaces or control characters.".into(),
        });
    }
    let after_scheme = if url.len() >= 8 && url[..8].eq_ignore_ascii_case("https://") {
        &url[8..]
    } else if url.len() >= 7 && url[..7].eq_ignore_ascii_case("http://") {
        &url[7..]
    } else {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Enter an http:// or https:// image URL.".into(),
        });
    };
    let host_port = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host = host_port
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Image URL must include a valid host name.".into(),
        });
    }
    Ok(url.to_string())
}

/// Fetches a user-supplied `http://` or `https://` cover image URL with local disk caching (16 MiB cap).
pub fn fetch_user_image_url(cache_dir: &Path, raw_url: &str) -> Result<Vec<u8>, TauError> {
    let url = validate_user_image_url(raw_url)?;
    let hash = game_art::game_key_hash(&format!("user-url:{url}"));
    let cache_path = cache_dir.join("user-url-art").join(format!("{hash}.bin"));
    if let Ok(bytes) = fs::read(&cache_path)
        && !bytes.is_empty()
        && game_art::sniff_image_mime(&bytes).is_some()
    {
        return Ok(bytes);
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(6)))
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(5)
        .http_status_as_error(false)
        .user_agent(concat!("Tau-Omega/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();

    let mut resp = match agent.get(&url).call() {
        Ok(r) => r,
        Err(ureq::Error::Timeout(_)) => {
            return Err(TauError {
                code: ErrorCode::Io,
                message: "Timed out while downloading cover image from that URL.".into(),
            });
        }
        Err(e) => {
            return Err(TauError {
                code: ErrorCode::Io,
                message: format!("Could not download cover image: {e}"),
            });
        }
    };

    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(TauError {
            code: ErrorCode::Io,
            message: format!("Cover URL returned HTTP {status}."),
        });
    }

    let bytes = resp
        .body_mut()
        .with_config()
        .limit(game_art::MAX_LOCAL_IMAGE_BYTES as u64)
        .read_to_vec()
        .map_err(|e| TauError {
            code: ErrorCode::UnsupportedCover,
            message: format!("Could not read image from URL (max 16 MB): {e}"),
        })?;

    if game_art::sniff_image_mime(&bytes).is_none() {
        return Err(TauError {
            code: ErrorCode::UnsupportedCover,
            message: "That URL did not return a PNG, JPEG, WebP, or GIF image.".into(),
        });
    }

    let _ = write_atomic(&cache_path, &bytes);
    Ok(bytes)
}

/// Fetches a Libretro directory index directly from `thumbnails.libretro.com` CDN HTML
/// (bypasses GitHub API rate limits cleanly).
pub fn fetch_libretro_cdn_index(
    cache_dir: &Path,
    system: &str,
    kind: GameArtKind,
) -> Result<Vec<String>, TauError> {
    let url = format!(
        "https://thumbnails.libretro.com/{}/{}/",
        game_art::percent_encode_segment(system),
        kind.libretro_dir()
    );
    let agent = agent_with_timeout(12);
    let bytes = match agent.get(&url).call() {
        Ok(mut resp) => resp
            .body_mut()
            .with_config()
            .limit(MAX_INDEX_BYTES)
            .read_to_vec()
            .map_err(|e| TauError {
                code: ErrorCode::Io,
                message: format!("Failed reading thumbnails.libretro.com index: {e}"),
            })?,
        Err(ureq::Error::StatusCode(404 | 410)) => return Ok(Vec::new()),
        Err(e) => {
            return Err(TauError {
                code: ErrorCode::Io,
                message: format!("Could not reach thumbnails.libretro.com: {e}"),
            });
        }
    };

    let html = String::from_utf8_lossy(&bytes);
    let mut names = BTreeSet::new();
    let mut rest = html.as_ref();
    while let Some(pos) = rest.find("href=\"") {
        let after = &rest[pos + 6..];
        let Some(end) = after.find('"') else {
            break;
        };
        let href = &after[..end];
        if let Some(stem_encoded) = href.strip_suffix(".png") {
            let file_only = stem_encoded.rsplit('/').next().unwrap_or(stem_encoded);
            let decoded = game_art::percent_decode(file_only).trim().to_string();
            if !decoded.is_empty() && decoded != "." && decoded != ".." {
                names.insert(decoded);
            }
        }
        rest = &after[end + 1..];
    }

    let sorted: Vec<String> = names.into_iter().collect();
    if !sorted.is_empty() {
        let safe_sys: String = system
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dest = cache_dir
            .join("indexes")
            .join(format!("{safe_sys}__{}.txt", kind.libretro_dir()));
        let _ = write_atomic(&dest, sorted.join("\n").as_bytes());
    }
    Ok(sorted)
}

/// Generates normalized No-Intro candidate stems from GoodTools, scene, or ROM-hack filenames
/// (strips leading dump numbers, `[...]` tags, version/mod suffixes, expands region shortcodes,
/// and emits `The X` <-> `X, The` article variants).
pub fn normalize_goodtools_stem(rom_name: &str) -> Vec<String> {
    let raw_stem = game_art::display_title(rom_name);
    if raw_stem.is_empty() {
        return Vec::new();
    }

    // Strip leading GoodTools / scene release numbers (e.g. `0123 - Title` or `1234_Title`).
    let mut trimmed = raw_stem.as_str();
    let digits_end = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (2..=5).contains(&digits_end) {
        let rest = &trimmed[digits_end..];
        if let Some(after) = rest
            .strip_prefix(" - ")
            .or_else(|| rest.strip_prefix(" _ "))
            .or_else(|| rest.strip_prefix('-'))
            .or_else(|| rest.strip_prefix('_'))
        {
            trimmed = after.trim_start();
        }
    }

    let spaced = trimmed.replace('_', " ");

    // Remove bracketed dump/translation tags `[...]`
    let mut no_brackets = String::with_capacity(spaced.len());
    let mut in_bracket = false;
    for ch in spaced.chars() {
        if ch == '[' {
            in_bracket = true;
        } else if ch == ']' {
            in_bracket = false;
        } else if !in_bracket {
            no_brackets.push(ch);
        }
    }

    let cleaned = no_brackets.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut expanded = cleaned.clone();
    for (short, full) in [
        ("(U)", "(USA)"),
        ("(E)", "(Europe)"),
        ("(J)", "(Japan)"),
        ("(W)", "(World)"),
        ("(UE)", "(USA, Europe)"),
        ("(JU)", "(Japan, USA)"),
        ("(K)", "(Korea)"),
        ("(F)", "(France)"),
        ("(G)", "(Germany)"),
        ("(S)", "(Spain)"),
        ("(I)", "(Italy)"),
        ("(A)", "(Australia)"),
        ("(B)", "(Brazil)"),
        ("(C)", "(China)"),
    ] {
        expanded = expanded.replace(short, full);
    }

    // Bare title without parenthesized tags
    let mut bare = String::with_capacity(expanded.len());
    let mut depth = 0usize;
    for ch in expanded.chars() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' && depth > 0 {
            depth -= 1;
        } else if depth == 0 {
            bare.push(ch);
        }
    }
    let bare = bare.split_whitespace().collect::<Vec<_>>().join(" ");
    let bare = game_art::strip_trailing_platform_hash(&bare).to_string();

    // Strip common trailing hack/version/revision descriptors from bare title for art fallback.
    let de_modded = strip_mod_and_version_suffix(&bare);

    let mut out = Vec::new();
    for cand in [expanded.clone(), cleaned, bare.clone(), de_modded.clone()] {
        push_title_with_article_variants(&cand, &raw_stem, &mut out);
    }
    out
}

fn push_title_with_article_variants(cand: &str, raw_stem: &str, out: &mut Vec<String>) {
    let t = cand.trim();
    if t.is_empty() {
        return;
    }
    if t != raw_stem && !out.iter().any(|x| x == t) {
        out.push(t.to_string());
    }
    if let Some(rest) = t.strip_prefix("The ").or_else(|| t.strip_prefix("the ")) {
        let comma = format!("{rest}, The");
        if comma != raw_stem && !out.iter().any(|x| x == &comma) {
            out.push(comma);
        }
    } else if let Some(prefix) = t
        .strip_suffix(", The")
        .or_else(|| t.strip_suffix(", the"))
        .or_else(|| t.strip_suffix(" The"))
        .or_else(|| t.strip_suffix(" the"))
    {
        let comma = format!("{prefix}, The");
        if comma != raw_stem && !out.iter().any(|x| x == &comma) {
            out.push(comma);
        }
        let front = format!("The {prefix}");
        if front != raw_stem && !out.iter().any(|x| x == &front) {
            out.push(front);
        }
    }
}

fn strip_mod_and_version_suffix(bare: &str) -> String {
    let mut tokens: Vec<&str> = bare.split_whitespace().collect();
    while let Some(&last) = tokens.last() {
        let lc = last
            .trim_matches(|c: char| !c.is_ascii_alphanumeric())
            .to_ascii_lowercase();
        let is_ver = lc.starts_with('v') && lc.len() >= 2 && lc.as_bytes()[1].is_ascii_digit();
        let is_mod_tag = matches!(
            lc.as_str(),
            "redux"
                | "dx"
                | "msu1"
                | "msu"
                | "uncensored"
                | "bugfix"
                | "hack"
                | "patched"
                | "translated"
                | "english"
                | "undub"
                | "final"
                | "complete"
                | "improved"
                | "deluxe"
                | "retranslation"
                | "randomizer"
                | "kaizo"
        );
        if is_ver || is_mod_tag {
            tokens.pop();
            if tokens.last().copied() == Some("-") {
                tokens.pop();
            }
            continue;
        }
        if tokens.len() >= 2
            && tokens[tokens.len() - 2].eq_ignore_ascii_case("rev")
            && lc.len() <= 2
            && lc.chars().all(|c| c.is_ascii_alphanumeric())
        {
            tokens.pop();
            tokens.pop();
            continue;
        }
        break;
    }
    tokens.join(" ")
}

/// Fetches GameTDB box art by internal Game Code for NDS (4-char), 3DS (4-char), or GC/Wii (6-char).
pub fn fetch_gametdb_cover(
    cache_dir: &Path,
    platform_id: &str,
    internal_code: &str,
) -> Option<(String, Vec<u8>)> {
    let plat_lc = platform_id.trim().to_ascii_lowercase();
    let (system_dir, expected_len) = match plat_lc.as_str() {
        "nds" => ("ds", 4usize),
        "3ds" | "n3ds" => ("3ds", 4usize),
        "gc" | "gamecube" | "wii" => ("wii", 6usize),
        _ => return None,
    };
    let code = internal_code.trim().to_ascii_uppercase();
    if code.len() != expected_len || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }

    let cache_path = cache_dir
        .join("gametdb")
        .join(format!("{system_dir}_{code}.bin"));
    if let Ok(bytes) = fs::read(&cache_path)
        && !bytes.is_empty()
        && game_art::sniff_image_mime(&bytes).is_some()
    {
        return Some((code, bytes));
    }

    let miss_path = cache_dir
        .join("gametdb")
        .join(format!("{system_dir}_{code}.miss"));
    if miss_path.is_file() {
        return None;
    }

    let pref_region = match code.as_bytes().get(3) {
        Some(b'J') => &["JA", "EN", "US"][..],
        Some(b'P') | Some(b'O') | Some(b'V') => &["EN", "US", "FR", "DE"][..],
        _ => &["US", "EN", "JA"][..],
    };

    for tier in ["coverHQ", "coverM", "cover"] {
        for reg in pref_region {
            let ext = if system_dir == "ds" { "jpg" } else { "png" };
            let url = format!("https://art.gametdb.com/{system_dir}/{tier}/{reg}/{code}.{ext}");
            if let Some(bytes) = fetch_url_image(cache_dir, &url) {
                let _ = write_atomic(&cache_path, &bytes);
                return Some((code, bytes));
            }
        }
    }

    let _ = write_atomic(&miss_path, b"miss");
    None
}

fn hasheous_cache_path(cache_dir: &Path, crc32: Option<&str>, sha256: Option<&str>) -> PathBuf {
    let key = sha256
        .map(|s| format!("sha_{s}"))
        .or_else(|| crc32.map(|c| format!("crc_{c}")))
        .unwrap_or_else(|| "none".into());
    cache_dir.join("hasheous").join(format!("{key}.json"))
}

fn extract_hasheous_fields(v: &Value) -> HasheousLookup {
    let canonical_title = v
        .get("name")
        .or_else(|| v.get("Name"))
        .or_else(|| v.get("game").and_then(|g| g.get("name")))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let platform_hint = v
        .get("platform")
        .or_else(|| v.get("Platform"))
        .and_then(|p| p.get("name").or_else(|| p.as_str().map(|_| p)))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let cover_url = v
        .get("artworkUrl")
        .or_else(|| v.get("coverUrl"))
        .or_else(|| v.get("game").and_then(|g| g.get("artworkUrl")))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| s.starts_with("https://"))
        .map(ToString::to_string);

    HasheousLookup {
        canonical_title,
        platform_hint,
        cover_url,
    }
}

/// Zero-key hash identification via Hasheous (`POST /api/v1/Lookup/ByHash`).
pub fn lookup_hasheous_by_hash(
    _consent: HashLookupConsent,
    cache_dir: &Path,
    crc32: Option<&str>,
    sha256: Option<&str>,
) -> Option<HasheousLookup> {
    let clean_crc = crc32.map(str::trim).filter(|s| !s.is_empty());
    let clean_sha = sha256.map(str::trim).filter(|s| !s.is_empty());
    if clean_crc.is_none() && clean_sha.is_none() {
        return None;
    }

    let cpath = hasheous_cache_path(cache_dir, clean_crc, clean_sha);
    if let Ok(raw) = fs::read_to_string(&cpath)
        && let Ok(parsed) = serde_json::from_str::<HasheousLookup>(&raw)
    {
        if parsed.canonical_title.is_none() && parsed.cover_url.is_none() {
            return None;
        }
        return Some(parsed);
    }

    let agent = agent_with_timeout(6);
    let payload = serde_json::to_string(&json!({
        "crc": clean_crc,
        "sha256": clean_sha,
    }))
    .ok()?;
    let mut resp = agent
        .post("https://hasheous.org/api/v1/Lookup/ByHash")
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(payload.as_bytes())
        .ok()?;

    let raw_bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_IMAGE_BYTES)
        .read_to_vec()
        .ok()?;
    let val: Value = serde_json::from_slice(&raw_bytes).ok()?;
    let lookup = if let Some(arr) = val.as_array() {
        arr.first().map(extract_hasheous_fields).unwrap_or_default()
    } else {
        extract_hasheous_fields(&val)
    };

    if let Ok(encoded) = serde_json::to_string(&lookup) {
        let _ = write_atomic(&cpath, encoded.as_bytes());
    }
    if lookup.canonical_title.is_none() && lookup.cover_url.is_none() {
        return None;
    }
    Some(lookup)
}

/// Searches Homebrew Hub (`hh.gbdev.io`) for GB / GBC / GBA homebrew titles & covers.
pub fn fetch_homebrew_hub_cover(
    cache_dir: &Path,
    platform_id: &str,
    query: &str,
) -> Option<(String, Vec<u8>)> {
    let plat_lc = platform_id.trim().to_ascii_lowercase();
    if !matches!(plat_lc.as_str(), "gb" | "gbc" | "gba") {
        return None;
    }
    let clean_q = game_art::display_title(query);
    if clean_q.len() < 3 {
        return None;
    }
    let key = format!("hh|{plat_lc}|{}", clean_q.to_ascii_lowercase());
    let cache_path = cache_dir
        .join("homebrew-hub")
        .join(format!("{}.bin", game_art::game_key_hash(&key)));
    if let Ok(bytes) = fs::read(&cache_path)
        && !bytes.is_empty()
        && game_art::sniff_image_mime(&bytes).is_some()
    {
        return Some((clean_q, bytes));
    }
    let miss_path = cache_path.with_extension("miss");
    if miss_path.is_file() {
        return None;
    }

    let url = format!(
        "https://hh.gbdev.io/api/search?q={}&ty=game",
        game_art::percent_encode_segment(&clean_q)
    );
    let agent = agent_with_timeout(5);
    let Ok(mut resp) = agent.get(&url).call() else {
        return None;
    };
    let Ok(raw_bytes) = resp
        .body_mut()
        .with_config()
        .limit(MAX_IMAGE_BYTES)
        .read_to_vec()
    else {
        return None;
    };
    let Ok(val) = serde_json::from_slice::<Value>(&raw_bytes) else {
        return None;
    };
    let first = val
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|arr| arr.first())?;
    let slug = first.get("slug").and_then(|s| s.as_str())?;
    let shot = first
        .get("screenshots")
        .and_then(|s| s.as_array())
        .and_then(|arr| arr.first())
        .and_then(|s| s.as_str())?;
    let img_url = if shot.starts_with("https://") {
        shot.to_string()
    } else {
        format!(
            "https://hh.gbdev.io/static/database/entries/{}/{}",
            game_art::percent_encode_segment(slug),
            shot.trim_start_matches('/')
        )
    };
    if let Some(bytes) = fetch_url_image(cache_dir, &img_url) {
        let _ = write_atomic(&cache_path, &bytes);
        let matched = first
            .get("title")
            .and_then(|t| t.as_str())
            .unwrap_or(&clean_q)
            .to_string();
        return Some((matched, bytes));
    }

    let _ = write_atomic(&miss_path, b"miss");
    None
}

#[cfg(test)]
mod tests {
    use super::normalize_goodtools_stem;

    #[test]
    fn normalizes_goodtools_scene_numbers_hacks_and_articles() {
        let gt =
            normalize_goodtools_stem("0123 - Legend_of_Zelda_The (U) (V1.1) [T+Eng1.0_Team] [!]");
        assert!(gt.iter().any(|s| s == "Legend of Zelda The (USA) (V1.1)"));
        assert!(gt.iter().any(|s| s == "Legend of Zelda, The"));
        assert!(gt.iter().any(|s| s == "The Legend of Zelda"));

        let article = normalize_goodtools_stem(
            "The Legend of Zelda - A Link to the Past Redux v2.1 (USA).sfc",
        );
        assert!(
            article
                .iter()
                .any(|s| s == "Legend of Zelda - A Link to the Past, The")
        );

        let mod_stem = normalize_goodtools_stem("Super Metroid Redux v1.4.3 MSU1.sfc");
        assert!(mod_stem.iter().any(|s| s == "Super Metroid"));
    }

    #[test]
    fn validates_and_reads_cached_user_image_urls() {
        assert!(super::validate_user_image_url("").is_err());
        assert!(super::validate_user_image_url("file:///tmp/a.png").is_err());
        assert!(super::validate_user_image_url("javascript:alert(1)").is_err());
        assert!(super::validate_user_image_url("https://example.com/my cover.png").is_err());
        assert!(super::validate_user_image_url("https:///nohost.png").is_err());

        let ok = super::validate_user_image_url("  HTTPS://example.com/cover.png  ").unwrap();
        assert_eq!(ok, "HTTPS://example.com/cover.png");

        let dir = std::env::temp_dir().join(format!("tau_url_art_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let hash = tau_core::game_art::game_key_hash(&format!("user-url:{ok}"));
        let cached = dir.join("user-url-art").join(format!("{hash}.bin"));
        let png = b"\x89PNG\r\n\x1a\nfake";
        super::write_atomic(&cached, png).unwrap();
        let got = super::fetch_user_image_url(&dir, &ok).unwrap();
        assert_eq!(got, png);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

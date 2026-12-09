//! Per-game artwork matching, local cache key derivation, and override storage
//! (`libretro-thumbnails` by default, plus app-local user overrides).
//!
//! All storage stays on the host (app cache and app data directories); the SD
//! card is never modified. Keys are derived from canonical platform IDs and
//! game titles so future Library views reuse the same cache and overrides.

use crate::{ErrorCode, TauError, platforms};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// Base URLs for official `libretro-thumbnails` and `libretro-database` repositories on GitHub.
pub const LIBRETRO_RAW_BASE_URL: &str = "https://raw.githubusercontent.com/libretro-thumbnails";
pub const LIBRETRO_API_BASE_URL: &str = "https://api.github.com/repos/libretro-thumbnails";
pub const LIBRETRO_DB_BASE_URL: &str =
    "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat";

/// Maximum local custom image file size accepted for game artwork overrides (16 MiB).
pub const MAX_LOCAL_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_OVERRIDE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum GameArtKind {
    #[default]
    Boxart,
    Title,
    Snap,
}

impl GameArtKind {
    pub fn libretro_dir(self) -> &'static str {
        match self {
            Self::Boxart => "Named_Boxarts",
            Self::Title => "Named_Titles",
            Self::Snap => "Named_Snaps",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Boxart => "Boxart",
            Self::Title => "Title screen",
            Self::Snap => "Screenshot",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Boxart => "boxart",
            Self::Title => "title",
            Self::Snap => "snap",
        }
    }

    pub fn parse_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "title" => Self::Title,
            "snap" | "screenshot" => Self::Snap,
            _ => Self::Boxart,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum GameArtSourceKind {
    OverrideLocal,
    OverrideLibretro,
    LibretroAuto,
}

impl GameArtSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OverrideLocal => "override_local",
            Self::OverrideLibretro => "override_libretro",
            Self::LibretroAuto => "libretro_auto",
        }
    }

    pub fn parse_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "override_local" => Self::OverrideLocal,
            "override_libretro" => Self::OverrideLibretro,
            _ => Self::LibretroAuto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GameArtResult {
    pub rom_name: String,
    pub platform_id: String,
    pub game_key: String,
    pub data_url: String,
    pub kind: GameArtKind,
    pub source: GameArtSourceKind,
    pub matched_name: Option<String>,
    pub libretro_system: Option<String>,
    pub has_override: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub saved_sidecar_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GameArtCandidate {
    pub system: String,
    pub kind: GameArtKind,
    pub name: String,
    pub data_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GameMeta {
    pub rom_name: String,
    pub platform_id: String,
    pub genre: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_year: Option<String>,
    pub region: Option<String>,
    pub matched_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GameDetailsView {
    pub rom_name: String,
    pub platform_id: String,
    pub display_title: String,
    pub meta: GameMeta,
    pub images: Vec<GameArtCandidate>,
    pub has_override: bool,
}

/// Resolves any platform alias to its canonical platform ID (or lowercased input if custom).
pub fn canonical_platform_id(platform_id: &str) -> String {
    let trimmed = platform_id.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(spec) = platforms::find(trimmed) {
        return spec.id.to_string();
    }
    trimmed.to_ascii_lowercase()
}

/// Returns the ordered Libretro database/thumbnail system names for a canonical or aliased platform ID.
pub fn libretro_systems_for_platform(platform_id: &str) -> Vec<&'static str> {
    platforms::find(platform_id)
        .map(|p| p.libretro_systems.to_vec())
        .unwrap_or_default()
}

/// Returns the filename without directory components or a final short alphanumeric extension.
pub fn strip_rom_extension(rom_name: &str) -> &str {
    let base = rom_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(rom_name)
        .trim();
    if let Some((stem, ext)) = base.rsplit_once('.')
        && !stem.is_empty()
        && !ext.is_empty()
        && ext.len() <= 8
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return stem;
    }
    base
}

/// Clean game title shown on grid cards and sheet headers (filename stem without extension).
pub fn display_title(rom_name: &str) -> String {
    strip_rom_extension(rom_name).trim().to_string()
}

/// Device-agnostic canonical cache/override key shared across Core Files and future Library views.
pub fn canonical_game_key(platform_id: &str, rom_name: &str) -> String {
    let plat = canonical_platform_id(platform_id);
    let stem = strip_rom_extension(rom_name).trim().to_ascii_lowercase();
    format!("{plat}:{stem}")
}

/// Collision-free, filesystem-safe 24-hex-character SHA-256 stem for any key string.
pub fn game_key_hash(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    let mut out = String::with_capacity(24);
    for byte in &digest[..12] {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Replaces characters that `libretro-thumbnails` swaps for `_` in file names.
pub fn libretro_sanitize(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '&' | '*' | '/' | ':' | '`' | '<' | '>' | '?' | '\\' | '|' | '"' => '_',
            other => other,
        })
        .collect()
}

/// Percent-encodes one URL path segment using RFC 3986 unreserved characters.
pub fn percent_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.as_bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(*byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Decodes `%XX` sequences in UTF-8 URL segments, keeping malformed sequences literal.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Converts a Libretro system name (e.g. `"Nintendo - Game Boy Advance"`) into its GitHub
/// `libretro-thumbnails` repository slug (e.g. `"Nintendo_-_Game_Boy_Advance"`).
pub fn libretro_repo_name(system: &str) -> String {
    system
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// GitHub recursive tree URL covering all artwork categories (`Named_Boxarts`, `Named_Titles`, `Named_Snaps`).
pub fn libretro_tree_url(system: &str) -> String {
    format!(
        "{LIBRETRO_API_BASE_URL}/{}/git/trees/master?recursive=1",
        libretro_repo_name(system)
    )
}

/// GitHub single-directory tree URL fallback when a recursive repo tree is truncated.
pub fn libretro_dir_tree_url(system: &str, kind: GameArtKind) -> String {
    format!(
        "{LIBRETRO_API_BASE_URL}/{}/git/trees/master:{}",
        libretro_repo_name(system),
        kind.libretro_dir()
    )
}

/// Directory listing URL (legacy HTML helper).
pub fn libretro_index_url(system: &str, kind: GameArtKind) -> String {
    format!(
        "{LIBRETRO_RAW_BASE_URL}/{}/master/{}/",
        libretro_repo_name(system),
        kind.libretro_dir()
    )
}

/// Direct PNG thumbnail URL via `raw.githubusercontent.com/libretro-thumbnails`.
pub fn libretro_image_url(system: &str, kind: GameArtKind, entry_name: &str) -> String {
    let clean = libretro_sanitize(entry_name);
    format!(
        "{LIBRETRO_RAW_BASE_URL}/{}/master/{}/{}.png",
        libretro_repo_name(system),
        kind.libretro_dir(),
        percent_encode_segment(&clean)
    )
}

/// Parses a GitHub recursive git tree JSON payload into sorted, deduplicated entry names per kind.
pub fn parse_github_tree_json(
    bytes: &[u8],
) -> Result<(bool, BTreeMap<GameArtKind, Vec<String>>), TauError> {
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|e| TauError::e(ErrorCode::Json, format!("Invalid GitHub tree JSON: {e}")))?;
    let truncated = root
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut sets: BTreeMap<GameArtKind, BTreeSet<String>> = BTreeMap::new();
    sets.insert(GameArtKind::Boxart, BTreeSet::new());
    sets.insert(GameArtKind::Title, BTreeSet::new());
    sets.insert(GameArtKind::Snap, BTreeSet::new());

    if let Some(items) = root.get("tree").and_then(Value::as_array) {
        for item in items {
            if item.get("type").and_then(Value::as_str) != Some("blob") {
                continue;
            }
            let Some(path) = item.get("path").and_then(Value::as_str) else {
                continue;
            };
            if path.len() <= 4 || !path[path.len() - 4..].eq_ignore_ascii_case(".png") {
                continue;
            }
            let no_ext = &path[..path.len() - 4];
            let parsed = if let Some(rest) = no_ext.strip_prefix("Named_Boxarts/") {
                Some((GameArtKind::Boxart, rest))
            } else if let Some(rest) = no_ext.strip_prefix("Named_Titles/") {
                Some((GameArtKind::Title, rest))
            } else {
                no_ext
                    .strip_prefix("Named_Snaps/")
                    .map(|rest| (GameArtKind::Snap, rest))
            };
            if let Some((kind, name)) = parsed
                && !name.is_empty()
                && let Some(set) = sets.get_mut(&kind)
            {
                set.insert(name.to_string());
            }
        }
    }

    let out = sets
        .into_iter()
        .map(|(k, s)| (k, s.into_iter().collect()))
        .collect();
    Ok((truncated, out))
}

/// Parses a single-directory GitHub git tree JSON response into sorted, deduplicated entry names.
pub fn parse_github_dir_tree_json(bytes: &[u8]) -> Result<Vec<String>, TauError> {
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|e| TauError::e(ErrorCode::Json, format!("Invalid GitHub tree JSON: {e}")))?;
    let mut set = BTreeSet::new();
    if let Some(items) = root.get("tree").and_then(Value::as_array) {
        for item in items {
            if item.get("type").and_then(Value::as_str) != Some("blob") {
                continue;
            }
            let Some(path) = item.get("path").and_then(Value::as_str) else {
                continue;
            };
            if path.len() <= 4 || !path[path.len() - 4..].eq_ignore_ascii_case(".png") {
                continue;
            }
            let name = &path[..path.len() - 4];
            if !name.is_empty() {
                set.insert(name.to_string());
            }
        }
    }
    Ok(set.into_iter().collect())
}

fn unescape_basic_html(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Parses an nginx/Apache directory listing HTML page from `thumbnails.libretro.com`
/// and returns sorted, deduplicated entry names (without `.png`).
pub fn parse_directory_index_html(html: &str) -> Vec<String> {
    let mut set = BTreeSet::new();
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut pos = 0;

    while let Some(rel) = lower[pos..].find("href=") {
        let mut start = pos + rel + 5;
        while start < bytes.len() && bytes[start].is_ascii_whitespace() {
            start += 1;
        }
        if start >= bytes.len() {
            break;
        }
        let quote = bytes[start];
        let (raw_href, next_pos) = if quote == b'"' || quote == b'\'' {
            let val_start = start + 1;
            let Some(end_rel) = html[val_start..].find(quote as char) else {
                break;
            };
            (
                &html[val_start..val_start + end_rel],
                val_start + end_rel + 1,
            )
        } else {
            let mut end = start;
            while end < bytes.len() && !bytes[end].is_ascii_whitespace() && bytes[end] != b'>' {
                end += 1;
            }
            (&html[start..end], end)
        };
        pos = next_pos;

        let href = raw_href.trim();
        if href.is_empty()
            || href.starts_with('#')
            || href.starts_with('?')
            || href.contains("..")
            || href.starts_with("http://")
            || href.starts_with("https://")
        {
            continue;
        }
        let segment = href.rsplit('/').next().unwrap_or(href);
        let segment_no_q = segment.split('?').next().unwrap_or(segment);
        if segment_no_q.len() <= 4 || !segment_no_q.to_ascii_lowercase().ends_with(".png") {
            continue;
        }
        let stem_raw = &segment_no_q[..segment_no_q.len() - 4];
        let decoded = unescape_basic_html(&percent_decode(stem_raw))
            .trim()
            .to_string();
        if !decoded.is_empty() {
            set.insert(decoded);
        }
    }

    set.into_iter().collect()
}

fn strip_leading_track_number(s: &str) -> &str {
    let trimmed = s.trim_start();
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 || i > 5 {
        return trimmed;
    }
    let rest = &trimmed[i..];
    if let Some(after) = rest.strip_prefix(" - ") {
        return after.trim_start();
    }
    if let Some(after) = rest.strip_prefix(". ") {
        return after.trim_start();
    }
    trimmed
}

fn strip_bracket_groups(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if paren_depth == 0 && bracket_depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Extracts normalized region and pre-release/variant tokens from `(...)` groups.
pub fn extract_region_tags(raw: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut pos = 0;
    while let Some(open) = raw[pos..].find('(') {
        let start = pos + open + 1;
        let Some(close_rel) = raw[start..].find(')') else {
            break;
        };
        let inner = &raw[start..start + close_rel];
        pos = start + close_rel + 1;
        for part in inner.split(',') {
            let t = part.trim().to_ascii_lowercase();
            if t.is_empty() {
                continue;
            }
            match t.as_str() {
                "u" => tags.push("usa".into()),
                "e" => tags.push("europe".into()),
                "j" => tags.push("japan".into()),
                "w" => tags.push("world".into()),
                _ => tags.push(t),
            }
        }
    }
    tags
}

/// Returns true if a trailing tag after `#` represents a known hardware platform slug/alias
/// (e.g. `Mario Party 2 # N64` -> `# N64`), avoiding numbered titles like `Game #2`.
fn is_platform_suffix_tag(tag: &str) -> bool {
    let trimmed = tag.trim();
    if trimmed.is_empty() || trimmed.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    if platforms::find(trimmed).is_some() {
        return true;
    }
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "n64"
            | "snes"
            | "sfc"
            | "nes"
            | "fc"
            | "gb"
            | "gbc"
            | "gba"
            | "nds"
            | "ds"
            | "3ds"
            | "n3ds"
            | "gc"
            | "ngc"
            | "wii"
            | "ps1"
            | "psx"
            | "ps2"
            | "psp"
            | "md"
            | "gen"
            | "genesis"
            | "sms"
            | "gg"
            | "pce"
            | "tg16"
            | "dc"
            | "sat"
            | "saturn"
            | "ws"
            | "wsc"
            | "ngp"
            | "ngpc"
            | "vb"
            | "lynx"
            | "a2600"
            | "2600"
            | "switch"
            | "nsw"
    )
}

/// Strips a trailing `# <platform>` collection tag (e.g. `Mario Party 2 # N64` -> `Mario Party 2`).
pub fn strip_trailing_platform_hash(s: &str) -> &str {
    if let Some((before, after)) = s.rsplit_once('#') {
        let head = before.trim();
        let tail = after.trim();
        if !head.is_empty() && is_platform_suffix_tag(tail) {
            return head;
        }
    }
    s
}

/// Produces a normalized title key for matching ROM names against Libretro thumbnail entries.
pub fn normalize_title(raw: &str) -> String {
    let stem = strip_rom_extension(raw);
    let no_num = strip_leading_track_number(stem);
    let no_groups = strip_bracket_groups(no_num);
    let no_plat_hash = strip_trailing_platform_hash(&no_groups);
    let ascii = deunicode::deunicode(no_plat_hash);

    // Strip punctuation (including `&` and `_`, since Libretro filenames turn `&` into `_`) and
    // split CamelCase / lowercase-to-digit boundaries (`MarioParty2` -> `mario party 2`) so
    // spaceless ROM headers match standard spaced titles cleanly.
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev_was_lower = false;
    for ch in ascii.chars() {
        if ch.is_ascii_alphanumeric() {
            if !cur.is_empty() && prev_was_lower && (ch.is_ascii_uppercase() || ch.is_ascii_digit())
            {
                tokens.push(std::mem::take(&mut cur));
            }
            cur.push(ch.to_ascii_lowercase());
            prev_was_lower = ch.is_ascii_lowercase();
        } else {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            prev_was_lower = false;
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }

    // Normalize leading/trailing articles (`"Legend of Zelda, The"` <-> `"The Legend of Zelda"`).
    if tokens.len() >= 2 && matches!(tokens.first().map(String::as_str), Some("the" | "a" | "an")) {
        tokens.remove(0);
    }
    if tokens.len() >= 2 && matches!(tokens.last().map(String::as_str), Some("the" | "a" | "an")) {
        tokens.pop();
    }

    tokens.join(" ")
}

fn score_candidate(rom_tags: &[String], entry: &str) -> i32 {
    let entry_tags = extract_region_tags(entry);
    let mut score: i32 = 0;

    // Reward region alignment with tags present on the user's ROM filename.
    for rtag in rom_tags {
        if matches!(
            rtag.as_str(),
            "usa" | "europe" | "japan" | "world" | "en" | "fr" | "de" | "es" | "it"
        ) && entry_tags.iter().any(|e| e == rtag)
        {
            score += 50;
        }
    }

    // Default clean release preference when ROM lacks region hints.
    if entry_tags.iter().any(|t| t == "usa") {
        score += 20;
    } else if entry_tags.iter().any(|t| t == "world") {
        score += 18;
    } else if entry_tags.iter().any(|t| t == "europe") {
        score += 15;
    } else if entry_tags.iter().any(|t| t == "japan") {
        score += 10;
    }

    if entry_tags.iter().any(|t| {
        t.contains("beta")
            || t.contains("proto")
            || t.contains("sample")
            || t.contains("demo")
            || t.contains("kiosk")
            || t == "unl"
    }) {
        score -= 40;
    }
    if entry_tags.iter().any(|t| {
        t.contains("virtual console")
            || t.contains("switch online")
            || t.contains("classic mini")
            || t.contains("evercade")
    }) {
        score -= 5;
    }

    score
}

/// Finds the best matching Libretro thumbnail entry name for `rom_name`.
pub fn match_in_index(rom_name: &str, entries: &[String]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let clean_stem = libretro_sanitize(strip_rom_extension(rom_name))
        .trim()
        .to_string();
    if clean_stem.is_empty() {
        return None;
    }

    // Tier 1: exact case-insensitive filename stem match.
    for entry in entries {
        if entry.eq_ignore_ascii_case(&clean_stem) {
            return Some(entry.clone());
        }
    }

    let query_norm = normalize_title(rom_name);
    if query_norm.is_empty() {
        return None;
    }
    let rom_tags = extract_region_tags(rom_name);

    // Tier 2: exact normalized title match, ranked by region/status tags.
    let mut exact_norm_hits: Vec<(i32, usize, &str)> = Vec::new();
    for entry in entries {
        if normalize_title(entry) == query_norm {
            let s = score_candidate(&rom_tags, entry);
            exact_norm_hits.push((s, entry.len(), entry.as_str()));
        }
    }
    if !exact_norm_hits.is_empty() {
        exact_norm_hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
        return Some(exact_norm_hits[0].2.to_string());
    }

    // Tier 2b: space-collapsed normalized match for spaceless ALL-CAPS ROM headers
    // (e.g. `MARIOPARTY2`, `SUPERMARIO64`, `MARIOGOLF64`).
    let query_compact: String = query_norm.chars().filter(|c| !c.is_whitespace()).collect();
    if query_compact.len() >= 5 {
        let mut compact_hits: Vec<(i32, usize, &str)> = Vec::new();
        for entry in entries {
            let e_compact_eq = normalize_title(entry)
                .chars()
                .filter(|c| !c.is_whitespace())
                .eq(query_compact.chars());
            if e_compact_eq {
                let s = score_candidate(&rom_tags, entry);
                compact_hits.push((s, entry.len(), entry.as_str()));
            }
        }
        if !compact_hits.is_empty() {
            compact_hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
            return Some(compact_hits[0].2.to_string());
        }
    }

    // Tier 3: high-confidence token Jaccard match (>= 0.80) for slightly varied punctuation/subtitles.
    let q_tokens: BTreeSet<&str> = query_norm.split_whitespace().collect();
    if q_tokens.len() >= 2 && query_norm.len() >= 6 {
        let mut best: Option<(u32, i32, usize, &str)> = None;
        for entry in entries {
            let e_norm = normalize_title(entry);
            if e_norm.is_empty() {
                continue;
            }
            let e_tokens: BTreeSet<&str> = e_norm.split_whitespace().collect();
            let inter = q_tokens.intersection(&e_tokens).count();
            if inter == 0 {
                continue;
            }
            let union = q_tokens.union(&e_tokens).count();
            let sim_milli = ((inter * 1000) / union) as u32;
            if sim_milli >= 800 {
                let tag_score = score_candidate(&rom_tags, entry);
                let cand = (sim_milli, tag_score, entry.len(), entry.as_str());
                let replace = match best {
                    None => true,
                    Some(cur) => {
                        cand.0 > cur.0
                            || (cand.0 == cur.0 && cand.1 > cur.1)
                            || (cand.0 == cur.0 && cand.1 == cur.1 && cand.2 < cur.2)
                    }
                };
                if replace {
                    best = Some(cand);
                }
            }
        }
        if let Some(hit) = best {
            return Some(hit.3.to_string());
        }
    }

    None
}

/// Searches a Libretro directory index for interactive picker candidates, ranked best-first.
pub fn search_index(query: &str, entries: &[String], limit: usize) -> Vec<String> {
    let q_norm = normalize_title(query);
    if q_norm.is_empty() || entries.is_empty() || limit == 0 {
        return Vec::new();
    }
    let q_tokens: Vec<&str> = q_norm.split_whitespace().collect();
    let rom_tags = extract_region_tags(query);

    let mut ranked: Vec<(i32, usize, &str)> = Vec::new();
    for entry in entries {
        let e_norm = normalize_title(entry);
        if e_norm.is_empty() {
            continue;
        }
        let match_score = if e_norm == q_norm {
            1000
        } else if e_norm.starts_with(&q_norm) {
            750
        } else if e_norm.contains(&q_norm) {
            550
        } else {
            let e_tokens: Vec<&str> = e_norm.split_whitespace().collect();
            let matched = q_tokens
                .iter()
                .filter(|qt| e_tokens.iter().any(|et| et == *qt || et.starts_with(*qt)))
                .count();
            if matched == q_tokens.len() {
                400
            } else if matched * 2 >= q_tokens.len() && matched > 0 {
                ((matched * 250) / q_tokens.len()) as i32
            } else {
                0
            }
        };
        if match_score == 0 {
            continue;
        }
        let total = match_score + score_candidate(&rom_tags, entry);
        ranked.push((total, entry.len(), entry.as_str()));
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, name)| name.to_string())
        .collect()
}

/// Sniffs supported image MIME types from header magic bytes.
pub fn sniff_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

/// Maps supported image magic bytes to a standard file extension (`png`, `jpg`, `webp`, `gif`).
pub fn image_extension_for_bytes(bytes: &[u8]) -> Option<&'static str> {
    match sniff_image_mime(bytes) {
        Some("image/png") => Some("png"),
        Some("image/jpeg") => Some("jpg"),
        Some("image/webp") => Some("webp"),
        Some("image/gif") => Some("gif"),
        _ => None,
    }
}

const SIDECAR_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];

/// Finds an existing image file sharing the ROM's folder and filename stem (e.g. `Manic Miner.png`).
pub fn find_sidecar_image(rom_path: &Path) -> Option<PathBuf> {
    let parent = rom_path.parent()?;
    if !parent.is_dir() {
        return None;
    }
    for ext in SIDECAR_IMAGE_EXTS {
        let candidate = rom_path.with_extension(ext);
        if let Ok(meta) = fs::symlink_metadata(&candidate)
            && meta.is_file()
            && meta.len() > 0
            && (meta.len() as usize) <= MAX_LOCAL_IMAGE_BYTES
        {
            return Some(candidate);
        }
    }
    None
}

/// Writes `bytes` atomically beside `rom_path` with matching stem and detected image extension,
/// removing any stale sibling image with a different extension.
pub fn write_sidecar_next_to_rom(rom_path: &Path, bytes: &[u8]) -> Result<PathBuf, TauError> {
    if bytes.len() > MAX_LOCAL_IMAGE_BYTES {
        return Err(TauError::e(
            ErrorCode::UnsupportedCover,
            "Image is larger than 16 MB; choose a smaller file.",
        ));
    }
    let ext = image_extension_for_bytes(bytes).ok_or_else(|| {
        TauError::e(
            ErrorCode::UnsupportedCover,
            "Unsupported image file: choose a PNG, JPEG, GIF or WebP image.",
        )
    })?;
    let Some(parent) = rom_path.parent() else {
        return Err(TauError::e(
            ErrorCode::SourceMissing,
            "ROM has no parent folder.",
        ));
    };
    if !parent.is_dir() {
        return Err(TauError::e(
            ErrorCode::SourceMissing,
            format!("Library folder does not exist: {}", parent.display()),
        ));
    }
    let target = rom_path.with_extension(ext);
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("cover");
    let part = parent.join(format!("{stem}.{ext}.tau-part"));
    fs::write(&part, bytes)?;
    fs::rename(&part, &target)?;

    for other_ext in SIDECAR_IMAGE_EXTS {
        if *other_ext != ext {
            let stale = rom_path.with_extension(other_ext);
            if stale != target
                && let Ok(meta) = fs::symlink_metadata(&stale)
                && meta.is_file()
            {
                let _ = fs::remove_file(&stale);
            }
        }
    }
    Ok(target)
}

/// Validates raw image bytes and encodes them as a `data:<mime>;base64,...` URL.
pub fn image_data_url(bytes: &[u8]) -> Result<String, TauError> {
    let mime = sniff_image_mime(bytes).ok_or_else(|| {
        TauError::e(
            ErrorCode::UnsupportedCover,
            "Unsupported image file: choose a PNG, JPEG, GIF or WebP image.",
        )
    })?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

/// Reads and validates raw bytes of a user-picked local image file (PNG/JPEG/GIF/WebP <= 16 MB).
pub fn read_local_image_bytes(path: &Path) -> Result<Vec<u8>, TauError> {
    let meta = fs::metadata(path).map_err(|_| {
        TauError::e(
            ErrorCode::SourceMissing,
            format!("Image file not found: {}", path.display()),
        )
    })?;
    if !meta.is_file() {
        return Err(TauError::e(
            ErrorCode::SourceMissing,
            format!("Not a regular file: {}", path.display()),
        ));
    }
    if meta.len() as usize > MAX_LOCAL_IMAGE_BYTES {
        return Err(TauError::e(
            ErrorCode::UnsupportedCover,
            "Image is larger than 16 MB; choose a smaller file.",
        ));
    }
    let bytes = fs::read(path)?;
    sniff_image_mime(&bytes).ok_or_else(|| {
        TauError::e(
            ErrorCode::UnsupportedCover,
            "Unsupported image file: choose a PNG, JPEG, GIF or WebP image.",
        )
    })?;
    Ok(bytes)
}

/// Reads and validates a user-picked local image file as a base64 data URL (no resizing/crop).
pub fn read_local_preview_data_url(path: &Path) -> Result<String, TauError> {
    let bytes = read_local_image_bytes(path)?;
    image_data_url(&bytes)
}

fn safe_platform_dir_segment(platform_id: &str) -> String {
    let canon = canonical_platform_id(platform_id);
    let clean: String = canon
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "_unknown".into()
    } else {
        clean
    }
}

fn override_paths(
    overrides_root: &Path,
    platform_id: &str,
    rom_name: &str,
) -> (PathBuf, PathBuf, String, String) {
    let plat = canonical_platform_id(platform_id);
    let key = canonical_game_key(&plat, rom_name);
    let hash = game_key_hash(&key);
    let dir = overrides_root.join(safe_platform_dir_segment(&plat));
    (
        dir.join(format!("{hash}.img")),
        dir.join(format!("{hash}.json")),
        plat,
        key,
    )
}

/// Reads a saved per-game local override if one exists.
pub fn read_override(
    overrides_root: &Path,
    platform_id: &str,
    rom_name: &str,
) -> Result<Option<GameArtResult>, TauError> {
    let (img_path, meta_path, plat, game_key) =
        override_paths(overrides_root, platform_id, rom_name);
    let meta = match fs::metadata(&img_path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(TauError::from(e)),
    };
    if !meta.is_file() || meta.len() > MAX_OVERRIDE_BYTES {
        return Ok(None);
    }
    let bytes = fs::read(&img_path)?;
    let Ok(data_url) = image_data_url(&bytes) else {
        return Ok(None);
    };

    let mut kind = GameArtKind::Boxart;
    let mut source = GameArtSourceKind::OverrideLocal;
    let mut matched_name = None;
    let mut libretro_system = None;

    if let Ok(raw_json) = fs::read_to_string(&meta_path)
        && let Ok(val) = serde_json::from_str::<Value>(&raw_json)
    {
        if let Some(k) = val.get("kind").and_then(Value::as_str) {
            kind = GameArtKind::parse_str(k);
        }
        if let Some(s) = val.get("source").and_then(Value::as_str) {
            source = GameArtSourceKind::parse_str(s);
        }
        matched_name = val
            .get("matched_name")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        libretro_system = val
            .get("libretro_system")
            .and_then(Value::as_str)
            .map(ToString::to_string);
    }

    Ok(Some(GameArtResult {
        rom_name: rom_name.to_string(),
        platform_id: plat,
        game_key,
        data_url,
        kind,
        source,
        matched_name,
        libretro_system,
        has_override: true,
        saved_sidecar_path: None,
    }))
}

/// Reads the saved unconditioned original override bytes (`<hash>.raw`) if present, else `<hash>.img`.
pub fn read_override_source_bytes(
    overrides_root: &Path,
    platform_id: &str,
    rom_name: &str,
) -> Result<Option<(Vec<u8>, GameArtResult)>, TauError> {
    let Some(meta_res) = read_override(overrides_root, platform_id, rom_name)? else {
        return Ok(None);
    };
    let (img_path, _, _, _) = override_paths(overrides_root, platform_id, rom_name);
    let raw_path = img_path.with_extension("raw");
    let bytes = match fs::metadata(&raw_path) {
        Ok(m) if m.is_file() && m.len() <= MAX_OVERRIDE_BYTES => fs::read(&raw_path)?,
        _ => fs::read(&img_path)?,
    };
    Ok(Some((bytes, meta_res)))
}

/// Writes a per-game local override atomically inside `overrides_root`. Never touches SD cards.
#[allow(clippy::too_many_arguments)]
pub fn write_override_bytes(
    overrides_root: &Path,
    platform_id: &str,
    rom_name: &str,
    bytes: &[u8],
    kind: GameArtKind,
    source: GameArtSourceKind,
    matched_name: Option<&str>,
    libretro_system: Option<&str>,
) -> Result<GameArtResult, TauError> {
    write_override_bytes_with_raw(
        overrides_root,
        platform_id,
        rom_name,
        bytes,
        None,
        kind,
        source,
        matched_name,
        libretro_system,
    )
}

/// Writes a conditioned override (`bytes`) while optionally preserving unconditioned `raw_bytes`.
#[allow(clippy::too_many_arguments)]
pub fn write_override_bytes_with_raw(
    overrides_root: &Path,
    platform_id: &str,
    rom_name: &str,
    bytes: &[u8],
    raw_bytes: Option<&[u8]>,
    kind: GameArtKind,
    source: GameArtSourceKind,
    matched_name: Option<&str>,
    libretro_system: Option<&str>,
) -> Result<GameArtResult, TauError> {
    if bytes.len() > MAX_LOCAL_IMAGE_BYTES {
        return Err(TauError::e(
            ErrorCode::UnsupportedCover,
            "Image is larger than 16 MB; choose a smaller file.",
        ));
    }
    let data_url = image_data_url(bytes)?;
    let (img_path, meta_path, plat, game_key) =
        override_paths(overrides_root, platform_id, rom_name);
    if let Some(parent) = img_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let img_part = img_path.with_extension("img.part");
    fs::write(&img_part, bytes)?;
    fs::rename(&img_part, &img_path)?;

    if let Some(raw) = raw_bytes.filter(|r| r.len() <= MAX_LOCAL_IMAGE_BYTES) {
        let raw_path = img_path.with_extension("raw");
        let raw_part = img_path.with_extension("raw.part");
        fs::write(&raw_part, raw)?;
        fs::rename(&raw_part, &raw_path)?;
    }

    let sidecar = json!({
        "platform_id": plat,
        "rom_name": rom_name,
        "game_key": game_key,
        "kind": kind.as_str(),
        "source": source.as_str(),
        "matched_name": matched_name,
        "libretro_system": libretro_system,
    });
    let meta_bytes = serde_json::to_vec_pretty(&sidecar)
        .map_err(|e| TauError::e(ErrorCode::Json, e.to_string()))?;
    let meta_part = meta_path.with_extension("json.part");
    fs::write(&meta_part, meta_bytes)?;
    fs::rename(&meta_part, &meta_path)?;

    Ok(GameArtResult {
        rom_name: rom_name.to_string(),
        platform_id: plat,
        game_key,
        data_url,
        kind,
        source,
        matched_name: matched_name.map(ToString::to_string),
        libretro_system: libretro_system.map(ToString::to_string),
        has_override: true,
        saved_sidecar_path: None,
    })
}

/// Reads a local image file and saves it as a per-game override.
pub fn write_override_from_file(
    overrides_root: &Path,
    platform_id: &str,
    rom_name: &str,
    source_path: &Path,
) -> Result<GameArtResult, TauError> {
    let meta = fs::metadata(source_path).map_err(|_| {
        TauError::e(
            ErrorCode::SourceMissing,
            format!("Image file not found: {}", source_path.display()),
        )
    })?;
    if !meta.is_file() {
        return Err(TauError::e(
            ErrorCode::SourceMissing,
            format!("Not a regular file: {}", source_path.display()),
        ));
    }
    if meta.len() as usize > MAX_LOCAL_IMAGE_BYTES {
        return Err(TauError::e(
            ErrorCode::UnsupportedCover,
            "Image is larger than 16 MB; choose a smaller file.",
        ));
    }
    let bytes = fs::read(source_path)?;
    let file_label = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .map(ToString::to_string);
    write_override_bytes(
        overrides_root,
        platform_id,
        rom_name,
        &bytes,
        GameArtKind::Boxart,
        GameArtSourceKind::OverrideLocal,
        file_label.as_deref(),
        None,
    )
}

/// Clears any per-game override files. Returns `true` if an override existed.
pub fn clear_override(
    overrides_root: &Path,
    platform_id: &str,
    rom_name: &str,
) -> Result<bool, TauError> {
    let (img_path, meta_path, _, _) = override_paths(overrides_root, platform_id, rom_name);
    let raw_path = img_path.with_extension("raw");
    let mut removed = false;
    for path in [&img_path, &raw_path, &meta_path] {
        match fs::remove_file(path) {
            Ok(()) => removed = true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(TauError::from(e)),
        }
    }
    Ok(removed)
}

/// Groups multiple candidate keys by normalized canonical key (helper for batch tests/telemetry).
pub fn group_roms_by_key<'a>(
    platform_id: &str,
    rom_names: &'a [String],
) -> BTreeMap<String, &'a str> {
    let mut map = BTreeMap::new();
    for rom in rom_names {
        map.insert(canonical_game_key(platform_id, rom), rom.as_str());
    }
    map
}

/// URL for one ClrMamePro metadata `.dat` file in `libretro-database` (`genre`, `developer`, `publisher`, `releaseyear`).
pub fn libretro_db_dat_url(field: &str, system: &str) -> String {
    format!(
        "{LIBRETRO_DB_BASE_URL}/{field}/{}.dat",
        percent_encode_segment(system)
    )
}

fn parse_dat_value(rest: &str) -> Option<String> {
    let trimmed = rest.trim();
    if let Some(after) = trimmed.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = after.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => {
                    if let Some(esc) = chars.next() {
                        out.push(esc);
                    }
                }
                '"' => return Some(out.trim().to_string()),
                other => out.push(other),
            }
        }
        return Some(out.trim().to_string());
    }
    let val = trimmed.split_whitespace().next().unwrap_or("").trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

/// Parses a `libretro-database` ClrMamePro `.dat` file into `normalize_title(title) -> value`.
pub fn parse_libretro_dat(text: &str, field: &str) -> BTreeMap<String, String> {
    let mut scored: BTreeMap<String, (i32, String)> = BTreeMap::new();
    let mut in_game = false;
    let mut comment: Option<String> = None;
    let mut name: Option<String> = None;
    let mut field_val: Option<String> = None;

    let flush = |scored: &mut BTreeMap<String, (i32, String)>,
                 comment: &mut Option<String>,
                 name: &mut Option<String>,
                 field_val: &mut Option<String>| {
        if let Some(title) = comment.take().or_else(|| name.take())
            && let Some(val) = field_val.take().filter(|v| !v.is_empty())
        {
            let norm = normalize_title(&title);
            if !norm.is_empty() {
                let s = score_candidate(&[], &title);
                let replace = scored.get(&norm).is_none_or(|(prev, _)| s > *prev);
                if replace {
                    scored.insert(norm, (s, val));
                }
            }
        } else {
            *comment = None;
            *name = None;
            *field_val = None;
        }
    };

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "game (" || trimmed.starts_with("game (") {
            if in_game {
                flush(&mut scored, &mut comment, &mut name, &mut field_val);
            }
            in_game = true;
            continue;
        }
        if !in_game {
            continue;
        }
        if trimmed == ")" {
            flush(&mut scored, &mut comment, &mut name, &mut field_val);
            in_game = false;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("comment ") {
            if comment.is_none() {
                comment = parse_dat_value(rest);
            }
        } else if let Some(rest) = trimmed.strip_prefix("name ") {
            if name.is_none() {
                name = parse_dat_value(rest);
            }
        } else if let Some(rest) = trimmed.strip_prefix(field)
            && rest.starts_with(char::is_whitespace)
        {
            field_val = parse_dat_value(rest);
        }
    }
    if in_game {
        flush(&mut scored, &mut comment, &mut name, &mut field_val);
    }

    scored.into_iter().map(|(k, (_, v))| (k, v)).collect()
}

/// Extracts clean display region string (e.g. `"USA, Europe"`, `"Japan"`) from ROM filename tags.
pub fn extract_display_region(rom_name: &str) -> Option<String> {
    let mut regions: Vec<&'static str> = Vec::new();
    for tag in extract_region_tags(rom_name) {
        let mapped = match tag.as_str() {
            "usa" => Some("USA"),
            "europe" => Some("Europe"),
            "japan" => Some("Japan"),
            "world" => Some("World"),
            "australia" => Some("Australia"),
            "france" => Some("France"),
            "germany" => Some("Germany"),
            "spain" => Some("Spain"),
            "italy" => Some("Italy"),
            "korea" => Some("Korea"),
            "brazil" => Some("Brazil"),
            _ => None,
        };
        if let Some(label) = mapped
            && !regions.contains(&label)
        {
            regions.push(label);
        }
    }
    if regions.is_empty() {
        None
    } else {
        Some(regions.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let uniq = crate::test_uniq();
        let dir = std::env::temp_dir().join(format!(
            "tau-game-art-{label}-{}-{nanos}-{uniq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 2, 2);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .unwrap()
            .write_image_data(&[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ])
            .unwrap();
        out
    }

    #[test]
    fn sanitize_and_urls_match_libretro_rules() {
        assert_eq!(
            libretro_repo_name("Nintendo - Game Boy Advance"),
            "Nintendo_-_Game_Boy_Advance"
        );
        assert_eq!(
            libretro_repo_name("Texas Instruments - TI-99/4A"),
            "Texas_Instruments_-_TI-99_4A"
        );
        assert_eq!(
            libretro_sanitize("Mario & Luigi: Superstar Saga (USA)"),
            "Mario _ Luigi_ Superstar Saga (USA)"
        );
        assert_eq!(
            libretro_image_url(
                "Nintendo - Game Boy Advance",
                GameArtKind::Boxart,
                "Mario & Luigi: Superstar Saga (USA)"
            ),
            "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Game_Boy_Advance/master/Named_Boxarts/Mario%20_%20Luigi_%20Superstar%20Saga%20%28USA%29.png"
        );
        assert_eq!(
            libretro_tree_url("Nintendo - Game Boy Advance"),
            "https://api.github.com/repos/libretro-thumbnails/Nintendo_-_Game_Boy_Advance/git/trees/master?recursive=1"
        );
        assert_eq!(
            libretro_dir_tree_url("Nintendo - Game Boy Advance", GameArtKind::Title),
            "https://api.github.com/repos/libretro-thumbnails/Nintendo_-_Game_Boy_Advance/git/trees/master:Named_Titles"
        );
    }

    #[test]
    fn github_tree_json_parses_all_kinds() {
        let payload = br#"{
            "truncated": false,
            "tree": [
                {"path": "Named_Boxarts", "type": "tree"},
                {"path": "Named_Boxarts/Boktai 2 (USA).png", "type": "blob"},
                {"path": "Named_Boxarts/Advance Wars (USA).png", "type": "blob"},
                {"path": "Named_Titles/Advance Wars (USA).png", "type": "blob"},
                {"path": "Named_Snaps/Mother 3 (Japan).png", "type": "blob"},
                {"path": "Named_Logos/Ignore.png", "type": "blob"},
                {"path": "README.md", "type": "blob"}
            ]
        }"#;
        let (truncated, map) = parse_github_tree_json(payload).unwrap();
        assert!(!truncated);
        assert_eq!(
            map.get(&GameArtKind::Boxart).unwrap(),
            &vec!["Advance Wars (USA)", "Boktai 2 (USA)"]
        );
        assert_eq!(
            map.get(&GameArtKind::Title).unwrap(),
            &vec!["Advance Wars (USA)"]
        );
        assert_eq!(
            map.get(&GameArtKind::Snap).unwrap(),
            &vec!["Mother 3 (Japan)"]
        );

        let dir_payload = br#"{
            "truncated": false,
            "tree": [
                {"path": "Mother 3 (Japan).png", "type": "blob"},
                {"path": "Advance Wars (USA).PNG", "type": "blob"},
                {"path": "notes.txt", "type": "blob"}
            ]
        }"#;
        assert_eq!(
            parse_github_dir_tree_json(dir_payload).unwrap(),
            vec!["Advance Wars (USA)", "Mother 3 (Japan)"]
        );
    }

    #[test]
    fn html_directory_listing_parses_decodes_and_skips_parents() {
        let html = r#"
        <html><body><pre>
        <a href="../">../</a>
        <a href="Advance%20Wars%20%28USA%29.png">Advance Wars (USA).png</a>
        <a href='Boktai%202%20-%20Solar%20Boy%20Django%20%28USA%29.png?v=1'>Boktai 2</a>
        <a href="Mario%20%26%20Luigi_%20Superstar%20Saga%20%28USA%29.png">M&amp;L</a>
        <a href="readme.txt">readme.txt</a>
        <a href="https://example.com/external.png">ext</a>
        </pre></body></html>
        "#;
        let entries = parse_directory_index_html(html);
        assert_eq!(
            entries,
            vec![
                "Advance Wars (USA)",
                "Boktai 2 - Solar Boy Django (USA)",
                "Mario & Luigi_ Superstar Saga (USA)",
            ]
        );
    }

    #[test]
    fn matches_nointro_clean_goodtools_numbered_the_and_regions() {
        let entries = vec![
            "Chrono Trigger (Beta)".into(),
            "Chrono Trigger (Japan)".into(),
            "Chrono Trigger (USA)".into(),
            "Legend of Zelda, The - A Link to the Past (Europe)".into(),
            "Legend of Zelda, The - A Link to the Past (USA)".into(),
            "Mario _ Luigi_ Superstar Saga (USA)".into(),
            "Mother 3 (Japan)".into(),
            "Pokemon - Red Version (USA, Europe)".into(),
            "Super Metroid (Japan, USA) (En,Ja)".into(),
            "Yoshi's Island - Super Mario Advance 3 (USA)".into(),
        ];

        assert_eq!(
            match_in_index("Super Metroid.sfc", &entries).as_deref(),
            Some("Super Metroid (Japan, USA) (En,Ja)")
        );
        assert_eq!(
            match_in_index("Mario & Luigi - Superstar Saga.gba", &entries).as_deref(),
            Some("Mario _ Luigi_ Superstar Saga (USA)")
        );
        assert_eq!(
            match_in_index("Chrono Trigger (U) [!].sfc", &entries).as_deref(),
            Some("Chrono Trigger (USA)")
        );
        assert_eq!(
            match_in_index("001 - Pokemon - Red Version.gb", &entries).as_deref(),
            Some("Pokemon - Red Version (USA, Europe)")
        );
        assert_eq!(
            match_in_index(
                "The Legend of Zelda - A Link to the Past (Europe).sfc",
                &entries
            )
            .as_deref(),
            Some("Legend of Zelda, The - A Link to the Past (Europe)")
        );
        assert_eq!(
            match_in_index("Mother 3.gba", &entries).as_deref(),
            Some("Mother 3 (Japan)")
        );
        assert_eq!(
            match_in_index("Definitely Not A Real Game 999.sfc", &entries),
            None
        );
    }

    #[test]
    fn search_index_ranks_exact_starts_and_partial_hits() {
        let entries = vec![
            "Advance Wars (USA)".into(),
            "Advance Wars 2 - Black Hole Rising (USA)".into(),
            "Mario & Luigi: Superstar Saga (USA)".into(),
            "Super Mario Advance 4 - Super Mario Bros. 3 (USA)".into(),
        ];
        let hits = search_index("Advance Wars", &entries, 10);
        assert_eq!(hits[0], "Advance Wars (USA)");
        assert_eq!(hits[1], "Advance Wars 2 - Black Hole Rising (USA)");
    }

    #[test]
    fn overrides_round_trip_and_clear() {
        let root = scratch_dir("ovr");
        let png_bytes = tiny_png();
        assert!(
            read_override(&root, "gameboyadvance", "Mother 3.gba")
                .unwrap()
                .is_none()
        );

        let written = write_override_bytes(
            &root,
            "gameboyadvance",
            "Mother 3.gba",
            &png_bytes,
            GameArtKind::Title,
            GameArtSourceKind::OverrideLibretro,
            Some("Mother 3 (Japan)"),
            Some("Nintendo - Game Boy Advance"),
        )
        .unwrap();
        assert_eq!(written.platform_id, "gba");
        assert_eq!(written.game_key, "gba:mother 3");
        assert!(written.has_override);
        assert!(written.data_url.starts_with("data:image/png;base64,"));

        let read_back = read_override(&root, "gba", "roms/Mother 3.gba")
            .unwrap()
            .unwrap();
        assert_eq!(read_back.kind, GameArtKind::Title);
        assert_eq!(read_back.source, GameArtSourceKind::OverrideLibretro);
        assert_eq!(read_back.matched_name.as_deref(), Some("Mother 3 (Japan)"));

        assert!(clear_override(&root, "gba", "Mother 3.gba").unwrap());
        assert!(!clear_override(&root, "gba", "Mother 3.gba").unwrap());
        assert!(
            read_override(&root, "gba", "Mother 3.gba")
                .unwrap()
                .is_none()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_libretro_dat_and_display_region() {
        let genre_dat = r#"
clrmamepro (
	name "Nintendo - Game Boy Advance"
)

game (
	comment "Advance Wars (USA) (Rev 1)"
	genre "Strategy"
	rom ( crc 12345678 )
)

game (
	name "Boktai 2 - Solar Boy Django (Europe)"
	genre "Role Playing"
)
"#;
        let genres = parse_libretro_dat(genre_dat, "genre");
        assert_eq!(
            genres.get("advance wars").map(String::as_str),
            Some("Strategy")
        );
        assert_eq!(
            genres.get("boktai 2 solar boy django").map(String::as_str),
            Some("Role Playing")
        );

        let year_dat = r#"
game (
	comment "Advance Wars (USA)"
	releaseyear 2001
)
game (
	comment "Mother 3 (Japan)"
	releaseyear "2006"
)
"#;
        let years = parse_libretro_dat(year_dat, "releaseyear");
        assert_eq!(years.get("advance wars").map(String::as_str), Some("2001"));
        assert_eq!(years.get("mother 3").map(String::as_str), Some("2006"));

        assert_eq!(
            extract_display_region("Advance Wars (USA, Europe) (Rev 1).gba").as_deref(),
            Some("USA, Europe")
        );
        assert_eq!(extract_display_region("Mother 3.gba"), None);
    }

    #[test]
    fn matches_hash_platform_suffixes_and_spaceless_rom_headers() {
        assert_eq!(normalize_title("Mario Party 2 # N64.N64"), "mario party 2");
        assert_eq!(normalize_title("MarioParty2"), "mario party 2");
        assert_eq!(normalize_title("Game #2.n64"), "game 2");

        let index = vec![
            "Dr. Mario 64 (USA)".to_string(),
            "Mario Golf (USA)".to_string(),
            "Mario Party 2 (USA)".to_string(),
            "Super Mario 64 (USA)".to_string(),
        ];

        assert_eq!(
            match_in_index("Mario Party 2 # N64.N64", &index).as_deref(),
            Some("Mario Party 2 (USA)")
        );
        assert_eq!(
            match_in_index("Dr. Mario 64 # N64.N64", &index).as_deref(),
            Some("Dr. Mario 64 (USA)")
        );
        assert_eq!(
            match_in_index("MarioParty2", &index).as_deref(),
            Some("Mario Party 2 (USA)")
        );
        assert_eq!(
            match_in_index("MARIOPARTY2", &index).as_deref(),
            Some("Mario Party 2 (USA)")
        );
    }

    #[test]
    fn writes_and_replaces_sidecar_image_next_to_rom() {
        let dir = std::env::temp_dir().join(format!("tau_sidecar_art_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let rom = dir.join("Jet Pac.tzx");
        fs::write(&rom, b"tape").unwrap();

        let jpg_path = super::write_sidecar_next_to_rom(&rom, b"\xff\xd8\xff\xe0fakejpg").unwrap();
        assert_eq!(jpg_path, dir.join("Jet Pac.jpg"));
        assert!(jpg_path.is_file());
        assert_eq!(
            super::find_sidecar_image(&rom).as_deref(),
            Some(jpg_path.as_path())
        );

        let png_path = super::write_sidecar_next_to_rom(&rom, b"\x89PNG\r\n\x1a\nfakepng").unwrap();
        assert_eq!(png_path, dir.join("Jet Pac.png"));
        assert!(png_path.is_file());
        assert!(!jpg_path.exists());
        assert_eq!(
            super::find_sidecar_image(&rom).as_deref(),
            Some(png_path.as_path())
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

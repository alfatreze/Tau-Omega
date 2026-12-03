//! Optional self-hosted RomM server adapter client (`D-030`, `M3 · v0.9`).
//!
//! Only executes when explicitly configured by the user. Credentials remain in OS Keychain.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tau_engine::{library_source::VaultItemRecord, platforms};

const ROMM_RESPONSE_LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RommSyncResult {
    pub server_url: String,
    pub platforms_count: usize,
    pub items: Vec<VaultItemRecord>,
}

/// Validates and normalizes an explicit `http://` or `https://` RomM server base URL.
pub fn normalize_romm_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Enter a RomM server URL (http:// or https://).".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("RomM server URL must start with http:// or https://.".into());
    }
    let after_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("");
    if after_scheme.is_empty() || after_scheme.chars().any(char::is_whitespace) {
        return Err("RomM server URL is malformed.".into());
    }
    Ok(trimmed.to_string())
}

/// Encodes `username:password` into an RFC 7617 Basic Authorization header value.
pub fn encode_basic_auth(username: &str, password: &str) -> String {
    let raw = format!("{username}:{password}");
    format!("Basic {}", encode_base64(raw.as_bytes()))
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(triple >> 18) & 0x3F] as char);
        out.push(TABLE[(triple >> 12) & 0x3F] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(triple >> 6) & 0x3F] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[triple & 0x3F] as char
        } else {
            '='
        });
    }
    out
}

fn auth_header_value(username: Option<&str>, secret_token: Option<&str>) -> Option<String> {
    let secret = secret_token.map(str::trim).filter(|s| !s.is_empty())?;
    let user = username.map(str::trim).filter(|s| !s.is_empty());
    match user {
        Some(u) => Some(encode_basic_auth(u, secret)),
        None => Some(format!("Bearer {secret}")),
    }
}

fn get_json(url: &str, auth: Option<&str>) -> Result<serde_json::Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(concat!("Tau-Omega/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();

    let mut req = agent.get(url).header("Accept", "application/json");
    if let Some(auth_val) = auth {
        req = req.header("Authorization", auth_val);
    }
    let mut resp = req
        .call()
        .map_err(|e| format!("RomM request failed ({url}): {e}"))?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(ROMM_RESPONSE_LIMIT)
        .read_to_vec()
        .map_err(|e| format!("Failed reading RomM response: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Invalid JSON from RomM: {e}"))
}

fn map_romm_platform(slug: Option<&str>, name: Option<&str>) -> Option<String> {
    for candidate in [slug, name].into_iter().flatten() {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(spec) = platforms::find(trimmed) {
            return Some(spec.id.to_string());
        }
        let lower = trimmed.to_ascii_lowercase();
        let alias = match lower.as_str() {
            "ndsi" | "nintendo-ds" | "nds" => Some("nds"),
            "gb" | "gameboy" => Some("gb"),
            "gbc" | "game-boy-color" => Some("gbc"),
            "gba" | "game-boy-advance" => Some("gba"),
            "nes" | "famicom" => Some("nes"),
            "snes" | "sfc" | "super-nintendo" => Some("snes"),
            "md" | "megadrive" | "genesis" => Some("genesis"),
            "sms" | "mastersystem" => Some("sms"),
            "gg" | "gamegear" => Some("gg"),
            "pce" | "tg16" => Some("pce"),
            "lynx" => Some("lynx"),
            _ => None,
        };
        if let Some(mapped) = alias {
            return Some(mapped.to_string());
        }
    }
    None
}

/// Parses a RomM `/api/roms` response JSON payload (array or `{ items: [...] }`) into `VaultItemRecord`s.
pub fn parse_romm_roms_payload(
    value: &serde_json::Value,
    source_id: &str,
    now_unix: i64,
) -> Result<Vec<VaultItemRecord>, String> {
    let array = if let Some(arr) = value.as_array() {
        arr
    } else if let Some(arr) = value.get("items").and_then(|v| v.as_array()) {
        arr
    } else {
        return Err("RomM /api/roms response was neither a list nor an { items } object.".into());
    };

    let mut out = Vec::new();
    for entry in array {
        let name = entry
            .get("name")
            .or_else(|| entry.get("fs_name_no_ext"))
            .or_else(|| entry.get("fs_name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled")
            .trim()
            .to_string();

        let slug = entry
            .get("platform_slug")
            .or_else(|| entry.get("platform").and_then(|p| p.get("slug")))
            .and_then(|v| v.as_str());
        let plat_name = entry
            .get("platform_name")
            .or_else(|| entry.get("platform").and_then(|p| p.get("name")))
            .and_then(|v| v.as_str());
        let platform_id = map_romm_platform(slug, plat_name);

        let fs_name = entry
            .get("fs_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("{name}.rom"));
        let rel_path = entry
            .get("path_covers_small")
            .or_else(|| entry.get("fs_path"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty() && !s.contains("assets/"))
            .map(|p| format!("{}/{fs_name}", p.trim_matches('/')))
            .unwrap_or_else(|| match &platform_id {
                Some(pid) => format!("{pid}/{fs_name}"),
                None => fs_name.clone(),
            });

        let bytes = entry
            .get("fs_size_bytes")
            .or_else(|| entry.get("file_size_bytes"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let region = entry
            .get("regions")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        let crc = entry
            .get("crc_hash")
            .and_then(|v| v.as_str())
            .map(|s| s.to_ascii_lowercase());
        let sha256 = entry
            .get("sha256_hash")
            .and_then(|v| v.as_str())
            .map(|s| s.to_ascii_lowercase());

        let is_recognized = platform_id.is_some();
        out.push(VaultItemRecord {
            source_id: source_id.to_string(),
            rel_path,
            platform_id,
            title: name,
            canonical_title: entry
                .get("name")
                .and_then(|v| v.as_str())
                .map(ToString::to_string),
            region,
            bytes,
            hash_method: None,
            raw_crc32: crc,
            raw_sha256: sha256,
            normalized_crc32: None,
            normalized_sha256: None,
            dat_verified: false,
            updated_at_unix: now_unix,
            internal_id: None,
            internal_title: None,
            parent_rel_path: None,
            mod_label: None,
            is_recognized,
            system_file: false,
        });
    }
    Ok(out)
}

/// Fetches `/api/platforms` and `/api/roms?limit=250` from an authenticated RomM instance.
pub fn fetch_romm_library(
    base_url: &str,
    username: Option<&str>,
    secret_token: Option<&str>,
    source_id: &str,
) -> Result<RommSyncResult, String> {
    let clean_url = normalize_romm_base_url(base_url)?;
    let auth = auth_header_value(username, secret_token);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);

    let platforms_val = get_json(&format!("{clean_url}/api/platforms"), auth.as_deref())?;
    let platforms_count = platforms_val.as_array().map_or(0, Vec::len);

    let roms_val = get_json(&format!("{clean_url}/api/roms?limit=250"), auth.as_deref())?;
    let items = parse_romm_roms_payload(&roms_val, source_id, now)?;

    let count = if platforms_count > 0 {
        platforms_count
    } else {
        items
            .iter()
            .filter_map(|i| i.platform_id.as_ref())
            .collect::<BTreeSet<_>>()
            .len()
    };

    Ok(RommSyncResult {
        server_url: clean_url,
        platforms_count: count,
        items,
    })
}

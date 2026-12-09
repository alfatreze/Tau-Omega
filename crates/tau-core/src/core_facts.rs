//! Deterministic core capability facts extracted from an openFPGA release zip (plus optional
//! release-tag README quotes) for side-by-side Marketplace comparison.
//!
//! Reads `Cores/<id>/{core,data,interact,video}.json` and root/directory license files directly
//! from the zip archive without extracting anything to disk. Every extracted fact carries its
//! provenance (`source`) so the UI never guesses or conflates zip-verified facts with README claims.

use crate::{
    ErrorCode, TauError,
    catalog::{CatalogCore, ReleaseSummary},
    catalog_release,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Maximum uncompressed bytes read from any single JSON or license file inside a zip (2 MiB).
const MAX_ENTRY_READ_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum number of quoted README excerpts attached to one core.
const MAX_README_QUOTES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum FactState {
    Yes,
    No,
    Partial,
    NotStated,
}

impl FactState {
    fn tag(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::Partial => "partial",
            Self::NotStated => "not_stated",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FactValue {
    pub state: FactState,
    pub detail: String,
    pub source: String,
}

impl FactValue {
    fn new(state: FactState, detail: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            state,
            detail: detail.into(),
            source: source.into(),
        }
    }

    fn not_stated(detail: impl Into<String>, source: impl Into<String>) -> Self {
        Self::new(FactState::NotStated, detail, source)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ReadmeQuote {
    pub topic: String,
    pub text: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CompareRow {
    pub id: String,
    pub label: String,
    pub values: Vec<FactValue>,
    pub differs: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CoreFacts {
    pub core_id: String,
    pub display_name: String,
    pub author: String,
    pub version: String,
    pub download_url: String,
    pub facts_hash: String,
    pub last_release: String,
    pub releases_last_12m: u32,
    pub min_firmware: String,
    pub requires_license: bool,
    pub license_filename: String,
    pub save_states: FactValue,
    pub dock: FactValue,
    pub link_port: FactValue,
    pub bios: FactValue,
    pub rtc: FactValue,
    pub display_modes: FactValue,
    pub open_source: FactValue,
    pub menu_features: Vec<String>,
    pub readme_quotes: Vec<ReadmeQuote>,
    pub extracted_from_zip: bool,
    pub release_tag: String,
}

/// Extracts `<tag>` from `https://github.com/<owner>/<repo>/releases/download/<tag>/<file>`.
pub fn extract_tag_from_download_url(download_url: &str) -> Option<String> {
    let rest = download_url.strip_prefix("https://github.com/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() < 6 || parts[2] != "releases" || parts[3] != "download" {
        return None;
    }
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains(['\\', '\0', ' ', '?', '#']))
    {
        return None;
    }
    let tag = parts[4..parts.len() - 1].join("/");
    (!tag.is_empty()).then_some(tag)
}

/// Extracts `(owner, repo, ref_name)` from a GitHub release asset URL or commit-pinned raw URL
/// so callers can fetch the release-pinned `README.md` without using `HEAD` or the GitHub REST API.
pub fn parse_github_readme_ref(download_url: &str) -> Option<(String, String, String)> {
    if let Some(addr) = catalog_release::parse_download_url(download_url) {
        return Some((addr.owner, addr.repo, addr.reference));
    }
    let rest = download_url.strip_prefix("https://github.com/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() < 6 || parts[2] != "releases" || parts[3] != "download" {
        return None;
    }
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains(['\\', '\0', ' ', '?', '#']))
    {
        return None;
    }
    Some((
        parts[0].to_string(),
        parts[1].to_string(),
        parts[4..parts.len() - 1].join("/"),
    ))
}

/// Computes a deterministic SHA-256 hex key over a set of compared cores using sorted
/// `(core_id, download_url, facts_hash)` tuples.
pub fn compare_cache_key(cores: &[CoreFacts]) -> String {
    let mut keys: Vec<(String, &str, &str)> = cores
        .iter()
        .map(|c| {
            (
                c.core_id.to_ascii_lowercase(),
                c.download_url.as_str(),
                c.facts_hash.as_str(),
            )
        })
        .collect();
    keys.sort();
    let mut hasher = Sha256::new();
    for (id, url, fhash) in keys {
        hasher.update(id.as_bytes());
        hasher.update([0]);
        hasher.update(url.as_bytes());
        hasher.update([0]);
        hasher.update(fhash.as_bytes());
        hasher.update([0x1e]);
    }
    format!("{:x}", hasher.finalize())
}

/// Computes a deterministic SHA-256 hex digest of the capability facts (excluding `version`,
/// `download_url`, `last_release`, `releases_last_12m`, and `release_tag`) so bulk rebuilds
/// that change only metadata hashes do not invalidate downstream comparison summaries.
pub fn compute_facts_hash(facts: &CoreFacts) -> String {
    let mut hasher = Sha256::new();
    let mut feed_str = |s: &str| {
        hasher.update(s.as_bytes());
        hasher.update([0]);
    };
    let feed_fact = |h: &mut Sha256, f: &FactValue| {
        h.update(f.state.tag().as_bytes());
        h.update([0x1f]);
        h.update(f.detail.as_bytes());
        h.update([0x1f]);
        h.update(f.source.as_bytes());
        h.update([0]);
    };

    feed_str(&facts.core_id);
    feed_str(&facts.min_firmware);
    feed_str(if facts.requires_license { "1" } else { "0" });
    feed_str(&facts.license_filename);
    feed_str(if facts.extracted_from_zip { "1" } else { "0" });

    feed_fact(&mut hasher, &facts.save_states);
    feed_fact(&mut hasher, &facts.dock);
    feed_fact(&mut hasher, &facts.link_port);
    feed_fact(&mut hasher, &facts.bios);
    feed_fact(&mut hasher, &facts.rtc);
    feed_fact(&mut hasher, &facts.display_modes);
    feed_fact(&mut hasher, &facts.open_source);

    for feat in &facts.menu_features {
        hasher.update(feat.as_bytes());
        hasher.update([0x1f]);
    }
    hasher.update([0]);

    format!("{:x}", hasher.finalize())
}

// ---- Date arithmetic (zero external crates) -----------------------------------------------------

/// Howard Hinnant's civil-to-days algorithm: days since 1970-01-01.
fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe as i64 - 719_468)
}

fn parse_ymd_days(date: &str) -> Option<i64> {
    let trimmed = date.trim();
    let prefix = trimmed.get(..10)?;
    let bytes = prefix.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i64 = prefix[0..4].parse().ok()?;
    let m: u32 = prefix[5..7].parse().ok()?;
    let d: u32 = prefix[8..10].parse().ok()?;
    days_from_civil(y, m, d)
}

fn today_unix_days() -> Option<i64> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some((secs / 86_400) as i64)
}

/// Counts releases whose `YYYY-MM-DD` date falls within 365 days of `reference_day`
/// (today, or the newest date in history if the history contains dates ahead of the local clock).
fn count_releases_last_12m(history: &[ReleaseSummary], fallback_date: &str) -> u32 {
    let mut days: Vec<i64> = history
        .iter()
        .filter_map(|r| parse_ymd_days(&r.release_date))
        .collect();
    if days.is_empty()
        && let Some(d) = parse_ymd_days(fallback_date)
    {
        days.push(d);
    }
    let Some(&latest) = days.iter().max() else {
        return 0;
    };
    let reference = today_unix_days().map_or(latest, |today| today.max(latest));
    days.into_iter()
        .filter(|&d| d <= reference && reference.saturating_sub(d) <= 365)
        .count() as u32
}

// ---- Zip inspection helpers ---------------------------------------------------------------------

fn normalize_zip_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim_start_matches("./").trim_end_matches('/');
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.contains(['\\', '\0']) {
        return None;
    }
    if trimmed
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn read_entry_capped<R: Read>(
    entry: &mut R,
    name: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, TauError> {
    let mut buf = Vec::new();
    entry
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| {
            TauError::e(
                ErrorCode::Io,
                format!("Could not read {name} from zip: {e}"),
            )
        })?;
    if buf.len() as u64 > max_bytes {
        return Err(TauError::e(
            ErrorCode::InstallRefused,
            format!("{name} exceeds the {} MiB safety limit.", max_bytes >> 20),
        ));
    }
    Ok(buf)
}

fn read_json_entry<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    index: usize,
    name: &str,
) -> Result<Option<Value>, TauError> {
    let mut entry = archive
        .by_index(index)
        .map_err(|e| TauError::e(ErrorCode::Io, format!("Could not open {name} in zip: {e}")))?;
    let bytes = read_entry_capped(&mut entry, name, MAX_ENTRY_READ_BYTES)?;
    Ok(serde_json::from_slice(&bytes).ok())
}

fn detect_license_label(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("gnu general public license") {
        if lower.contains("version 3") {
            return Some("GPL-3.0");
        }
        if lower.contains("version 2") {
            return Some("GPL-2.0");
        }
        return Some("GPL");
    }
    if lower.contains("gnu lesser general public license") {
        return Some("LGPL");
    }
    if lower.contains("gnu affero general public license") {
        return Some("AGPL");
    }
    if lower.contains("mit license")
        || lower.contains("permission is hereby granted, free of charge")
    {
        return Some("MIT");
    }
    if lower.contains("apache license") {
        return Some("Apache-2.0");
    }
    if lower.contains("mozilla public license") {
        return Some("MPL-2.0");
    }
    if lower.contains("bsd 3-clause") || lower.contains("neither the name of the") {
        return Some("BSD-3-Clause");
    }
    if lower.contains("bsd 2-clause")
        || lower.contains("redistribution and use in source and binary forms")
    {
        return Some("BSD");
    }
    if lower.contains("isc license") {
        return Some("ISC");
    }
    if lower.contains("unlicense") {
        return Some("Unlicense");
    }
    if lower.contains("creative commons") || lower.contains("cc0") {
        return Some("CC0");
    }
    None
}

fn is_license_or_source_entry(path: &str, core_prefix_lower: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if !lower.contains('/') {
        return lower.starts_with("license")
            || lower.starts_with("licence")
            || lower.starts_with("copying")
            || lower == "source.md"
            || lower == "source.txt"
            || lower == "source";
    }
    let top = lower.split('/').next().unwrap_or_default();
    if matches!(top, "licenses" | "license" | "licences" | "licence") {
        return true;
    }
    if let Some(rel) = lower.strip_prefix(core_prefix_lower)
        && !rel.contains('/')
    {
        return rel.starts_with("license")
            || rel.starts_with("licence")
            || rel.starts_with("copying")
            || rel == "source.md";
    }
    false
}

// ---- Field extractors ---------------------------------------------------------------------------

fn bool_fact(val: Option<bool>, yes: &str, no: &str, source: &str) -> FactValue {
    match val {
        Some(true) => FactValue::new(FactState::Yes, yes, source),
        Some(false) => FactValue::new(FactState::No, no, source),
        None => FactValue::not_stated("Not stated", source),
    }
}

fn extract_save_states(core_json: Option<&Value>, core: &CatalogCore) -> FactValue {
    if let Some(v) = core_json.and_then(|j| {
        j.pointer("/core/framework/sleep_supported")
            .and_then(Value::as_bool)
    }) {
        return bool_fact(Some(v), "Supported", "Not supported", "core.json");
    }
    if let Some(v) = core.sleep_supported {
        return bool_fact(Some(v), "Supported", "Not supported", "catalog");
    }
    FactValue::not_stated(
        "Not stated",
        if core_json.is_some() {
            "core.json"
        } else {
            "catalog"
        },
    )
}

fn extract_dock(core_json: Option<&Value>, core: &CatalogCore) -> FactValue {
    if let Some(j) = core_json {
        let supported = j
            .pointer("/core/framework/dock/supported")
            .and_then(Value::as_bool)
            .or_else(|| j.pointer("/core/framework/dock").and_then(Value::as_bool));
        if let Some(sup) = supported {
            if sup {
                let analog = j
                    .pointer("/core/framework/dock/analog_output")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let detail = if analog {
                    "Supported (analog out)"
                } else {
                    "Supported"
                };
                return FactValue::new(FactState::Yes, detail, "core.json");
            }
            return FactValue::new(FactState::No, "Not supported", "core.json");
        }
    }
    if let Some(v) = core.dock_supported {
        return bool_fact(Some(v), "Supported", "Not supported", "catalog");
    }
    FactValue::not_stated(
        "Not stated",
        if core_json.is_some() {
            "core.json"
        } else {
            "catalog"
        },
    )
}

fn extract_link_port(core_json: Option<&Value>, core: &CatalogCore) -> FactValue {
    if let Some(v) = core_json.and_then(|j| {
        j.pointer("/core/framework/hardware/link_port")
            .and_then(Value::as_bool)
    }) {
        return bool_fact(Some(v), "Supported", "Not supported", "core.json");
    }
    if let Some(v) = core.link_port {
        return bool_fact(Some(v), "Supported", "Not supported", "catalog");
    }
    FactValue::not_stated(
        "Not stated",
        if core_json.is_some() {
            "core.json"
        } else {
            "catalog"
        },
    )
}

fn mentions_rtc_keyword(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if lower.contains("overclock") || lower.contains("clock speed") || lower.contains("clock rate")
    {
        return false;
    }
    if lower.contains("real-time clock")
        || lower.contains("real time clock")
        || lower.contains("realtime clock")
        || lower.contains("playtime")
    {
        return true;
    }
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| matches!(tok, "rtc" | "clock"))
}

fn is_bios_slot(slot: &Value) -> bool {
    let name = slot
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let filename = slot
        .get("filename")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let nonvolatile = slot
        .get("nonvolatile")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let explicit_bios = |s: &str| {
        s.contains("bios")
            || s.contains("bootrom")
            || s.contains("boot rom")
            || s.contains("boot_rom")
            || s.contains("firmware")
            || s.contains("kickstart")
            || s.contains("sysrom")
            || s.contains("system rom")
            || s.contains("ipl")
    };
    if explicit_bios(&name) || explicit_bios(&filename) {
        return true;
    }
    if nonvolatile || filename.is_empty() {
        return false;
    }
    let non_bios_fixed = |s: &str| {
        s.contains("save")
            || s.contains("sram")
            || s.contains("eeprom")
            || s.contains("rtc")
            || s.contains("clock")
            || s.contains("playtime")
            || s.contains("palette")
            || s.contains("border")
            || s.contains("shader")
            || s.contains("cheat")
            || s.contains("config")
            || s.contains("beta.bin")
            || s.contains("license")
            || s.contains("cartridge")
            || s.contains("game")
            || s.contains("rom")
    };
    if non_bios_fixed(&name) || non_bios_fixed(&filename) {
        return false;
    }
    let extensions: Vec<String> = slot
        .get("extensions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str().map(str::to_ascii_lowercase))
        .collect();
    filename.ends_with(".bin")
        || filename.ends_with(".bios")
        || filename.ends_with(".fw")
        || extensions
            .iter()
            .any(|e| matches!(e.as_str(), "bin" | "bios" | "fw"))
}

fn extract_bios(data_json: Option<&Value>, core: &CatalogCore) -> FactValue {
    let Some(slots) = data_json
        .and_then(|j| j.pointer("/data/data_slots"))
        .and_then(Value::as_array)
    else {
        let fixed: Vec<&str> = core
            .assets
            .iter()
            .filter(|a| !a.filename.trim().is_empty())
            .map(|a| a.filename.as_str())
            .collect();
        if fixed.is_empty() {
            return FactValue::not_stated("Not stated in catalog", "catalog");
        }
        return FactValue::new(
            FactState::Yes,
            format!("Required ({})", fixed.join(", ")),
            "catalog",
        );
    };

    let mut required_names: Vec<String> = Vec::new();
    let mut optional_names: Vec<String> = Vec::new();
    for slot in slots {
        if !is_bios_slot(slot) {
            continue;
        }
        let label = slot
            .get("filename")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                slot.get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("BIOS")
            .to_string();
        let required = slot
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if required {
            if !required_names.contains(&label) {
                required_names.push(label);
            }
        } else if !optional_names.contains(&label) {
            optional_names.push(label);
        }
    }

    if !required_names.is_empty() {
        FactValue::new(
            FactState::Yes,
            format!("Required ({})", required_names.join(", ")),
            "data.json",
        )
    } else if !optional_names.is_empty() {
        FactValue::new(
            FactState::Partial,
            format!("Optional ({})", optional_names.join(", ")),
            "data.json",
        )
    } else {
        FactValue::new(FactState::No, "None required", "data.json")
    }
}

fn extract_rtc(data_json: Option<&Value>, interact_json: Option<&Value>) -> FactValue {
    let mut data_match: Option<String> = None;
    if let Some(slots) = data_json
        .and_then(|j| j.pointer("/data/data_slots"))
        .and_then(Value::as_array)
    {
        for slot in slots {
            let name = slot.get("name").and_then(Value::as_str).unwrap_or_default();
            let filename = slot
                .get("filename")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let ext_hit = slot
                .get("extensions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(mentions_rtc_keyword);
            if mentions_rtc_keyword(name) || mentions_rtc_keyword(filename) || ext_hit {
                let label = if !name.trim().is_empty() {
                    name.trim().to_string()
                } else if !filename.trim().is_empty() {
                    filename.trim().to_string()
                } else {
                    "RTC slot".to_string()
                };
                data_match = Some(label);
                break;
            }
        }
    }

    let mut interact_match: Option<String> = None;
    if let Some(vars) = interact_json
        .and_then(|j| j.pointer("/interact/variables"))
        .and_then(Value::as_array)
    {
        for var in vars {
            let name = var.get("name").and_then(Value::as_str).unwrap_or_default();
            let opt_hit = var
                .get("options")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|o| o.get("name").and_then(Value::as_str))
                .any(mentions_rtc_keyword);
            if mentions_rtc_keyword(name) || opt_hit {
                let label = if !name.trim().is_empty() {
                    name.trim().to_string()
                } else {
                    "RTC option".to_string()
                };
                interact_match = Some(label);
                break;
            }
        }
    }

    match (data_match, interact_match) {
        (Some(d), Some(_)) => FactValue::new(
            FactState::Yes,
            format!("Supported ({d})"),
            "data.json, interact.json",
        ),
        (Some(d), None) => FactValue::new(FactState::Yes, format!("Supported ({d})"), "data.json"),
        (None, Some(i)) => {
            FactValue::new(FactState::Yes, format!("Supported ({i})"), "interact.json")
        }
        (None, None) if data_json.is_some() => FactValue::new(FactState::No, "None", "data.json"),
        (None, None) => FactValue::not_stated("Not stated", "catalog"),
    }
}

fn extract_display_modes(video_json: Option<&Value>) -> FactValue {
    let Some(video) = video_json else {
        return FactValue::not_stated("Not stated", "zip");
    };
    let modes = video
        .pointer("/video/scaler_modes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if modes.is_empty() {
        return FactValue::new(FactState::No, "None", "video.json");
    }

    let mut labels: Vec<String> = Vec::new();
    for m in modes {
        let label = m
            .get("name")
            .or_else(|| m.get("label"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                let w = m.get("width").and_then(Value::as_u64)?;
                let h = m.get("height").and_then(Value::as_u64)?;
                let aspect = match (
                    m.get("aspect_w").and_then(Value::as_u64),
                    m.get("aspect_h").and_then(Value::as_u64),
                ) {
                    (Some(aw), Some(ah)) if aw > 0 && ah > 0 => format!(" {aw}:{ah}"),
                    _ => String::new(),
                };
                let rot = m
                    .get("rotation")
                    .and_then(Value::as_u64)
                    .filter(|&r| r != 0)
                    .map(|r| format!(" {r}°"))
                    .unwrap_or_default();
                Some(format!("{w}x{h}{aspect}{rot}"))
            });
        if let Some(lbl) = label
            && !labels.contains(&lbl)
        {
            labels.push(lbl);
        }
    }

    let count = modes.len();
    let preview = if labels.is_empty() {
        String::new()
    } else if labels.len() <= 3 {
        format!(" ({})", labels.join(", "))
    } else {
        format!(" ({}, …)", labels[..3].join(", "))
    };

    if count == 1 {
        FactValue::new(FactState::Partial, format!("1 mode{preview}"), "video.json")
    } else {
        FactValue::new(
            FactState::Yes,
            format!("{count} modes{preview}"),
            "video.json",
        )
    }
}

fn is_divider_or_internal(name: &str, kind: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let kind_lower = kind.to_ascii_lowercase();
    if matches!(
        kind_lower.as_str(),
        "divider" | "separator" | "spacer" | "header" | "label"
    ) {
        return true;
    }
    if trimmed
        .chars()
        .all(|c| matches!(c, '-' | '=' | '_' | '*' | '~' | '.' | ' ' | '─' | '═'))
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with('_')
        || lower.starts_with("internal")
        || lower.starts_with("reserved")
        || lower.starts_with("debug_")
}

fn extract_menu_features(interact_json: Option<&Value>) -> Vec<String> {
    let Some(vars) = interact_json
        .and_then(|j| j.pointer("/interact/variables"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for var in vars {
        let name = var
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let kind = var.get("type").and_then(Value::as_str).unwrap_or_default();
        if is_divider_or_internal(name, kind) {
            continue;
        }
        if seen.insert(name.to_ascii_lowercase()) {
            out.push(name.to_string());
        }
    }
    out
}

fn extract_open_source(license_entries: &[(String, String)], core: &CatalogCore) -> FactValue {
    let catalog_license = core.license.trim();
    let usable_catalog_license = !catalog_license.is_empty()
        && !catalog_license.eq_ignore_ascii_case("NOASSERTION")
        && !catalog_license.eq_ignore_ascii_case("NONE");

    if !license_entries.is_empty() {
        let mut detected: Option<&'static str> = None;
        let mut primary_path = license_entries[0].0.as_str();
        for (path, content) in license_entries {
            if let Some(spdx) = detect_license_label(content) {
                detected = Some(spdx);
                primary_path = path.as_str();
                break;
            }
        }
        let detail = if let Some(spdx) = detected {
            spdx.to_string()
        } else if usable_catalog_license {
            catalog_license.to_string()
        } else if primary_path.to_ascii_lowercase().contains("source") {
            "Source documented".to_string()
        } else {
            format!("License included ({primary_path})")
        };
        return FactValue::new(FactState::Yes, detail, format!("zip ({primary_path})"));
    }

    if usable_catalog_license {
        return FactValue::new(FactState::Yes, catalog_license, "catalog");
    }

    FactValue::not_stated("Not stated", "zip")
}

// ---- Public API ---------------------------------------------------------------------------------

/// Safely reads openFPGA JSON descriptors and license/source files directly from `zip_path`
/// without extracting files to disk, returning deterministic capability [`CoreFacts`].
pub fn extract_from_zip(zip_path: &Path, core: &CatalogCore) -> Result<CoreFacts, TauError> {
    let file = fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| TauError::e(ErrorCode::InstallRefused, format!("Invalid core zip: {e}")))?;

    let exact_prefix = format!("Cores/{}/", core.id);
    let exact_prefix_lower = exact_prefix.to_ascii_lowercase();

    // First pass: locate descriptor and license entries by index without decompressing payloads.
    let mut core_json_idx: Option<(usize, String)> = None;
    let mut fallback_core_json_idx: Option<(usize, String, String)> = None;
    let mut data_json_idx: Option<(usize, String)> = None;
    let mut interact_json_idx: Option<(usize, String)> = None;
    let mut video_json_idx: Option<(usize, String)> = None;
    let mut all_core_files: Vec<(usize, String, String)> = Vec::new();
    let mut license_indices: Vec<(usize, String)> = Vec::new();

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| TauError::e(ErrorCode::Io, format!("Could not inspect zip entry: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        if entry
            .unix_mode()
            .is_some_and(|m| m & 0o170_000 == 0o120_000)
        {
            continue;
        }
        let Some(path) = normalize_zip_path(entry.name()) else {
            continue;
        };
        let lower = path.to_ascii_lowercase();

        if is_license_or_source_entry(&path, &exact_prefix_lower) {
            license_indices.push((i, path.clone()));
        }

        if let Some(rel) = lower.strip_prefix(&exact_prefix_lower) {
            match rel {
                "core.json" => core_json_idx = Some((i, path)),
                "data.json" => data_json_idx = Some((i, path)),
                "interact.json" => interact_json_idx = Some((i, path)),
                "video.json" => video_json_idx = Some((i, path)),
                _ => {}
            }
        } else if let Some(rest) = lower.strip_prefix("cores/")
            && let Some((folder, file_rel)) = rest.split_once('/')
            && !file_rel.contains('/')
        {
            if file_rel == "core.json" && fallback_core_json_idx.is_none() {
                fallback_core_json_idx = Some((i, path.clone(), format!("cores/{folder}/")));
            }
            if matches!(file_rel, "data.json" | "interact.json" | "video.json") {
                all_core_files.push((i, path, format!("cores/{folder}/{file_rel}")));
            }
        }
    }

    // If the zip used a slightly different core folder casing/name, fall back to its single core dir.
    if core_json_idx.is_none()
        && let Some((idx, path, fb_prefix)) = fallback_core_json_idx
    {
        core_json_idx = Some((idx, path));
        for (i, p, lower_full) in all_core_files {
            if let Some(rel) = lower_full.strip_prefix(&fb_prefix) {
                match rel {
                    "data.json" if data_json_idx.is_none() => data_json_idx = Some((i, p)),
                    "interact.json" if interact_json_idx.is_none() => {
                        interact_json_idx = Some((i, p))
                    }
                    "video.json" if video_json_idx.is_none() => video_json_idx = Some((i, p)),
                    _ => {}
                }
            }
        }
    }

    let core_json = match core_json_idx {
        Some((idx, name)) => read_json_entry(&mut archive, idx, &name)?,
        None => None,
    };
    let data_json = match data_json_idx {
        Some((idx, name)) => read_json_entry(&mut archive, idx, &name)?,
        None => None,
    };
    let interact_json = match interact_json_idx {
        Some((idx, name)) => read_json_entry(&mut archive, idx, &name)?,
        None => None,
    };
    let video_json = match video_json_idx {
        Some((idx, name)) => read_json_entry(&mut archive, idx, &name)?,
        None => None,
    };

    license_indices.sort_by(|a, b| a.1.cmp(&b.1));
    let mut license_entries = Vec::new();
    for (idx, path) in license_indices.into_iter().take(8) {
        if let Ok(mut entry) = archive.by_index(idx)
            && let Ok(bytes) = read_entry_capped(&mut entry, &path, 64 * 1024)
        {
            license_entries.push((path, String::from_utf8_lossy(&bytes).into_owned()));
        }
    }

    let meta_str = |k: &str| -> String {
        core_json
            .as_ref()
            .and_then(|j| j.pointer(&format!("/core/metadata/{k}")))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string()
    };

    let display_name = if !core.name.trim().is_empty() {
        core.name.clone()
    } else {
        let short = meta_str("shortname");
        if !short.is_empty() {
            short
        } else {
            core.id.clone()
        }
    };
    let author = if !core.author.trim().is_empty() {
        core.author.clone()
    } else {
        meta_str("author")
    };
    let version = if !core.version.trim().is_empty() {
        core.version.clone()
    } else {
        meta_str("version")
    };
    let last_release = if !core.release_date.trim().is_empty() {
        core.release_date.clone()
    } else {
        meta_str("date_release")
    };
    let min_firmware = core_json
        .as_ref()
        .and_then(|j| j.pointer("/core/framework/version_required"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| core.firmware_required.clone());

    let releases_last_12m = count_releases_last_12m(&core.history, &last_release);
    let release_tag = extract_tag_from_download_url(&core.download_url).unwrap_or_default();

    let mut facts = CoreFacts {
        core_id: core.id.clone(),
        display_name,
        author,
        version,
        download_url: core.download_url.clone(),
        facts_hash: String::new(),
        last_release,
        releases_last_12m,
        min_firmware,
        requires_license: core.requires_license,
        license_filename: core.license_filename.clone(),
        save_states: extract_save_states(core_json.as_ref(), core),
        dock: extract_dock(core_json.as_ref(), core),
        link_port: extract_link_port(core_json.as_ref(), core),
        bios: extract_bios(data_json.as_ref(), core),
        rtc: extract_rtc(data_json.as_ref(), interact_json.as_ref()),
        display_modes: extract_display_modes(video_json.as_ref()),
        open_source: extract_open_source(&license_entries, core),
        menu_features: extract_menu_features(interact_json.as_ref()),
        readme_quotes: Vec::new(),
        extracted_from_zip: true,
        release_tag,
    };
    facts.facts_hash = compute_facts_hash(&facts);
    Ok(facts)
}

/// Clean fallback when a core has no published `download_url` or its release zip is unavailable.
pub fn fallback_from_catalog(core: &CatalogCore) -> CoreFacts {
    let display_name = if !core.name.trim().is_empty() {
        core.name.clone()
    } else {
        core.id.clone()
    };
    let releases_last_12m = count_releases_last_12m(&core.history, &core.release_date);
    let release_tag = extract_tag_from_download_url(&core.download_url).unwrap_or_default();

    let fixed_assets: Vec<&str> = core
        .assets
        .iter()
        .filter(|a| !a.filename.trim().is_empty())
        .map(|a| a.filename.as_str())
        .collect();
    let bios = if fixed_assets.is_empty() {
        FactValue::not_stated("Not stated in catalog", "catalog")
    } else {
        FactValue::new(
            FactState::Yes,
            format!("Required ({})", fixed_assets.join(", ")),
            "catalog",
        )
    };

    let catalog_license = core.license.trim();
    let open_source = if !catalog_license.is_empty()
        && !catalog_license.eq_ignore_ascii_case("NOASSERTION")
        && !catalog_license.eq_ignore_ascii_case("NONE")
    {
        FactValue::new(FactState::Yes, catalog_license, "catalog")
    } else {
        FactValue::not_stated("Not stated", "catalog")
    };

    let mut facts = CoreFacts {
        core_id: core.id.clone(),
        display_name,
        author: core.author.clone(),
        version: core.version.clone(),
        download_url: core.download_url.clone(),
        facts_hash: String::new(),
        last_release: core.release_date.clone(),
        releases_last_12m,
        min_firmware: core.firmware_required.clone(),
        requires_license: core.requires_license,
        license_filename: core.license_filename.clone(),
        save_states: bool_fact(
            core.sleep_supported,
            "Supported",
            "Not supported",
            "catalog",
        ),
        dock: bool_fact(core.dock_supported, "Supported", "Not supported", "catalog"),
        link_port: bool_fact(core.link_port, "Supported", "Not supported", "catalog"),
        bios,
        rtc: FactValue::not_stated("Not stated in catalog", "catalog"),
        display_modes: FactValue::not_stated("Not stated in catalog", "catalog"),
        open_source,
        menu_features: Vec::new(),
        readme_quotes: Vec::new(),
        extracted_from_zip: false,
        release_tag,
    };
    facts.facts_hash = compute_facts_hash(&facts);
    facts
}

// ---- README quote extraction --------------------------------------------------------------------

fn strip_markdown(line: &str) -> String {
    let mut s = line.trim();
    // Strip leading bullet or quote markers.
    loop {
        let next = s
            .strip_prefix("- ")
            .or_else(|| s.strip_prefix("* "))
            .or_else(|| s.strip_prefix("+ "))
            .or_else(|| s.strip_prefix("> "))
            .map(str::trim_start);
        match next {
            Some(rest) => s = rest,
            None => break,
        }
    }
    // Strip leading numbered list markers like "1. "
    if let Some((num, rest)) = s.split_once(". ")
        && !num.is_empty()
        && num.len() <= 3
        && num.chars().all(|c| c.is_ascii_digit())
    {
        s = rest.trim_start();
    }

    // Flatten markdown links `[label](url)` -> `label` and strip images `![alt](url)`.
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[' {
            // Skip image badge/markdown entirely.
            if let Some(close_br) = chars[i + 2..].iter().position(|&c| c == ']') {
                let after = i + 2 + close_br + 1;
                if after < chars.len()
                    && chars[after] == '('
                    && let Some(close_p) = chars[after + 1..].iter().position(|&c| c == ')')
                {
                    i = after + 1 + close_p + 1;
                    continue;
                }
            }
        }
        if chars[i] == '['
            && let Some(close_br) = chars[i + 1..].iter().position(|&c| c == ']')
        {
            let after = i + 1 + close_br + 1;
            if after < chars.len()
                && chars[after] == '('
                && let Some(close_p) = chars[after + 1..].iter().position(|&c| c == ')')
            {
                let label: String = chars[i + 1..i + 1 + close_br].iter().collect();
                out.push_str(&label);
                i = after + 1 + close_p + 1;
                continue;
            }
        }
        // Strip basic HTML tags like `<br>`, `<b>`, `<img ...>`.
        if chars[i] == '<'
            && let Some(close_gt) = chars[i + 1..].iter().position(|&c| c == '>')
            && close_gt < 120
        {
            i = i + 1 + close_gt + 1;
            continue;
        }
        if !matches!(chars[i], '`' | '*') {
            out.push(chars[i]);
        }
        i += 1;
    }

    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_quote(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut end_byte = 0;
    let mut last_space = 0;
    for (idx, (byte_idx, ch)) in text.char_indices().enumerate() {
        if idx >= max_chars {
            break;
        }
        end_byte = byte_idx + ch.len_utf8();
        if ch.is_whitespace() {
            last_space = byte_idx;
        }
    }
    let cut = if last_space > max_chars / 2 {
        last_space
    } else {
        end_byte
    };
    format!("{}…", text[..cut].trim_end_matches([' ', ',', ';', ':']))
}

fn classify_readme_topic(lower: &str) -> Option<&'static str> {
    if lower.contains("save state")
        || lower.contains("savestate")
        || lower.contains("sleep mode")
        || lower.contains("memories")
    {
        return Some("Save states");
    }
    if lower.contains("fast forward")
        || lower.contains("fast-forward")
        || lower.contains("turbo")
        || lower.contains("speedup")
    {
        return Some("Fast forward");
    }
    if lower.contains("real-time clock")
        || lower.contains("real time clock")
        || lower.contains("realtime clock")
        || lower.contains("playtime")
        || lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == "rtc")
    {
        return Some("RTC");
    }
    if lower.contains("link cable")
        || lower.contains("link port")
        || lower.contains("two-player")
        || lower.contains("2-player")
        || lower.contains("multiplayer")
    {
        return Some("Link cable");
    }
    if lower.contains("rumble")
        || lower.contains("gyro")
        || lower.contains("solar")
        || lower.contains("accelerometer")
        || lower.contains("tilt sensor")
        || lower.contains("light sensor")
    {
        return Some("Peripherals");
    }
    if lower.contains("limitation")
        || lower.contains("known issue")
        || lower.contains("not supported")
        || lower.contains("does not support")
        || lower.contains("doesn't support")
        || lower.contains("unsupported")
        || lower.contains("partial ")
        || lower.contains("partially ")
        || lower.contains("caveat")
    {
        return Some("Limitations");
    }
    None
}

/// Extracts up to 5 concise quoted excerpts from a release-tag `README.md` mentioning save states,
/// fast forward, RTC, link cable, peripherals (rumble/gyro/solar), or limitations.
///
/// Never mutates or overwrites zip-verified `FactValue` fields.
pub fn attach_readme_quotes(facts: &mut CoreFacts, readme_md: &str, tag: &str) {
    let source = if tag.trim().is_empty() {
        "README".to_string()
    } else {
        format!("README @ {}", tag.trim())
    };
    if facts.release_tag.is_empty() && !tag.trim().is_empty() {
        facts.release_tag = tag.trim().to_string();
    }

    let mut in_code_fence = false;
    let mut quotes: Vec<ReadmeQuote> = Vec::new();
    let mut seen_text: BTreeSet<String> = BTreeSet::new();
    let mut topic_counts: std::collections::BTreeMap<&'static str, usize> =
        std::collections::BTreeMap::new();

    for raw_line in readme_md.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if in_code_fence || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // Skip markdown table divider lines or bare URLs.
        if trimmed.starts_with('|') && trimmed.contains("---") {
            continue;
        }
        let cleaned = strip_markdown(trimmed);
        if cleaned.len() < 12 || cleaned.starts_with("http://") || cleaned.starts_with("https://") {
            continue;
        }

        // Split long paragraphs into individual sentences so each quote stays concise.
        let candidates: Vec<&str> = if cleaned.len() > 200 {
            cleaned.split(". ").collect()
        } else {
            vec![cleaned.as_str()]
        };

        for cand in candidates {
            let text = cand.trim().trim_end_matches('.').trim();
            if text.len() < 12 {
                continue;
            }
            let lower = text.to_ascii_lowercase();
            let Some(topic) = classify_readme_topic(&lower) else {
                continue;
            };
            if *topic_counts.get(topic).unwrap_or(&0) >= 2 {
                continue;
            }
            let concise = truncate_quote(text, 180);
            let norm = concise.to_ascii_lowercase();
            if !seen_text.insert(norm) {
                continue;
            }
            *topic_counts.entry(topic).or_insert(0) += 1;
            quotes.push(ReadmeQuote {
                topic: topic.to_string(),
                text: concise,
                source: source.clone(),
            });
            if quotes.len() >= MAX_README_QUOTES {
                facts.readme_quotes = quotes;
                return;
            }
        }
    }

    facts.readme_quotes = quotes;
}

// ---- Comparison table builder -------------------------------------------------------------------

fn make_row(id: &str, label: &str, values: Vec<FactValue>) -> CompareRow {
    let differs = if let Some(first) = values.first() {
        values
            .iter()
            .skip(1)
            .any(|v| v.state != first.state || v.detail != first.detail)
    } else {
        false
    };
    CompareRow {
        id: id.to_string(),
        label: label.to_string(),
        values,
        differs,
    }
}

/// Builds deterministic side-by-side comparison rows across `cores`, marking `differs = true`
/// whenever any compared core differs in state or detail.
pub fn compare_rows(cores: &[CoreFacts]) -> Vec<CompareRow> {
    let last_release = cores
        .iter()
        .map(|c| {
            let source = if c.extracted_from_zip {
                "core.json"
            } else {
                "catalog"
            };
            if c.last_release.is_empty() {
                FactValue::not_stated("Unknown", source)
            } else if c.version.is_empty() {
                FactValue::new(FactState::Yes, c.last_release.clone(), source)
            } else {
                FactValue::new(
                    FactState::Yes,
                    format!("{} ({})", c.last_release, c.version),
                    source,
                )
            }
        })
        .collect();

    let activity = cores
        .iter()
        .map(|c| {
            let (state, detail) = match c.releases_last_12m {
                0 => (FactState::No, "0 releases in last 12m".to_string()),
                1 => (FactState::Yes, "1 release in last 12m".to_string()),
                n => (FactState::Yes, format!("{n} releases in last 12m")),
            };
            FactValue::new(state, detail, "catalog")
        })
        .collect();

    let min_firmware = cores
        .iter()
        .map(|c| {
            let source = if c.extracted_from_zip {
                "core.json"
            } else {
                "catalog"
            };
            if c.min_firmware.is_empty() {
                FactValue::not_stated("Not stated", source)
            } else {
                FactValue::new(
                    FactState::Yes,
                    format!("Pocket OS {}", c.min_firmware),
                    source,
                )
            }
        })
        .collect();

    let license = cores
        .iter()
        .map(|c| {
            if c.requires_license {
                let detail = if c.license_filename.is_empty() {
                    "Requires license key".to_string()
                } else {
                    format!("Requires {}", c.license_filename)
                };
                FactValue::new(FactState::Partial, detail, "catalog")
            } else {
                FactValue::new(FactState::Yes, "Free (no key)", "catalog")
            }
        })
        .collect();

    let menu_features = cores
        .iter()
        .map(|c| {
            if !c.extracted_from_zip && c.menu_features.is_empty() {
                FactValue::not_stated("Not inspected", "catalog")
            } else if c.menu_features.is_empty() {
                FactValue::new(FactState::No, "None", "interact.json")
            } else if c.menu_features.len() <= 6 {
                FactValue::new(FactState::Yes, c.menu_features.join(", "), "interact.json")
            } else {
                let shown = c.menu_features[..6].join(", ");
                let extra = c.menu_features.len() - 6;
                FactValue::new(
                    FactState::Yes,
                    format!("{shown} (+{extra} more)"),
                    "interact.json",
                )
            }
        })
        .collect();

    vec![
        make_row("last_release", "Last release", last_release),
        make_row("activity", "Activity (12m)", activity),
        make_row("min_firmware", "Min firmware", min_firmware),
        make_row("license", "License", license),
        make_row(
            "save_states",
            "Save states",
            cores.iter().map(|c| c.save_states.clone()).collect(),
        ),
        make_row(
            "bios",
            "BIOS",
            cores.iter().map(|c| c.bios.clone()).collect(),
        ),
        make_row(
            "rtc",
            "Real-time clock (RTC)",
            cores.iter().map(|c| c.rtc.clone()).collect(),
        ),
        make_row(
            "display_modes",
            "Display modes",
            cores.iter().map(|c| c.display_modes.clone()).collect(),
        ),
        make_row("menu_features", "Core menu options", menu_features),
        make_row(
            "dock",
            "Analogue Dock",
            cores.iter().map(|c| c.dock.clone()).collect(),
        ),
        make_row(
            "link_port",
            "Link port",
            cores.iter().map(|c| c.link_port.clone()).collect(),
        ),
        make_row(
            "open_source",
            "Open source",
            cores.iter().map(|c| c.open_source.clone()).collect(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{CatalogAsset, Repository};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &[u8])]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tau-core-facts-{}-{}",
            std::process::id(),
            crate::test_uniq()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("core.zip");
        let file = fs::File::create(&path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default();
        for (name, bytes) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(bytes).unwrap();
        }
        zw.finish().unwrap();
        path
    }

    fn sample_gba_core(id: &str, version: &str, date: &str, url: &str) -> CatalogCore {
        CatalogCore {
            id: id.into(),
            author: id.split('.').next().unwrap_or_default().into(),
            name: "Game Boy Advance".into(),
            repository: Repository {
                owner: "mincer".into(),
                name: "openfpga-gba".into(),
            },
            version: version.into(),
            release_date: date.into(),
            download_url: url.into(),
            firmware_required: "1.1".into(),
            dock_supported: Some(true),
            link_port: Some(true),
            sleep_supported: Some(true),
            history: vec![
                ReleaseSummary {
                    version: version.into(),
                    release_date: date.into(),
                    download_url: url.into(),
                },
                ReleaseSummary {
                    version: "1.0.0".into(),
                    release_date: "2026-08-15".into(),
                    download_url: url.into(),
                },
                ReleaseSummary {
                    version: "0.9.0".into(),
                    release_date: "2024-01-10".into(),
                    download_url: url.into(),
                },
            ],
            ..CatalogCore::default()
        }
    }

    fn gba_zip_entries(core_id: &str, version: &str) -> Vec<(String, Vec<u8>)> {
        let core_json = format!(
            r#"{{
              "core": {{
                "metadata": {{
                  "shortname": "GBA",
                  "author": "mincer_ray",
                  "version": "{version}",
                  "date_release": "2026-11-01"
                }},
                "framework": {{
                  "version_required": "1.1",
                  "sleep_supported": true,
                  "dock": {{ "supported": true, "analog_output": true }},
                  "hardware": {{ "link_port": true }}
                }}
              }}
            }}"#
        );
        let data_json = r#"{
          "data": {
            "data_slots": [
              { "name": "Cartridge", "id": 1, "required": true, "extensions": ["gba"] },
              { "name": "GBA BIOS", "id": 2, "required": false, "filename": "gba_bios.bin", "extensions": ["bin"] },
              { "name": "Save", "id": 3, "required": false, "nonvolatile": true, "extensions": ["sav"] },
              { "name": "RTC Data", "id": 4, "required": false, "nonvolatile": true, "extensions": ["rtc"] }
            ]
          }
        }"#;
        let interact_json = r#"{
          "interact": {
            "variables": [
              { "name": "--- Performance ---", "id": 1, "type": "divider" },
              { "name": "Fast Forward", "id": 2, "type": "list" },
              { "name": "Turbo", "id": 3, "type": "check" },
              { "name": "Modify Colors", "id": 4, "type": "check" },
              { "name": "_internal_debug", "id": 5, "type": "check" },
              { "name": "Fast Forward", "id": 6, "type": "check" }
            ]
          }
        }"#;
        let video_json = r#"{
          "video": {
            "scaler_modes": [
              { "width": 240, "height": 160, "aspect_w": 3, "aspect_h": 2, "name": "Original" },
              { "width": 240, "height": 160, "aspect_w": 3, "aspect_h": 2, "name": "Original LCD" },
              { "width": 240, "height": 160, "aspect_w": 3, "aspect_h": 2, "name": "SP101" },
              { "width": 240, "height": 160, "aspect_w": 3, "aspect_h": 2, "name": "CRT" },
              { "width": 240, "height": 160, "aspect_w": 4, "aspect_h": 3, "name": "4:3" },
              { "width": 240, "height": 160, "aspect_w": 16, "aspect_h": 9, "name": "Wide" },
              { "width": 240, "height": 160, "aspect_w": 3, "aspect_h": 2, "name": "Integer" },
              { "width": 240, "height": 160, "aspect_w": 3, "aspect_h": 2, "name": "Full" }
            ]
          }
        }"#;
        let license = "GNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n";
        vec![
            (format!("Cores/{core_id}/core.json"), core_json.into_bytes()),
            (
                format!("Cores/{core_id}/data.json"),
                data_json.as_bytes().to_vec(),
            ),
            (
                format!("Cores/{core_id}/interact.json"),
                interact_json.as_bytes().to_vec(),
            ),
            (
                format!("Cores/{core_id}/video.json"),
                video_json.as_bytes().to_vec(),
            ),
            ("LICENSE".into(), license.as_bytes().to_vec()),
        ]
    }

    #[test]
    fn extracts_gba_zip_facts_accurately() {
        let core = sample_gba_core(
            "mincer_ray.GBA",
            "1.1.0",
            "2026-11-01",
            "https://github.com/mincer/openfpga-gba/releases/download/v1.1.0/mincer_ray.GBA.zip",
        );
        let raw = gba_zip_entries(&core.id, "1.1.0");
        let refs: Vec<(&str, &[u8])> = raw
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect();
        let zip_path = make_zip(&refs);

        let facts = extract_from_zip(&zip_path, &core).unwrap();
        assert!(facts.extracted_from_zip);
        assert_eq!(facts.release_tag, "v1.1.0");
        assert_eq!(facts.min_firmware, "1.1");
        assert_eq!(facts.releases_last_12m, 2);

        assert_eq!(facts.save_states.state, FactState::Yes);
        assert_eq!(facts.save_states.source, "core.json");
        assert_eq!(facts.dock.state, FactState::Yes);
        assert!(facts.dock.detail.contains("analog"));
        assert_eq!(facts.link_port.state, FactState::Yes);

        assert_eq!(facts.bios.state, FactState::Partial);
        assert!(facts.bios.detail.contains("Optional"));
        assert!(facts.bios.detail.contains("gba_bios.bin"));
        assert_eq!(facts.bios.source, "data.json");

        assert_eq!(facts.rtc.state, FactState::Yes);
        assert!(facts.rtc.detail.contains("RTC"));

        assert_eq!(facts.display_modes.state, FactState::Yes);
        assert!(facts.display_modes.detail.starts_with("8 modes"));
        assert!(facts.display_modes.detail.contains("Original"));

        assert_eq!(facts.open_source.state, FactState::Yes);
        assert_eq!(facts.open_source.detail, "GPL-3.0");
        assert_eq!(facts.open_source.source, "zip (LICENSE)");

        assert_eq!(
            facts.menu_features,
            vec!["Fast Forward", "Turbo", "Modify Colors"]
        );
        assert_eq!(facts.facts_hash.len(), 64);

        let _ = fs::remove_dir_all(zip_path.parent().unwrap());
    }

    #[test]
    fn facts_hash_stays_stable_when_only_version_and_url_change() {
        let c1 = sample_gba_core(
            "mincer_ray.GBA",
            "1.1.0",
            "2026-11-01",
            "https://github.com/mincer/openfpga-gba/releases/download/v1.1.0/mincer_ray.GBA.zip",
        );
        let c2 = sample_gba_core(
            "mincer_ray.GBA",
            "1.1.1-rebuild",
            "2026-12-04",
            "https://github.com/mincer/openfpga-gba/releases/download/v1.1.1/mincer_ray.GBA.zip",
        );
        let raw1 = gba_zip_entries(&c1.id, "1.1.0");
        let refs1: Vec<(&str, &[u8])> = raw1
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect();
        let zip1 = make_zip(&refs1);

        let raw2 = gba_zip_entries(&c2.id, "1.1.1-rebuild");
        let refs2: Vec<(&str, &[u8])> = raw2
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect();
        let zip2 = make_zip(&refs2);

        let f1 = extract_from_zip(&zip1, &c1).unwrap();
        let f2 = extract_from_zip(&zip2, &c2).unwrap();
        assert_ne!(f1.version, f2.version);
        assert_ne!(f1.download_url, f2.download_url);
        assert_eq!(f1.facts_hash, f2.facts_hash);

        let _ = fs::remove_dir_all(zip1.parent().unwrap());
        let _ = fs::remove_dir_all(zip2.parent().unwrap());
    }

    #[test]
    fn extracts_tag_from_github_release_urls() {
        assert_eq!(
            extract_tag_from_download_url(
                "https://github.com/agg23/openfpga-arduboy/releases/download/0.9.0/agg23.Arduboy.0.9.0.zip"
            ),
            Some("0.9.0".to_string())
        );
        assert_eq!(
            extract_tag_from_download_url(
                "https://github.com/Mazamars312/openfpga-pcengine-cd/releases/download/Mazamars312.PCECD.0.1.6-07/02/2023/x.zip"
            ),
            Some("Mazamars312.PCECD.0.1.6-07/02/2023".to_string())
        );
        assert_eq!(
            extract_tag_from_download_url(
                "https://raw.githubusercontent.com/Coin-OpCollection/Distribution-OpenFPGA/49b4091fb8d71116eb5920a88aae72b910322fa4/Releases/coc.bublbobl.zip"
            ),
            None
        );
        assert_eq!(
            extract_tag_from_download_url("https://example.com/foo/bar/releases/download/v1/x.zip"),
            None
        );
    }

    #[test]
    fn attach_readme_quotes_caps_at_five_and_never_overwrites_zip_facts() {
        let core = sample_gba_core(
            "mincer_ray.GBA",
            "1.1.0",
            "2026-11-01",
            "https://github.com/mincer/openfpga-gba/releases/download/v1.1.0/mincer_ray.GBA.zip",
        );
        let mut facts = fallback_from_catalog(&core);
        facts.save_states = FactValue::new(FactState::Yes, "Supported", "core.json");
        facts.rtc = FactValue::new(FactState::No, "None", "data.json");

        let readme = r#"
# GBA Core
![Badge](https://img.shields.io/badge/build-passing-green)
- Full **save states** and sleep mode support via Analogue Memories.
- Supports **Fast Forward** (2x/4x) and Turbo button mapping.
- Built-in **RTC** (Real-Time Clock) support for Pokemon games.
- Partial two-player **link cable** support for selected titles.
- Includes **rumble** and **solar** sensor emulation for Boktai.
- Known limitation: accuracy branch does not support fast forward yet.
```
fast forward code block should be ignored
```
"#;

        attach_readme_quotes(&mut facts, readme, "v1.1.0");

        assert_eq!(facts.readme_quotes.len(), 5);
        assert!(
            facts
                .readme_quotes
                .iter()
                .all(|q| q.source == "README @ v1.1.0")
        );
        assert!(
            facts
                .readme_quotes
                .iter()
                .all(|q| !q.text.contains("code block"))
        );
        // Zip-verified facts remain completely untouched.
        assert_eq!(facts.save_states.state, FactState::Yes);
        assert_eq!(facts.save_states.source, "core.json");
        assert_eq!(facts.rtc.state, FactState::No);
        assert_eq!(facts.rtc.source, "data.json");
    }

    #[test]
    fn compare_rows_marks_differences_and_shared_rows_accurately() {
        let c1 = sample_gba_core(
            "mincer_ray.GBA",
            "1.1.0",
            "2026-11-01",
            "https://github.com/mincer/openfpga-gba/releases/download/v1.1.0/mincer_ray.GBA.zip",
        );
        let raw1 = gba_zip_entries(&c1.id, "1.1.0");
        let refs1: Vec<(&str, &[u8])> = raw1
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect();
        let zip1 = make_zip(&refs1);
        let f1 = extract_from_zip(&zip1, &c1).unwrap();

        let mut c2 = CatalogCore {
            id: "Spiritualized.GBA".into(),
            author: "Spiritualized".into(),
            name: "Game Boy Advance".into(),
            version: "1.2.0".into(),
            release_date: "2022-09-03".into(),
            download_url: String::new(),
            firmware_required: "1.1".into(),
            dock_supported: Some(true),
            link_port: Some(true),
            sleep_supported: Some(true),
            assets: vec![CatalogAsset {
                platform: "gba".into(),
                filename: "gba_bios.bin".into(),
                extensions: vec!["bin".into()],
                core_specific: false,
            }],
            history: vec![ReleaseSummary {
                version: "1.2.0".into(),
                release_date: "2022-09-03".into(),
                download_url: String::new(),
            }],
            ..CatalogCore::default()
        };
        c2.requires_license = false;
        let f2 = fallback_from_catalog(&c2);

        let rows = compare_rows(&[f1, f2]);
        let row = |id: &str| rows.iter().find(|r| r.id == id).unwrap();

        assert_eq!(rows.len(), 12);
        assert!(row("last_release").differs);
        assert!(row("activity").differs);
        assert!(!row("min_firmware").differs);
        assert!(!row("license").differs);
        assert!(!row("save_states").differs);
        assert!(row("bios").differs); // Optional vs Required
        assert!(row("rtc").differs); // Yes vs NotStated
        assert!(row("display_modes").differs); // 8 modes vs NotStated
        assert!(row("menu_features").differs);
        assert!(!row("link_port").differs);
        assert!(row("open_source").differs); // GPL-3.0 vs NotStated

        let _ = fs::remove_dir_all(zip1.parent().unwrap());
    }
}

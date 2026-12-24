//! Domain types, core-ranking heuristics, and intent parsing for **Bit** (Tau Omega AI assistant).
//!
//! Pure domain logic with zero network or filesystem dependencies so it can be unit-tested
//! deterministically and exported via `ts-rs` to TypeScript.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum BitProviderKind {
    Openai,
    Anthropic,
    Gemini,
    Ollama,
    OpenaiCompatible,
    #[default]
    Offline,
}

impl BitProviderKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Openai => "OpenAI",
            Self::Anthropic => "Claude (Anthropic)",
            Self::Gemini => "Google Gemini",
            Self::Ollama => "Ollama (Local)",
            Self::OpenaiCompatible => "Local OpenAI-Compatible",
            Self::Offline => "Built-in Offline Assistant",
        }
    }

    pub fn requires_api_key(self) -> bool {
        matches!(self, Self::Openai | Self::Anthropic | Self::Gemini)
    }

    pub fn all() -> &'static [BitProviderKind] {
        &[
            Self::Openai,
            Self::Anthropic,
            Self::Gemini,
            Self::Ollama,
            Self::OpenaiCompatible,
            Self::Offline,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitProviderProfile {
    pub provider: BitProviderKind,
    pub label: String,
    pub base_url: String,
    pub model: String,
    pub has_api_key: bool,
    pub requires_api_key: bool,
    pub preset_models: Vec<String>,
}

/// Models earlier versions offered that their service has since retired, or retires by 14 January 2027. A saved choice of one moves to
/// the current default, or Bit would fail on every message.
const RETIRED_MODELS: &[(BitProviderKind, &[&str])] = &[
    (
        BitProviderKind::Openai,
        &["gpt-4o-mini", "gpt-4o", "gpt-4.1-mini", "gpt-4.1"],
    ),
    (
        BitProviderKind::Anthropic,
        &[
            "claude-sonnet-4-20250514",
            "claude-3-7-sonnet-latest",
            "claude-3-5-haiku-latest",
            "claude-opus-4-20250514",
        ],
    ),
    (
        BitProviderKind::Gemini,
        &["gemini-2.5-flash", "gemini-2.5-pro", "gemini-2.0-flash"],
    ),
];

fn is_retired(provider: BitProviderKind, model: &str) -> bool {
    RETIRED_MODELS
        .iter()
        .any(|(kind, names)| *kind == provider && names.contains(&model.trim()))
}

impl BitProviderProfile {
    /// The other computer this profile talks to; `None` for the built-in assistant and anything running on this one.
    pub fn online_host(&self) -> Option<String> {
        if self.provider == BitProviderKind::Offline {
            return None;
        }
        let url = self.base_url.trim();
        let rest = url.split_once("://").map_or(url, |(_, r)| r);
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host_port = authority.rsplit('@').next().unwrap_or("");
        let host = match host_port.strip_prefix('[') {
            Some(v6) => v6.split(']').next().unwrap_or(""),
            None => host_port.split(':').next().unwrap_or(""),
        }
        .to_ascii_lowercase();
        let this_computer = host == "localhost"
            || host == "::1"
            || host
                .parse::<std::net::Ipv4Addr>()
                .is_ok_and(|ip| ip.is_loopback());
        (!host.is_empty() && !this_computer).then_some(host)
    }

    pub fn default_for(provider: BitProviderKind) -> Self {
        match provider {
            BitProviderKind::Openai => Self {
                provider,
                label: provider.display_name().to_string(),
                base_url: "https://api.openai.com/v1".to_string(),
                model: "gpt-6-luna".to_string(),
                has_api_key: false,
                requires_api_key: true,
                preset_models: vec!["gpt-6-luna".into()],
            },
            BitProviderKind::Anthropic => Self {
                provider,
                label: provider.display_name().to_string(),
                base_url: "https://api.anthropic.com/v1".to_string(),
                model: "claude-sonnet-5-6".to_string(),
                has_api_key: false,
                requires_api_key: true,
                preset_models: vec![
                    "claude-sonnet-5-6".into(),
                    "claude-haiku-5-5".into(),
                    "claude-opus-5-6".into(),
                ],
            },
            BitProviderKind::Gemini => Self {
                provider,
                label: provider.display_name().to_string(),
                base_url: "https://generativelanguage.googleapis.com/v1beta".to_string(),
                model: "gemini-3.5-flash-lite".to_string(),
                has_api_key: false,
                requires_api_key: true,
                preset_models: vec!["gemini-3.5-flash-lite".into(), "gemini-3.8-flash".into()],
            },
            BitProviderKind::Ollama => Self {
                provider,
                label: provider.display_name().to_string(),
                base_url: "http://localhost:11434".to_string(),
                model: "llama3.2".to_string(),
                has_api_key: false,
                requires_api_key: false,
                preset_models: vec![
                    "llama3.2".into(),
                    "qwen2.5:7b".into(),
                    "mistral".into(),
                    "gemma3:4b".into(),
                ],
            },
            BitProviderKind::OpenaiCompatible => Self {
                provider,
                label: provider.display_name().to_string(),
                base_url: "http://localhost:1234/v1".to_string(),
                model: "local-model".to_string(),
                has_api_key: false,
                requires_api_key: false,
                preset_models: vec!["local-model".into()],
            },
            BitProviderKind::Offline => Self {
                provider,
                label: provider.display_name().to_string(),
                base_url: String::new(),
                model: "built-in".to_string(),
                has_api_key: false,
                requires_api_key: false,
                preset_models: vec!["built-in".into()],
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitConfig {
    pub active_provider: BitProviderKind,
    pub profiles: Vec<BitProviderProfile>,
    pub max_results: u32,
    /// Online services the user agreed to send Bit's messages to, by host name. Nothing is sent to any other.
    #[cfg_attr(feature = "serde", serde(default))]
    pub agreed_hosts: Vec<String>,
}

impl Default for BitConfig {
    fn default() -> Self {
        Self {
            active_provider: BitProviderKind::Offline,
            profiles: BitProviderKind::all()
                .iter()
                .copied()
                .map(BitProviderProfile::default_for)
                .collect(),
            max_results: 50,
            agreed_hosts: Vec::new(),
        }
    }
}

impl BitConfig {
    pub fn active_profile(&self) -> BitProviderProfile {
        self.profile_for(self.active_provider)
    }

    /// The online service that still needs the user's yes before Bit may send it anything.
    pub fn host_to_agree(&self) -> Option<String> {
        self.active_profile()
            .online_host()
            .filter(|host| !self.agreed_hosts.contains(host))
    }

    pub fn profile_for(&self, provider: BitProviderKind) -> BitProviderProfile {
        self.profiles
            .iter()
            .find(|p| p.provider == provider)
            .cloned()
            .unwrap_or_else(|| BitProviderProfile::default_for(provider))
    }

    /// Ensures every supported provider exists in `profiles` while preserving user overrides.
    pub fn normalize(&mut self) {
        let mut normalized = Vec::with_capacity(BitProviderKind::all().len());
        for &kind in BitProviderKind::all() {
            let defaults = BitProviderProfile::default_for(kind);
            if let Some(existing) = self.profiles.iter().find(|p| p.provider == kind) {
                let mut merged = existing.clone();
                if merged.label.trim().is_empty() {
                    merged.label = defaults.label;
                }
                if merged.base_url.trim().is_empty() && kind != BitProviderKind::Offline {
                    merged.base_url = defaults.base_url;
                }
                if merged.model.trim().is_empty() {
                    merged.model.clone_from(&defaults.model);
                }
                if is_retired(kind, &merged.model) {
                    merged.model = defaults.model;
                }
                merged.preset_models.retain(|m| !is_retired(kind, m));
                for model in defaults.preset_models {
                    if !merged.preset_models.contains(&model) {
                        merged.preset_models.push(model);
                    }
                }
                merged.requires_api_key = kind.requires_api_key();
                normalized.push(merged);
            } else {
                normalized.push(defaults);
            }
        }
        self.profiles = normalized;
        if self.max_results == 0 || self.max_results > 200 {
            self.max_results = 50;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum BitRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitMessage {
    pub role: BitRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitConnectionTestResult {
    pub ok: bool,
    pub provider: BitProviderKind,
    pub model: String,
    pub latency_ms: u32,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum BitActionKind {
    #[default]
    SearchOnly,
    AddToCard,
    CreateCollection,
    RunEnrichers,
    InspectTrash,
    CompareCores,
    Help,
}

#[cfg_attr(not(feature = "serde"), allow(dead_code))]
fn default_one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitMatchedGame {
    pub group_key: String,
    pub title: String,
    pub platform_id: String,
    pub platform_name: String,
    pub region: String,
    pub is_mod: bool,
    pub supported_on_target: bool,
    pub selected_by_default: bool,
    pub core_installed: bool,
    pub missing_core_id: Option<String>,
    #[cfg_attr(feature = "serde", serde(default = "default_one"))]
    pub variant_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitCoreOption {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub requires_license: bool,
    pub license_filename: Option<String>,
    pub firmware_required: bool,
    pub score: i32,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitMissingCore {
    pub platform_id: String,
    pub platform_name: String,
    pub affected_game_count: u32,
    pub recommended: BitCoreOption,
    pub alternatives: Vec<BitCoreOption>,
    pub install_selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitCollectionDraft {
    pub name: String,
    pub description: String,
    pub query: String,
    pub smart: bool,
    pub platform_ids: Vec<String>,
    pub include_mods: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitActionPlan {
    pub kind: BitActionKind,
    pub summary: String,
    pub query: String,
    pub target_card_id: Option<String>,
    pub target_card_label: Option<String>,
    pub target_device: Option<String>,
    pub matched_games: Vec<BitMatchedGame>,
    pub missing_cores: Vec<BitMissingCore>,
    pub unsupported_platforms: Vec<String>,
    pub collection_draft: Option<BitCollectionDraft>,
    pub trash_count: Option<u32>,
    pub enricher_summary: Option<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub compare_core_ids: Vec<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub compare_platform_name: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BitChatResponse {
    pub reply: String,
    pub used_provider: BitProviderKind,
    pub used_model: String,
    pub fell_back_offline: bool,
    pub fallback_reason: Option<String>,
    pub plan: Option<BitActionPlan>,
}

/// Lightweight input extracted from a catalog core for pure ranking tests & selection.
#[derive(Debug, Clone)]
pub struct CoreRankingInput<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub author: &'a str,
    pub version: &'a str,
    pub requires_license: bool,
    pub license_filename: Option<&'a str>,
    /// True when the core requires an external BIOS/firmware file (a fixed-filename data slot),
    /// NOT Pocket OS `framework.version_required`.
    pub bios_required: bool,
    pub dock_supported: bool,
    pub sleep_supported: bool,
    pub replaces: Option<&'a str>,
    /// Release date string (typically `YYYY-MM-DD`) used to reward actively maintained cores.
    pub release_date: Option<&'a str>,
    /// Count of extra hardware/core features (e.g., link port, save states, RTC, cheats).
    pub extra_features_count: u32,
}

fn release_year(date: Option<&str>) -> Option<u32> {
    let trimmed = date?.trim();
    let year = trimmed.get(0..4)?;
    if year.bytes().all(|b| b.is_ascii_digit()) {
        year.parse::<u32>().ok()
    } else {
        None
    }
}

/// Ranks available catalog cores for a platform and returns `(recommended, alternatives)`.
///
/// Scoring prefers:
/// 1. Free / open cores over cores requiring an external license file.
/// 2. Actively maintained recent releases over dormant older cores.
/// 3. Trusted community/official maintainers (modest bonus, never outweighing active maintenance).
/// 4. Fewer manual dependencies (no extra BIOS required), handheld ergonomics (sleep & dock), and extra features.
pub fn rank_cores_for_platform(
    cores: &[CoreRankingInput<'_>],
) -> Option<(BitCoreOption, Vec<BitCoreOption>)> {
    if cores.is_empty() {
        return None;
    }

    let mut scored: Vec<BitCoreOption> = cores
        .iter()
        .map(|core| {
            let mut score: i32 = 100;
            let mut reasons: Vec<&str> = Vec::new();

            if !core.requires_license {
                score += 40;
                reasons.push("no license key required");
            } else {
                score -= 40;
                reasons.push("requires external license");
            }

            match release_year(core.release_date) {
                Some(year) if year >= 2024 => {
                    score += 25;
                    reasons.push("actively maintained");
                }
                Some(2023) => {
                    score += 10;
                    reasons.push("updated in 2023");
                }
                _ => {}
            }

            let author_lc = core.author.to_ascii_lowercase();
            let id_lc = core.id.to_ascii_lowercase();
            if author_lc.contains("agg23")
                || author_lc.contains("budude2")
                || author_lc.contains("jotego")
                || author_lc.contains("gamebub")
                || author_lc.contains("game bub")
                || author_lc.contains("mincer_ray")
                || author_lc.contains("pram0d")
                || author_lc.contains("mazamars")
                || author_lc.contains("spiritualized")
                || author_lc.contains("eric")
                || id_lc.contains("gamebub")
                || id_lc.contains("official")
            {
                score += 15;
                reasons.push("trusted maintainer");
            }

            if !core.bios_required {
                score += 10;
                reasons.push("ready without extra BIOS");
            } else {
                score -= 5;
            }

            if core.sleep_supported {
                score += 8;
                reasons.push("sleep supported");
            }
            if core.dock_supported {
                score += 4;
            }
            if core.replaces.is_some() {
                score += 5;
            }
            score += (core.extra_features_count.min(8) as i32) * 2;

            let reason = if reasons.is_empty() {
                "Matches platform".to_string()
            } else {
                let mut joined = reasons.join(", ");
                if let Some(first) = joined.get_mut(0..1) {
                    first.make_ascii_uppercase();
                }
                joined
            };

            BitCoreOption {
                id: core.id.to_string(),
                name: core.name.to_string(),
                author: core.author.to_string(),
                version: core.version.to_string(),
                requires_license: core.requires_license,
                license_filename: core.license_filename.map(ToString::to_string),
                firmware_required: core.bios_required,
                score,
                reason,
            }
        })
        .collect();

    scored.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.id.cmp(&b.id))
    });

    let recommended = scored.remove(0);
    Some((recommended, scored))
}

/// Structured intent produced either by the configured LLM or the offline fallback parser.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BitParsedIntent {
    #[cfg_attr(feature = "serde", serde(default))]
    pub kind: BitActionKind,
    #[cfg_attr(feature = "serde", serde(default))]
    pub query: String,
    #[cfg_attr(feature = "serde", serde(default))]
    pub platform_ids: Vec<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub include_mods: Option<bool>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub target_hint: Option<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub collection_name: Option<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub smart_collection: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub reply: String,
}

/// Returns a concise system prompt guiding external LLMs to emit JSON matching `BitParsedIntent`.
pub fn bit_system_prompt(library_summary: &str, targets_summary: &str) -> String {
    format!(
        "You are Bit, the integrated library & handheld assistant inside Tau Omega.\n\
         Respond ONLY with a single JSON object (no markdown commentary outside JSON) matching this schema:\n\
         {{\n\
           \"kind\": \"search_only\" | \"add_to_card\" | \"create_collection\" | \"run_enrichers\" | \"inspect_trash\" | \"compare_cores\" | \"help\",\n\
           \"query\": string,\n\
           \"platform_ids\": string[],\n\
           \"include_mods\": boolean | null,\n\
           \"target_hint\": \"pocket\" | \"gamebub\" | \"dspico\" | null,\n\
           \"collection_name\": string | null,\n\
           \"smart_collection\": boolean,\n\
           \"reply\": string\n\
         }}\n\
         Rules:\n\
         - Never claim an action already executed; write `reply` proposing the plan for user confirmation.\n\
         - For requests like \"search all Zelda games and add to my Analogue Pocket\", set `kind`=\"add_to_card\", `query`=\"Zelda\", `target_hint`=\"pocket\".\n\
         - For questions asking which core is best or comparing cores for a system (e.g. \"what's the best GBA core?\", \"compare SNES cores\"), set `kind`=\"compare_cores\", `platform_ids`=[\"gba\"], `query`=\"gba\".\n\
         - Keep `query` crisp (franchise/title keywords), use `platform_ids` only if the user narrowed to specific systems (e.g. gba, gb, gbc, snes, nes, genesis, nds).\n\
         - Workspace context: {library_summary}\n\
         - Registered cards/targets: {targets_summary}"
    )
}

/// Extracts a `BitParsedIntent` from an LLM response (raw JSON, fenced ```json``` block, or embedded object).
#[cfg(feature = "serde")]
pub fn extract_json_intent(raw: &str) -> Option<BitParsedIntent> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(parsed) = serde_json::from_str::<BitParsedIntent>(trimmed) {
        return Some(parsed);
    }

    // Try fenced code block
    if let Some(start_fence) = trimmed.find("```") {
        let after_fence = &trimmed[start_fence + 3..];
        let body_start = after_fence.find('\n').map(|idx| idx + 1).unwrap_or(0);
        if let Some(end_fence) = after_fence[body_start..].find("```") {
            let candidate = after_fence[body_start..body_start + end_fence].trim();
            if let Ok(parsed) = serde_json::from_str::<BitParsedIntent>(candidate) {
                return Some(parsed);
            }
        }
    }

    // Try outermost `{ ... }`
    let first_brace = trimmed.find('{')?;
    let last_brace = trimmed.rfind('}')?;
    if last_brace > first_brace {
        let candidate = &trimmed[first_brace..=last_brace];
        if let Ok(parsed) = serde_json::from_str::<BitParsedIntent>(candidate) {
            return Some(parsed);
        }
    }

    None
}

/// Deterministic offline natural-language intent parser used both when `Offline` mode is selected
/// and as graceful fallback if a configured cloud/local provider is unreachable.
pub fn parse_offline_intent(user_text: &str) -> BitParsedIntent {
    let normalized = user_text.trim().replace(['\u{2019}', '\u{2018}'], "'");
    let trimmed = normalized.as_str();
    let lower = trimmed.to_ascii_lowercase();

    let target_hint = detect_target_hint(&lower);
    let platform_ids = detect_platform_hints(&lower);
    let include_mods = if lower.contains("no mod")
        || lower.contains("without mod")
        || lower.contains("only original")
        || lower.contains("originals only")
        || lower.contains("original only")
        || lower.contains("exclude mod")
    {
        Some(false)
    } else if lower.contains("only mod")
        || lower.contains("rom hack")
        || lower.contains("romhack")
        || lower.contains("hacks only")
    {
        Some(true)
    } else {
        None
    };

    if is_help_request(&lower) {
        return BitParsedIntent {
            kind: BitActionKind::Help,
            query: String::new(),
            platform_ids: Vec::new(),
            include_mods: None,
            target_hint: None,
            collection_name: None,
            smart_collection: false,
            reply: "I can search your library (e.g. \"search all Zelda games and add to my Analogue Pocket\"), compare cores (e.g. \"what's the best GBA core?\"), check missing cores on your handheld cards, make collections, fill in missing covers and details, or show what is in the Trash.".to_string(),
        };
    }

    if lower.contains("trash")
        || lower.contains("quarantine")
        || lower.contains("deleted")
        || lower.contains("recover")
    {
        return BitParsedIntent {
            kind: BitActionKind::InspectTrash,
            query: String::new(),
            platform_ids,
            include_mods,
            target_hint,
            collection_name: None,
            smart_collection: false,
            reply: "Here is the Trash. You can restore files or delete them for good.".to_string(),
        };
    }

    if lower.contains("enrich")
        || lower.contains("missing cover")
        || lower.contains("metadata")
        || lower.contains("boxart")
        || lower.contains("artwork")
    {
        return BitParsedIntent {
            kind: BitActionKind::RunEnrichers,
            query: String::new(),
            platform_ids,
            include_mods,
            target_hint,
            collection_name: None,
            smart_collection: false,
            reply: "I can look for the missing covers and details in your library.".to_string(),
        };
    }

    if lower.contains("collection") || lower.contains("smart rule") || lower.contains("playlist") {
        let query = extract_search_query(trimmed);
        let smart = !lower.contains("manual collection");
        let name = if query.is_empty() {
            "Custom Collection".to_string()
        } else {
            format!("{} Collection", title_case_phrase(&query))
        };
        return BitParsedIntent {
            kind: BitActionKind::CreateCollection,
            query,
            platform_ids,
            include_mods,
            target_hint,
            collection_name: Some(name),
            smart_collection: smart,
            reply: "Here is a draft collection ready for you to confirm.".to_string(),
        };
    }

    let explicit_card_game_add = lower.contains("add to")
        || lower.contains("put on")
        || lower.contains("copy to")
        || lower.contains("send to")
        || lower.contains("sync to")
        || lower.contains("add them")
        || lower.contains("add these")
        || lower.contains("my card")
        || lower.contains("sd card");

    let mentions_core = contains_word(&lower, "core") || contains_word(&lower, "cores");
    let asks_core_comparison = !explicit_card_game_add
        && ((mentions_core
            && (contains_word(&lower, "best")
                || lower.contains("compare")
                || lower.contains("comparison")
                || lower.contains("difference")
                || contains_word(&lower, "diff")
                || contains_word(&lower, "which")
                || lower.contains("recommend")
                || contains_word(&lower, "versus")
                || contains_word(&lower, "vs")
                || contains_word(&lower, "better")
                || contains_word(&lower, "choose")
                || contains_word(&lower, "pick")
                || contains_word(&lower, "options")
                || contains_word(&lower, "alternatives")
                || lower.contains("should i use")
                || lower.contains("should i install")
                || lower.contains("what's")
                || contains_word(&lower, "whats")
                || lower.contains("tell me about")
                || contains_word(&lower, "good")))
            || ((lower.contains("compare")
                || contains_word(&lower, "vs")
                || contains_word(&lower, "versus"))
                && !platform_ids.is_empty()));

    if asks_core_comparison {
        let query = extract_search_query(trimmed);
        return BitParsedIntent {
            kind: BitActionKind::CompareCores,
            query,
            platform_ids,
            include_mods,
            target_hint,
            collection_name: None,
            smart_collection: false,
            reply: "Let's compare the available cores for that system.".to_string(),
        };
    }

    let wants_card_add = target_hint.is_some()
        || lower.contains("add to")
        || lower.contains("put on")
        || lower.contains("copy to")
        || lower.contains("send to")
        || lower.contains("install on")
        || lower.contains("sync to")
        || lower.contains("my card")
        || lower.contains("sd card");

    let query = extract_search_query(trimmed);
    let kind = if wants_card_add {
        BitActionKind::AddToCard
    } else {
        BitActionKind::SearchOnly
    };

    let reply = if query.is_empty() && kind == BitActionKind::SearchOnly {
        "Tell me a franchise, title, or handheld (like \"search all Zelda games and add to my Analogue Pocket\") and I'll look it up.".to_string()
    } else if kind == BitActionKind::AddToCard {
        format!(
            "Here is the plan for matching \"{}\" games and preparing your handheld.",
            if query.is_empty() { "library" } else { &query }
        )
    } else {
        format!("Here is what I found in your library for \"{}\".", query)
    };

    BitParsedIntent {
        kind,
        query,
        platform_ids,
        include_mods,
        target_hint,
        collection_name: None,
        smart_collection: false,
        reply,
    }
}

/// Expands common retro franchise keywords so searches like "Zelda" match *Link's Awakening*,
/// *A Link to the Past*, *Ocarina of Time*, *The Minish Cap*, *Oracle of Seasons*, etc.
pub fn expand_search_terms(query: &str) -> Vec<String> {
    let trimmed = query.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut terms = vec![trimmed.clone()];
    let extras: &[&str] = if trimmed.contains("zelda") || trimmed == "loz" {
        &[
            "zelda",
            "link's awakening",
            "links awakening",
            "link to the past",
            "ocarina of time",
            "majora's mask",
            "minish cap",
            "oracle of",
            "phantom hourglass",
            "spirit tracks",
            "four swords",
            "adventure of link",
            "triforce",
        ]
    } else if trimmed.contains("metroidvania") {
        &[
            "metroid",
            "samus",
            "castlevania",
            "aria of sorrow",
            "harmony of dissonance",
            "circle of the moon",
            "dawn of sorrow",
            "portrait of ruin",
            "order of ecclesia",
            "symphony of the night",
            "shantae",
            "cave story",
            "blaster master",
        ]
    } else if trimmed.contains("metroid") {
        &["metroid", "samus"]
    } else if trimmed == "rpg" || trimmed == "jrpg" || trimmed.contains("role playing") {
        &[
            "final fantasy",
            "chrono",
            "dragon quest",
            "breath of fire",
            "earthbound",
            "mother",
            "golden sun",
            "mana",
            "lufia",
            "phantasy star",
            "fire emblem",
            "pokemon",
        ]
    } else if trimmed.contains("shmup") || trimmed.contains("shoot em up") {
        &[
            "gradius",
            "r-type",
            "darius",
            "thunder force",
            "axelay",
            "musha",
            "ikaruga",
        ]
    } else if trimmed.contains("pokemon") || trimmed.contains("pokémon") {
        &[
            "pokemon",
            "pokémon",
            "pikachu",
            "firered",
            "leafgreen",
            "emerald",
            "ruby",
            "sapphire",
            "heartgold",
            "soulsilver",
            "platinum",
            "black",
            "white",
        ]
    } else if trimmed == "mario" || trimmed.contains("super mario") {
        &[
            "mario",
            "yoshi's island",
            "yoshis island",
            "luigi",
            "wario land",
        ]
    } else if trimmed.contains("castlevania") {
        &[
            "castlevania",
            "aria of sorrow",
            "harmony of dissonance",
            "circle of the moon",
            "dawn of sorrow",
            "portrait of ruin",
            "order of ecclesia",
            "symphony of the night",
        ]
    } else if trimmed.contains("mega man") || trimmed.contains("megaman") {
        &["mega man", "megaman", "rockman"]
    } else if trimmed.contains("chrono") {
        &["chrono trigger", "chrono cross"]
    } else {
        &[]
    };

    for &term in extras {
        if !terms.iter().any(|t| t == term) {
            terms.push(term.to_string());
        }
    }
    terms
}

fn is_help_request(lower: &str) -> bool {
    lower == "help"
        || lower == "?"
        || lower.contains("what can you do")
        || lower.contains("how do i use bit")
        || lower.contains("capabilities")
}

fn detect_target_hint(lower: &str) -> Option<String> {
    if lower.contains("analogue pocket") || lower.contains("pocket") {
        Some("pocket".to_string())
    } else if lower.contains("gamebub") || lower.contains("game bub") {
        Some("gamebub".to_string())
    } else if lower.contains("dspico") || lower.contains("ds pico") {
        Some("dspico".to_string())
    } else {
        None
    }
}

fn detect_platform_hints(lower: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let checks: &[(&str, &str)] = &[
        ("game boy advance", "gba"),
        ("gba", "gba"),
        ("game boy color", "gbc"),
        ("gbc", "gbc"),
        ("game boy", "gb"),
        ("super nintendo", "snes"),
        ("snes", "snes"),
        ("nintendo ds", "nds"),
        ("nds", "nds"),
        ("genesis", "genesis"),
        ("mega drive", "genesis"),
        ("master system", "sms"),
        ("sms", "sms"),
        ("game gear", "gg"),
        ("pc engine", "pce"),
        ("turbografx", "pce"),
        ("neo geo pocket", "ngp"),
        ("ngp", "ngp"),
        ("neo geo", "neogeo"),
        ("neogeo", "neogeo"),
        ("zx spectrum", "spectrum"),
        ("spectrum", "spectrum"),
        ("atari 2600", "a2600"),
        ("atari 7800", "a7800"),
        ("commodore 64", "c64"),
        ("c64", "c64"),
        ("amiga", "amiga"),
        ("playstation", "psx"),
        ("psx", "psx"),
        ("ps1", "psx"),
        ("lynx", "lynx"),
        ("wonderswan", "wonderswan"),
        ("arcade", "arcade"),
        ("nes", "nes"),
    ];
    for &(needle, platform_id) in checks {
        if contains_word(lower, needle) && !ids.iter().any(|p| p == platform_id) {
            // Avoid matching "nes" inside "snes" or "genesis"
            if needle == "nes" && (lower.contains("snes") || lower.contains("genesis")) {
                continue;
            }
            // Avoid matching "game boy" if already matched gba or gbc exclusively
            if needle == "game boy"
                && (lower.contains("game boy advance") || lower.contains("game boy color"))
            {
                continue;
            }
            // Avoid matching "neo geo" when user specifically said "neo geo pocket"
            if needle == "neo geo" && lower.contains("neo geo pocket") {
                continue;
            }
            ids.push(platform_id.to_string());
        }
    }
    ids
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    if let Some(idx) = haystack.find(needle) {
        let before_ok = idx == 0
            || !haystack[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        let after_idx = idx + needle.len();
        let after_ok = after_idx == haystack.len()
            || !haystack[after_idx..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn extract_search_query(raw: &str) -> String {
    let normalized_input = raw.replace(['\u{2019}', '\u{2018}'], "'");
    let normalized_chars: String = normalized_input
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '\'' || c == '-' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let mut cleaned = format!(" {} ", normalized_chars);

    // Strip target/action/conversational phrases first so filler never pollutes title queries
    for phrase in &[
        "and add them to my",
        "and add it to my",
        "and add to my",
        "add these to my",
        "add them to my",
        "add it to my",
        "add to my",
        "put them on my",
        "put on my",
        "copy to my",
        "send to my",
        "sync to my",
        "install on my",
        "analogue pocket",
        "game bub",
        "gamebub",
        "ds pico",
        "dspico",
        "smart collection",
        "collection",
        "sd card",
        "handheld",
        "should i install",
        "should i use",
        "tell me about",
        "do i have",
        "do we have",
        "are there",
        "tell me",
        "what's",
        "which's",
        "who's",
        "that's",
        "there's",
        "it's",
        "whats",
        "search for all",
        "search all",
        "find all",
        "show all",
        "list all",
        "get all",
        "look up",
        "can you",
        "could you",
        "please",
        "create",
        "build",
        "make",
        "open",
        "inspect",
        "compare",
        "comparison",
        "recommend",
        "differences",
        "difference",
        "check",
        "filter",
        "search",
        "find",
        "show me",
        "show",
        "list",
        "new",
        "what",
        "which",
        "where",
        "any",
        "does",
        "have",
        "has",
        "there",
        "these",
        "those",
        "them",
        "originals",
        "original",
        "pocket",
        "cores",
        "core",
        "best",
        "better",
        "versus",
        "vs",
        "games",
        "game",
        "roms",
        "rom",
        "hacks",
        "mods",
        "mod",
        "only",
        "without",
        "about",
        "with",
        "all",
        "my",
        "the",
        "for",
        "into",
        "from",
        "onto",
        "are",
        "is",
        "do",
        "it",
        "to",
        "on",
        "in",
        "and",
        "add",
        "me",
        "i",
        "a",
    ] {
        cleaned = strip_whole_phrase(&cleaned, phrase);
    }

    cleaned
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_whole_phrase(haystack: &str, phrase: &str) -> String {
    let target = format!(" {} ", phrase);
    let mut out = haystack.to_string();
    while let Some(idx) = out.find(&target) {
        out.replace_range(idx..idx + target.len(), " ");
    }
    out
}

/// Strips GoodTools/No-Intro parenthetical region/revision tags `(U)`, `(USA)`, `(J)`
/// and bracketed dump flags `[!]`, `[f1]`, `[h1C]`, `[b1]` to produce a clean human title.
pub fn clean_display_title(raw_title: &str) -> String {
    let mut out = String::with_capacity(raw_title.len());
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    for ch in raw_title.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' => {
                if paren_depth > 0 {
                    paren_depth -= 1;
                    out.push(' ');
                }
            }
            '[' => bracket_depth += 1,
            ']' => {
                if bracket_depth > 0 {
                    bracket_depth -= 1;
                    out.push(' ');
                }
            }
            _ if paren_depth == 0 && bracket_depth == 0 => out.push(ch),
            _ => {}
        }
    }

    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        raw_title.trim().to_string()
    } else {
        collapsed
    }
}

/// Canonical lowercase stem used to group multiple dumps (`[!]`, `[f1]`, `[h1C]`, `[b1]`,
/// regional variants) of the exact same title on a given platform.
pub fn canonical_game_stem(raw_title: &str) -> String {
    let cleaned = clean_display_title(raw_title)
        .to_ascii_lowercase()
        .replace(", the", "")
        .replace(" - ", " ");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Scores ROM dump quality so verified `[!]` / USA / World clean dumps beat `[b]`, `[f]`, `[h]`, `[o]`.
pub fn dump_quality_rank(title_or_path: &str) -> i32 {
    let lc = title_or_path.to_ascii_lowercase();
    let mut score: i32 = 50;

    if lc.contains("[!]") {
        score += 40;
    }
    if lc.contains("(usa)") || lc.contains("(u)") || lc.contains("(world)") {
        score += 20;
    } else if lc.contains("(europe)") || lc.contains("(e)") {
        score += 12;
    } else if lc.contains("(japan)") || lc.contains("(j)") {
        score += 4;
    }

    if lc.contains("[t+") || lc.contains("translation") {
        score += 8;
    }
    if lc.contains("[f") {
        score -= 22;
    }
    if lc.contains("[h") {
        score -= 25;
    }
    if lc.contains("[o") {
        score -= 30;
    }
    if lc.contains("[a") {
        score -= 10;
    }
    if lc.contains("[b") || lc.contains("bad dump") {
        score -= 45;
    }
    score
}

fn title_case_phrase(input: &str) -> String {
    input
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_computer_needs_a_yes() {
        let host = |provider, url: &str| {
            let mut p = BitProviderProfile::default_for(provider);
            p.base_url = url.into();
            p.online_host()
        };
        let compatible = BitProviderKind::OpenaiCompatible;
        assert_eq!(host(compatible, "http://localhost:1234/v1"), None);
        assert_eq!(host(compatible, "http://127.0.0.1:8080"), None);
        assert_eq!(host(compatible, "http://[::1]:8080/v1"), None);
        assert_eq!(
            host(compatible, "http://192.168.1.5:1234/v1").as_deref(),
            Some("192.168.1.5")
        );
        assert_eq!(
            host(compatible, "https://localhost@Evil.example/v1").as_deref(),
            Some("evil.example")
        );
        assert_eq!(
            host(BitProviderKind::Offline, "https://api.openai.com"),
            None
        );

        let mut cfg = BitConfig::default();
        assert_eq!(cfg.host_to_agree(), None, "built in, so nothing to ask");
        cfg.active_provider = BitProviderKind::Anthropic;
        assert_eq!(cfg.host_to_agree().as_deref(), Some("api.anthropic.com"));
        cfg.agreed_hosts.push("api.openai.com".into());
        assert!(
            cfg.host_to_agree().is_some(),
            "a yes to one service is not a yes to another"
        );
        cfg.agreed_hosts.push("api.anthropic.com".into());
        assert_eq!(cfg.host_to_agree(), None);
    }

    #[test]
    fn a_saved_retired_model_moves_to_the_current_one_and_a_custom_one_stays() {
        let mut cfg = BitConfig::default();
        for p in &mut cfg.profiles {
            match p.provider {
                BitProviderKind::Anthropic => {
                    p.model = "claude-sonnet-4-20250514".into();
                    p.preset_models = vec!["claude-sonnet-4-20250514".into(), "my-own".into()];
                }
                BitProviderKind::Openai => p.model = "my-own".into(),
                _ => {}
            }
        }
        cfg.normalize();
        let claude = cfg.profile_for(BitProviderKind::Anthropic);
        assert_eq!(claude.model, "claude-sonnet-5-6");
        assert_eq!(claude.preset_models[0], "my-own");
        assert!(
            !claude
                .preset_models
                .contains(&"claude-sonnet-4-20250514".to_string())
        );
        assert_eq!(cfg.profile_for(BitProviderKind::Openai).model, "my-own");
        for kind in BitProviderKind::all() {
            assert!(!is_retired(
                *kind,
                &BitProviderProfile::default_for(*kind).model
            ));
        }
    }

    #[test]
    fn offline_intent_parses_zelda_to_analogue_pocket() {
        let intent = parse_offline_intent("search all Zelda games and add to my Analogue Pocket");
        assert_eq!(intent.kind, BitActionKind::AddToCard);
        assert_eq!(intent.query, "zelda");
        assert_eq!(intent.target_hint.as_deref(), Some("pocket"));
    }

    #[test]
    fn offline_intent_parses_collection_and_enricher_and_trash() {
        let col = parse_offline_intent("create a smart collection for Metroid");
        assert_eq!(col.kind, BitActionKind::CreateCollection);
        assert!(col.smart_collection);
        assert_eq!(col.query, "metroid");
        assert_eq!(col.collection_name.as_deref(), Some("Metroid Collection"));

        assert_eq!(
            parse_offline_intent("Fill in missing covers and details").kind,
            BitActionKind::RunEnrichers
        );
        assert_eq!(
            parse_offline_intent("Show what is in the Trash").kind,
            BitActionKind::InspectTrash
        );
        let enrich = parse_offline_intent("run auto enrichers for missing artwork");
        assert_eq!(enrich.kind, BitActionKind::RunEnrichers);

        let trash = parse_offline_intent("open safe trash quarantine");
        assert_eq!(trash.kind, BitActionKind::InspectTrash);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn json_intent_extractor_handles_raw_and_fenced_blocks() {
        let fenced = "Sure!\n```json\n{\"kind\":\"add_to_card\",\"query\":\"Zelda\",\"target_hint\":\"pocket\",\"reply\":\"Found Zelda.\"}\n```";
        let parsed = extract_json_intent(fenced).expect("should parse fenced JSON");
        assert_eq!(parsed.kind, BitActionKind::AddToCard);
        assert_eq!(parsed.query, "Zelda");
        assert_eq!(parsed.target_hint.as_deref(), Some("pocket"));
    }

    #[test]
    fn core_ranking_prefers_free_and_actively_maintained_cores() {
        let cores = vec![
            CoreRankingInput {
                id: "someone.gba_paid",
                name: "Licensed GBA",
                author: "someone",
                version: "2.0.0",
                requires_license: true,
                license_filename: Some("key.bin"),
                bios_required: false,
                dock_supported: true,
                sleep_supported: true,
                replaces: None,
                release_date: Some("2026-04-01"),
                extra_features_count: 5,
            },
            CoreRankingInput {
                id: "Spiritualized.GBA",
                name: "GBA",
                author: "Spiritualized",
                version: "1.2.0",
                requires_license: false,
                license_filename: None,
                bios_required: true,
                dock_supported: true,
                sleep_supported: true,
                replaces: None,
                release_date: Some("2022-08-29"),
                extra_features_count: 0,
            },
            CoreRankingInput {
                id: "mincer_ray.GBA",
                name: "GBA (mincer_ray)",
                author: "mincer_ray",
                version: "1.5.0",
                requires_license: false,
                license_filename: None,
                bios_required: true,
                dock_supported: true,
                sleep_supported: true,
                replaces: None,
                release_date: Some("2026-02-15"),
                extra_features_count: 3,
            },
        ];

        let (best, alts) = rank_cores_for_platform(&cores).expect("non-empty ranking");
        assert_eq!(best.id, "mincer_ray.GBA");
        assert_eq!(alts.len(), 2);
        assert_eq!(alts[0].id, "Spiritualized.GBA");
        assert_eq!(alts[1].id, "someone.gba_paid");
        assert!(best.score > alts[0].score);
        assert!(alts[0].score > alts[1].score);
    }

    #[test]
    fn core_ranking_active_2026_core_beats_dormant_2022_spiritualized_even_without_known_author() {
        let cores = vec![
            CoreRankingInput {
                id: "Spiritualized.GBA",
                name: "GBA",
                author: "Spiritualized",
                version: "1.2.0",
                requires_license: false,
                license_filename: None,
                bios_required: true,
                dock_supported: true,
                sleep_supported: true,
                replaces: None,
                release_date: Some("2022-08-29"),
                extra_features_count: 0,
            },
            CoreRankingInput {
                id: "BitBird.GBA",
                name: "GBA (BitBird)",
                author: "BitBird",
                version: "0.9.0",
                requires_license: false,
                license_filename: None,
                bios_required: true,
                dock_supported: true,
                sleep_supported: true,
                replaces: None,
                release_date: Some("2026-01-10"),
                extra_features_count: 0,
            },
        ];

        let (best, alts) = rank_cores_for_platform(&cores).expect("non-empty ranking");
        assert_eq!(best.id, "BitBird.GBA");
        assert_eq!(alts[0].id, "Spiritualized.GBA");
        assert!(best.score > alts[0].score);
    }

    #[test]
    fn core_ranking_applies_bios_free_bonus_when_no_bios_asset_is_required() {
        let cores = vec![
            CoreRankingInput {
                id: "dev.core_with_bios",
                name: "Core With BIOS",
                author: "dev",
                version: "1.0.0",
                requires_license: false,
                license_filename: None,
                bios_required: true,
                dock_supported: true,
                sleep_supported: true,
                replaces: None,
                release_date: Some("2025-05-01"),
                extra_features_count: 0,
            },
            CoreRankingInput {
                id: "dev.core_bios_free",
                name: "Core BIOS Free",
                author: "dev",
                version: "1.0.0",
                requires_license: false,
                license_filename: None,
                bios_required: false,
                dock_supported: true,
                sleep_supported: true,
                replaces: None,
                release_date: Some("2025-05-01"),
                extra_features_count: 0,
            },
        ];

        let (best, alts) = rank_cores_for_platform(&cores).expect("non-empty ranking");
        assert_eq!(best.id, "dev.core_bios_free");
        assert!(!best.firmware_required);
        assert!(best.reason.contains("ready without extra BIOS"));
        assert_eq!(alts[0].id, "dev.core_with_bios");
        assert!(alts[0].firmware_required);
        assert_eq!(best.score - alts[0].score, 15);
    }

    #[test]
    fn franchise_expansion_includes_links_awakening_for_zelda() {
        let terms = expand_search_terms("Zelda");
        assert!(terms.iter().any(|t| t == "zelda"));
        assert!(terms.iter().any(|t| t.contains("awakening")));
        assert!(terms.iter().any(|t| t.contains("minish cap")));
    }

    #[test]
    fn offline_intent_parses_conversational_metroidvania_question() {
        let intent = parse_offline_intent("what metroidvania games do i have?");
        assert_eq!(intent.kind, BitActionKind::SearchOnly);
        assert_eq!(intent.query, "metroidvania");

        let terms = expand_search_terms(&intent.query);
        assert!(terms.iter().any(|t| t == "metroid"));
        assert!(terms.iter().any(|t| t == "castlevania"));
    }

    #[test]
    fn offline_intent_routes_core_comparison_and_normalizes_curly_apostrophe() {
        let gba =
            parse_offline_intent("what\u{2019}s the best GBA core to play all my cool GBA games");
        assert_eq!(gba.kind, BitActionKind::CompareCores);
        assert_eq!(gba.platform_ids, vec!["gba"]);

        let snes = parse_offline_intent("compare SNES cores");
        assert_eq!(snes.kind, BitActionKind::CompareCores);
        assert_eq!(snes.platform_ids, vec!["snes"]);

        let zelda = parse_offline_intent("what\u{2019}s my best Zelda game");
        assert_eq!(zelda.kind, BitActionKind::SearchOnly);
        assert!(!zelda.query.contains("'s"));
        assert_eq!(zelda.query, "zelda");
    }

    #[test]
    fn canonical_stem_groups_duplicate_dumps_and_ranks_verified_highest() {
        let a = "Akumajou Dracula (J) [!]";
        let b = "Akumajou Dracula (J) [f1]";
        let c = "Akumajou Dracula (J) [h1C]";
        let d = "Akumajou Dracula XX (J)";

        assert_eq!(canonical_game_stem(a), "akumajou dracula");
        assert_eq!(canonical_game_stem(b), "akumajou dracula");
        assert_eq!(canonical_game_stem(c), "akumajou dracula");
        assert_eq!(canonical_game_stem(d), "akumajou dracula xx");
        assert_eq!(clean_display_title(a), "Akumajou Dracula");

        assert!(dump_quality_rank(a) > dump_quality_rank(b));
        assert!(dump_quality_rank(a) > dump_quality_rank(c));
        assert!(
            dump_quality_rank("Super Metroid (U) [!]")
                > dump_quality_rank("Super Metroid (J) [b1]")
        );
    }

    #[test]
    fn default_config_normalizes_all_providers() {
        let mut cfg = BitConfig {
            active_provider: BitProviderKind::Ollama,
            profiles: vec![BitProviderProfile {
                provider: BitProviderKind::Ollama,
                label: String::new(),
                base_url: "http://127.0.0.1:11434".into(),
                model: "qwen2.5:14b".into(),
                has_api_key: false,
                requires_api_key: false,
                preset_models: vec![],
            }],
            max_results: 0,
            agreed_hosts: vec![],
        };
        cfg.normalize();
        assert_eq!(cfg.profiles.len(), BitProviderKind::all().len());
        assert_eq!(cfg.max_results, 50);
        assert_eq!(
            cfg.profile_for(BitProviderKind::Ollama).model,
            "qwen2.5:14b"
        );
    }
}

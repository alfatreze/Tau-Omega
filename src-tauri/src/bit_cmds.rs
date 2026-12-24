//! Tauri commands for **Bit**, the integrated AI assistant (`D-004` Plan-then-Confirm).
//!
//! Configuration lives in SQLite (`HostState.store`, namespace `"bit_ai"`); API keys for cloud
//! providers are stored strictly in the OS Keychain (`HostState.secrets`), never in SQLite.

use crate::{ErrorCode, TauError, host_cmds::HostState};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::{
    catalog::{Catalog, CatalogCore, Filter, Sort},
    device::DeviceKind,
};
use tau_host::secrets::SecretStore;
use tau_engine::{
    layout::{DestRequest, library_dest},
    bit_ai::{
        BitActionKind, BitActionPlan, BitChatResponse, BitCollectionDraft,
        BitConfig, BitConnectionTestResult, BitMatchedGame, BitMessage,
        BitMissingCore, BitParsedIntent, BitProviderKind, BitProviderProfile, BitRole,
        CoreRankingInput, bit_system_prompt, canonical_game_stem, clean_display_title,
        dump_quality_rank, expand_search_terms, extract_json_intent, parse_offline_intent,
        rank_cores_for_platform,
    },
    library_source::VaultItemRecord,
    offline_intent::{IntentOpKind, IntentStatus, OfflineIntentRecord, validate_intent_dest_rel},
    platforms,
    target_pack::CardBindingRecord,
};
use tauri::State;

const BIT_KV_NAMESPACE: &str = "bit_ai";
const BIT_KV_CONFIG_KEY: &str = "config";
static BIT_INTENT_SEQ: AtomicU64 = AtomicU64::new(1);

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn io_err(msg: impl Into<String>) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: msg.into(),
    }
}

fn map_host_err(err: tau_host::HostError) -> TauError {
    io_err(err.to_string())
}

fn map_secret_err(err: tau_host::secrets::SecretError) -> TauError {
    io_err(err.to_string())
}

fn keychain_account(provider: BitProviderKind) -> String {
    let suffix = match provider {
        BitProviderKind::Openai => "openai",
        BitProviderKind::Anthropic => "anthropic",
        BitProviderKind::Gemini => "gemini",
        BitProviderKind::Ollama => "ollama",
        BitProviderKind::OpenaiCompatible => "openai_compatible",
        BitProviderKind::Offline => "offline",
    };
    format!("bit_ai:{suffix}")
}

fn hydrate_key_flags(secrets: &dyn SecretStore, cfg: &mut BitConfig) {
    cfg.normalize();
    for profile in &mut cfg.profiles {
        if profile.provider == BitProviderKind::Offline {
            profile.has_api_key = false;
            continue;
        }
        profile.has_api_key = secrets
            .has_secret(&keychain_account(profile.provider))
            .unwrap_or(false);
    }
}

fn load_config(state: &HostState) -> Result<BitConfig, TauError> {
    let raw = state
        .store
        .kv_get(BIT_KV_NAMESPACE, BIT_KV_CONFIG_KEY)
        .map_err(map_host_err)?;
    let mut cfg = raw
        .and_then(|json| serde_json::from_str::<BitConfig>(&json).ok())
        .unwrap_or_default();
    hydrate_key_flags(state.secrets.as_ref(), &mut cfg);
    Ok(cfg)
}

fn save_config(state: &HostState, mut cfg: BitConfig) -> Result<BitConfig, TauError> {
    cfg.normalize();
    for p in &mut cfg.profiles {
        // Never persist secret presence flags statically; always hydrate from OS Keychain on read.
        p.has_api_key = false;
    }
    let json = serde_json::to_string(&cfg).map_err(|e| io_err(e.to_string()))?;
    state
        .store
        .kv_set(BIT_KV_NAMESPACE, BIT_KV_CONFIG_KEY, &json)
        .map_err(map_host_err)?;
    hydrate_key_flags(state.secrets.as_ref(), &mut cfg);
    Ok(cfg)
}

#[tauri::command(async)]
pub fn bit_config_get(state: State<'_, HostState>) -> Result<BitConfig, TauError> {
    load_config(&state)
}

#[tauri::command(async)]
pub fn bit_config_set(state: State<'_, HostState>, config: BitConfig) -> Result<BitConfig, TauError> {
    save_config(&state, config)
}

/// An online service Bit may not use yet, for the question the interface asks first.
#[derive(serde::Serialize)]
pub struct BitOnlineNotice {
    pub service: String,
    pub host: String,
}

#[tauri::command(async)]
pub fn bit_online_notice(state: State<'_, HostState>) -> Result<Option<BitOnlineNotice>, TauError> {
    let cfg = load_config(&state)?;
    Ok(cfg.host_to_agree().map(|host| BitOnlineNotice { service: cfg.active_profile().label, host }))
}

/// The user's yes to sending Bit's messages to `host`, or taking it back.
#[tauri::command(async)]
pub fn bit_online_allow(state: State<'_, HostState>, host: String, allow: bool) -> Result<BitConfig, TauError> {
    let mut cfg = load_config(&state)?;
    cfg.agreed_hosts.retain(|h| *h != host);
    if allow {
        cfg.agreed_hosts.push(host);
    }
    save_config(&state, cfg)
}

#[tauri::command(async)]
pub fn bit_set_api_key(
    state: State<'_, HostState>,
    provider: BitProviderKind,
    api_key: String,
) -> Result<BitConfig, TauError> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        state
            .secrets
            .delete_secret(&keychain_account(provider))
            .map_err(map_secret_err)?;
    } else {
        state
            .secrets
            .set_secret(&keychain_account(provider), trimmed)
            .map_err(map_secret_err)?;
    }
    load_config(&state)
}

#[tauri::command(async)]
pub fn bit_delete_api_key(
    state: State<'_, HostState>,
    provider: BitProviderKind,
) -> Result<BitConfig, TauError> {
    state
        .secrets
        .delete_secret(&keychain_account(provider))
        .map_err(map_secret_err)?;
    load_config(&state)
}

#[tauri::command(async)]
pub fn bit_list_models(
    state: State<'_, HostState>,
    provider: BitProviderKind,
    base_url_override: Option<String>,
) -> Result<Vec<String>, TauError> {
    let cfg = load_config(&state)?;
    let mut profile = cfg.profile_for(provider);
    if let Some(url) = base_url_override.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()) {
        profile.base_url = url;
    }
    let key = if provider == BitProviderKind::Offline {
        None
    } else {
        state
            .secrets
            .get_secret(&keychain_account(provider))
            .map_err(map_secret_err)?
    };
    tau_net::bit_ai::list_provider_models(&profile, key.as_deref()).map_err(io_err)
}

#[tauri::command(async)]
pub fn bit_test_connection(
    state: State<'_, HostState>,
    provider: BitProviderKind,
    base_url_override: Option<String>,
    model_override: Option<String>,
) -> Result<BitConnectionTestResult, TauError> {
    let cfg = load_config(&state)?;
    let mut profile: BitProviderProfile = cfg.profile_for(provider);
    if let Some(url) = base_url_override.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()) {
        profile.base_url = url;
    }
    if let Some(model) = model_override.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()) {
        profile.model = model;
    }
    let key = if provider == BitProviderKind::Offline {
        None
    } else {
        state
            .secrets
            .get_secret(&keychain_account(provider))
            .map_err(map_secret_err)?
    };
    Ok(tau_net::bit_ai::test_provider_connection(
        &profile,
        key.as_deref(),
    ))
}

#[tauri::command(async)]
pub fn bit_chat(
    app: tauri::AppHandle,
    state: State<'_, HostState>,
    history: Vec<BitMessage>,
    active_card: Option<String>,
    active_device: Option<String>,
    on_this_computer: Option<bool>,
) -> Result<BitChatResponse, TauError> {
    let mut cfg = load_config(&state)?;
    // Without a yes nothing leaves this computer, whatever the interface asked for.
    if on_this_computer.unwrap_or(false) || cfg.host_to_agree().is_some() {
        cfg.active_provider = BitProviderKind::Offline;
    }
    let last_user_text = history
        .iter()
        .rev()
        .find(|m| m.role == BitRole::User)
        .map(|m| m.content.trim())
        .unwrap_or("")
        .to_string();

    if last_user_text.is_empty() {
        return Ok(BitChatResponse {
            reply: "Ask me to find games, get them ready for your Analogue Pocket or Game Bub, make a collection, or show the Trash.".to_string(),
            used_provider: BitProviderKind::Offline,
            used_model: "built-in".to_string(),
            fell_back_offline: false,
            fallback_reason: None,
            plan: None,
        });
    }

    let all_items = state
        .store
        .vault_list_items(None, None)
        .map_err(map_host_err)?;
    let bindings = state
        .store
        .list_card_bindings()
        .map_err(map_host_err)?;

    let mut used_provider = cfg.active_provider;
    let active_profile = cfg.active_profile();
    let mut used_model = active_profile.model.clone();
    let mut fell_back_offline = false;
    let mut fallback_reason: Option<String> = None;

    let mut intent: BitParsedIntent = if cfg.active_provider == BitProviderKind::Offline {
        parse_offline_intent(&last_user_text)
    } else {
        let key = state
            .secrets
            .get_secret(&keychain_account(cfg.active_provider))
            .unwrap_or(None);
        let lib_summary = summarize_library(&all_items);
        let target_summary = summarize_targets(
            active_card.as_deref(),
            active_device.as_deref(),
            &bindings,
        );
        let sys_prompt = bit_system_prompt(&lib_summary, &target_summary);
        let trimmed_history: Vec<BitMessage> = if history.len() > 8 {
            history[history.len() - 8..].to_vec()
        } else {
            history.clone()
        };

        match tau_net::bit_ai::chat_completion(
            &active_profile,
            key.as_deref(),
            &sys_prompt,
            &trimmed_history,
        ) {
            Ok(raw_reply) => match extract_json_intent(&raw_reply) {
                Some(mut parsed) => {
                    if parsed.query.trim().is_empty()
                        && matches!(
                            parsed.kind,
                            BitActionKind::SearchOnly | BitActionKind::AddToCard
                        )
                    {
                        parsed.query = parse_offline_intent(&last_user_text).query;
                    }
                    parsed
                }
                None => {
                    let mut offline = parse_offline_intent(&last_user_text);
                    let clean_raw = raw_reply.trim();
                    if !clean_raw.is_empty() && clean_raw.len() < 320 {
                        offline.reply = clean_raw.to_string();
                    }
                    offline
                }
            },
            Err(err_msg) => {
                fell_back_offline = true;
                fallback_reason = Some(err_msg);
                used_provider = BitProviderKind::Offline;
                used_model = "built-in".to_string();
                parse_offline_intent(&last_user_text)
            }
        }
    };

    // Inherit prior topic query on conversational follow-ups (e.g. "Add these to my Pocket", "Filter originals only")
    if intent.query.trim().is_empty()
        && matches!(
            intent.kind,
            BitActionKind::SearchOnly | BitActionKind::AddToCard | BitActionKind::CreateCollection
        )
    {
        for prev in history.iter().rev().skip(1) {
            if prev.role != BitRole::User {
                continue;
            }
            let prev_q = parse_offline_intent(&prev.content).query;
            if !prev_q.trim().is_empty() {
                intent.query = prev_q;
                break;
            }
        }
    }

    let (plan, enriched_reply) = build_action_plan(
        &app,
        &state,
        &intent,
        &all_items,
        &bindings,
        active_card.as_deref(),
        active_device.as_deref(),
        cfg.max_results,
    )?;

    let final_reply = if enriched_reply.trim().is_empty() {
        intent.reply
    } else {
        enriched_reply
    };

    Ok(BitChatResponse {
        reply: final_reply,
        used_provider,
        used_model,
        fell_back_offline,
        fallback_reason,
        plan,
    })
}

#[tauri::command(async)]
pub fn bit_queue_to_card(
    state: State<'_, HostState>,
    card_key: String,
    card_label: String,
    target_device: String,
    group_keys: Vec<String>,
) -> Result<u32, TauError> {
    let clean_card = card_key.trim().trim_end_matches(['/', '\\']).to_string();
    if clean_card.is_empty() {
        return Err(io_err("No target card selected."));
    }
    let canon_card = fs::canonicalize(&clean_card)
        .unwrap_or_else(|_| PathBuf::from(&clean_card))
        .to_string_lossy()
        .into_owned();
    let label = if card_label.trim().is_empty() {
        Path::new(&clean_card)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Target Card".to_string())
    } else {
        card_label.trim().to_string()
    };

    let sources = state.store.library_source_list().map_err(map_host_err)?;
    let source_roots: BTreeMap<String, String> = sources
        .into_iter()
        .map(|s| (s.id, s.location))
        .collect();
    let all_items = state
        .store
        .vault_list_items(None, None)
        .map_err(map_host_err)?;
    let item_by_key: BTreeMap<String, &VaultItemRecord> = all_items
        .iter()
        .map(|it| (format!("{}:{}", it.source_id, it.rel_path), it))
        .collect();

    let card_id = crate::cards::intended(&state, &canon_card)?;
    let now = unix_now();
    let mut queued = 0u32;
    let target_id = normalize_target_id(&target_device);

    for key in group_keys {
        let Some(item) = item_by_key.get(&key) else {
            continue;
        };
        let Some(src_root) = source_roots.get(&item.source_id) else {
            continue;
        };
        let full_src = Path::new(src_root).join(&item.rel_path);
        let filename = Path::new(&item.rel_path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{}.rom", item.title));
        let Some(raw_dest) = library_dest(&DestRequest {
            hardware_id: &target_id,
            item_platform: item.platform_id.as_deref(),
            file_name: &filename,
            ..DestRequest::default()
        }) else {
            continue;
        };
        let Ok(clean_dest) = validate_intent_dest_rel(&raw_dest) else {
            continue;
        };

        let seq = BIT_INTENT_SEQ.fetch_add(1, Ordering::Relaxed);
        let rec = OfflineIntentRecord {
            id: format!("bit-{now}-{seq}"),
            card_key: canon_card.clone(),
            card_label: label.clone(),
            target_id: target_id.clone(),
            op_kind: IntentOpKind::CopyToCard,
            title: item.title.clone(),
            source_path: Some(full_src.to_string_lossy().into_owned()),
            dest_rel_path: clean_dest,
            expected_source_sha256: item.raw_sha256.clone(),
            expected_card_sha256: None,
            patch_spec: None,
            status: IntentStatus::Queued,
            created_at: now,
            updated_at: now,
            card_id: card_id.clone(),
        };
        state
            .store
            .upsert_offline_intent(&rec)
            .map_err(map_host_err)?;
        for part in crate::intent_cmds::disc_parts(&rec) {
            state.store.upsert_offline_intent(&part).map_err(map_host_err)?;
        }
        queued += 1;
    }

    Ok(queued)
}

// ---------------------------------------------------------------------------
// Planning helpers
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn build_action_plan(
    app: &tauri::AppHandle,
    state: &HostState,
    intent: &BitParsedIntent,
    all_items: &[VaultItemRecord],
    bindings: &[CardBindingRecord],
    active_card: Option<&str>,
    active_device: Option<&str>,
    max_results: u32,
) -> Result<(Option<BitActionPlan>, String), TauError> {
    match intent.kind {
        BitActionKind::Help => Ok((
            Some(BitActionPlan {
                kind: BitActionKind::Help,
                summary: "Bit capabilities overview".to_string(),
                query: String::new(),
                target_card_id: None,
                target_card_label: None,
                target_device: None,
                matched_games: Vec::new(),
                missing_cores: Vec::new(),
                unsupported_platforms: Vec::new(),
                collection_draft: None,
                trash_count: None,
                enricher_summary: None,
                compare_core_ids: Vec::new(),
                compare_platform_name: None,
                warnings: Vec::new(),
            }),
            intent.reply.clone(),
        )),
        BitActionKind::InspectTrash => {
            let trash = state.store.trash_list(None).map_err(map_host_err)?;
            let count = trash.len() as u32;
            let msg = if count == 0 {
                "The Trash is empty.".to_string()
            } else {
                format!(
                    "The Trash holds {count} file(s). You can restore them or delete them for good."
                )
            };
            Ok((
                Some(BitActionPlan {
                    kind: BitActionKind::InspectTrash,
                    summary: format!("Show the Trash ({count} files)"),
                    query: String::new(),
                    target_card_id: None,
                    target_card_label: None,
                    target_device: None,
                    matched_games: Vec::new(),
                    missing_cores: Vec::new(),
                    unsupported_platforms: Vec::new(),
                    collection_draft: None,
                    trash_count: Some(count),
                    enricher_summary: None,
                    compare_core_ids: Vec::new(),
                    compare_platform_name: None,
                    warnings: Vec::new(),
                }),
                msg,
            ))
        }
        BitActionKind::RunEnrichers => {
            let summary = format!(
                "{} file(s) in your library to look up.",
                all_items.len()
            );
            Ok((
                Some(BitActionPlan {
                    kind: BitActionKind::RunEnrichers,
                    summary: "Fill in missing covers and details".to_string(),
                    query: String::new(),
                    target_card_id: None,
                    target_card_label: None,
                    target_device: None,
                    matched_games: Vec::new(),
                    missing_cores: Vec::new(),
                    unsupported_platforms: Vec::new(),
                    collection_draft: None,
                    trash_count: None,
                    enricher_summary: Some(summary.clone()),
                    compare_core_ids: Vec::new(),
                    compare_platform_name: None,
                    warnings: Vec::new(),
                }),
                format!("Ready to fill in covers and details. {summary}"),
            ))
        }
        BitActionKind::CreateCollection => {
            let matches = match_vault_games(all_items, intent, max_results);
            let name = intent
                .collection_name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    if intent.query.trim().is_empty() {
                        "Custom Collection".to_string()
                    } else {
                        format!("{} Collection", intent.query.trim())
                    }
                });
            let draft = BitCollectionDraft {
                name: name.clone(),
                description: format!(
                    "Created by Bit for query \"{}\"",
                    if intent.query.is_empty() {
                        "all games"
                    } else {
                        intent.query.as_str()
                    }
                ),
                query: intent.query.clone(),
                smart: intent.smart_collection,
                platform_ids: intent.platform_ids.clone(),
                include_mods: intent.include_mods,
            };
            let reply = if matches.is_empty() {
                format!("Prepared Smart Collection \"{name}\", but nothing in your library matches it yet.")
            } else {
                format!(
                    "Prepared {} collection \"{name}\" matching {} item(s) in your library. Confirm below to save it.",
                    if draft.smart { "Smart" } else { "Manual" },
                    matches.len()
                )
            };
            Ok((
                Some(BitActionPlan {
                    kind: BitActionKind::CreateCollection,
                    summary: format!("Create collection \"{name}\""),
                    query: intent.query.clone(),
                    target_card_id: None,
                    target_card_label: None,
                    target_device: None,
                    matched_games: matches,
                    missing_cores: Vec::new(),
                    unsupported_platforms: Vec::new(),
                    collection_draft: Some(draft),
                    trash_count: None,
                    enricher_summary: None,
                    compare_core_ids: Vec::new(),
                    compare_platform_name: None,
                    warnings: Vec::new(),
                }),
                reply,
            ))
        }
        BitActionKind::CompareCores => build_compare_cores_plan(
            app,
            intent,
            all_items,
            bindings,
            active_card,
            active_device,
        ),
        BitActionKind::SearchOnly | BitActionKind::AddToCard => {
            let mut matches = match_vault_games(all_items, intent, max_results);
            if intent.kind == BitActionKind::SearchOnly {
                let count = matches.len();
                let total_files: u32 = matches.iter().map(|g| g.variant_count.max(1)).sum();
                let reply = if count == 0 {
                    format!(
                        "I couldn't find any indexed ROMs matching \"{}\" in your library.",
                        intent.query
                    )
                } else if total_files as usize > count {
                    format!(
                        "Found {count} unique title(s) ({total_files} ROM files grouped) matching \"{}\".",
                        intent.query
                    )
                } else {
                    format!(
                        "Found {count} matching title(s) in your library for \"{}\".",
                        intent.query
                    )
                };
                return Ok((
                    Some(BitActionPlan {
                        kind: BitActionKind::SearchOnly,
                        summary: format!("Library search: {} match(es)", count),
                        query: intent.query.clone(),
                        target_card_id: None,
                        target_card_label: None,
                        target_device: None,
                        matched_games: matches,
                        missing_cores: Vec::new(),
                        unsupported_platforms: Vec::new(),
                        collection_draft: None,
                        trash_count: None,
                        enricher_summary: None,
                        compare_core_ids: Vec::new(),
                        compare_platform_name: None,
                        warnings: Vec::new(),
                    }),
                    reply,
                ));
            }

            // AddToCard: resolve target card & inspect installed/missing cores.
            let target = resolve_target_card(
                intent.target_hint.as_deref(),
                active_card,
                active_device,
                bindings,
            );

            let Some(target) = target else {
                let count = matches.len();
                let mut warnings = vec![
                    "No Analogue Pocket, Game Bub, or DSpico SD card is currently selected or bound. Connect a card or bind one in Cards & Targets to check cores and copy games.".to_string(),
                ];
                if count == 0 {
                    warnings.push(format!("Nothing in your library matches \"{}\".", intent.query));
                }
                return Ok((
                    Some(BitActionPlan {
                        kind: BitActionKind::AddToCard,
                        summary: format!("Prepare {count} game(s) for handheld"),
                        query: intent.query.clone(),
                        target_card_id: None,
                        target_card_label: None,
                        target_device: intent.target_hint.clone(),
                        matched_games: matches,
                        missing_cores: Vec::new(),
                        unsupported_platforms: Vec::new(),
                        collection_draft: None,
                        trash_count: None,
                        enricher_summary: None,
                        compare_core_ids: Vec::new(),
                        compare_platform_name: None,
                        warnings,
                    }),
                    format!(
                        "Found {count} matching title(s), but I need a mounted or bound card to check installed cores and queue them."
                    ),
                ));
            };

            let (missing_cores, unsupported_platforms, warnings) = inspect_cores_for_matches(
                app,
                &target,
                &mut matches,
            );
            let (compare_core_ids, compare_platform_name) = missing_cores
                .iter()
                .find(|mc| !mc.alternatives.is_empty())
                .map(|mc| {
                    let mut ids = Vec::with_capacity(4);
                    ids.push(mc.recommended.id.clone());
                    for alt in mc.alternatives.iter().take(3) {
                        ids.push(alt.id.clone());
                    }
                    (ids, Some(mc.platform_name.clone()))
                })
                .unwrap_or_else(|| (Vec::new(), None));

            let supported_count = matches.iter().filter(|g| g.supported_on_target).count();
            let total_matches = matches.len();
            let mut reply_parts = vec![format!(
                "Found {total_matches} matching game(s) for {} ({} ready for {}).",
                if intent.query.is_empty() {
                    "your query"
                } else {
                    intent.query.as_str()
                },
                supported_count,
                target.label
            )];
            if !missing_cores.is_empty() {
                let extra_alts: usize = missing_cores.iter().map(|m| m.alternatives.len()).sum();
                if extra_alts > 0 {
                    reply_parts.push(format!(
                        "{} required core(s) are not installed yet — I preselected the best match for each and included other options if you'd like to review.",
                        missing_cores.len()
                    ));
                } else {
                    reply_parts.push(format!(
                        "{} required core(s) are missing on your card — confirm below to install them.",
                        missing_cores.len()
                    ));
                }
            }
            if !unsupported_platforms.is_empty() {
                reply_parts.push(format!(
                    "Excluded unsupported platform(s) on {}: {}.",
                    target.device_label,
                    unsupported_platforms.join(", ")
                ));
            }

            Ok((
                Some(BitActionPlan {
                    kind: BitActionKind::AddToCard,
                    summary: format!("Add {supported_count} game(s) to {}", target.label),
                    query: intent.query.clone(),
                    target_card_id: Some(target.card_key.clone()),
                    target_card_label: Some(target.label.clone()),
                    target_device: Some(target.device_id.clone()),
                    matched_games: matches,
                    missing_cores,
                    unsupported_platforms,
                    collection_draft: None,
                    trash_count: None,
                    enricher_summary: None,
                    compare_core_ids,
                    compare_platform_name,
                    warnings,
                }),
                reply_parts.join(" "),
            ))
        }
    }
}

struct ResolvedTarget {
    card_key: String,
    label: String,
    device_id: String,
    device_label: String,
    mounted: bool,
}

fn resolve_target_card(
    hint: Option<&str>,
    active_card: Option<&str>,
    active_device: Option<&str>,
    bindings: &[CardBindingRecord],
) -> Option<ResolvedTarget> {
    let norm_hint = hint.map(normalize_target_id);

    // 1. Prefer active card if it exists on disk and either matches hint or hint is absent
    if let Some(card_path) = active_card.map(str::trim).filter(|p| !p.is_empty()) {
        let dev = active_device
            .map(normalize_target_id)
            .unwrap_or_else(|| "pocket".to_string());
        if norm_hint.as_deref().is_none_or(|h| h == dev) {
            let mounted = Path::new(card_path).is_dir();
            let label = bindings
                .iter()
                .find(|b| b.card_key == card_path)
                .map(|b| b.card_label.clone())
                .unwrap_or_else(|| {
                    Path::new(card_path)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| target_display_name(&dev).to_string())
                });
            return Some(ResolvedTarget {
                card_key: card_path.to_string(),
                label,
                device_label: target_display_name(&dev).to_string(),
                device_id: dev,
                mounted,
            });
        }
    }

    // 2. Otherwise search persisted card bindings matching hint (or newest binding if no hint)
    let matched_binding = bindings.iter().find(|b| {
        let b_dev = normalize_target_id(&b.hardware_id);
        norm_hint.as_deref().is_none_or(|h| h == b_dev)
    });
    if let Some(b) = matched_binding {
        let dev = normalize_target_id(&b.hardware_id);
        return Some(ResolvedTarget {
            card_key: b.card_key.clone(),
            label: b.card_label.clone(),
            device_label: target_display_name(&dev).to_string(),
            device_id: dev,
            mounted: Path::new(&b.card_key).is_dir(),
        });
    }

    // 3. Fall back to active card even if device hint differed (still useful, warning added elsewhere if needed)
    active_card
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|card_path| {
            let dev = active_device
                .map(normalize_target_id)
                .unwrap_or_else(|| "pocket".to_string());
            ResolvedTarget {
                card_key: card_path.to_string(),
                label: Path::new(card_path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Active Card".to_string()),
                device_label: target_display_name(&dev).to_string(),
                device_id: dev,
                mounted: Path::new(card_path).is_dir(),
            }
        })
}

fn match_vault_games(
    all_items: &[VaultItemRecord],
    intent: &BitParsedIntent,
    max_results: u32,
) -> Vec<BitMatchedGame> {
    let terms = expand_search_terms(&intent.query);
    let plat_filter: BTreeSet<String> = intent
        .platform_ids
        .iter()
        .map(|p| platforms::canonical_id(p))
        .collect();

    let mut matched: Vec<BitMatchedGame> = Vec::new();
    let mut best_rank: Vec<i32> = Vec::new();
    let mut index_by_key: BTreeMap<String, usize> = BTreeMap::new();

    for it in all_items {
        let is_mod = it.parent_rel_path.is_some() || it.mod_label.is_some();
        if let Some(want_mods) = intent.include_mods
            && want_mods != is_mod
        {
            continue;
        }

        let norm_plat = platforms::canonical_id(it.platform_id.as_deref().unwrap_or("other"));
        if !plat_filter.is_empty() && !plat_filter.contains(&norm_plat) {
            continue;
        }

        if !terms.is_empty() {
            let title_lc = it.title.to_ascii_lowercase();
            let canon_lc = it
                .canonical_title
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase();
            let rel_lc = it.rel_path.to_ascii_lowercase();
            let int_lc = it
                .internal_title
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase();
            let hit = terms.iter().any(|t| {
                title_lc.contains(t)
                    || canon_lc.contains(t)
                    || rel_lc.contains(t)
                    || int_lc.contains(t)
            });
            if !hit {
                continue;
            }
        }

        // Group duplicate/hacked/bad ROM dumps of the same game on the same platform, keeping highest quality primary
        let stem = canonical_game_stem(&it.title);
        let dedup_key = if is_mod {
            format!(
                "{}:{}:mod:{}",
                norm_plat,
                stem,
                it.mod_label.as_deref().unwrap_or("")
            )
        } else {
            format!("{}:{}", norm_plat, stem)
        };

        let rank = dump_quality_rank(&it.rel_path) + dump_quality_rank(&it.title);
        let clean_title = if is_mod {
            format!(
                "{} [{}]",
                clean_display_title(&it.title),
                it.mod_label.as_deref().unwrap_or("Mod")
            )
        } else {
            clean_display_title(&it.title)
        };
        let region = it
            .region
            .clone()
            .filter(|r| !r.trim().is_empty())
            .unwrap_or_else(|| "Unknown".to_string());
        let group_key = format!("{}:{}", it.source_id, it.rel_path);

        if let Some(&existing_idx) = index_by_key.get(&dedup_key) {
            matched[existing_idx].variant_count += 1;
            if rank > best_rank[existing_idx] {
                best_rank[existing_idx] = rank;
                matched[existing_idx].group_key = group_key;
                matched[existing_idx].title = clean_title;
                if region != "Unknown" {
                    matched[existing_idx].region = region;
                }
            }
            continue;
        }

        let platform_name = platforms::find(&norm_plat)
            .map(|p| p.name.to_string())
            .unwrap_or_else(|| norm_plat.to_ascii_uppercase());

        index_by_key.insert(dedup_key, matched.len());
        best_rank.push(rank);
        matched.push(BitMatchedGame {
            group_key,
            title: clean_title,
            platform_id: norm_plat,
            platform_name,
            region,
            is_mod,
            supported_on_target: true,
            selected_by_default: true,
            core_installed: false,
            missing_core_id: None,
            variant_count: 1,
        });
    }

    matched.truncate(max_results as usize);
    matched
}

fn inspect_cores_for_matches(
    app: &tauri::AppHandle,
    target: &ResolvedTarget,
    matches: &mut [BitMatchedGame],
) -> (Vec<BitMissingCore>, Vec<String>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut unsupported_platforms = Vec::new();
    let mut unsupported_set = BTreeSet::new();

    if target.device_id == "dspico" {
        for game in matches.iter_mut() {
            if game.platform_id == "nds" {
                game.supported_on_target = true;
                game.core_installed = true;
                game.selected_by_default = true;
            } else {
                game.supported_on_target = false;
                game.core_installed = false;
                game.selected_by_default = false;
                if unsupported_set.insert(game.platform_name.clone()) {
                    unsupported_platforms.push(game.platform_name.clone());
                }
            }
        }
        return (Vec::new(), unsupported_platforms, warnings);
    }

    // Collect installed platforms/cores on the mounted card
    let installed_platforms: BTreeSet<String> = if !target.mounted {
        warnings.push(format!(
            "{} is not currently mounted — Bit couldn't verify installed cores on the SD card, so missing-core checks assume an empty card.",
            target.label
        ));
        BTreeSet::new()
    } else if target.device_id == "gamebub" {
        let view = tau_core::gamebub::inspect_card(Path::new(&target.card_key));
        let mut set = BTreeSet::new();
        for c in view.cores {
            let cid = platforms::canonical_id(
                c.core
                    .id
                    .strip_prefix("gamebub-")
                    .unwrap_or(&c.core.id),
            );
            set.insert(cid);
        }
        set
    } else {
        match tau_core::corehub::platform_tree(Path::new(&target.card_key)) {
            Ok(nodes) => {
                let mut set = BTreeSet::new();
                for node in nodes {
                    let enabled_count = node.cores.iter().filter(|c| !c.disabled).count();
                    if enabled_count > 0 {
                        set.insert(platforms::canonical_id(&node.platform.id));
                        for core in &node.cores {
                            if !core.disabled {
                                set.insert(platforms::canonical_id(&core.platform));
                                for p in &core.platforms {
                                    set.insert(platforms::canonical_id(p));
                                }
                            }
                        }
                    }
                }
                set
            }
            Err(e) => {
                warnings.push(format!("Could not read installed cores cleanly: {}", e.message));
                BTreeSet::new()
            }
        }
    };

    // Load Marketplace catalog (uses local offline cache cleanly if network unavailable)
    let catalog_cores: Vec<CatalogCore> = match crate::marketplace_cmds::full_catalog(app, false) {
        Ok(res) => res.catalog.cores,
        Err(e) => {
            warnings.push(format!(
                "Core catalog cache unavailable ({}); check Marketplace online once to install missing cores.",
                e.message
            ));
            Vec::new()
        }
    };

    let target_kind = if target.device_id == "gamebub" {
        DeviceKind::GameBub
    } else {
        DeviceKind::AnaloguePocket
    };

    // Group needed platforms & count matched games per platform
    let mut counts_by_plat: BTreeMap<String, (String, u32)> = BTreeMap::new();
    for g in matches.iter() {
        let entry = counts_by_plat
            .entry(g.platform_id.clone())
            .or_insert_with(|| (g.platform_name.clone(), 0));
        entry.1 += 1;
    }

    let mut missing_by_plat: BTreeMap<String, BitMissingCore> = BTreeMap::new();

    for (pid, (pname, game_count)) in counts_by_plat {
        if installed_platforms.contains(&pid) {
            continue;
        }

        // Find catalog cores compatible with this device & platform
        let matching_cores: Vec<&CatalogCore> = catalog_cores
            .iter()
            .filter(|c| c.device == target_kind && catalog_core_matches_platform(c, &pid))
            .collect();

        if matching_cores.is_empty() {
            // Check whether platform is completely unsupported on this device (no core in catalog)
            if !catalog_cores.is_empty() && unsupported_set.insert(pname.clone()) {
                unsupported_platforms.push(pname);
            }
            continue;
        }

        let inputs: Vec<CoreRankingInput<'_>> = matching_cores
            .iter()
            .map(|c| core_to_ranking_input(c))
            .collect();

        if let Some((recommended, alternatives)) = rank_cores_for_platform(&inputs) {
            missing_by_plat.insert(
                pid.clone(),
                BitMissingCore {
                    platform_id: pid,
                    platform_name: pname,
                    affected_game_count: game_count,
                    recommended,
                    alternatives,
                    install_selected: true,
                },
            );
        }
    }

    for g in matches.iter_mut() {
        if unsupported_set.contains(&g.platform_name) {
            g.supported_on_target = false;
            g.selected_by_default = false;
            g.core_installed = false;
        } else if installed_platforms.contains(&g.platform_id) {
            g.supported_on_target = true;
            g.selected_by_default = true;
            g.core_installed = true;
        } else if let Some(mc) = missing_by_plat.get(&g.platform_id) {
            g.supported_on_target = true;
            g.selected_by_default = true;
            g.core_installed = false;
            g.missing_core_id = Some(mc.recommended.id.clone());
        } else {
            g.supported_on_target = true;
            g.selected_by_default = true;
            g.core_installed = !target.mounted;
        }
    }

    (
        missing_by_plat.into_values().collect(),
        unsupported_platforms,
        warnings,
    )
}

fn core_to_ranking_input(c: &CatalogCore) -> CoreRankingInput<'_> {
    CoreRankingInput {
        id: c.id.as_str(),
        name: c.name.as_str(),
        author: c.author.as_str(),
        version: c.version.as_str(),
        requires_license: c.requires_license,
        license_filename: (!c.license_filename.is_empty()).then_some(c.license_filename.as_str()),
        bios_required: c.assets.iter().any(|a| !a.filename.trim().is_empty()),
        dock_supported: c.dock_supported.unwrap_or(false),
        sleep_supported: c.sleep_supported.unwrap_or(false),
        replaces: c.replaces.first().map(String::as_str),
        release_date: (!c.release_date.trim().is_empty()).then_some(c.release_date.as_str()),
        extra_features_count: u32::from(c.link_port.unwrap_or(false)),
    }
}

fn normalize_catalog_platform(raw: &str) -> String {
    let canon = platforms::canonical_id(raw);
    if canon == "spectrum" {
        "zxspectrum".to_string()
    } else {
        canon
    }
}

fn catalog_core_matches_platform(core: &CatalogCore, norm_plat: &str) -> bool {
    let target = normalize_catalog_platform(norm_plat);
    if !core.platform_id.trim().is_empty()
        && normalize_catalog_platform(&core.platform_id) == target
    {
        return true;
    }
    let id_tail = core.id.rsplit('.').next().unwrap_or(&core.id);
    normalize_catalog_platform(id_tail) == target
}

struct PreparedCompareSelection {
    platform_id: String,
    platform_name: String,
    missing_core: BitMissingCore,
    compare_ids: Vec<String>,
}

fn prepare_compare_selection(
    catalog: &Catalog,
    target_kind: DeviceKind,
    platform_ids: &[String],
    query: &str,
    all_items: &[VaultItemRecord],
) -> Option<PreparedCompareSelection> {
    let norm_plats: Vec<String> = platform_ids
        .iter()
        .map(|p| normalize_catalog_platform(p))
        .filter(|p| !p.is_empty())
        .collect();

    let matching_cores: Vec<&CatalogCore> = if !norm_plats.is_empty() {
        catalog
            .cores
            .iter()
            .filter(|c| {
                c.device == target_kind
                    && norm_plats
                        .iter()
                        .any(|p| catalog_core_matches_platform(c, p))
            })
            .collect()
    } else if !query.trim().is_empty() {
        catalog
            .search(
                &Filter {
                    query: query.trim().to_string(),
                    ..Default::default()
                },
                Sort::Newest,
            )
            .into_iter()
            .filter(|c| c.device == target_kind)
            .collect()
    } else {
        Vec::new()
    };

    if matching_cores.is_empty() {
        return None;
    }

    let primary_pid = norm_plats
        .first()
        .cloned()
        .unwrap_or_else(|| normalize_catalog_platform(&matching_cores[0].platform_id));
    let platform_name = platforms::find(&primary_pid)
        .map(|p| p.name.to_string())
        .or_else(|| {
            (!matching_cores[0].category.is_empty()).then(|| matching_cores[0].category.clone())
        })
        .unwrap_or_else(|| primary_pid.to_ascii_uppercase());

    let inputs: Vec<CoreRankingInput<'_>> = matching_cores
        .iter()
        .map(|c| core_to_ranking_input(c))
        .collect();
    let (recommended, alternatives) = rank_cores_for_platform(&inputs)?;

    let mut compare_ids = Vec::with_capacity(4);
    compare_ids.push(recommended.id.clone());
    for alt in alternatives.iter().take(3) {
        compare_ids.push(alt.id.clone());
    }

    let affected_game_count = all_items
        .iter()
        .filter(|it| {
            it.platform_id
                .as_deref()
                .is_some_and(|p| normalize_catalog_platform(p) == primary_pid)
        })
        .count() as u32;

    Some(PreparedCompareSelection {
        platform_id: primary_pid.clone(),
        platform_name: platform_name.clone(),
        missing_core: BitMissingCore {
            platform_id: primary_pid,
            platform_name,
            affected_game_count,
            recommended,
            alternatives,
            install_selected: true,
        },
        compare_ids,
    })
}

fn build_compare_cores_plan(
    app: &tauri::AppHandle,
    intent: &BitParsedIntent,
    all_items: &[VaultItemRecord],
    bindings: &[CardBindingRecord],
    active_card: Option<&str>,
    active_device: Option<&str>,
) -> Result<(Option<BitActionPlan>, String), TauError> {
    let target_id = intent
        .target_hint
        .as_deref()
        .or(active_device)
        .map(normalize_target_id)
        .unwrap_or_else(|| "pocket".to_string());
    let target_kind = if target_id == "gamebub" {
        DeviceKind::GameBub
    } else {
        DeviceKind::AnaloguePocket
    };
    let resolved_target = resolve_target_card(
        intent.target_hint.as_deref(),
        active_card,
        active_device,
        bindings,
    );

    let catalog = match crate::marketplace_cmds::full_catalog(app, false) {
        Ok(res) => res.catalog,
        Err(e) => {
            return Ok((
                None,
                format!(
                    "I couldn't load the Marketplace catalog to compare cores ({}). Try opening Marketplace online once.",
                    e.message
                ),
            ));
        }
    };

    let Some(prepared) = prepare_compare_selection(
        &catalog,
        target_kind,
        &intent.platform_ids,
        &intent.query,
        all_items,
    ) else {
        return Ok((
            None,
            "I couldn't find matching cores for that system or game. Try asking for a platform like GBA, SNES, NES, GB, GBC, Genesis, or a specific arcade game.".to_string(),
        ));
    };

    let mc = &prepared.missing_core;
    let rec = &mc.recommended;
    let pname = &prepared.platform_name;
    let compare_count = prepared.compare_ids.len();

    let mut reply_parts = vec![format!(
        "Top pick for {}: {} by {} (v{}) — {}.",
        pname, rec.name, rec.author, rec.version, rec.reason
    )];

    if compare_count >= 2 {
        if let Ok(compare_resp) = crate::marketplace_cmds::compare_cores_inner(
            app,
            prepared.compare_ids.clone(),
            false,
        ) {
            let summary = crate::marketplace_cmds::synthesize_offline_summary(&compare_resp);
            reply_parts.push(format!(
                "Key differences across {} {} cores:\n{}",
                compare_resp.cores.len(),
                pname,
                summary
            ));
        } else {
            let alt_names: Vec<String> = mc
                .alternatives
                .iter()
                .take(3)
                .map(|a| format!("{} (v{})", a.id, a.version))
                .collect();
            if !alt_names.is_empty() {
                reply_parts.push(format!("Other options: {}.", alt_names.join(", ")));
            }
        }
        reply_parts.push(
            "Open the side-by-side comparison below to inspect BIOS, RTC, display modes, menu options, and release notes."
                .to_string(),
        );
    }

    let summary = if compare_count >= 2 {
        format!("Compare {compare_count} {pname} cores")
    } else {
        format!("{pname} core details")
    };
    let plan_query = if intent.query.trim().is_empty() {
        prepared.platform_id.clone()
    } else {
        intent.query.clone()
    };

    Ok((
        Some(BitActionPlan {
            kind: BitActionKind::CompareCores,
            summary,
            query: plan_query,
            target_card_id: resolved_target.as_ref().map(|t| t.card_key.clone()),
            target_card_label: resolved_target.as_ref().map(|t| t.label.clone()),
            target_device: Some(target_id),
            matched_games: Vec::new(),
            missing_cores: vec![prepared.missing_core],
            unsupported_platforms: Vec::new(),
            collection_draft: None,
            trash_count: None,
            enricher_summary: None,
            compare_core_ids: if compare_count >= 2 {
                prepared.compare_ids
            } else {
                Vec::new()
            },
            compare_platform_name: Some(prepared.platform_name),
            warnings: Vec::new(),
        }),
        reply_parts.join("\n\n"),
    ))
}

fn normalize_target_id(raw: &str) -> String {
    let lc = raw.trim().to_ascii_lowercase();
    if lc.contains("gamebub") || lc.contains("game_bub") || lc.contains("game bub") {
        "gamebub".to_string()
    } else if lc.contains("dspico") || lc.contains("ds_pico") || lc.contains("ds pico") {
        "dspico".to_string()
    } else {
        "pocket".to_string()
    }
}

fn target_display_name(target_id: &str) -> &'static str {
    match target_id {
        "gamebub" => "Game Bub",
        "dspico" => "DSpico",
        _ => "Analogue Pocket",
    }
}

fn summarize_library(items: &[VaultItemRecord]) -> String {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for it in items {
        let p = it.platform_id.as_deref().unwrap_or("other");
        *counts.entry(p.to_string()).or_insert(0) += 1;
    }
    let plat_summary = counts
        .into_iter()
        .map(|(k, v)| format!("{k}:{v}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{} files in the library ({})", items.len(), plat_summary)
}

fn summarize_targets(
    active_card: Option<&str>,
    active_device: Option<&str>,
    bindings: &[CardBindingRecord],
) -> String {
    let mut parts = Vec::new();
    if let Some(card) = active_card.filter(|c| !c.trim().is_empty()) {
        parts.push(format!(
            "Active card={} ({})",
            // The name only: where it is on this computer is nobody's business.
            Path::new(card).file_name().map_or_else(|| "card".into(), |n| n.to_string_lossy()),
            active_device.unwrap_or("pocket")
        ));
    }
    for b in bindings {
        parts.push(format!("Bound: {} [{}]", b.card_label, b.hardware_id));
    }
    if parts.is_empty() {
        "No cards mounted or bound yet.".to_string()
    } else {
        parts.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_gba_core(id: &str, author: &str, version: &str, release_date: &str, link: bool) -> CatalogCore {
        CatalogCore {
            id: id.into(),
            name: format!("GBA ({author})"),
            author: author.into(),
            platform_id: "gba".into(),
            version: version.into(),
            release_date: release_date.into(),
            device: DeviceKind::AnaloguePocket,
            link_port: Some(link),
            sleep_supported: Some(true),
            dock_supported: Some(true),
            ..CatalogCore::default()
        }
    }

    #[test]
    fn prepare_compare_selection_ranks_and_collects_up_to_four_cores() {
        let catalog = Catalog {
            cores: vec![
                sample_gba_core("Spiritualized.GBA", "Spiritualized", "1.2.0", "2022-08-29", false),
                sample_gba_core("mincer_ray.GBA", "mincer_ray", "1.5.0", "2026-02-15", true),
                sample_gba_core("BitBird.GBA", "BitBird", "0.9.0", "2026-01-10", true),
                sample_gba_core("K3V.GBA", "K3V", "1.0.0", "2025-11-01", false),
                sample_gba_core("extra.GBA", "Extra", "0.1.0", "2021-01-01", false),
            ],
        };
        let items = vec![VaultItemRecord {
            source_id: "src1".into(),
            rel_path: "gba/Minish Cap.gba".into(),
            platform_id: Some("gba".into()),
            title: "Minish Cap".into(),
            canonical_title: None,
            region: Some("USA".into()),
            bytes: 1024,
            hash_method: None,
            raw_crc32: None,
            raw_sha256: Some("abc".into()),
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
        }];

        let sel = prepare_compare_selection(
            &catalog,
            DeviceKind::AnaloguePocket,
            &["gba".to_string()],
            "gba",
            &items,
        )
        .expect("should build GBA compare selection");

        assert_eq!(sel.platform_id, "gba");
        assert_eq!(sel.platform_name, "Game Boy Advance");
        assert_eq!(sel.compare_ids.len(), 4);
        assert_eq!(sel.missing_core.recommended.id, "mincer_ray.GBA");
        assert_eq!(sel.compare_ids[0], "mincer_ray.GBA");
        assert_eq!(sel.missing_core.affected_game_count, 1);
    }
}

//! Tauri commands for modular Hardware + Software Stack packs and Card Setup Wizard (`D-029`).

use crate::{begin_card_write, host_cmds::HostState, TauError};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::ErrorCode;
use tau_engine::{
    device::DeviceKind,
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    staging::ApprovedTempRoot,
    target_pack::{
        auto_bind_candidate, rank_card_candidates, CardBindingRecord, CardDetectionResult,
        CardLayoutMode, InstalledPackRecord, PackCatalogEntry, PackKind, TargetCardInspect,
    },
};
use tau_targets::{
    descriptor_driver::{execute_prepare_blank_card, inspect_descriptor_card},
    packs::{
        PACK_CATALOG_VERSION, builtin_hardware_packs, builtin_stack_packs,
        catalog_entries_with_enabled, find_hardware_pack, find_stack_pack, hardware_pack_sha256,
        stack_pack_sha256,
    },
};

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn map_host_err(err: tau_host::HostError) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: err.to_string(),
    }
}

fn canonical_card_key(card: &str) -> String {
    let trimmed = card.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    fs::canonicalize(trimmed)
        .unwrap_or_else(|_| Path::new(trimmed).to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn card_label_for(card: &str) -> String {
    Path::new(card)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| card.to_string())
}

fn persist_pack_state(
    state: &HostState,
    pack_id: &str,
    enabled: bool,
    now: i64,
) -> Result<(), TauError> {
    if let Some(hw) = find_hardware_pack(pack_id) {
        let sha = hardware_pack_sha256(&hw);
        let manifest_json = serde_json::to_string(&hw).unwrap_or_else(|_| "{}".into());
        state
            .store
            .upsert_installed_pack(&InstalledPackRecord {
                pack_id: hw.id,
                pack_kind: PackKind::Hardware,
                version: PACK_CATALOG_VERSION.into(),
                enabled,
                manifest_json,
                sha256: sha,
                installed_at: now,
            })
            .map_err(map_host_err)?;
        return Ok(());
    }
    if let Some(st) = find_stack_pack(pack_id) {
        let sha = stack_pack_sha256(&st);
        let manifest_json = serde_json::to_string(&st).unwrap_or_else(|_| "{}".into());
        state
            .store
            .upsert_installed_pack(&InstalledPackRecord {
                pack_id: st.id,
                pack_kind: PackKind::Stack,
                version: PACK_CATALOG_VERSION.into(),
                enabled,
                manifest_json,
                sha256: sha,
                installed_at: now,
            })
            .map_err(map_host_err)?;
        return Ok(());
    }
    Err(TauError {
        code: ErrorCode::NotFound,
        message: format!("Unknown pack '{pack_id}'."),
    })
}

fn build_pack_catalog(state: &HostState) -> Result<Vec<PackCatalogEntry>, TauError> {
    let stored = state.store.list_installed_packs().map_err(map_host_err)?;
    let map: BTreeMap<String, bool> = stored
        .into_iter()
        .map(|r| (r.pack_id, r.enabled))
        .collect();
    Ok(catalog_entries_with_enabled(|id, default_enabled| {
        map.get(id).copied().unwrap_or(default_enabled)
    }))
}

#[tauri::command(async)]
pub fn packs_catalog(state: tauri::State<'_, HostState>) -> Result<Vec<PackCatalogEntry>, TauError> {
    build_pack_catalog(&state)
}

#[tauri::command(async)]
pub fn packs_set_enabled(
    state: tauri::State<'_, HostState>,
    pack_id: String,
    enabled: bool,
) -> Result<Vec<PackCatalogEntry>, TauError> {
    let current = build_pack_catalog(&state)?;
    let entry = current
        .iter()
        .find(|p| p.id == pack_id)
        .cloned()
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Unknown pack '{pack_id}'."),
        })?;

    if !enabled && pack_id == "analogue_pocket" {
        let other_hw_enabled = current
            .iter()
            .any(|p| p.kind == PackKind::Hardware && p.id != "analogue_pocket" && p.enabled);
        if !other_hw_enabled {
            return Err(TauError {
                code: ErrorCode::InvalidPathReference,
                message: "Analogue Pocket cannot be disabled while no other hardware system is enabled."
                    .into(),
            });
        }
    }

    let now = unix_now();
    persist_pack_state(&state, &pack_id, enabled, now)?;

    // Auto-enable primary compatible stack when enabling a multi-stack hardware pack if none is active.
    if enabled && entry.kind == PackKind::Hardware && !entry.compatible_stacks.is_empty() {
        let any_stack_enabled = current
            .iter()
            .any(|p| entry.compatible_stacks.contains(&p.id) && p.enabled);
        if !any_stack_enabled {
            let primary_stack = &entry.compatible_stacks[0];
            let _ = persist_pack_state(&state, primary_stack, true, now);
        }
    }

    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("pack-{pack_id}-{now}"),
        kind: ActivityKind::CoreInstall,
        title: if enabled {
            format!("Enabled {} pack", entry.name)
        } else {
            format!("Disabled {} pack", entry.name)
        },
        detail: format!("Updated modular pack '{pack_id}' ({PACK_CATALOG_VERSION})"),
        target_device: match pack_id.as_str() {
            "analogue_pocket" => Some(DeviceKind::AnaloguePocket),
            "game_bub" => Some(DeviceKind::GameBub),
            _ => None,
        },
        card_label: None,
        stage: DurabilityStage::Verified,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            verified_files: 1,
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    build_pack_catalog(&state)
}

#[tauri::command(async)]
pub fn card_detect_candidates(
    state: tauri::State<'_, HostState>,
    card: String,
) -> Result<CardDetectionResult, TauError> {
    let key = canonical_card_key(&card);
    if key.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Card path cannot be empty.".into(),
        });
    }
    let mut binding = state.store.get_card_binding(&key).map_err(map_host_err)?;
    let hws = builtin_hardware_packs();
    let stacks = builtin_stack_packs();
    let candidates = rank_card_candidates(Path::new(&card), &hws, &stacks);

    if binding.is_none()
        && let Some(auto) = auto_bind_candidate(&candidates, &hws)
    {
        let hw = find_hardware_pack(&auto.hardware_id);
        let revision_id = hw
            .as_ref()
            .and_then(|h| h.revisions.first().map(|r| r.id.clone()));
        let now = unix_now();
        let rec = CardBindingRecord {
            card_key: key.clone(),
            card_label: card_label_for(&card),
            hardware_id: auto.hardware_id.clone(),
            revision_id,
            stack_id: auto.stack_id.clone(),
            layout_mode: CardLayoutMode::KeepExisting,
            confirmed_at: now,
        };
        state.store.upsert_card_binding(&rec).map_err(map_host_err)?;
        let _ = persist_pack_state(&state, &rec.hardware_id, true, now);
        if let Some(st_id) = rec.stack_id.as_deref() {
            let _ = persist_pack_state(&state, st_id, true, now);
        }
        binding = Some(rec);
    }

    let needs_wizard = binding.is_none();

    Ok(CardDetectionResult {
        card_key: key,
        binding,
        candidates,
        needs_wizard,
    })
}

#[tauri::command(async)]
pub fn card_confirm_binding(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    card: String,
    hardware_id: String,
    revision_id: Option<String>,
    stack_id: Option<String>,
    layout_mode: CardLayoutMode,
) -> Result<TargetCardInspect, TauError> {
    let hw = find_hardware_pack(&hardware_id).ok_or_else(|| TauError {
        code: ErrorCode::NotFound,
        message: format!("Unknown hardware pack '{hardware_id}'."),
    })?;
    let clean_stack = stack_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let stack = match &clean_stack {
        Some(sid) => Some(find_stack_pack(sid).ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("Unknown software stack '{sid}'."),
        })?),
        None => None,
    };

    if let (Some(rev_id), Some(st)) = (revision_id.as_deref(), stack.as_ref())
        && let Some(rev) = hw.revisions.iter().find(|r| r.id == rev_id)
        && rev.incompatible_stacks.contains(&st.id)
    {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: format!(
                "Software stack '{}' is blocked on revision '{}' for brick safety.",
                st.name, rev.label
            ),
        });
    }

    let now = unix_now();
    persist_pack_state(&state, &hw.id, true, now)?;
    if let Some(st) = &stack {
        persist_pack_state(&state, &st.id, true, now)?;
    }

    let card_key = canonical_card_key(&card);
    let card_label = card_label_for(&card);

    let mut created_dirs = Vec::new();
    if layout_mode == CardLayoutMode::PreparedBlank {
        let _guard = begin_card_write(&app, &card)?;
        let stage = ApprovedTempRoot::new_in_system_temp("tau-card-prep").map_err(|e| TauError {
            code: ErrorCode::Io,
            message: e.to_string(),
        })?;
        created_dirs = execute_prepare_blank_card(Path::new(&card), &hw, stack.as_ref(), &stage)?;
    }

    let binding = CardBindingRecord {
        card_key,
        card_label: card_label.clone(),
        hardware_id: hw.id.clone(),
        revision_id: revision_id.clone(),
        stack_id: clean_stack.clone(),
        layout_mode,
        confirmed_at: now,
    };
    state
        .store
        .upsert_card_binding(&binding)
        .map_err(map_host_err)?;

    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("bind-{}-{now}", hw.id),
        kind: ActivityKind::CardTransfer,
        title: format!("Confirmed card as {}", hw.name),
        detail: if created_dirs.is_empty() {
            format!("Bound '{card_label}' to {}", hw.name)
        } else {
            format!(
                "Prepared {} folder(s) on '{card_label}' for {}",
                created_dirs.len(),
                hw.name
            )
        },
        target_device: match hw.id.as_str() {
            "analogue_pocket" => Some(DeviceKind::AnaloguePocket),
            "game_bub" => Some(DeviceKind::GameBub),
            _ => None,
        },
        card_label: Some(card_label),
        stage: DurabilityStage::Verified,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            verified_files: created_dirs.len() as u32,
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    Ok(inspect_descriptor_card(
        Path::new(&card),
        &hw,
        revision_id.as_deref(),
        stack.as_ref(),
    ))
}

#[tauri::command(async)]
pub fn card_inspect_target(
    state: tauri::State<'_, HostState>,
    card: String,
) -> Result<TargetCardInspect, TauError> {
    let key = canonical_card_key(&card);
    let binding = state.store.get_card_binding(&key).map_err(map_host_err)?;
    let hws = builtin_hardware_packs();
    let stacks = builtin_stack_packs();

    let (hw_id, rev_id, st_id) = if let Some(b) = binding {
        (b.hardware_id, b.revision_id, b.stack_id)
    } else {
        let ranked = rank_card_candidates(Path::new(&card), &hws, &stacks);
        if let Some(top) = ranked.first() {
            (top.hardware_id.clone(), None, top.stack_id.clone())
        } else {
            ("analogue_pocket".into(), None, None)
        }
    };

    let hw = find_hardware_pack(&hw_id).ok_or_else(|| TauError {
        code: ErrorCode::NotFound,
        message: format!("Unknown hardware pack '{hw_id}'."),
    })?;
    let stack = st_id.as_deref().and_then(find_stack_pack);
    Ok(inspect_descriptor_card(
        Path::new(&card),
        &hw,
        rev_id.as_deref(),
        stack.as_ref(),
    ))
}

#[tauri::command(async)]
pub fn card_list_bindings(
    state: tauri::State<'_, HostState>,
) -> Result<Vec<CardBindingRecord>, TauError> {
    state.store.list_card_bindings().map_err(map_host_err)
}

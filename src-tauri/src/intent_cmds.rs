//! Tauri W1 commands for queuing and auto-reconciling Offline Intents (`D-027`, `D-032`).
//!
//! Intents can be queued while a bound SD card is disconnected (or anytime) and are
//! automatically diffed when the card reconnects via `offline_intent_reconcile`.
//! Every mutation executes under the single W1 `begin_card_write` lock using
//! `ApprovedTempRoot`, SHA-256 verification, outside-card backups, and `ActivityRecord`.

use crate::{TauError, begin_card_write, host_cmds::HostState, install_backup_root};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::ErrorCode;
use tau_engine::{
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    identity,
    offline_intent::{
        IntentOpKind, IntentStatus, ObservedCardFile, ObservedHostFile, OfflineIntentRecord,
        ReconcileExecuteReport, ReconcilePlan, ReconcileVerdict, SyncPatchSpec,
        reconcile_offline_intents, sha256_file_if_exists, validate_intent_dest_rel,
    },
    patch,
    staging::ApprovedTempRoot,
};

static INTENT_SEQ: AtomicU64 = AtomicU64::new(1);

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

fn err(code: ErrorCode, msg: impl Into<String>) -> TauError {
    TauError {
        code,
        message: msg.into(),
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

fn copy_verified(src: &Path, dest: &Path, expected_sha: &str) -> Result<u64, TauError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = fs::copy(src, dest)?;
    fs::OpenOptions::new().write(true).open(dest)?.sync_all()?;
    let (ok, _, actual_sha) = sha256_file_if_exists(dest);
    if !ok || actual_sha.as_deref() != Some(expected_sha) {
        let _ = fs::remove_file(dest);
        return Err(err(
            ErrorCode::VerificationFailed,
            format!("SHA-256 verification failed writing {}", dest.display()),
        ));
    }
    Ok(bytes)
}

fn resolve_card_context(
    state: &HostState,
    card: &str,
) -> Result<(String, String, String), TauError> {
    let key = canonical_card_key(card);
    if key.is_empty() {
        return Err(err(ErrorCode::InvalidPathReference, "Empty card path."));
    }
    if let Some(b) = state.store.get_card_binding(&key).map_err(map_host_err)? {
        return Ok((b.card_key, b.card_label, b.hardware_id));
    }
    Ok((key, card_label_for(card), "analogue_pocket".into()))
}

fn build_reconcile_plan(state: &HostState, card: &str) -> Result<ReconcilePlan, TauError> {
    let (card_key, card_label, hardware_id) = resolve_card_context(state, card)?;
    let queued = state
        .store
        .list_offline_intents(Some(&card_key), Some(IntentStatus::Queued))
        .map_err(map_host_err)?;

    let card_root = Path::new(card);
    let mut observed_card: BTreeMap<String, ObservedCardFile> = BTreeMap::new();
    let mut observed_host: BTreeMap<String, ObservedHostFile> = BTreeMap::new();

    for intent in &queued {
        if !observed_card.contains_key(&intent.dest_rel_path) {
            let full = card_root.join(&intent.dest_rel_path);
            let (exists, bytes, sha256) = sha256_file_if_exists(&full);
            observed_card.insert(
                intent.dest_rel_path.clone(),
                ObservedCardFile {
                    rel_path: intent.dest_rel_path.clone(),
                    exists,
                    bytes,
                    sha256,
                },
            );
        }
        if let Some(src) = &intent.source_path
            && !observed_host.contains_key(src)
        {
            let (exists, bytes, sha256) = sha256_file_if_exists(Path::new(src));
            observed_host.insert(
                src.clone(),
                ObservedHostFile {
                    path: src.clone(),
                    exists,
                    bytes,
                    sha256,
                },
            );
        }
        if let Some(spec) = &intent.patch_spec {
            for step in &spec.steps {
                if !observed_host.contains_key(&step.patch_path) {
                    let (exists, bytes, sha256) =
                        sha256_file_if_exists(Path::new(&step.patch_path));
                    observed_host.insert(
                        step.patch_path.clone(),
                        ObservedHostFile {
                            path: step.patch_path.clone(),
                            exists,
                            bytes,
                            sha256,
                        },
                    );
                }
            }
        }
    }

    Ok(reconcile_offline_intents(
        &card_key,
        &card_label,
        &hardware_id,
        &queued,
        &observed_card,
        &observed_host,
    ))
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn offline_intent_queue(
    state: tauri::State<'_, HostState>,
    card_key: String,
    card_label: String,
    target_id: String,
    op_kind: IntentOpKind,
    title: String,
    source_path: Option<String>,
    dest_rel_path: String,
    patch_spec: Option<SyncPatchSpec>,
) -> Result<OfflineIntentRecord, TauError> {
    let clean_dest =
        validate_intent_dest_rel(&dest_rel_path).map_err(|m| err(ErrorCode::InvalidPathReference, m))?;
    let canon_card = canonical_card_key(&card_key);
    if canon_card.is_empty() {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "Select a bound card before queuing an offline intent.",
        ));
    }

    let clean_source = source_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let expected_source_sha256 = match op_kind {
        IntentOpKind::CopyToCard | IntentOpKind::PatchAndCopyToCard | IntentOpKind::SyncSave => {
            let src = clean_source.as_deref().ok_or_else(|| {
                err(
                    ErrorCode::InvalidPathReference,
                    "A host source path is required to queue a copy, patch-on-sync, or save sync.",
                )
            })?;
            let (exists, _, sha) = sha256_file_if_exists(Path::new(src));
            if !exists {
                return Err(err(
                    ErrorCode::NotFound,
                    format!("Host file does not exist: {src}"),
                ));
            }
            sha
        }
        IntentOpKind::RemoveFromCard => None,
    };

    let normalized_patch_spec = if op_kind == IntentOpKind::PatchAndCopyToCard {
        let mut spec = patch_spec.ok_or_else(|| {
            err(
                ErrorCode::InvalidPathReference,
                "A patch specification is required for patch-on-sync intents.",
            )
        })?;
        if spec.steps.is_empty() {
            return Err(err(
                ErrorCode::InvalidPathReference,
                "Add at least one patch step before queuing patch-on-sync.",
            ));
        }
        let base_src = clean_source.as_deref().unwrap_or("");
        let base_bytes = fs::read(Path::new(base_src))?;
        let base_name = Path::new(base_src)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("rom.bin");
        let mut loaded: Vec<(Vec<u8>, String, patch::HeaderMode)> =
            Vec::with_capacity(spec.steps.len());
        for (idx, step) in spec.steps.iter_mut().enumerate() {
            step.patch_path = step.patch_path.trim().to_string();
            let p = Path::new(&step.patch_path);
            if !p.is_file() {
                return Err(err(
                    ErrorCode::NotFound,
                    format!("Patch file not found: {}", step.patch_path),
                ));
            }
            if step.patch_name.trim().is_empty() {
                step.patch_name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("patch_{}", idx + 1));
            }
            let p_bytes = fs::read(p)?;
            step.patch_sha256 = Some(identity::compute_identity(&p_bytes, None).raw_sha256);
            loaded.push((p_bytes, step.patch_name.clone(), step.header_mode));
        }
        let refs: Vec<(&[u8], &str, patch::HeaderMode)> = loaded
            .iter()
            .map(|(b, n, m)| (b.as_slice(), n.as_str(), *m))
            .collect();
        let (patched_bytes, _) =
            patch::apply_patch_chain(&base_bytes, base_name, &refs).map_err(|e| err(ErrorCode::Io, e.0))?;
        let out_id = identity::compute_identity(&patched_bytes, None);
        spec.expected_output_crc32 = Some(out_id.raw_crc32);
        spec.expected_output_sha256 = Some(out_id.raw_sha256);
        spec.expected_output_bytes = Some(patched_bytes.len() as u64);
        Some(spec)
    } else {
        None
    };

    let card_mounted = Path::new(&canon_card).is_dir();
    let expected_card_sha256 = if card_mounted {
        let card_dest = Path::new(&canon_card).join(&clean_dest);
        let (card_exists, _, card_sha) = sha256_file_if_exists(&card_dest);
        if op_kind == IntentOpKind::RemoveFromCard && !card_exists {
            return Err(err(
                ErrorCode::NotFound,
                format!("File is already absent on the card: {clean_dest}"),
            ));
        }
        card_sha
    } else {
        None
    };

    let now = unix_now();
    let seq = INTENT_SEQ.fetch_add(1, Ordering::Relaxed);
    let rec = OfflineIntentRecord {
        id: format!("intent-{now}-{seq}"),
        card_key: canon_card,
        card_label: if card_label.trim().is_empty() {
            card_label_for(&card_key)
        } else {
            card_label.trim().to_string()
        },
        target_id: if target_id.trim().is_empty() {
            "analogue_pocket".into()
        } else {
            target_id.trim().to_string()
        },
        op_kind,
        title: if title.trim().is_empty() {
            clean_dest.clone()
        } else {
            title.trim().to_string()
        },
        source_path: clean_source,
        dest_rel_path: clean_dest,
        expected_source_sha256,
        expected_card_sha256,
        patch_spec: normalized_patch_spec,
        status: IntentStatus::Queued,
        created_at: now,
        updated_at: now,
    };

    state
        .store
        .upsert_offline_intent(&rec)
        .map_err(map_host_err)?;
    Ok(rec)
}

#[tauri::command(async)]
pub fn offline_intent_list(
    state: tauri::State<'_, HostState>,
    card_key: Option<String>,
    include_history: Option<bool>,
) -> Result<Vec<OfflineIntentRecord>, TauError> {
    let key_owned = card_key
        .as_deref()
        .map(canonical_card_key)
        .filter(|s| !s.is_empty());
    let status_filter = if include_history.unwrap_or(false) {
        None
    } else {
        Some(IntentStatus::Queued)
    };
    state
        .store
        .list_offline_intents(key_owned.as_deref(), status_filter)
        .map_err(map_host_err)
}

#[tauri::command(async)]
pub fn offline_intent_dismiss(
    state: tauri::State<'_, HostState>,
    id: String,
) -> Result<bool, TauError> {
    state
        .store
        .set_offline_intent_status(id.trim(), IntentStatus::Dismissed)
        .map_err(map_host_err)
}

#[tauri::command(async)]
pub fn offline_intent_reconcile(
    state: tauri::State<'_, HostState>,
    card: String,
) -> Result<ReconcilePlan, TauError> {
    build_reconcile_plan(&state, &card)
}

#[tauri::command(async)]
pub fn offline_intent_execute(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    card: String,
    confirmation: String,
    include_conflicts: bool,
    intent_ids: Option<Vec<String>>,
) -> Result<ReconcileExecuteReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let plan = build_reconcile_plan(&state, &card)?;
    if plan.plan_id != confirmation {
        return Err(err(
            ErrorCode::ConfirmationMismatch,
            "Card or host files changed after reconciliation preview was built; review again.",
        ));
    }

    let filter_set: Option<BTreeSet<String>> = intent_ids.map(|v| v.into_iter().collect());
    let selected = |id: &str| filter_set.as_ref().is_none_or(|s| s.contains(id));

    let backup_root = install_backup_root(&app)?;
    let short_id = &plan.plan_id[..plan.plan_id.len().min(12)];
    let backup_dir: PathBuf = backup_root.join("offline-intent").join(short_id);
    let mut created_backup = false;

    let stage = ApprovedTempRoot::new_in_system_temp("tau-offline-intent")
        .map_err(|e| err(ErrorCode::Io, e.to_string()))?;
    let card_root = Path::new(&card);

    let mut applied = 0usize;
    let mut already_satisfied = 0usize;
    let mut skipped = 0usize;
    let mut bytes_written = 0u64;

    for (idx, item) in plan.items.iter().enumerate() {
        if !selected(&item.intent.id) {
            skipped += 1;
            continue;
        }
        match item.verdict {
            ReconcileVerdict::AlreadySatisfied => {
                let _ = state
                    .store
                    .set_offline_intent_status(&item.intent.id, IntentStatus::Applied);
                already_satisfied += 1;
            }
            ReconcileVerdict::BlockedMissingSource => {
                skipped += 1;
            }
            ReconcileVerdict::DriftConflict if !include_conflicts => {
                skipped += 1;
            }
            ReconcileVerdict::Ready | ReconcileVerdict::DriftConflict => {
                let card_dest = card_root.join(&item.intent.dest_rel_path);
                if let (true, _, Some(old_sha)) = sha256_file_if_exists(&card_dest) {
                    let bak_dest = backup_dir.join(&item.intent.dest_rel_path);
                    copy_verified(&card_dest, &bak_dest, &old_sha)?;
                    created_backup = true;
                }

                match item.intent.op_kind {
                    IntentOpKind::RemoveFromCard => {
                        if card_dest.exists() {
                            fs::remove_file(&card_dest)?;
                        }
                    }
                    IntentOpKind::CopyToCard | IntentOpKind::SyncSave => {
                        let Some(src_path) = item.intent.source_path.as_deref() else {
                            skipped += 1;
                            continue;
                        };
                        let Some(host_sha) = item.host_sha256_now.as_deref() else {
                            skipped += 1;
                            continue;
                        };
                        let staged = stage
                            .resolve_rel(Path::new(&format!("item-{idx}.bin")))
                            .map_err(|e| err(ErrorCode::Io, e.to_string()))?;
                        let copied_bytes = copy_verified(Path::new(src_path), &staged, host_sha)?;
                        copy_verified(&staged, &card_dest, host_sha)?;
                        bytes_written += copied_bytes;
                    }
                    IntentOpKind::PatchAndCopyToCard => {
                        let Some(src_path) = item.intent.source_path.as_deref() else {
                            skipped += 1;
                            continue;
                        };
                        let Some(spec) = item.intent.patch_spec.as_ref() else {
                            skipped += 1;
                            continue;
                        };
                        let base_bytes = fs::read(Path::new(src_path))?;
                        let base_name = Path::new(src_path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("rom.bin");
                        let mut loaded: Vec<(Vec<u8>, String, patch::HeaderMode)> =
                            Vec::with_capacity(spec.steps.len());
                        for step in &spec.steps {
                            let p_bytes = fs::read(Path::new(&step.patch_path))?;
                            loaded.push((p_bytes, step.patch_name.clone(), step.header_mode));
                        }
                        let refs: Vec<(&[u8], &str, patch::HeaderMode)> = loaded
                            .iter()
                            .map(|(b, n, m)| (b.as_slice(), n.as_str(), *m))
                            .collect();
                        let (patched_bytes, _) = patch::apply_patch_chain(&base_bytes, base_name, &refs)
                            .map_err(|e| err(ErrorCode::Io, e.0))?;
                        let actual_sha = identity::compute_identity(&patched_bytes, None).raw_sha256;
                        if !include_conflicts
                            && let Some(expected_out) = spec.expected_output_sha256.as_deref()
                            && expected_out != actual_sha
                        {
                            return Err(err(
                                ErrorCode::VerificationFailed,
                                format!(
                                    "Patched output SHA-256 drifted for {}; review before writing.",
                                    item.intent.title
                                ),
                            ));
                        }
                        let staged = stage
                            .resolve_rel(Path::new(&format!("patched-{idx}.bin")))
                            .map_err(|e| err(ErrorCode::Io, e.to_string()))?;
                        fs::write(&staged, &patched_bytes)?;
                        fs::OpenOptions::new().write(true).open(&staged)?.sync_all()?;
                        copy_verified(&staged, &card_dest, &actual_sha)?;
                        bytes_written += patched_bytes.len() as u64;
                    }
                }
                let _ = state
                    .store
                    .set_offline_intent_status(&item.intent.id, IntentStatus::Applied);
                applied += 1;
            }
        }
    }

    let now = unix_now();
    let activity_id = format!("intent-reconcile-{}-{now}", short_id);
    let _ = state.store.activity_upsert(&ActivityRecord {
        id: activity_id.clone(),
        kind: ActivityKind::LibrarySync,
        title: format!("Reconciled offline intents for {}", plan.card_label),
        detail: format!(
            "{applied} applied, {already_satisfied} already up to date, {skipped} skipped"
        ),
        target_device: None,
        card_label: Some(plan.card_label.clone()),
        stage: DurabilityStage::SafeToEject,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            bytes_written,
            verified_files: u32::try_from(applied).unwrap_or(u32::MAX),
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    Ok(ReconcileExecuteReport {
        applied,
        already_satisfied,
        skipped,
        bytes_written,
        backup_dir: created_backup.then(|| backup_dir.to_string_lossy().into_owned()),
        activity_id,
    })
}

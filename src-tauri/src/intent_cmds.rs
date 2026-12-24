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
use tau_core::{ErrorCode, storage::check_capacity};
use tau_engine::{
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    identity,
    offline_intent::{
        IntentOpKind, IntentStatus, ObservedCardFile, ObservedHostFile, OfflineIntentRecord,
        ReconcileExecuteReport, ReconcileItem, ReconcilePlan, ReconcileVerdict, SyncPatchSpec,
        reconcile_offline_intents, sha256_file_if_exists, validate_intent_dest_rel,
    },
    patch,
    staging::ApprovedTempRoot,
};
use tau_providers::transfer;

/// Kept free on the card for its own bookkeeping.
const SPACE_MARGIN: u64 = 16 * 1024 * 1024;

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

/// The most free space a run needs at any moment: each new file lies beside the one it replaces until it is complete.
/// The tracks a `.cue` or `.gdi` needs, to go to the card beside it. Their ids start with the disc's, so they are sent and dismissed with it.
pub(crate) fn disc_parts(disc: &OfflineIntentRecord) -> Vec<OfflineIntentRecord> {
    let Some(source) = disc.source_path.as_deref().map(Path::new) else {
        return Vec::new();
    };
    let (Some(folder), Some(name)) = (source.parent(), source.file_name().and_then(|n| n.to_str()))
    else {
        return Vec::new();
    };
    if disc.op_kind != IntentOpKind::CopyToCard {
        return Vec::new();
    }
    let dest_folder = disc.dest_rel_path.rsplit_once('/').map_or("", |(dir, _)| dir);
    tau_providers::discs::parts_of(folder, name)
        .into_iter()
        .enumerate()
        .filter_map(|(i, part)| {
            let dest = format!("{dest_folder}/{}", part.rel_path);
            let from = folder.join(&part.rel_path);
            Some(OfflineIntentRecord {
                id: format!("{}{PART}{}", disc.id, i + 1),
                title: part.rel_path,
                dest_rel_path: validate_intent_dest_rel(dest.trim_start_matches('/')).ok()?,
                expected_source_sha256: sha256_file_if_exists(&from).2,
                source_path: Some(from.to_string_lossy().into_owned()),
                expected_card_sha256: Path::new(&disc.card_key)
                    .is_dir()
                    .then(|| sha256_file_if_exists(&Path::new(&disc.card_key).join(dest.trim_start_matches('/'))).2)
                    .flatten(),
                ..disc.clone()
            })
        })
        .collect()
}

const PART: &str = "-part-";

/// The disc a queued track belongs to, or the item itself.
fn disc_id(id: &str) -> &str {
    id.split_once(PART).map_or(id, |(disc, _)| disc)
}

fn space_needed(steps: &[(u64, u64)]) -> u64 {
    let (mut used, mut peak) = (0i128, 0i128);
    for (new, old) in steps {
        peak = peak.max(used + i128::from(*new));
        used += i128::from(*new) - i128::from(*old);
    }
    u64::try_from(peak).unwrap_or(0)
}

/// Keeps a copy of a card file outside the card before it is replaced or removed. An earlier copy is never overwritten.
fn back_up(card_file: &Path, dest: &Path) -> Result<(), TauError> {
    let (Some(folder), Some(name)) = (dest.parent(), dest.file_name()) else {
        return Err(err(ErrorCode::InvalidPathReference, "No backup folder."));
    };
    transfer::copy_into(card_file, folder, &name.to_string_lossy())?;
    Ok(())
}

/// Carries out one queued change. The card's file is backed up first, and a new one takes its name only once complete.
/// `None` when the entry lacks what it needs.
fn apply_item(
    item: &ReconcileItem,
    card_root: &Path,
    backup_dir: &Path,
    stage: &ApprovedTempRoot,
    include_conflicts: bool,
    backed_up: &mut bool,
) -> Result<Option<u64>, TauError> {
    let intent = &item.intent;
    let dest = card_root.join(&intent.dest_rel_path);
    // What to write, and its fingerprint; nothing for a removal.
    let new: Option<(PathBuf, String)> = match intent.op_kind {
        IntentOpKind::RemoveFromCard => None,
        IntentOpKind::CopyToCard | IntentOpKind::SyncSave => {
            let (Some(source), Some(sha)) = (&intent.source_path, &item.host_sha256_now) else {
                return Ok(None);
            };
            Some((PathBuf::from(source), sha.clone()))
        }
        IntentOpKind::PatchAndCopyToCard => {
            let (Some(source), Some(spec)) = (&intent.source_path, &intent.patch_spec) else {
                return Ok(None);
            };
            let base = Path::new(source);
            let base_bytes = fs::read(base)?;
            let base_name = base.file_name().and_then(|s| s.to_str()).unwrap_or("rom.bin");
            let patches = spec
                .steps
                .iter()
                .map(|step| Ok((fs::read(&step.patch_path)?, step)))
                .collect::<Result<Vec<_>, TauError>>()?;
            let refs: Vec<(&[u8], &str, patch::HeaderMode)> = patches
                .iter()
                .map(|(b, step)| (b.as_slice(), step.patch_name.as_str(), step.header_mode))
                .collect();
            let (patched, _) = patch::apply_patch_chain(&base_bytes, base_name, &refs)
                .map_err(|e| err(ErrorCode::Io, e.0))?;
            let sha = identity::compute_identity(&patched, None).raw_sha256;
            if !include_conflicts
                && spec.expected_output_sha256.as_ref().is_some_and(|expected| *expected != sha)
            {
                return Err(err(
                    ErrorCode::VerificationFailed,
                    "the patched game is not the one you reviewed. Queue it again.",
                ));
            }
            let staged = stage
                .resolve_rel(Path::new("patched.bin"))
                .map_err(|e| err(ErrorCode::Io, e.to_string()))?;
            fs::write(&staged, &patched)?;
            Some((staged, sha))
        }
    };
    if dest.is_file() {
        back_up(&dest, &backup_dir.join(&intent.dest_rel_path))?;
        *backed_up = true;
    }
    match new {
        Some((source, sha)) => Ok(Some(transfer::copy_over(&source, &dest, &sha)?)),
        None => {
            if dest.exists() {
                fs::remove_file(&dest)?;
            }
            Ok(Some(0))
        }
    }
}

/// What to tell someone whose send stopped partway.
fn stopped_message(title: &str, why: &str, applied: usize, backup: Option<&str>) -> String {
    let done = match applied {
        0 => "Nothing before it was changed".to_string(),
        1 => "1 change before it is done".to_string(),
        n => format!("{n} changes before it are done"),
    };
    let kept = backup.map_or_else(String::new, |b| format!(" Files that were replaced or removed are kept in {b}."));
    format!("Stopped at {title}: {why} {done}. The rest is still waiting, so you can try again.{kept}")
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
    for part in disc_parts(&rec) {
        state.store.upsert_offline_intent(&part).map_err(map_host_err)?;
    }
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
    let id = id.trim();
    let queued = state
        .store
        .list_offline_intents(None, Some(IntentStatus::Queued))
        .map_err(map_host_err)?;
    for part in queued.iter().filter(|q| q.id != id && disc_id(&q.id) == id) {
        state
            .store
            .set_offline_intent_status(&part.id, IntentStatus::Dismissed)
            .map_err(map_host_err)?;
    }
    state
        .store
        .set_offline_intent_status(id, IntentStatus::Dismissed)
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
    let selected = |id: &str| filter_set.as_ref().is_none_or(|s| s.contains(id) || s.contains(disc_id(id)));

    let backup_root = install_backup_root(&app)?;
    let short_id = &plan.plan_id[..plan.plan_id.len().min(12)];
    let backup_dir: PathBuf = backup_root.join("offline-intent").join(short_id);
    let mut created_backup = false;

    let stage = ApprovedTempRoot::new_in_system_temp("tau-offline-intent")
        .map_err(|e| err(ErrorCode::Io, e.to_string()))?;
    let card_root = Path::new(&card);

    let runs = |item: &ReconcileItem| {
        selected(&item.intent.id)
            && match item.verdict {
                ReconcileVerdict::Ready => true,
                ReconcileVerdict::DriftConflict => include_conflicts,
                _ => false,
            }
    };
    let size = |path: &Path| fs::metadata(path).map_or(0, |m| m.len());
    let steps: Vec<(u64, u64)> = plan
        .items
        .iter()
        .filter(|item| runs(item))
        .map(|item| {
            let intent = &item.intent;
            let new = match (&intent.op_kind, &intent.source_path) {
                (IntentOpKind::RemoveFromCard, _) | (_, None) => 0,
                (_, Some(source)) => intent
                    .patch_spec
                    .as_ref()
                    .and_then(|s| s.expected_output_bytes)
                    .unwrap_or_else(|| size(Path::new(source))),
            };
            (new, size(&card_root.join(&intent.dest_rel_path)))
        })
        .collect();
    let needed = space_needed(&steps);
    // A card that cannot be measured is not refused.
    if needed > 0 && check_capacity(card_root, needed, SPACE_MARGIN).is_ok_and(|c| !c.fits) {
        return Err(err(
            ErrorCode::InsufficientSpace,
            "There is not enough free space on the card. Nothing was changed.",
        ));
    }

    let mut applied = 0usize;
    let mut already_satisfied = 0usize;
    let mut skipped = 0usize;
    let mut bytes_written = 0u64;
    let mut stopped: Option<(String, TauError)> = None;

    for item in &plan.items {
        if selected(&item.intent.id) && item.verdict == ReconcileVerdict::AlreadySatisfied {
            let _ = state
                .store
                .set_offline_intent_status(&item.intent.id, IntentStatus::Applied);
            already_satisfied += 1;
            continue;
        }
        if !runs(item) {
            skipped += 1;
            continue;
        }
        match apply_item(item, card_root, &backup_dir, &stage, include_conflicts, &mut created_backup) {
            Ok(Some(bytes)) => {
                let _ = state
                    .store
                    .set_offline_intent_status(&item.intent.id, IntentStatus::Applied);
                applied += 1;
                bytes_written += bytes;
            }
            Ok(None) => skipped += 1,
            Err(e) => {
                stopped = Some((item.intent.title.clone(), e));
                break;
            }
        }
    }
    let backup = created_backup.then(|| backup_dir.to_string_lossy().into_owned());

    let now = unix_now();
    let activity_id = format!("intent-reconcile-{}-{now}", short_id);
    let failure = stopped
        .as_ref()
        .map(|(title, e)| stopped_message(title, &e.message, applied, backup.as_deref()));
    let _ = state.store.activity_upsert(&ActivityRecord {
        id: activity_id.clone(),
        kind: ActivityKind::LibrarySync,
        title: if failure.is_some() {
            format!("Stopped partway: {}", plan.card_label)
        } else {
            format!("Reconciled offline intents for {}", plan.card_label)
        },
        detail: failure.clone().unwrap_or_else(|| {
            format!("{applied} applied, {already_satisfied} already up to date, {skipped} skipped")
        }),
        target_device: None,
        card_label: Some(plan.card_label.clone()),
        stage: if failure.is_some() { DurabilityStage::NeedsRecovery } else { DurabilityStage::SafeToEject },
        status: if failure.is_some() { ActivityStatus::Failed } else { ActivityStatus::Completed },
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: failure.clone(),
        evidence: DurabilityEvidence {
            backup_path: backup.clone(),
            bytes_written,
            verified_files: u32::try_from(applied).unwrap_or(u32::MAX),
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    if let (Some((_, e)), Some(message)) = (stopped, failure) {
        return Err(TauError { code: e.code, message });
    }

    Ok(ReconcileExecuteReport {
        applied,
        already_satisfied,
        skipped,
        bytes_written,
        backup_dir: backup,
        activity_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        root: ApprovedTempRoot,
        stage: ApprovedTempRoot,
    }

    impl Bench {
        fn new() -> Self {
            let root = ApprovedTempRoot::new_in_system_temp("send").unwrap();
            for d in ["card", "library"] {
                fs::create_dir_all(root.path().join(d)).unwrap();
            }
            Self { root, stage: ApprovedTempRoot::new_in_system_temp("send-stage").unwrap() }
        }

        fn item(&self, op: IntentOpKind, name: &str, text: &str) -> ReconcileItem {
            let source = self.root.path().join("library").join(name);
            fs::write(&source, text).unwrap();
            ReconcileItem {
                intent: OfflineIntentRecord {
                    id: name.into(),
                    card_key: "card".into(),
                    card_label: "Card".into(),
                    target_id: "analogue_pocket".into(),
                    op_kind: op,
                    title: name.into(),
                    source_path: Some(source.to_string_lossy().into_owned()),
                    dest_rel_path: format!("Assets/gb/common/{name}"),
                    expected_source_sha256: None,
                    expected_card_sha256: None,
                    patch_spec: None,
                    status: IntentStatus::Queued,
                    created_at: 0,
                    updated_at: 0,
                },
                verdict: ReconcileVerdict::Ready,
                reason: String::new(),
                bytes_delta: 0,
                card_sha256_now: None,
                host_sha256_now: sha256_file_if_exists(&source).2,
            }
        }

        fn run(&self, item: &ReconcileItem, backed_up: &mut bool) -> Result<Option<u64>, TauError> {
            let (card, kept) = (self.root.path().join("card"), self.root.path().join("kept"));
            apply_item(item, &card, &kept, &self.stage, false, backed_up)
        }

        fn read(&self, rel: &str) -> Option<String> {
            fs::read_to_string(self.root.path().join(rel)).ok()
        }
    }

    #[test]
    fn a_replaced_file_is_kept_and_an_interrupted_copy_leaves_the_old_one_whole() {
        let bench = Bench::new();
        let on_card = "card/Assets/gb/common/Game.gb";
        let mut backed_up = false;
        assert_eq!(bench.run(&bench.item(IntentOpKind::CopyToCard, "Game.gb", "one"), &mut backed_up).unwrap(), Some(3));
        assert!(!backed_up, "nothing was there to keep");

        // The source is not what was reviewed any more, so the copy is not taken.
        let mut changed = bench.item(IntentOpKind::CopyToCard, "Game.gb", "two");
        changed.host_sha256_now = Some("another fingerprint".into());
        assert!(bench.run(&changed, &mut backed_up).is_err());
        assert_eq!(bench.read(on_card).as_deref(), Some("one"));
        let folder = bench.root.path().join("card/Assets/gb/common");
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1, "no part file is left");

        bench.run(&bench.item(IntentOpKind::CopyToCard, "Game.gb", "two"), &mut backed_up).unwrap();
        assert_eq!(bench.read(on_card).as_deref(), Some("two"));
        assert!(backed_up);
        assert_eq!(bench.read("kept/Assets/gb/common/Game.gb").as_deref(), Some("one"));

        bench.run(&bench.item(IntentOpKind::RemoveFromCard, "Game.gb", "two"), &mut backed_up).unwrap();
        assert_eq!(bench.read(on_card), None);
        assert_eq!(bench.read("kept/Assets/gb/common/Game (2).gb").as_deref(), Some("two"));
        assert_eq!(bench.read("kept/Assets/gb/common/Game.gb").as_deref(), Some("one"), "the first copy stays");
    }

    #[test]
    fn a_disc_takes_its_tracks_to_the_same_folder() {
        let b = Bench::new();
        let track = b.root.path().join("library/Game (Track 1).bin");
        fs::write(&track, "data").unwrap();
        let cue = b.item(IntentOpKind::CopyToCard, "Game.cue", "FILE \"game (track 1).bin\" BINARY\n");
        let parts = disc_parts(&cue.intent);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].dest_rel_path, "Assets/gb/common/Game (Track 1).bin");
        assert_eq!(parts[0].source_path.as_deref().map(Path::new), Some(track.as_path()));
        assert!(parts[0].expected_source_sha256.is_some());
        assert_eq!(disc_id(&parts[0].id), cue.intent.id);
        assert_eq!(disc_id("intent-1-2"), "intent-1-2");

        assert!(disc_parts(&b.item(IntentOpKind::CopyToCard, "Mario.gb", "game").intent).is_empty());
        assert!(disc_parts(&b.item(IntentOpKind::PatchAndCopyToCard, "Game.cue", "FILE \"Game (Track 1).bin\" BINARY").intent).is_empty());
    }

    #[test]
    fn a_missing_backup_place_stops_before_the_card_is_touched() {
        let bench = Bench::new();
        let mut backed_up = false;
        bench.run(&bench.item(IntentOpKind::CopyToCard, "Game.gb", "one"), &mut backed_up).unwrap();
        fs::write(bench.root.path().join("kept"), "a file where the folder should go").unwrap();
        assert!(bench.run(&bench.item(IntentOpKind::CopyToCard, "Game.gb", "two"), &mut backed_up).is_err());
        assert!(!backed_up);
        assert_eq!(bench.read("card/Assets/gb/common/Game.gb").as_deref(), Some("one"));
    }

    #[test]
    fn space_counts_the_new_file_beside_the_old_one() {
        assert_eq!(space_needed(&[]), 0);
        assert_eq!(space_needed(&[(10, 10)]), 10, "a replacement still needs room for the new file");
        assert_eq!(space_needed(&[(10, 10), (4, 0)]), 10);
        assert_eq!(space_needed(&[(0, 100), (50, 0)]), 0, "a removal first makes the room");
        assert_eq!(space_needed(&[(50, 0), (0, 100)]), 50);
    }

    #[test]
    fn a_stopped_send_says_what_is_done_and_where_the_old_files_are() {
        let said = stopped_message("Zelda", "The card is gone.", 2, Some("/backups/x"));
        assert!(said.contains("Stopped at Zelda") && said.contains("2 changes before it are done"));
        assert!(said.contains("kept in /backups/x"));
        assert!(!stopped_message("Zelda", "x", 0, None).contains("kept in"));
    }
}

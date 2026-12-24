//! Tauri W1 commands for queuing and auto-reconciling Offline Intents (`D-027`, `D-032`).
//!
//! Intents can be queued while a bound SD card is disconnected (or anytime) and are
//! automatically diffed when the card reconnects via `offline_intent_reconcile`.
//! Every mutation executes under the single W1 `begin_card_write` lock using
//! `ApprovedTempRoot`, SHA-256 verification, outside-card backups, and `ActivityRecord`.

use crate::{
    JobRegistry, TauError, begin_card_write, cards, host_cmds::HostState, install_backup_root,
    known_files::KnownFiles, with_job,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::{ErrorCode, Progress, ProgressObserver, Stage, storage::check_capacity};
use tau_engine::{
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    identity,
    offline_intent::{
        IntentOpKind, IntentRequest, IntentStatus, ObservedCardFile, ObservedHostFile, OfflineIntentRecord,
        ReconcileExecuteReport, ReconcileItem, ReconcilePlan, ReconcileVerdict, SyncPatchSpec,
        meant_for, reconcile_offline_intents, validate_intent_dest_rel,
    },
    patch,
    staging::ApprovedTempRoot,
};
use tau_host::store::{CardFile, CardRecord};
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

/// The most free space a run needs at any moment: each new file lies beside the one it replaces until it is complete.
/// The tracks a `.cue` or `.gdi` needs, to go to the card beside it. Their ids start with the disc's, so they are sent and dismissed with it.
fn disc_parts(disc: &OfflineIntentRecord, known: &mut KnownFiles<'_>) -> Vec<OfflineIntentRecord> {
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
            let dest = validate_intent_dest_rel(dest.trim_start_matches('/')).ok()?;
            Some(OfflineIntentRecord {
                id: format!("{}{PART}{}", disc.id, i + 1),
                title: part.rel_path,
                expected_source_sha256: known.here(&from).2,
                source_path: Some(from.to_string_lossy().into_owned()),
                expected_card_sha256: known.on_card(&dest).2,
                dest_rel_path: dest,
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

/// The bytes written, and what is on the card now where that is remembered.
type Done = (u64, Option<CardFile>);

/// Carries out one queued change. The card's file is backed up first, and a new one takes its name only once complete.
/// `None` when the entry lacks what it needs, or the file on the card is not the one that was reviewed.
fn apply_item(
    item: &ReconcileItem,
    card_root: &Path,
    backup_dir: &Path,
    stage: &ApprovedTempRoot,
    include_conflicts: bool,
    backed_up: &mut bool,
    known: &mut KnownFiles<'_>,
) -> Result<Option<Done>, TauError> {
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
        // What is remembered decides what to propose; what is replaced or removed is looked at again (safety rule 14).
        if known.on_card_now(&intent.dest_rel_path).2 != item.card_sha256_now {
            return Ok(None);
        }
        back_up(&dest, &backup_dir.join(&intent.dest_rel_path))?;
        *backed_up = true;
    }
    match new {
        Some((source, sha)) => {
            let bytes = transfer::copy_over(&source, &dest, &sha)?;
            let now_there = known.sent(&intent.dest_rel_path, &sha).map(|file| match intent.op_kind {
                // A save is the player's, not something Omega put there.
                IntentOpKind::SyncSave => CardFile { sent_sha256: None, sent_at: None, ..file },
                _ => file,
            });
            Ok(Some((bytes, now_there)))
        }
        None => {
            if dest.exists() {
                fs::remove_file(&dest)?;
            }
            known.gone(&intent.dest_rel_path);
            Ok(Some((0, None)))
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

pub(crate) fn build_reconcile_plan(
    state: &HostState,
    card: &CardRecord,
    known: &mut KnownFiles<'_>,
    progress: &mut Watch<'_>,
) -> Result<ReconcilePlan, TauError> {
    let queued = state
        .store
        .list_offline_intents(None, Some(IntentStatus::Queued))
        .map_err(map_host_err)?;
    let (queued, unsure) = meant_for(&cards::seen(card), queued);
    let hardware_id = card
        .binding
        .as_ref()
        .map_or("analogue_pocket", |b| b.hardware_id.as_str());

    let mut observed_card: BTreeMap<String, ObservedCardFile> = BTreeMap::new();
    let mut observed_host: BTreeMap<String, ObservedHostFile> = BTreeMap::new();
    for (i, intent) in queued.iter().enumerate() {
        tell(progress, Stage::Hashing, i, queued.len(), &intent.title)?;
        if !observed_card.contains_key(&intent.dest_rel_path) {
            let (exists, bytes, sha256) = known.on_card(&intent.dest_rel_path);
            let rel_path = intent.dest_rel_path.clone();
            observed_card.insert(rel_path.clone(), ObservedCardFile { rel_path, exists, bytes, sha256 });
        }
        let patches = intent.patch_spec.iter().flat_map(|spec| &spec.steps).map(|step| &step.patch_path);
        for path in intent.source_path.iter().chain(patches) {
            if !observed_host.contains_key(path) {
                let (exists, bytes, sha256) = known.here(Path::new(path));
                observed_host.insert(path.clone(), ObservedHostFile { path: path.clone(), exists, bytes, sha256 });
            }
        }
    }
    known.save();

    Ok(ReconcilePlan {
        unsure,
        ..reconcile_offline_intents(&card.path, &card.label, hardware_id, &queued, &observed_card, &observed_host)
    })
}

type Watch<'a> = Option<&'a mut dyn ProgressObserver>;

/// Reports what is being done; an error when the user pressed Stop.
fn tell(progress: &mut Watch<'_>, stage: Stage, done: usize, total: usize, what: &str) -> Result<(), TauError> {
    let step = Progress { stage, done: done as u64, total: total as u64, path: Some(what.to_string()) };
    if progress.as_mut().is_none_or(|p| p.report(step)) {
        Ok(())
    } else {
        Err(err(ErrorCode::Cancelled, "Stopped."))
    }
}

/// The patched game is made once now, so the user knows what will be sent and a bad patch shows at once.
fn check_patch(base: &Path, mut spec: SyncPatchSpec) -> Result<SyncPatchSpec, TauError> {
    if spec.steps.is_empty() {
        return Err(err(ErrorCode::InvalidPathReference, "Add at least one patch step before queuing patch-on-sync."));
    }
    let base_bytes = fs::read(base)?;
    let base_name = base.file_name().and_then(|s| s.to_str()).unwrap_or("rom.bin");
    let mut loaded: Vec<(Vec<u8>, String, patch::HeaderMode)> = Vec::with_capacity(spec.steps.len());
    for (idx, step) in spec.steps.iter_mut().enumerate() {
        step.patch_path = step.patch_path.trim().to_string();
        let p = Path::new(&step.patch_path);
        if !p.is_file() {
            return Err(err(ErrorCode::NotFound, format!("Patch file not found: {}", step.patch_path)));
        }
        if step.patch_name.trim().is_empty() {
            step.patch_name = p
                .file_name()
                .and_then(|s| s.to_str())
                .map_or_else(|| format!("patch_{}", idx + 1), ToString::to_string);
        }
        let bytes = fs::read(p)?;
        step.patch_sha256 = Some(identity::compute_identity(&bytes, None).raw_sha256);
        loaded.push((bytes, step.patch_name.clone(), step.header_mode));
    }
    let refs: Vec<(&[u8], &str, patch::HeaderMode)> =
        loaded.iter().map(|(b, n, m)| (b.as_slice(), n.as_str(), *m)).collect();
    let (patched, _) = patch::apply_patch_chain(&base_bytes, base_name, &refs).map_err(|e| err(ErrorCode::Io, e.0))?;
    let out = identity::compute_identity(&patched, None);
    spec.expected_output_crc32 = Some(out.raw_crc32);
    spec.expected_output_sha256 = Some(out.raw_sha256);
    spec.expected_output_bytes = Some(patched.len() as u64);
    Ok(spec)
}

/// Where changes are to go.
pub(crate) struct QueueFor<'a> {
    pub card_key: &'a str,
    pub card_label: &'a str,
    pub target_id: &'a str,
}

/// Puts changes on the waiting list, all or none. Gives back one entry for each request; the tracks of a disc are added
/// by themselves.
pub(crate) fn queue(
    state: &HostState,
    to: &QueueFor<'_>,
    requests: Vec<IntentRequest>,
    progress: &mut Watch<'_>,
) -> Result<Vec<OfflineIntentRecord>, TauError> {
    let path = cards::canonical_path(to.card_key);
    if path.is_empty() {
        return Err(err(ErrorCode::InvalidPathReference, "Select a bound card before queuing an offline intent."));
    }
    let card = if Path::new(&path).is_dir() { Some(cards::connected(state, &path)?) } else { None };
    let card_id = match &card {
        Some(card) => Some(card.id.clone()),
        None => cards::intended(state, &path)?,
    };
    queue_on(state, to, path, (card.as_ref(), card_id), requests, progress)
}

/// `card` is the connected card, if there is one, and the name of the card the changes are for, if that is known.
fn queue_on(
    state: &HostState,
    to: &QueueFor<'_>,
    path: String,
    (card, card_id): (Option<&CardRecord>, Option<String>),
    requests: Vec<IntentRequest>,
    progress: &mut Watch<'_>,
) -> Result<Vec<OfflineIntentRecord>, TauError> {
    let or = |text: &str, other: &str| if text.trim().is_empty() { other.to_string() } else { text.trim().to_string() };
    let (card_label, target_id) = (or(to.card_label, &cards::label_for(&path)), or(to.target_id, "analogue_pocket"));
    let mut known = KnownFiles::new(state, card)?;

    let now = unix_now();
    let total = requests.len();
    let (mut firsts, mut all) = (Vec::with_capacity(total), Vec::with_capacity(total));
    for (i, request) in requests.into_iter().enumerate() {
        tell(progress, Stage::Hashing, i, total, &request.title)?;
        let dest_rel_path = validate_intent_dest_rel(&request.dest_rel_path)
            .map_err(|m| err(ErrorCode::InvalidPathReference, m))?;
        let source_path = request.source_path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let removal = request.op_kind == IntentOpKind::RemoveFromCard;
        let expected_source_sha256 = if removal {
            None
        } else {
            let source = source_path.as_deref().ok_or_else(|| {
                err(
                    ErrorCode::InvalidPathReference,
                    "A host source path is required to queue a copy, patch-on-sync, or save sync.",
                )
            })?;
            let (exists, _, sha) = known.here(Path::new(source));
            if !exists {
                return Err(err(ErrorCode::NotFound, format!("Host file does not exist: {source}")));
            }
            sha
        };
        let patch_spec = if request.op_kind == IntentOpKind::PatchAndCopyToCard {
            let spec = request.patch_spec.ok_or_else(|| {
                err(ErrorCode::InvalidPathReference, "A patch specification is required for patch-on-sync intents.")
            })?;
            Some(check_patch(Path::new(source_path.as_deref().unwrap_or("")), spec)?)
        } else {
            None
        };
        let (on_card, _, expected_card_sha256) = known.on_card(&dest_rel_path);
        if removal && card.is_some() && !on_card {
            return Err(err(
                ErrorCode::NotFound,
                format!("File is already absent on the card: {dest_rel_path}"),
            ));
        }
        // What the user agreed to replace or remove, not what happens to be there now.
        let expected_card_sha256 = match request.card_sha256 {
            Some(agreed) => Some(agreed).filter(|sha| !sha.is_empty()),
            None => expected_card_sha256,
        };
        let rec = OfflineIntentRecord {
            id: format!("intent-{now}-{}", INTENT_SEQ.fetch_add(1, Ordering::Relaxed)),
            card_key: path.clone(),
            card_label: card_label.clone(),
            target_id: target_id.clone(),
            op_kind: request.op_kind,
            title: or(&request.title, &dest_rel_path),
            source_path,
            dest_rel_path,
            expected_source_sha256,
            expected_card_sha256,
            patch_spec,
            status: IntentStatus::Queued,
            created_at: now,
            updated_at: now,
            card_id: card_id.clone(),
        };
        all.push(rec.clone());
        all.extend(disc_parts(&rec, &mut known));
        firsts.push(rec);
    }
    known.save();

    // Two files cannot have one name. The same file twice (a track two discs share) is fine and goes once.
    let mut places: BTreeMap<String, &OfflineIntentRecord> = BTreeMap::new();
    let mut twice = BTreeSet::new();
    for rec in &all {
        let place = rec.dest_rel_path.to_lowercase();
        if let Some(first) = places.get(&place) {
            let same = first.op_kind == rec.op_kind
                && first.expected_source_sha256 == rec.expected_source_sha256
                && first.patch_spec == rec.patch_spec;
            if !same {
                return Err(err(
                    ErrorCode::InvalidPathReference,
                    format!(
                        "{} and {} would both be {} on the card. Choose one of them.",
                        first.title, rec.title, rec.dest_rel_path
                    ),
                ));
            }
            twice.insert(rec.id.clone());
        } else {
            places.insert(place, rec);
        }
    }
    all.retain(|rec| !twice.contains(&rec.id));
    state.store.offline_intents_queue(&all).map_err(map_host_err)?;
    Ok(firsts)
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
    let to = QueueFor { card_key: &card_key, card_label: &card_label, target_id: &target_id };
    let request = IntentRequest { op_kind, title, source_path, dest_rel_path, patch_spec, card_sha256: None };
    queue(&state, &to, vec![request], &mut None)?
        .pop()
        .ok_or_else(|| err(ErrorCode::Io, "Nothing was queued."))
}

/// Many changes for one card in one go, all or none.
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn offline_intent_queue_many(
    window: tauri::Window,
    jobs: tauri::State<'_, JobRegistry>,
    state: tauri::State<'_, HostState>,
    card_key: String,
    card_label: String,
    target_id: String,
    requests: Vec<IntentRequest>,
    job_id: String,
) -> Result<Vec<OfflineIntentRecord>, TauError> {
    let to = QueueFor { card_key: &card_key, card_label: &card_label, target_id: &target_id };
    with_job(&window, &jobs, job_id, |progress| queue(&state, &to, requests, progress))
}

#[tauri::command(async)]
pub fn offline_intent_list(
    state: tauri::State<'_, HostState>,
    card_key: Option<String>,
    include_history: Option<bool>,
) -> Result<Vec<OfflineIntentRecord>, TauError> {
    let key_owned = card_key
        .as_deref()
        .map(cards::canonical_path)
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
    let card = cards::connected(&state, &card)?;
    build_reconcile_plan(&state, &card, &mut KnownFiles::new(&state, Some(&card))?, &mut None)
}

/// The answer to "Is this the same card?" for changes Omega could not place: they are for the connected card, or they go
/// on waiting for another one.
#[tauri::command(async)]
pub fn offline_intent_same_card(
    state: tauri::State<'_, HostState>,
    card: String,
    ids: Vec<String>,
    same: bool,
) -> Result<(), TauError> {
    let known = cards::connected(&state, &card)?;
    if same {
        return state
            .store
            .offline_intents_are_for(&ids, &known.id, &known.path)
            .map_err(map_host_err);
    }
    cards::declined(&state, &known)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn offline_intent_execute(
    app: tauri::AppHandle,
    window: tauri::Window,
    jobs: tauri::State<'_, JobRegistry>,
    state: tauri::State<'_, HostState>,
    card: String,
    confirmation: String,
    include_conflicts: bool,
    intent_ids: Option<Vec<String>>,
    job_id: Option<String>,
) -> Result<ReconcileExecuteReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let card = cards::connected(&state, &card)?;
    let backup_root = install_backup_root(&app)?;
    let what = Send { confirmation, include_conflicts, intent_ids };
    with_job(&window, &jobs, job_id.unwrap_or_default(), |progress| {
        send(&state, &card, what, &backup_root, progress)
    })
}

/// What the user agreed to send.
pub(crate) struct Send {
    pub confirmation: String,
    pub include_conflicts: bool,
    pub intent_ids: Option<Vec<String>>,
}

/// Carries out the waiting changes the user agreed to. Stop is heeded between two files, so the one being written is
/// always finished; what was not done goes on waiting.
pub(crate) fn send(
    state: &HostState,
    card: &CardRecord,
    Send { confirmation, include_conflicts, intent_ids }: Send,
    backup_root: &Path,
    progress: &mut Watch<'_>,
) -> Result<ReconcileExecuteReport, TauError> {
    let mut known = KnownFiles::new(state, Some(card))?;
    let plan = build_reconcile_plan(state, card, &mut known, progress)?;
    if plan.plan_id != confirmation {
        return Err(err(
            ErrorCode::ConfirmationMismatch,
            "Card or host files changed after reconciliation preview was built; review again.",
        ));
    }

    let filter_set: Option<BTreeSet<String>> = intent_ids.map(|v| v.into_iter().collect());
    let selected = |id: &str| filter_set.as_ref().is_none_or(|s| s.contains(id) || s.contains(disc_id(id)));

    let short_id = &plan.plan_id[..plan.plan_id.len().min(12)];
    let backup_dir: PathBuf = backup_root.join("offline-intent").join(short_id);
    let mut created_backup = false;

    let stage = ApprovedTempRoot::new_in_system_temp("tau-offline-intent")
        .map_err(|e| err(ErrorCode::Io, e.to_string()))?;
    let card_root = Path::new(&card.path);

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
    let mut by_user = false;

    let selected: Vec<&ReconcileItem> = plan.items.iter().filter(|item| selected(&item.intent.id)).collect();
    for (i, item) in selected.iter().enumerate() {
        if tell(progress, Stage::Copying, i, selected.len(), &item.intent.title).is_err() {
            by_user = true;
            break;
        }
        if item.verdict == ReconcileVerdict::AlreadySatisfied {
            let _ = state.store.set_offline_intent_status(&item.intent.id, IntentStatus::Applied);
            already_satisfied += 1;
            continue;
        }
        if !runs(item) {
            skipped += 1;
            continue;
        }
        match apply_item(item, card_root, &backup_dir, &stage, include_conflicts, &mut created_backup, &mut known) {
            Ok(Some((bytes, now_there))) => {
                let (id, rel) = (&item.intent.id, &item.intent.dest_rel_path);
                let _ = state.store.offline_intent_done(id, &card.id, rel, now_there.as_ref());
                applied += 1;
                bytes_written += bytes;
            }
            Ok(None) => skipped += 1,
            Err(e) => {
                if let Some(source) = &item.intent.source_path {
                    known.doubt(Path::new(source));
                }
                stopped = Some((item.intent.title.clone(), e));
                break;
            }
        }
    }
    known.save();
    let backup = created_backup.then(|| backup_dir.to_string_lossy().into_owned());

    let now = unix_now();
    let activity_id = format!("intent-reconcile-{}-{now}", short_id);
    let failure = stopped
        .as_ref()
        .map(|(title, e)| stopped_message(title, &e.message, applied, backup.as_deref()));
    let _ = state.store.activity_upsert(&ActivityRecord {
        id: activity_id.clone(),
        kind: ActivityKind::LibrarySync,
        title: if failure.is_some() || by_user {
            format!("Stopped partway: {}", plan.card_label)
        } else {
            format!("Sent to {}", plan.card_label)
        },
        detail: failure.clone().unwrap_or_else(|| {
            let done = format!("{applied} sent, {already_satisfied} already there, {skipped} skipped");
            if by_user { format!("You stopped it: {done}. The rest is still waiting.") } else { done }
        }),
        target_device: None,
        card_label: Some(plan.card_label.clone()),
        stage: if failure.is_some() { DurabilityStage::NeedsRecovery } else { DurabilityStage::SafeToEject },
        status: match (&failure, by_user) {
            (Some(_), _) => ActivityStatus::Failed,
            (None, true) => ActivityStatus::Cancelled,
            (None, false) => ActivityStatus::Completed,
        },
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
        stopped: by_user,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tau_engine::{library_source::LibrarySourceConfig, offline_intent::sha256_file_if_exists};
    use tau_host::HostStore;

    struct Bench {
        root: ApprovedTempRoot,
        stage: ApprovedTempRoot,
        state: HostState,
        card: CardRecord,
    }

    impl Bench {
        fn new() -> Self {
            let root = ApprovedTempRoot::new_in_system_temp("send").unwrap();
            for d in ["card", "library"] {
                fs::create_dir_all(root.path().join(d)).unwrap();
            }
            let state = HostState::new(HostStore::open_in_memory().unwrap());
            let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
                "id": "s", "kind": "local_vault", "name": "Games",
                "location": root.path().join("library").to_string_lossy(), "enabled": true,
                "capabilities": {"offline_available": true, "supports_collections": false,
                    "supports_saves_sync": false, "requires_auth": false}
            }))
            .unwrap();
            state.store.library_source_upsert(&source).unwrap();
            // The card's path is what the test says, and its name is not that of the disk the test runs on.
            let path = cards::canonical_path(&root.path().join("card").to_string_lossy());
            let card = cards::connected_as(&state, path, "one".into()).unwrap();
            Self { root, stage: ApprovedTempRoot::new_in_system_temp("send-stage").unwrap(), state, card }
        }

        /// Writes a library file last changed `ago` seconds ago.
        fn put(&self, name: &str, text: &str, ago: u64) -> String {
            let path = self.root.path().join("library").join(name);
            fs::write(&path, text).unwrap();
            let when = SystemTime::now() - Duration::from_secs(ago);
            fs::File::options().write(true).open(&path).unwrap().set_modified(when).unwrap();
            path.to_string_lossy().into_owned()
        }

        fn copy(&self, name: &str, text: &str) -> IntentRequest {
            IntentRequest {
                op_kind: IntentOpKind::CopyToCard,
                title: name.into(),
                source_path: Some(self.put(name, text, 100)),
                dest_rel_path: format!("Assets/gb/common/{name}"),
                patch_spec: None,
                card_sha256: None,
            }
        }

        fn remove(name: &str) -> IntentRequest {
            IntentRequest {
                op_kind: IntentOpKind::RemoveFromCard,
                title: name.into(),
                source_path: None,
                dest_rel_path: format!("Assets/gb/common/{name}"),
                patch_spec: None,
                card_sha256: None,
            }
        }

        /// As the command does, but for the test's card whatever disk it is on.
        fn queue(&self, requests: Vec<IntentRequest>) -> Result<usize, TauError> {
            let to = QueueFor { card_key: &self.card.path, card_label: "Card", target_id: "analogue_pocket" };
            let card = (Some(&self.card), Some(self.card.id.clone()));
            let recs = queue_on(&self.state, &to, self.card.path.clone(), card, requests, &mut None)?;
            Ok(recs.len())
        }

        fn waiting(&self) -> Vec<OfflineIntentRecord> {
            self.state.store.list_offline_intents(None, Some(IntentStatus::Queued)).unwrap()
        }

        fn plan(&self) -> ReconcilePlan {
            let mut known = KnownFiles::new(&self.state, Some(&self.card)).unwrap();
            build_reconcile_plan(&self.state, &self.card, &mut known, &mut None).unwrap()
        }

        /// Sends what the plan shows, stopping before file number `stop_at`.
        fn send(&self, plan: &ReconcilePlan, stop_at: Option<u64>) -> Result<ReconcileExecuteReport, TauError> {
            let mut watch = |p: Progress| p.stage != Stage::Copying || Some(p.done) != stop_at;
            let what = Send { confirmation: plan.plan_id.clone(), include_conflicts: false, intent_ids: None };
            send(&self.state, &self.card, what, &self.root.path().join("kept"), &mut Some(&mut watch))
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
                    card_id: None,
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
            let mut known = KnownFiles::new(&self.state, Some(&self.card)).unwrap();
            let mut item = item.clone();
            item.card_sha256_now = known.on_card(&item.intent.dest_rel_path).2;
            Ok(apply_item(&item, &card, &kept, &self.stage, false, backed_up, &mut known)?.map(|(bytes, _)| bytes))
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
        let mut known = KnownFiles::new(&b.state, None).unwrap();
        let parts = disc_parts(&cue.intent, &mut known);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].dest_rel_path, "Assets/gb/common/Game (Track 1).bin");
        assert_eq!(parts[0].source_path.as_deref().map(Path::new), Some(track.as_path()));
        assert!(parts[0].expected_source_sha256.is_some());
        assert_eq!(disc_id(&parts[0].id), cue.intent.id);
        assert_eq!(disc_id("intent-1-2"), "intent-1-2");

        assert!(disc_parts(&b.item(IntentOpKind::CopyToCard, "Mario.gb", "game").intent, &mut known).is_empty());
        assert!(disc_parts(&b.item(IntentOpKind::PatchAndCopyToCard, "Game.cue", "FILE \"Game (Track 1).bin\" BINARY").intent, &mut known).is_empty());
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

    #[test]
    fn a_stopped_send_finishes_its_file_and_the_rest_goes_on_waiting() {
        let b = Bench::new();
        let games: Vec<_> = (0..5).map(|n| b.copy(&format!("{n}.gb"), &format!("game {n}"))).collect();
        assert_eq!(b.queue(games).unwrap(), 5);
        let report = b.send(&b.plan(), Some(2)).unwrap();
        assert!(report.stopped);
        assert_eq!((report.applied, b.waiting().len()), (2, 3));
        assert_eq!(b.read("card/Assets/gb/common/1.gb").as_deref(), Some("game 1"));
        assert_eq!(b.read("card/Assets/gb/common/2.gb"), None);
        let report = b.send(&b.plan(), None).unwrap();
        assert!(!report.stopped);
        assert_eq!((report.applied, b.waiting().len()), (3, 0));
        let sent = b.state.store.card_files("one").unwrap();
        assert_eq!(sent.len(), 5);
        assert!(sent.values().all(|f| f.sent_sha256.as_ref() == Some(&f.sha256)));
    }

    #[test]
    fn a_file_changed_on_the_card_after_it_was_remembered_is_not_replaced_or_removed() {
        let b = Bench::new();
        b.queue(vec![b.copy("A.gb", "one"), b.copy("B.gb", "one")]).unwrap();
        b.send(&b.plan(), None).unwrap();
        let on_card = b.root.path().join("card/Assets/gb/common");
        let old = SystemTime::now() - Duration::from_secs(500);
        let date = |name: &str| fs::File::options().write(true).open(on_card.join(name)).unwrap().set_modified(old).unwrap();
        date("A.gb");
        date("B.gb");
        b.queue(vec![b.copy("A.gb", "second"), Bench::remove("B.gb")]).unwrap();
        let plan = b.plan();
        assert_eq!(plan.ready_count, 2);
        // The size and date say nothing happened.
        for name in ["A.gb", "B.gb"] {
            fs::write(on_card.join(name), "eno").unwrap();
            date(name);
        }
        let report = b.send(&plan, None).unwrap();
        assert_eq!((report.applied, report.skipped), (0, 2));
        assert_eq!(b.read("card/Assets/gb/common/A.gb").as_deref(), Some("eno"));
        assert_eq!(b.read("card/Assets/gb/common/B.gb").as_deref(), Some("eno"));
        assert_eq!(b.plan().conflict_count, 2, "now it shows");
    }

    #[test]
    fn a_library_file_that_only_looks_unchanged_is_not_sent_as_something_else() {
        let b = Bench::new();
        b.queue(vec![b.copy("A.gb", "one")]).unwrap();
        let plan = b.plan();
        b.put("A.gb", "eno", 100);
        assert!(b.send(&plan, None).is_err());
        assert_eq!(b.read("card/Assets/gb/common/A.gb"), None);
        assert_eq!(b.waiting().len(), 1);
        assert_eq!(b.plan().conflict_count, 1, "read again, and it says that the file changed");
    }

    #[test]
    fn what_the_user_agreed_to_holds_when_the_card_changed_before_it_was_queued() {
        let b = Bench::new();
        fs::create_dir_all(b.root.path().join("card/Assets/gb/common")).unwrap();
        for name in ["A.gb", "B.gb", "C.gb"] {
            fs::write(b.root.path().join("card/Assets/gb/common").join(name), "new save").unwrap();
        }
        let agreed = |request: IntentRequest, sha: &str| IntentRequest { card_sha256: Some(sha.into()), ..request };
        // A was to replace another file, B to go where there was none, and C to remove another file.
        b.queue(vec![
            agreed(b.copy("A.gb", "one"), "something else"),
            agreed(b.copy("B.gb", "one"), ""),
            agreed(Bench::remove("C.gb"), "something else"),
        ])
        .unwrap();
        let plan = b.plan();
        assert_eq!((plan.ready_count, plan.conflict_count), (0, 3));
        assert_eq!(b.send(&plan, None).unwrap().skipped, 3);
        assert_eq!(b.read("card/Assets/gb/common/C.gb").as_deref(), Some("new save"));
    }

    #[test]
    fn two_games_with_one_name_are_refused_and_a_new_choice_takes_the_place_of_the_old() {
        let b = Bench::new();
        let mut other = b.copy("Other.gb", "other");
        other.dest_rel_path = "Assets/gb/common/a.GB".into();
        let refused = b.queue(vec![b.copy("A.gb", "one"), other.clone()]).unwrap_err();
        assert!(refused.message.contains("A.gb and Other.gb"), "{}", refused.message);
        assert!(b.waiting().is_empty(), "all or none");

        b.queue(vec![b.copy("A.gb", "one")]).unwrap();
        b.queue(vec![other]).unwrap();
        let waiting = b.waiting();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].title, "Other.gb");
    }

    /// Run by hand: `cargo test --release --locked thousands -- --ignored --nocapture`.
    #[test]
    #[ignore = "takes a while"]
    fn thousands_of_files() {
        let b = Bench::new();
        let games: Vec<_> = (0..5000).map(|n| b.copy(&format!("{n}.gb"), &format!("game {n}"))).collect();
        let timed = |what: &str, since: std::time::Instant| println!("{what}: {:.2?}", since.elapsed());
        let t = std::time::Instant::now();
        b.queue(games.clone()).unwrap();
        timed("queue", t);
        let t = std::time::Instant::now();
        let plan = b.plan();
        timed("review", t);
        let t = std::time::Instant::now();
        assert_eq!(b.send(&plan, Some(2500)).unwrap().applied, 2500);
        timed("send half", t);
        assert_eq!(b.send(&b.plan(), None).unwrap().applied, 2500);
        b.queue(games).unwrap();
        let t = std::time::Instant::now();
        assert_eq!(b.plan().satisfied_count, 5000);
        timed("review of what is there", t);
        let t = std::time::Instant::now();
        b.plan();
        timed("again", t);
    }
}

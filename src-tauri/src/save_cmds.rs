//! Tauri commands for dated copies of a core's saves on this computer (D-043). Thin: `tau_core::core_save_copies` does the work.
//! Backing up only reads the card; putting a copy back is a plan, then a confirmed, checked write under the card write lock.

use std::path::{Path, PathBuf};

use tau_core::core_save_copies::{
    self as copies, BackUpReport, RestorePlan, RestoreReport, SaveCopy, SaveLayout,
};
use tau_engine::{
    durability::{ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage},
    device::DeviceKind,
};

use crate::{TauError, begin_card_write, data_dir, gamebub_cmds, host_cmds::HostState, read_prefs};

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Where save copies go: the user's chosen backup folder, else a folder in the app's data directory.
fn copies_root(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(match read_prefs(app)?.backup_dir {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("saves"),
        _ => data_dir(app)?.join("save-copies"),
    })
}

fn card_name(card: &str) -> String {
    Path::new(card)
        .file_name()
        .map_or_else(|| card.to_string(), |n| n.to_string_lossy().into_owned())
}

/// How this card keeps saves, with the folder pinned for the core on a Game Bub card.
struct Layout {
    is_game_bub: bool,
    folder: Option<String>,
}

impl Layout {
    fn of(app: &tauri::AppHandle, card: &str, core_id: &str) -> Result<Self, TauError> {
        let is_game_bub = gamebub_cmds::card_detect_device(card.to_string()).device == Some(DeviceKind::GameBub);
        let folder = if is_game_bub { gamebub_cmds::pinned_folder(app, card, core_id)? } else { None };
        Ok(Self { is_game_bub, folder })
    }

    fn get(&self) -> SaveLayout<'_> {
        if self.is_game_bub {
            SaveLayout::GameBub { folder: self.folder.as_deref() }
        } else {
            SaveLayout::Pocket
        }
    }
}

/// Written down whether it worked or not: a restore that stopped partway must be findable afterwards.
fn record(
    state: &HostState,
    kind: ActivityKind,
    title: String,
    card: &str,
    now: i64,
    detail: String,
    stopped: Option<String>,
    evidence: DurabilityEvidence,
) {
    let failed = stopped.is_some();
    let _ = state.store.activity_upsert(&ActivityRecord {
        id: format!("saves-{}-{now}", if kind == ActivityKind::Backup { "copy" } else { "restore" }),
        kind,
        title,
        detail,
        target_device: None,
        card_label: Some(card_name(card)),
        stage: match (failed, kind) {
            (true, _) => DurabilityStage::NeedsRecovery,
            (false, ActivityKind::Backup) => DurabilityStage::Verified,
            (false, _) => DurabilityStage::SafeToEject,
        },
        status: if failed { ActivityStatus::Failed } else { ActivityStatus::Completed },
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: stopped,
        evidence: DurabilityEvidence { verified_at_unix: Some(now), host_verified_only: true, ..evidence },
    });
}

fn files(n: usize) -> String {
    if n == 1 { "1 save".into() } else { format!("{n} saves") }
}

/// The copies of one core's saves kept on this computer, newest first, from any card.
#[tauri::command(async)]
pub fn save_copies_list(app: tauri::AppHandle, core_id: String) -> Result<Vec<SaveCopy>, TauError> {
    Ok(copies::list(&copies_root(&app)?, Some(&core_id)))
}

/// Copies the core's saves and save states to this computer. Changes nothing on the card.
#[tauri::command(async)]
pub fn save_copies_back_up(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    card: String,
    core_id: String,
) -> Result<BackUpReport, TauError> {
    let layout = Layout::of(&app, &card, &core_id)?;
    let now = unix_now();
    let report = copies::back_up(Path::new(&card), &core_id, layout.get(), &card_name(&card), &copies_root(&app)?, now)?;
    if !report.already_backed_up {
        record(
            &state,
            ActivityKind::Backup,
            format!("Saves backed up · {core_id}"),
            &card,
            now,
            format!("{} copied to this computer", files(report.copy.files.len())),
            None,
            DurabilityEvidence {
                backup_path: Some(report.copy.folder.to_string_lossy().into_owned()),
                bytes_written: report.copy.total_bytes,
                verified_files: u32::try_from(report.copy.files.len()).unwrap_or(u32::MAX),
                ..DurabilityEvidence::default()
            },
        );
    }
    Ok(report)
}

/// What putting a copy back would do to each save on the card. Writes nothing.
#[tauri::command(async)]
pub fn save_copies_plan_restore(app: tauri::AppHandle, card: String, core_id: String, copy_id: String) -> Result<RestorePlan, TauError> {
    let layout = Layout::of(&app, &card, &core_id)?;
    copies::plan_restore(Path::new(&card), &core_id, layout.get(), &copies_root(&app)?, &copy_id)
}

/// Puts the chosen saves of the reviewed copy back. What they replace is copied to this computer first.
#[tauri::command(async)]
pub fn save_copies_restore(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    card: String,
    core_id: String,
    copy_id: String,
    files: Vec<String>,
    confirmation: String,
) -> Result<RestoreReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let layout = Layout::of(&app, &card, &core_id)?;
    let root = copies_root(&app)?;
    let now = unix_now();
    let report = copies::execute_restore(
        Path::new(&card),
        &core_id,
        layout.get(),
        &card_name(&card),
        &root,
        &copy_id,
        &files,
        &confirmation,
        now,
    )?;
    let written = report.added + report.replaced;
    record(
        &state,
        ActivityKind::Restore,
        format!("Saves put back · {core_id}"),
        &card,
        now,
        format!("{} put back, {} replaced", self::files(written), report.replaced),
        report.stopped.clone(),
        DurabilityEvidence {
            backup_path: report.before.as_ref().map(|c| c.folder.to_string_lossy().into_owned()),
            bytes_written: report.bytes_written,
            verified_files: u32::try_from(written).unwrap_or(u32::MAX),
            ..DurabilityEvidence::default()
        },
    );
    Ok(report)
}

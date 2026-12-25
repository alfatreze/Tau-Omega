// Tauri hands each command its arguments one by one (state, window, ids), so some commands are long by design.
#![allow(clippy::too_many_arguments)]

mod cacheflush;
mod device;
mod updates;
mod asset_cmds;
mod favorites_cmds;
mod artwork_cmds;
mod jotego_cmds;
mod bit_cmds;
mod game_art_cmds;
mod meter_preset_cmds;
mod convert_cmds;
mod core_cmds;
mod feedback_cmds;
mod gamebub_cmds;
mod firmware_cmds;
mod host_cmds;
mod intent_cmds;
mod m3_cmds;
mod save_cmds;
mod palette_cmds;
mod plugins;
mod profile_cmds;
mod system_cmds;
mod target_cmds;
mod vault_cmds;
mod cards;
mod known_files;
mod library_scan;
mod filetype_cmds;
mod gamedb_cmds;
mod import_cmds;
mod meter_bin_cmds;
mod meter_settings_cmds;
mod state_cmds;
mod manual_cmds;
mod marketplace_cmds;
mod omega_update;
mod skip_cmds;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tau_core::{compare::MediaComparison, ErrorCode, IndexStatus, ProgressObserver, TauError};
use tauri::{Emitter, Manager, State, Window};

// P1-1: with tau-core's optional `serde` feature enabled, most of this
// adapter's former hand-written DTOs are gone -- `TauError`, `Warning`,
// `PersistedSetting` and `MediaDifference` are returned to the front-end
// directly, since they now implement `Serialize` themselves. The views that
// remain (`CoreView`, `SyncPlanView`, `ComparisonView`, `PlaylistView`,
// `MediaScanView`, `TrackRow`/`LibraryScanView`) stay because they do real
// work a serde derive can't: `CoreView` turns `IndexStatus` into an English
// sentence and `TrackRow` picks friendly display fields out of `Entry::tags`
// (presentation, not a serde limitation); the others aggregate counts
// (`new_files`, `tracks`, `only_left`, ...) that are not fields stored on the
// engine type, only derivable from it. `find_problems` returns
// `tau_core::problems::Problem` directly -- it's already exactly the shape a
// front-end needs, no DTO layer earns its keep there.

#[derive(Serialize)]
struct CoreView { id: String, author: String, shortname: String, version: String, platform: String, platforms: Vec<String>, media_platform: String, platform_category: Option<String>, library_capable: bool, audio_formats: Vec<String>, index_status: String, tracks: Option<usize> }

/// One album's worth of `plan_sync`'s discovered `art_sidecars`: enough for
/// the Sync screen to list what would be written and to ask
/// `preview_art_sidecar` for a look at one of them, without sending every
/// track's own destination path across the boundary.
#[derive(Serialize, Clone)]
struct ArtSidecarPreviewView { folder: String, cover_source: String }
#[derive(Serialize)]
struct SyncPlanView { id: String, new_files: usize, updates: usize, unchanged: usize, bytes_to_write: u64, art_sidecars: usize, art_sidecar_previews: Vec<ArtSidecarPreviewView>, warnings: Vec<tau_core::Warning> }
#[derive(Serialize)]
struct ComparisonView {
    #[serde(flatten)]
    comparison: MediaComparison,
    only_left: usize,
    only_right: usize,
    different: usize,
    identical: usize,
}
#[derive(Serialize)]
struct PlaylistView { name: String, tracks: usize }
/// The Playlists page's own scan view: unlike `PlaylistView`, it needs each
/// playlist's tracks (as media-relative paths, to target rename/reorder/
/// import at a specific entry and to reorder in place) and `file` -- real
/// work `tau_core::Playlist` can't do itself, since it only stores `rel_ids`
/// (indices into a scan's own `entries`, meaningless once that scan is gone).
#[derive(Serialize)]
struct PlaylistDetailView { name: String, file: String, tracks: Vec<String> }
#[derive(Serialize)]
struct MediaScanView { playlists: Vec<PlaylistDetailView>, warnings: Vec<tau_core::Warning> }
/// One row for the Library screen's track table: friendly display fields
/// derived from `Entry::tags` (untouched original tag text, not the
/// ASCII-folded index encoding `build_index` produces) -- this is
/// presentation, same as `CoreView`'s status sentence, not a serde
/// limitation, so it stays a hand-written view.
#[derive(Serialize)]
struct TrackRow {
    rel: String,
    title: String,
    artist: String,
    album: String,
    secs: u16,
    format: &'static str,
}
fn track_row(entry: tau_core::Entry) -> TrackRow {
    let title = entry
        .tags
        .get("TIT2")
        .cloned()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            entry
                .file
                .rsplit_once('.')
                .map(|(stem, _)| stem.to_string())
                .unwrap_or_else(|| entry.file.clone())
        });
    let artist = entry
        .tags
        .get("TPE1")
        .or_else(|| entry.tags.get("TPE2"))
        .cloned()
        .unwrap_or_default();
    let album = entry.tags.get("TALB").cloned().unwrap_or_default();
    TrackRow {
        rel: entry.rel,
        title,
        artist,
        album,
        secs: entry.secs,
        format: if entry.fmt == 2 { "FLAC" } else { "MP3" },
    }
}
#[derive(Serialize)]
struct LibraryScanView { tracks: Vec<TrackRow>, playlists: Vec<PlaylistView>, warnings: Vec<tau_core::Warning> }

/// A serialisable mirror of `tau_core::Progress`, emitted as a `"tau://progress"`
/// window event so the front-end can show a live scan/copy indicator (P0-3).
#[derive(Serialize, Clone)]
struct ProgressEvent {
    job_id: String,
    stage: &'static str,
    done: u64,
    total: u64,
    path: Option<String>,
}

/// Cancellation flags for running jobs, keyed by a caller-chosen job id. A
/// front-end starts a job with a job id, then calls `cancel_job` with the same
/// id to stop it; the flag is checked once per progress tick (P0-3).
/// Commands now run off the window's main thread, so two could overlap. Card
/// writes must never: one at a time, and a second request is refused with a
/// clear message rather than queued silently behind a long copy.
static CARD_WRITE: Mutex<()> = Mutex::new(());

pub(crate) fn card_write_guard() -> Result<std::sync::MutexGuard<'static, ()>, TauError> {
    if omega_update::UPDATING.load(Ordering::SeqCst) {
        return Err(TauError { code: ErrorCode::Io, message: "Tau Omega is updating itself; try again in a moment".into() });
    }
    match CARD_WRITE.try_lock() {
        Ok(guard) => Ok(guard),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => Ok(poisoned.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => Err(TauError {
            code: ErrorCode::Io,
            message: "another change to a card is already running; wait for it to finish".into(),
        }),
    }
}

/// Held while a command writes to a card. When it ends, what the user should know about their favorites and play counts (they could
/// not follow the new library, and why) is sent to the window, whichever command it was.
pub(crate) struct CardWrite {
    app: tauri::AppHandle,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl Drop for CardWrite {
    fn drop(&mut self) {
        let notices = tau_core::user_state::card::take_notices();
        if !notices.is_empty() {
            let _ = self.app.emit("tau://card-notices", notices);
        }
    }
}

/// Takes the card write lock and, if the user chose to keep Spotlight off Pocket cards, makes sure the card holding
/// `path` carries the `.metadata_never_index` marker (best effort: a failure here never blocks the write itself).
pub(crate) fn begin_card_write(app: &tauri::AppHandle, path: &str) -> Result<CardWrite, TauError> {
    let guard = card_write_guard()?;
    if cfg!(target_os = "macos") && read_prefs(app).map(|p| p.card_marker == "on").unwrap_or(false) {
        let _ = tau_core::marker::ensure(Path::new(path));
    }
    Ok(CardWrite { app: app.clone(), _guard: guard })
}

#[derive(Serialize)]
struct MarkerStatus {
    setting: String,
    is_card: bool,
    present: bool,
    /// Spotlight is a macOS thing: nothing is offered elsewhere.
    applies: bool,
}

/// The Spotlight setting and whether the card holding `path` has the marker. Read-only.
#[tauri::command(async)]
fn card_marker_status(app: tauri::AppHandle, path: String) -> Result<MarkerStatus, TauError> {
    let present = tau_core::marker::is_present(Path::new(&path));
    Ok(MarkerStatus { setting: read_prefs(&app)?.card_marker, is_card: present.is_some(), present: present.unwrap_or(false), applies: cfg!(target_os = "macos") })
}

/// Saves the user's answer (`"on"`, `"off"`) and, for `"on"`, adds the marker to the card holding `path` now (the
/// user just agreed to this write).
#[tauri::command(async)]
fn set_card_marker(app: tauri::AppHandle, setting: String, path: Option<String>) -> Result<MarkerStatus, TauError> {
    if !matches!(setting.as_str(), "on" | "off") {
        return Err(TauError { code: ErrorCode::InvalidPathReference, message: "card_marker must be on or off".into() });
    }
    let mut prefs = read_prefs(&app)?;
    prefs.card_marker = setting.clone();
    let dir = config_dir(&app)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(PREFS_FILE), serde_json::to_vec_pretty(&prefs).map_err(|e| TauError { code: ErrorCode::Json, message: e.to_string() })?)?;
    if setting == "on"
        && let Some(path) = &path
    {
        let _write = card_write_guard()?;
        tau_core::marker::ensure(Path::new(path))?;
    }
    card_marker_status(app, path.unwrap_or_default())
}

/// Removes the marker from the card holding `path` (the user's explicit action; the setting is not changed).
#[tauri::command(async)]
fn remove_card_marker(app: tauri::AppHandle, path: String) -> Result<MarkerStatus, TauError> {
    {
        let _write = card_write_guard()?;
        tau_core::marker::remove(Path::new(&path))?;
    }
    card_marker_status(app, path)
}

#[derive(Default)]
struct JobRegistry(Mutex<HashMap<String, Arc<AtomicBool>>>);

#[tauri::command]
fn cancel_job(job_id: String, jobs: State<JobRegistry>) {
    if let Some(flag) = jobs.0.lock().unwrap().get(&job_id) {
        flag.store(true, Ordering::SeqCst);
    }
}

/// Builds a progress observer that emits `"tau://progress"` events on `window`
/// and asks the running call to stop once `cancelled` is set. Registers and
/// unregisters `job_id` in `jobs` so a matching `cancel_job` call can find it.
struct JobObserver<'a> {
    window: &'a Window,
    job_id: String,
    cancelled: Arc<AtomicBool>,
}
impl ProgressObserver for JobObserver<'_> {
    fn report(&mut self, progress: tau_core::Progress) -> bool {
        let _ = self.window.emit(
            "tau://progress",
            ProgressEvent {
                job_id: self.job_id.clone(),
                stage: match progress.stage {
                    tau_core::Stage::Scanning => "scanning",
                    tau_core::Stage::Hashing => "hashing",
                    tau_core::Stage::Copying => "copying",
                    tau_core::Stage::BuildingIndex => "building_index",
                    tau_core::Stage::Verifying => "verifying",
                    tau_core::Stage::Deleting => "deleting",
                    tau_core::Stage::Editing => "editing",
                    tau_core::Stage::Analysing => "analysing",
                    tau_core::Stage::Converting => "converting",
                    tau_core::Stage::Silence => "silence",
                },
                done: progress.done,
                total: progress.total,
                path: progress.path,
            },
        );
        !self.cancelled.load(Ordering::SeqCst)
    }
}

/// Registers a cancellable job under `job_id`, runs `body` with a progress
/// observer wired to `window`, then unregisters the job regardless of outcome.
fn with_job<T>(
    window: &Window,
    jobs: &JobRegistry,
    job_id: String,
    body: impl FnOnce(&mut Option<&mut dyn ProgressObserver>) -> Result<T, TauError>,
) -> Result<T, TauError> {
    let cancelled = Arc::new(AtomicBool::new(false));
    jobs.0.lock().unwrap().insert(job_id.clone(), cancelled.clone());
    let mut observer = JobObserver { window, job_id: job_id.clone(), cancelled };
    let mut observer: Option<&mut dyn ProgressObserver> = Some(&mut observer);
    let result = body(&mut observer);
    jobs.0.lock().unwrap().remove(&job_id);
    result
}

#[tauri::command(async)]
fn scan_library(path: String, job_id: String, window: Window, jobs: State<JobRegistry>) -> Result<LibraryScanView, TauError> {
    let scan = with_job(&window, &jobs, job_id, |progress| {
        tau_core::scan_dir_with_progress(Path::new(&path), true, progress)
    })?;
    Ok(LibraryScanView {
        tracks: scan.entries.into_iter().map(track_row).collect(),
        playlists: scan
            .playlists
            .into_iter()
            .map(|playlist| PlaylistView { name: playlist.name, tracks: playlist.rel_ids.len() })
            .collect(),
        warnings: scan.warnings,
    })
}

#[tauri::command(async)]
fn read_journal(path: String) -> Result<Value, TauError> {
    tau_core::journal::read_journal(path)
}

#[tauri::command(async)]
fn list_journals(dir: String) -> Result<Vec<tau_core::journal::JournalSummary>, TauError> {
    tau_core::journal::list_journals(dir)
}

const REPORTS_DIR_FILE: &str = "reports_dir.txt";

/// Where Tau Omega remembers the user's chosen reports directory: one small
/// text file in this app's own config directory (Tauri's per-OS location),
/// not a card or media root. Reading a config dir that does not exist yet
/// (a first run) is `Ok(None)`, not an error. See [`get_reports_dir`] for the
/// folder actually used.
fn configured_reports_dir(app: &tauri::AppHandle) -> Result<Option<String>, TauError> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?
        .join(REPORTS_DIR_FILE);
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents.trim().to_string()).filter(|c| !c.is_empty())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(TauError::from(error)),
    }
}

/// The folder every journal goes in: the folder the user chose in Settings, or
/// a default `reports` folder in the app's data directory. Always a real path,
/// so sync history works without any setup.
#[tauri::command(async)]
fn get_reports_dir(app: tauri::AppHandle) -> Result<Option<String>, TauError> {
    Ok(Some(resolved_reports_dir(&app)?.to_string_lossy().into_owned()))
}

#[tauri::command(async)]
fn set_reports_dir(app: tauri::AppHandle, path: String) -> Result<(), TauError> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(REPORTS_DIR_FILE), path.trim())?;
    Ok(())
}

const RECENT_CARDS_FILE: &str = "recent_cards.txt";
const RECENT_CARDS_MAX: usize = 8;

/// Cards this app has successfully opened before, most-recent-first, so the
/// Cards screen can offer them back on the next launch instead of the user
/// retyping a path -- one small text file in this app's config directory,
/// same convention as [`get_reports_dir`]. A card that no longer exists
/// (ejected, renamed) stays listed; the frontend decides how to handle that
/// when the user picks it, this command only remembers paths.
#[tauri::command(async)]
fn get_recent_cards(app: tauri::AppHandle) -> Result<Vec<String>, TauError> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?
        .join(RECENT_CARDS_FILE);
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(contents.lines().map(str::to_string).collect()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(TauError::from(error)),
    }
}

/// Records a successfully opened card: moves it to the front if already
/// remembered, otherwise prepends it, and caps the list at
/// [`RECENT_CARDS_MAX`] entries.
#[tauri::command(async)]
fn record_recent_card(app: tauri::AppHandle, path: String) -> Result<(), TauError> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?;
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(RECENT_CARDS_FILE);
    let path = path.trim().to_string();
    let mut recent: Vec<String> = match std::fs::read_to_string(&file) {
        Ok(contents) => contents.lines().map(str::to_string).collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(TauError::from(error)),
    };
    recent.retain(|existing| existing != &path);
    recent.insert(0, path);
    recent.truncate(RECENT_CARDS_MAX);
    std::fs::write(file, recent.join("\n"))?;
    Ok(())
}

/// Looks for mounted volumes that look like an Analogue Pocket card (a
/// top-level folder with both `Cores` and `Assets`). A cheap directory check
/// on the platform's usual mount locations (see `device::mounted_cards`), so
/// the front-end can poll it to notice a card or the Pocket being connected.
#[tauri::command(async)]
fn list_mounted_cards() -> Result<Vec<String>, TauError> {
    Ok(device::mounted_cards())
}

/// How a card is connected: the Pocket's own (slow) USB mode, a card reader,
/// or unknown when the OS will not say.
/// Where the space on a card goes: each Tau platform's media (one segment per
/// platform folder; cores sharing a platform share a segment) against everything
/// else. Names and sizes only, off the main thread, cancellable by job id.
#[tauri::command(async)]
fn card_breakdown(card: String, cores: Vec<tau_core::breakdown::CoreRef>, job_id: String, window: Window, jobs: State<JobRegistry>) -> Result<tau_core::breakdown::CardBreakdown, TauError> {
    with_job(&window, &jobs, job_id, |progress| tau_core::breakdown::card_breakdown(Path::new(&card), &cores, progress))
}

/// Unmounts and ejects a card so it is safe to unplug (flushes anything the OS
/// still holds). Refused while a card write is running, and holds the write
/// guard for its duration so none can start halfway through.
#[tauri::command(async)]
fn eject_card(path: String) -> Result<device::EjectResult, TauError> {
    let _write = card_write_guard()?;
    let tidied = tau_core::card_tidy::tidy_card(Path::new(&path));
    let mut result = device::eject(Path::new(&path));
    if result.ok && tidied.total() > 0 {
        result.message.push_str(&format!(" Removed {} macOS leftover file(s) from the card first.", tidied.total()));
    }
    Ok(result)
}

/// Whether read-backs after a write are checked against the device itself (true
/// where a cache evictor is registered) and how many evictions have failed.
#[derive(Serialize)]
struct ReadbackStatus {
    checks_the_device: bool,
    failed_evictions: u64,
}

#[tauri::command]
fn readback_status() -> ReadbackStatus {
    let (checks_the_device, failed_evictions) = tau_core::sync::readback_report();
    ReadbackStatus { checks_the_device, failed_evictions }
}

/// Forgets what the app remembers about the card holding this media root. Always safe: the next scan
/// simply reads the files again.
#[tauri::command(async)]
fn ledger_forget(media_root: String) -> bool {
    tau_core::ledger::clear(Path::new(&media_root))
}

#[tauri::command(async)]
fn detect_connection(path: String) -> device::ConnectionInfo {
    device::detect_connection(Path::new(&path))
}

const PREFS_FILE: &str = "workbench_prefs.json";

/// Library-workbench preferences, kept as one small JSON file in the app's
/// config directory (same convention as the other settings files).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Prefs {
    /// `"backup"` (copy removed files to `backup_dir` first), `"ask"` (ask
    /// each time) or `"none"` (just remove).
    remove_mode: String,
    /// User-chosen backup folder; `None` means the app's default folder.
    backup_dir: Option<String>,
    /// Whether the one-time "removals are staged and backed up" note was shown.
    remove_explained: bool,
    /// The user ticked "don't ask again" on the slow direct-connection alert.
    slow_alert_suppressed: bool,
    /// Last measured write speed per card name, in bytes per second.
    speeds: std::collections::BTreeMap<String, f64>,
    /// Manual "how is this card connected" override per card name.
    connections: std::collections::BTreeMap<String, String>,
    /// Sync history retention: keep at most this many entries (`0` = no limit).
    history_keep_last: usize,
    /// Sync history retention: delete entries older than this many days (`0` = no limit).
    history_keep_days: u64,
    /// Look for a newer Tau release on GitHub when the app starts (only the check; installing is always the user's action).
    check_updates: bool,
    /// The one-time note about what the update check sends was shown.
    update_notice_shown: bool,
    /// Keep macOS Spotlight from scanning Pocket cards: `"ask"` (not decided yet), `"on"` (add the marker file when
    /// writing to a card) or `"off"`.
    card_marker: String,
    /// Conversion of files the Pocket cannot play, and ReplayGain, for every sync.
    convert: tau_core::convert::ConvertSettings,
    /// Which Tau Omega builds the app follows for its own updates: `auto` (the channel of the running build), `stable`, `preview` or `dev`.
    omega_channel: String,
    /// Silence skipping: leading and trailing silence the player skips, measured at sync (on by default).
    trim: tau_core::trim::TrimSettings,
    /// Hand edits of skip silence, per media root: track path (relative to it) to edit.
    skip_edits: std::collections::BTreeMap<String, std::collections::BTreeMap<String, tau_core::trim::Override>>,
    /// Cores the Pocket cannot use (missing files, broken): `"ask"` (offer to disable them when a card is opened), `"auto"` (disable them without asking) or `"never"` (no suggestions).
    core_disable: String,
    /// Per card (its volume name), core ids the user wants left enabled and never suggested ("keep enabled", "don't remind me again").
    core_keep: std::collections::BTreeMap<String, Vec<String>>,
    /// The marketplace whose listing is shown (and checked for updates) when a core is distributed by several; a strictly newer
    /// version in another marketplace overrides it (`tau_core::catalog::merge_sources`).
    marketplace_default_source: String,
    /// Enabled community image packs shown when picking alternative platform/core artwork.
    enabled_image_packs: Vec<String>,
    /// Optional per-card + core pinned ROM folder for Game Bub (`card::core_id` -> card-relative path).
    gamebub_rom_folders: std::collections::BTreeMap<String, String>,
    /// Opt-in: keep Jotego platforms on the card showing clean names (`Platforms/jt*.json` only, never `Cores/`), re-applied after core installs.
    #[serde(default)]
    manage_jotego_names: bool,
    /// Test option: write the cue index even where a Tau core on the card cannot read it (that core then shows an empty library).
    #[serde(default)]
    force_cue_index: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            remove_mode: "backup".into(),
            backup_dir: None,
            remove_explained: false,
            slow_alert_suppressed: false,
            speeds: Default::default(),
            connections: Default::default(),
            history_keep_last: 100,
            history_keep_days: 365,
            check_updates: true,
            update_notice_shown: false,
            card_marker: "ask".into(),
            convert: tau_core::convert::ConvertSettings::product(),
            omega_channel: "auto".into(),
            // Skip silence is on by default: the numbers are only written next to the music; the player skips silence only when its own switch is on.
            trim: tau_core::trim::TrimSettings { enabled: true, ..Default::default() },
            skip_edits: Default::default(),
            core_disable: "ask".into(),
            core_keep: Default::default(),
            marketplace_default_source: tau_core::catalog::LIBRARY_SOURCE.into(),
            enabled_image_packs: vec![
                "spiritualized1997/openFPGA-Platform-Art-Set".into(),
                "dyreschlock/pocket-platform-images#home".into(),
            ],
            gamebub_rom_folders: Default::default(),
            manage_jotego_names: false,
            force_cue_index: false,
        }
    }
}

/// `Prefs` as the front-end sees them: the same fields plus the resolved
/// default folders, so the UI can always show a real path.
#[derive(Serialize)]
struct PrefsView {
    #[serde(flatten)]
    prefs: Prefs,
    default_backup_dir: String,
    reports_dir: String,
}

fn config_dir(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    app.path().app_config_dir().map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })
}
fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    app.path().app_data_dir().map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })
}
fn read_prefs(app: &tauri::AppHandle) -> Result<Prefs, TauError> {
    match std::fs::read(config_dir(app)?.join(PREFS_FILE)) {
        Ok(bytes) => {
            let mut prefs: Prefs = serde_json::from_slice(&bytes).unwrap_or_default();
            if prefs.omega_channel == "preview" {
                prefs.omega_channel = "experimental".into();
            }
            tau_core::trim::set_active(prefs.trim);
            tau_core::compat::set_force_cue_index(prefs.force_cue_index);
            for (root, edits) in &prefs.skip_edits {
                tau_core::trim::set_overrides(Path::new(root), edits.clone());
            }
            Ok(prefs)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Prefs::default()),
        Err(error) => Err(TauError::from(error)),
    }
}
/// The folder journals go in: the user's chosen reports directory if they set
/// one on the Jobs page, otherwise a folder in the app's own data directory.
fn resolved_reports_dir(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    if let Some(dir) = configured_reports_dir(app)? {
        return Ok(PathBuf::from(dir));
    }
    Ok(data_dir(app)?.join("reports"))
}
fn prefs_view(app: &tauri::AppHandle) -> Result<PrefsView, TauError> {
    Ok(PrefsView {
        prefs: read_prefs(app)?,
        default_backup_dir: data_dir(app)?.join("removed-backups").to_string_lossy().into_owned(),
        reports_dir: resolved_reports_dir(app)?.to_string_lossy().into_owned(),
    })
}

/// Release manifests (`tau-compat.json`) seen so far, kept so an install plan knows them even when offline.
fn manifest_cache(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(app.path().app_cache_dir().map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?.join("manifests"))
}

/// Whether a replaced core's saved settings may be carried to its successor (read-only; see `settings_migrate`).
#[tauri::command(async)]
fn plan_settings_migration(app: tauri::AppHandle, card: String, from_core: String, to_core: String) -> Result<tau_core::settings_migrate::MigrationPlan, TauError> {
    let docs = tau_core::release_check::load_cached(&manifest_cache(&app)?);
    tau_core::settings_migrate::plan(Path::new(&card), &from_core, &to_core, &docs)
}

#[tauri::command(async)]
fn execute_settings_migration(app: tauri::AppHandle, card: String, from_core: String, to_core: String, confirmation: String) -> Result<tau_core::settings_migrate::MigrationReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let docs = tau_core::release_check::load_cached(&manifest_cache(&app)?);
    let plan = tau_core::settings_migrate::plan(Path::new(&card), &from_core, &to_core, &docs)?;
    tau_core::settings_migrate::execute(&plan, &confirmation)
}

#[tauri::command(async)]
fn rollback_settings_migration(app: tauri::AppHandle, card: String, report: tau_core::settings_migrate::MigrationReport) -> Result<(), TauError> {
    let _write = begin_card_write(&app, &card)?;
    tau_core::settings_migrate::rollback(Path::new(&card), &report)
}

/// Looks for a newer Tau release on GitHub, comparing with the Tau core on `card` when one is given. Does nothing
/// (returns `None`) when the user turned the check off. Never downloads or installs anything.
#[tauri::command(async)]
fn update_check(app: tauri::AppHandle, card: Option<String>) -> Result<Option<tau_core::release_check::UpdateCheck>, TauError> {
    if !read_prefs(&app)?.check_updates {
        return Ok(None);
    }
    updates::check(card.as_deref(), &manifest_cache(&app)?)
}

/// Downloads the chosen zips of one release into the app's cache, verified against the release's checksums. Only
/// called when the user presses Update.
#[tauri::command(async)]
fn update_download(app: tauri::AppHandle, tag: String, names: Vec<String>) -> Result<Vec<updates::Downloaded>, TauError> {
    let cache = app.path().app_cache_dir().map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?;
    updates::download(&tag, &names, cache.join("updates"), &manifest_cache(&app)?)
}

/// The library's health (cheap, no tag scan) for the badge: present, valid, rooted at this core, files all there.
#[tauri::command(async)]
fn library_health(media_root: String) -> tau_core::refresh::IndexState {
    tau_core::refresh::index_state(Path::new(&media_root))
}

/// Plans cover files for the albums of one core's media folder that have none. Reads; writes nothing.
#[tauri::command(async)]
fn plan_cover_files(media_root: String) -> Result<tau_core::sync::CoverFilePlan, TauError> {
    tau_core::sync::plan_cover_files(Path::new(&media_root))
}

/// Writes a reviewed set of cover files and rebuilds the library index so the Pocket's details see them.
#[tauri::command(async)]
fn execute_cover_files(app: tauri::AppHandle, media_root: String, confirmation: String) -> Result<usize, TauError> {
    let _write = begin_card_write(&app, &media_root)?;
    let root = Path::new(&media_root);
    let plan = tau_core::sync::plan_cover_files(root)?;
    tau_core::sync::execute_cover_files(root, &plan, &confirmation)
}

/// Plans a library refresh of one core's media folder (`Assets/<platform>/common`). Reads tags; writes nothing.
#[tauri::command(async)]
fn plan_library_refresh(media_root: String) -> Result<tau_core::refresh::RefreshPlan, TauError> {
    tau_core::refresh::plan_refresh(Path::new(&media_root))
}

/// Runs a reviewed refresh: backs up what it replaces outside the card, renames, rewrites playlists, rebuilds and
/// verifies the index; rolls back by itself on any failure.
#[tauri::command(async)]
fn execute_library_refresh(app: tauri::AppHandle, media_root: String, confirmation: String) -> Result<tau_core::refresh::RefreshReport, TauError> {
    let _write = begin_card_write(&app, &media_root)?;
    let root = Path::new(&media_root);
    let plan = tau_core::refresh::plan_refresh(root)?;
    tau_core::refresh::execute_refresh(root, &plan, &confirmation, &refresh_backup_root(&app)?)
}

/// Undoes a refresh from its backup folder.
#[tauri::command(async)]
fn rollback_library_refresh(app: tauri::AppHandle, media_root: String, backup_dir: String) -> Result<(), TauError> {
    let _write = begin_card_write(&app, &media_root)?;
    tau_core::refresh::rollback_refresh(Path::new(&media_root), Path::new(&backup_dir))
}

fn refresh_backup_root(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(match read_prefs(app)?.backup_dir {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("refreshes"),
        _ => data_dir(app)?.join("refresh-backups"),
    })
}

/// Where artwork backups go when replacing Pocket `.bin` banners or icons.
pub(crate) fn artwork_backup_root(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(match read_prefs(app)?.backup_dir {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("artwork"),
        _ => data_dir(app)?.join("artwork-backups"),
    })
}

/// Where Jotego platform-name backups go (`originals/` + per-run session folders): the user's chosen backup folder, else the app's data directory.
pub(crate) fn jotego_backup_root(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(match read_prefs(app)?.backup_dir {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("jotego-names"),
        _ => data_dir(app)?.join("jotego-names-backups"),
    })
}

/// Where install backups go: the user's chosen backup folder, else a folder in the app's data directory.
fn install_backup_root(app: &tauri::AppHandle) -> Result<PathBuf, TauError> {
    Ok(match read_prefs(app)?.backup_dir {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("installs"),
        _ => data_dir(app)?.join("install-backups"),
    })
}

/// The running app's version, as its installer names it (`0.7.0-experimental.7`). The crates' own version is not it: a test build only sets this one.
pub(crate) fn omega_version(app: &tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Plans installing or updating a core package on a card: verdict, backups, cleanup, space, refusals. Writes nothing.
#[tauri::command(async)]
fn plan_core_update(app: tauri::AppHandle, zip: String, card: String, allow_downgrade: bool) -> Result<tau_core::install_plan::InstallPlan, TauError> {
    let docs = tau_core::release_check::manifests_for_install(&manifest_cache(&app)?, Path::new(&zip));
    tau_core::install_plan::plan(Path::new(&zip), Path::new(&card), &docs, allow_downgrade, &omega_version(&app))
}

/// Runs a reviewed install plan: verified backup outside the card, the writes, cleanup, the post-install check. Rolls
/// back by itself if a step fails.
#[tauri::command(async)]
fn execute_core_update(app: tauri::AppHandle, zip: String, card: String, allow_downgrade: bool, confirmation: String) -> Result<tau_core::install_exec::InstallReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    let (zip, card) = (Path::new(&zip), Path::new(&card));
    // The same manifests the plan was made with (so the confirmation token matches), unless the cache changed meanwhile.
    let docs = tau_core::release_check::manifests_for_install(&manifest_cache(&app)?, zip);
    let plan = tau_core::install_plan::plan(zip, card, &docs, allow_downgrade, &omega_version(&app))?;
    let report = tau_core::install_exec::execute(zip, card, &plan, &confirmation, &install_backup_root(&app)?, &docs)?;
    jotego_cmds::auto_reapply(&app, card);
    Ok(report)
}

/// Puts a card back as it was before an install, from that install's backup folder.
#[tauri::command(async)]
fn rollback_core_update(app: tauri::AppHandle, card: String, backup_dir: String) -> Result<tau_core::install_exec::RollbackReport, TauError> {
    let _write = begin_card_write(&app, &card)?;
    tau_core::install_exec::rollback(Path::new(&card), Path::new(&backup_dir))
}

#[tauri::command(async)]
fn get_prefs(app: tauri::AppHandle) -> Result<PrefsView, TauError> {
    prefs_view(&app)
}

#[tauri::command(async)]
fn set_prefs(app: tauri::AppHandle, prefs: Prefs) -> Result<PrefsView, TauError> {
    if !matches!(prefs.remove_mode.as_str(), "backup" | "ask" | "none") {
        return Err(TauError { code: ErrorCode::InvalidPathReference, message: "remove_mode must be backup, ask or none".into() });
    }
    if !matches!(
        prefs.omega_channel.as_str(),
        "auto" | "stable" | "experimental" | "preview" | "dev"
    ) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "omega_channel must be auto, stable, experimental or dev".into(),
        });
    }
    if !matches!(prefs.core_disable.as_str(), "ask" | "auto" | "never") {
        return Err(TauError { code: ErrorCode::InvalidPathReference, message: "core_disable must be ask, auto or never".into() });
    }
    // The keep-enabled lists are changed only by the core_keep command, so a stale Settings page can never overwrite them.
    let mut prefs = prefs;
    if prefs.omega_channel == "preview" {
        prefs.omega_channel = "experimental".into();
    }
    let stored = read_prefs(&app)?;
    prefs.core_keep = stored.core_keep;
    prefs.trim = prefs.trim.clamped();
    prefs.skip_edits = stored.skip_edits;
    prefs.enabled_image_packs = stored.enabled_image_packs;
    prefs.gamebub_rom_folders = stored.gamebub_rom_folders;
    let dir = config_dir(&app)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(PREFS_FILE), serde_json::to_vec_pretty(&prefs).map_err(|e| TauError { code: ErrorCode::Json, message: e.to_string() })?)?;
    prefs_view(&app)
}

const MANUAL_PLAYERS_FILE: &str = "manual_players.txt";

/// Core ids the user has manually marked as a player (`Set as player`) even
/// though their platform's own `category` isn't `"Media Players"` (or is
/// unknown) -- an override list, not a replacement for the real signal.
/// Same one-file-in-the-config-dir convention as recent cards.
#[tauri::command(async)]
fn get_manual_players(app: tauri::AppHandle) -> Result<Vec<String>, TauError> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?
        .join(MANUAL_PLAYERS_FILE);
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(contents.lines().map(str::to_string).collect()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(TauError::from(error)),
    }
}

/// Adds or removes one core id from the manual-players override list.
#[tauri::command(async)]
fn set_manual_player(app: tauri::AppHandle, core_id: String, enabled: bool) -> Result<(), TauError> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|error| TauError { code: ErrorCode::Io, message: error.to_string() })?;
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(MANUAL_PLAYERS_FILE);
    let mut ids: Vec<String> = match std::fs::read_to_string(&file) {
        Ok(contents) => contents.lines().map(str::to_string).collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(TauError::from(error)),
    };
    ids.retain(|existing| existing != &core_id);
    if enabled {
        ids.push(core_id);
    }
    std::fs::write(file, ids.join("\n"))?;
    Ok(())
}

#[tauri::command(async)]
fn scan_media(path: String, job_id: String, window: Window, jobs: State<JobRegistry>) -> Result<MediaScanView, TauError> {
    let scan = with_job(&window, &jobs, job_id, |progress| {
        tau_core::scan_dir_with_progress(Path::new(&path), true, progress)
    })?;
    let playlists = scan
        .playlists
        .into_iter()
        .map(|playlist| PlaylistDetailView {
            name: playlist.name,
            file: playlist.file,
            tracks: playlist
                .rel_ids
                .iter()
                .filter_map(|&id| scan.entries.get(id).map(|entry| entry.rel.clone()))
                .collect(),
        })
        .collect();
    Ok(MediaScanView { playlists, warnings: scan.warnings })
}

mod playlist_cmds;
#[tauri::command(async)]
fn find_problems(path: String) -> Result<Vec<tau_core::problems::Problem>, TauError> {
    let scan = tau_core::scan_dir(Path::new(&path), false)?;
    tau_core::problems::find_problems(&path, &scan.entries)
}

mod diag_cmds;
#[tauri::command(async)]
fn inspect_card(path: String) -> Result<Vec<CoreView>, TauError> {
    Ok(tau_core::inspect_card(path)?.cores.into_iter().map(|core| {
        let (index_status, tracks) = match core.index_status {
            IndexStatus::NoIndex => ("No index".to_string(), None),
            IndexStatus::Ready { tracks } => ("Index ready".to_string(), Some(tracks as usize)),
            IndexStatus::NeedsRepair => ("Index needs repair".to_string(), None),
        };
        CoreView { id: core.id, author: core.author, shortname: core.shortname, version: core.version, platform: core.platform, platforms: core.platforms, media_platform: core.media_platform, platform_category: core.platform_category, library_capable: core.library_capable, audio_formats: core.audio_formats, index_status, tracks }
    }).collect())
}

#[tauri::command(async)]
fn compare_media(left: String, right: String) -> Result<ComparisonView, TauError> {
    let comparison = tau_core::compare::media_roots(Path::new(&left), Path::new(&right))?;
    let only_left = comparison.count(tau_core::compare::DifferenceState::OnlyLeft);
    let only_right = comparison.count(tau_core::compare::DifferenceState::OnlyRight);
    let different = comparison.count(tau_core::compare::DifferenceState::Different);
    let identical = comparison.count(tau_core::compare::DifferenceState::Identical);
    Ok(ComparisonView { comparison, only_left, only_right, different, identical })
}

/// The conversion settings a sync runs with: the user's preferences plus where this app keeps its own
/// tools and its loudness memory.
fn runtime_convert(app: &tauri::AppHandle) -> Result<tau_core::convert::ConvertSettings, TauError> {
    let mut settings = read_prefs(app)?.convert;
    let data = data_dir(app)?;
    settings.lame_dir = Some(data.join("tools"));
    settings.analysis_cache = Some(data.join("analysis-cache.json"));
    Ok(settings)
}

fn make_plan(app: &tauri::AppHandle, sources: Vec<String>, destination: String, embed_covers: bool, art_sidecar_pal256: bool) -> Result<tau_core::sync::SyncPlan, TauError> {
    let destination = PathBuf::from(destination);
    let source_paths = sources.into_iter().filter(|source| !source.trim().is_empty()).map(PathBuf::from).collect::<Vec<_>>();
    let root_prefix = tau_core::root_prefix(&destination)?;
    tau_core::sync::plan(
        &source_paths,
        &destination,
        &root_prefix,
        tau_core::sync::PlanOptions { mirror: false, embed_covers, art_sidecar_pal256, convert: runtime_convert(app)? },
        &mut None,
    )
}
fn make_core_copy_plan(source: String, destination: String) -> Result<tau_core::sync::SyncPlan, TauError> {
    let destination_path = PathBuf::from(&destination);
    let root_prefix = tau_core::root_prefix(&destination_path)?;
    tau_core::sync::plan_core_copy(Path::new(&source), &destination_path, &root_prefix, &mut None)
}

#[tauri::command(async)]
fn plan_sync(app: tauri::AppHandle, sources: Vec<String>, destination: String, embed_covers: bool, art_sidecar_pal256: bool) -> Result<SyncPlanView, TauError> {
    let plan = make_plan(&app, sources, destination, embed_covers, art_sidecar_pal256)?;
    Ok(sync_plan_view(plan))
}

/// Shared by `plan_sync`/`plan_core_copy` so both surface the same counts and
/// the same `art_sidecar_previews` list, computed once instead of twice.
fn sync_plan_view(plan: tau_core::sync::SyncPlan) -> SyncPlanView {
    let art_sidecar_previews = plan
        .art_sidecars
        .iter()
        .map(|item| ArtSidecarPreviewView {
            folder: item
                .source_folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| item.source_folder.to_string_lossy().into_owned()),
            cover_source: item.cover_source.to_string_lossy().into_owned(),
        })
        .collect();
    SyncPlanView { id: plan.id, new_files: plan.items.iter().filter(|item| item.state == tau_core::sync::CopyState::New).count(), updates: plan.items.iter().filter(|item| item.state == tau_core::sync::CopyState::Update).count(), unchanged: plan.items.iter().filter(|item| item.state == tau_core::sync::CopyState::Same).count(), bytes_to_write: plan.bytes_to_write, art_sidecars: plan.art_sidecars.len(), art_sidecar_previews, warnings: plan.warnings }
}

#[tauri::command(async)]
fn plan_core_copy(source: String, destination: String) -> Result<SyncPlanView, TauError> {
    let plan = make_core_copy_plan(source, destination)?;
    Ok(sync_plan_view(plan))
}

/// Whether a plan's `bytes_needed` fits at `path`'s volume, with the
/// engine's own default safety margin. Read-only: this never reserves
/// space, so an executing plan still handles a full-disk failure itself.
#[tauri::command(async)]
fn check_storage_capacity(path: String, bytes_needed: u64) -> Result<tau_core::storage::CapacityCheck, TauError> {
    tau_core::storage::check_capacity(Path::new(&path), bytes_needed, tau_core::storage::DEFAULT_MARGIN_BYTES)
}

/// Plans backing up an arbitrary folder onto another -- a dry-run preview
/// only (`STATUS_HANDOFF.md` item 5); there is deliberately no
/// `execute_backup` yet.
#[tauri::command(async)]
fn plan_backup(source: String, destination: String) -> Result<tau_core::backup::BackupPlan, TauError> {
    tau_core::backup::plan(Path::new(&source), Path::new(&destination))
}

mod package_cmds;
#[tauri::command(async)]
fn execute_sync(app: tauri::AppHandle, sources: Vec<String>, destination: String, confirmation: String, manifest_path: String, embed_covers: bool, art_sidecar_pal256: bool, job_id: String, window: Window, jobs: State<JobRegistry>) -> Result<tau_core::sync::SyncReport, TauError> {
    let _write = begin_card_write(&app, &destination)?;
    let plan = make_plan(&app, sources, destination, embed_covers, art_sidecar_pal256)?;
    let manifest = PathBuf::from(manifest_path);
    with_job(&window, &jobs, job_id, |progress| {
        tau_core::journal::execute_to_journal(&plan, &confirmation, "sync", &manifest, progress)
    })
}

#[tauri::command(async)]
fn execute_core_copy(app: tauri::AppHandle, source: String, destination: String, confirmation: String, manifest_path: String, job_id: String, window: Window, jobs: State<JobRegistry>) -> Result<tau_core::sync::SyncReport, TauError> {
    let _write = begin_card_write(&app, &destination)?;
    let plan = make_core_copy_plan(source, destination)?;
    with_job(&window, &jobs, job_id, |progress| {
        tau_core::journal::execute_to_journal(&plan, &confirmation, "core_copy", Path::new(&manifest_path), progress)
    })
}

#[tauri::command(async)]
fn execute_core_move(app: tauri::AppHandle, source: String, destination: String, confirmation: String, delete_confirmation: String, backup_path: String, manifest_path: String, job_id: String, window: Window, jobs: State<JobRegistry>) -> Result<tau_core::sync::SyncReport, TauError> {
    let _write = begin_card_write(&app, &destination)?;
    let plan = make_core_copy_plan(source.clone(), destination)?;
    let source_path = PathBuf::from(&source);
    let source_root_prefix = tau_core::root_prefix(&source_path)?;
    with_job(&window, &jobs, job_id, |progress| {
        tau_core::journal::execute_core_move_to_journal(
            &plan, &confirmation, &delete_confirmation, &source_path, &source_root_prefix, Path::new(&backup_path), Path::new(&manifest_path), progress,
        )
    })
}

mod library_cmds;
fn main() {
    cacheflush::register();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(JobRegistry::default())
        .setup(|app| {
            // What the app remembers about each card lives in its own cache folder, never on the card.
            if let Ok(dir) = app.path().app_cache_dir() {
                tau_core::ledger_host::init(dir);
            }
            // Copies of the player's favorites and play counts, and of the libraries they belong to.
            if let Ok(dir) = app.path().app_data_dir() {
                tau_core::user_state::card::register_store(&dir);
            }
            // Open unified Host SQLite state store under app config dir (falls back to in-memory if unavailable).
            let store = app
                .path()
                .app_config_dir()
                .ok()
                .and_then(|dir| tau_host::HostStore::open(&dir.join("tau-omega.sqlite")).ok())
                .unwrap_or_else(|| {
                    tau_host::HostStore::open_in_memory().expect("in-memory HostStore init")
                });
            app.manage(host_cmds::HostState::new(store));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![favorites_cmds::favorites_cores, favorites_cmds::favorites_open, favorites_cmds::favorites_change, favorites_cmds::favorites_restore, favorites_cmds::favorites_read_m3u, favorites_cmds::favorites_write_m3u, bit_cmds::bit_config_get, bit_cmds::bit_config_set, bit_cmds::bit_online_notice, bit_cmds::bit_online_allow, bit_cmds::bit_set_api_key, bit_cmds::bit_delete_api_key, bit_cmds::bit_list_models, bit_cmds::bit_test_connection, bit_cmds::bit_chat, bit_cmds::bit_queue_to_card, host_cmds::host_kv_get, host_cmds::host_kv_set, host_cmds::host_kv_list, host_cmds::host_kv_import_batch, host_cmds::host_secret_has, host_cmds::host_secret_set, host_cmds::host_secret_delete, host_cmds::activity_list, host_cmds::activity_record, host_cmds::activity_advance_stage, host_cmds::core_plugins_list, plugins::plugin_library_refresh, plugins::plugin_publish_plan, plugins::plugin_set_preferred, plugins::plugin_set_controls, plugins::plugin_known_controls, plugins::plugin_metadata_lookup, plugins::plugin_game_covers, plugins::plugin_publish_execute, plugins::plugin_card_only_games, plugins::plugin_pull_from_card_plan, plugins::plugin_pull_from_card_execute, host_cmds::library_sources_list, host_cmds::library_sources_upsert, host_cmds::library_sources_delete, vault_cmds::vault_scan_source, vault_cmds::vault_scan_pause, vault_cmds::vault_scan_resume, vault_cmds::vault_scan_cancel, vault_cmds::vault_list_items, vault_cmds::vault_identify_file, vault_cmds::vault_preview_patch, vault_cmds::vault_apply_patch, vault_cmds::vault_preview_patch_chain, vault_cmds::vault_apply_patch_chain, vault_cmds::vault_revert_ppf_mod, vault_cmds::vault_list_derivations, vault_cmds::vault_plan_bound_move, vault_cmds::vault_rename_file, vault_cmds::vault_move_to_platform, filetype_cmds::vault_set_system, filetype_cmds::vault_suggest_systems, filetype_cmds::vault_unlisted, filetype_cmds::vault_disc_sets, filetype_cmds::vault_bring_back, gamedb_cmds::game_database_plan, gamedb_cmds::game_database_check, import_cmds::import_scan, import_cmds::import_cancel, import_cmds::import_plan, import_cmds::import_execute, import_cmds::import_undo, import_cmds::import_past, import_cmds::import_database_plan, import_cmds::import_database_check, vault_cmds::vault_import_files, vault_cmds::vault_card_missing_roms, vault_cmds::vault_pull_from_card_plan, vault_cmds::vault_pull_from_card_execute, vault_cmds::vault_link_mod, vault_cmds::vault_unlink_mod, vault_cmds::vault_detect_mods, vault_cmds::vault_apply_detected_mods, vault_cmds::vault_mod_meta_list, vault_cmds::vault_mod_meta_upsert, vault_cmds::vault_update_mod_patch, vault_cmds::vault_identify_internal, vault_cmds::vault_plan_reorganize, vault_cmds::vault_execute_reorganize, vault_cmds::vault_sync_recipe_create, vault_cmds::vault_sync_recipe_list, vault_cmds::vault_sync_recipe_delete, vault_cmds::vault_enricher_config_get, vault_cmds::vault_enricher_config_set, vault_cmds::vault_run_enrichers, vault_cmds::vault_cancel_enrichers, vault_cmds::vault_trash_move, vault_cmds::vault_trash_list, vault_cmds::vault_trash_restore, vault_cmds::vault_trash_purge, vault_cmds::vault_trash_empty, vault_cmds::vault_collections_list, vault_cmds::vault_collection_upsert, vault_cmds::vault_collection_delete, vault_cmds::vault_collection_set_members, target_cmds::packs_catalog, target_cmds::packs_set_enabled, target_cmds::card_detect_candidates, target_cmds::card_confirm_binding, target_cmds::card_inspect_target, target_cmds::card_list_bindings, intent_cmds::offline_intent_queue, intent_cmds::offline_intent_queue_many, intent_cmds::offline_intent_list, intent_cmds::offline_intent_dismiss, intent_cmds::offline_intent_reconcile, intent_cmds::offline_intent_same_card, intent_cmds::offline_intent_execute, profile_cmds::card_profiles, profile_cmds::card_profile_save, profile_cmds::card_profile_delete, profile_cmds::card_profile_use, profile_cmds::card_profile_review, m3_cmds::romm_connect_and_sync, m3_cmds::vault_filter_1g1r, save_cmds::save_copies_list, save_cmds::save_copies_back_up, save_cmds::save_copies_plan_restore, save_cmds::save_copies_restore, m3_cmds::metadata_locks_list, m3_cmds::metadata_lock_upsert, meter_preset_cmds::meter_presets_read, meter_preset_cmds::meter_presets_plan, meter_preset_cmds::meter_presets_install, inspect_card, scan_library, scan_media, playlist_cmds::export_playlist, find_problems, compare_media, read_journal, list_journals, get_reports_dir, set_reports_dir, get_recent_cards, record_recent_card, list_mounted_cards, get_manual_players, set_manual_player, plan_sync, plan_core_copy, execute_sync, execute_core_copy, execute_core_move, playlist_cmds::plan_playlist_write, playlist_cmds::execute_playlist_write, playlist_cmds::plan_playlist_rename, playlist_cmds::execute_playlist_rename, playlist_cmds::plan_playlist_import, playlist_cmds::execute_playlist_import, check_storage_capacity, plan_backup, package_cmds::inspect_package, package_cmds::plan_package_install, package_cmds::execute_package_install, package_cmds::plan_remove_core, package_cmds::execute_remove_core, diag_cmds::list_screenshots, diag_cmds::read_core_icon, diag_cmds::read_platform_image, diag_cmds::preview_art_sidecar, cancel_job, detect_connection, eject_card, readback_status, card_breakdown, ledger_forget, asset_cmds::appearance_check, asset_cmds::appearance_open, asset_cmds::appearance_export, asset_cmds::appearance_plan_install, asset_cmds::appearance_install, asset_cmds::halcyon_open, asset_cmds::halcyon_import_apo, asset_cmds::halcyon_curve, asset_cmds::halcyon_validate, asset_cmds::halcyon_export, asset_cmds::halcyon_plan_install, asset_cmds::halcyon_install, omega_update::omega_update_check, omega_update::omega_update_install, omega_update::omega_build_info, omega_update::omega_changelog, get_prefs, set_prefs, plan_settings_migration, execute_settings_migration, rollback_settings_migration, update_check, update_download, core_cmds::cores_tree, state_cmds::core_suggestions, state_cmds::disabled_cores, state_cmds::plan_core_state, state_cmds::execute_core_state, state_cmds::core_keep, core_cmds::core_detail, core_cmds::core_files, core_cmds::core_needed_files, core_cmds::core_settings, core_cmds::core_screenshots, core_cmds::screenshot_thumbnail, core_cmds::plan_core_add, core_cmds::execute_core_add, core_cmds::plan_core_remove, manual_cmds::manual_classify, manual_cmds::manual_inspect, manual_cmds::manual_register, manual_cmds::manual_registry_list, core_cmds::execute_core_remove, core_cmds::export_core_media, core_cmds::plan_delete_core_media, core_cmds::execute_delete_core_media, core_cmds::plan_rename_core_media, core_cmds::execute_rename_core_media, marketplace_cmds::marketplace_catalog, marketplace_cmds::marketplace_popularity, gamebub_cmds::card_detect_device, gamebub_cmds::gamebub_inspect_card, gamebub_cmds::gamebub_download_core, gamebub_cmds::gamebub_plan_install, gamebub_cmds::gamebub_execute_install, gamebub_cmds::gamebub_plan_remove, gamebub_cmds::gamebub_execute_remove, gamebub_cmds::gamebub_core_files, gamebub_cmds::gamebub_set_rom_folder, gamebub_cmds::gamebub_plan_add_files, gamebub_cmds::gamebub_execute_add_files, gamebub_cmds::gamebub_plan_delete_files, gamebub_cmds::gamebub_execute_delete_files, palette_cmds::gb_palettes_list, palette_cmds::gb_palettes_plan_install, palette_cmds::gb_palettes_execute_install, palette_cmds::gb_palettes_plan_remove, palette_cmds::gb_palettes_execute_remove, firmware_cmds::systems_list, firmware_cmds::firmware_status, firmware_cmds::firmware_latest, firmware_cmds::firmware_download, firmware_cmds::firmware_plan_install, firmware_cmds::firmware_execute_install, firmware_cmds::firmware_save_copy, system_cmds::platforms_catalog, system_cmds::system_list_cores, system_cmds::system_core_profile, artwork_cmds::artwork_list_packs, artwork_cmds::artwork_set_enabled_packs, artwork_cmds::artwork_download_pack, artwork_cmds::artwork_pack_samples, artwork_cmds::artwork_alternatives, artwork_cmds::artwork_preview_local, artwork_cmds::artwork_plan_apply, artwork_cmds::artwork_execute_apply, artwork_cmds::artwork_plan_pack_apply, artwork_cmds::artwork_execute_pack_apply, artwork_cmds::artwork_read_override, artwork_cmds::artwork_set_override, artwork_cmds::artwork_clear_override, artwork_cmds::artwork_read_original, artwork_cmds::artwork_restore_original, game_art_cmds::game_art_resolve_batch, game_art_cmds::game_art_search, game_art_cmds::game_art_preview_local, game_art_cmds::game_art_preview_enhanced, game_art_cmds::game_art_enhance_config_get, game_art_cmds::game_art_enhance_config_set, game_art_cmds::game_art_set_override, game_art_cmds::game_art_clear_override, game_art_cmds::game_meta_resolve_batch, game_art_cmds::game_details_read, feedback_cmds::feedback_info, feedback_cmds::feedback_send, feedback_cmds::feedback_open_issue, meter_settings_cmds::meters_on_card, meter_bin_cmds::meter_package_inspect, meter_bin_cmds::meter_bin_plan_edit, meter_bin_cmds::meter_bin_execute_edit, meter_bin_cmds::meter_bin_plan_install, meter_bin_cmds::meter_bin_execute_install, meter_bin_cmds::meter_bin_plan_reset, meter_bin_cmds::meter_bin_execute_reset, meter_settings_cmds::meter_settings_scan, meter_settings_cmds::meter_settings_plan_delete, meter_settings_cmds::meter_settings_delete, marketplace_cmds::marketplace_art, marketplace_cmds::marketplace_repo_details, marketplace_cmds::marketplace_open_repo, marketplace_cmds::marketplace_gallery, marketplace_cmds::marketplace_core_updates, marketplace_cmds::marketplace_download, marketplace_cmds::marketplace_compare_cores, marketplace_cmds::marketplace_compare_summarize, card_marker_status, set_card_marker, remove_card_marker, plan_core_update, execute_core_update, rollback_core_update, jotego_cmds::jotego_rename_drift, jotego_cmds::jotego_rename_plan, jotego_cmds::jotego_rename_execute, jotego_cmds::jotego_rename_restore, convert_cmds::lame_status, convert_cmds::check_lame, convert_cmds::install_lame, library_health, plan_cover_files, execute_cover_files, plan_library_refresh, execute_library_refresh, rollback_library_refresh, library_cmds::list_library, library_cmds::list_library_saved, library_cmds::plan_changes, library_cmds::execute_changes, library_cmds::list_history, library_cmds::prune_history, library_cmds::clear_history, library_cmds::album_thumbnails, library_cmds::image_thumbnail, skip_cmds::skip_tracks, skip_cmds::skip_detail, skip_cmds::skip_set_edit])
        .run(tauri::generate_context!())
        .expect("Tau Omega failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The UI reads `PrefsView` (prefs plus resolved folders) and sends the
    /// whole object back to `set_prefs`; the extra fields must be ignored and
    /// a missing field must fall back to its default.
    #[test]
    fn prefs_round_trip_through_the_view_the_ui_sends_back() {
        let view = PrefsView {
            prefs: Prefs { remove_mode: "ask".into(), ..Prefs::default() },
            default_backup_dir: "/data/removed-backups".into(),
            reports_dir: "/data/reports".into(),
        };
        let json = serde_json::to_string(&view).unwrap();
        assert!(json.contains("\"remove_mode\":\"ask\"") && json.contains("\"default_backup_dir\""));
        let back: Prefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back.remove_mode, "ask");
        let sparse: Prefs = serde_json::from_str(r#"{"slow_alert_suppressed": true}"#).unwrap();
        assert_eq!(sparse.remove_mode, "backup");
        assert!(sparse.slow_alert_suppressed && !sparse.remove_explained);
        assert_eq!((sparse.history_keep_last, sparse.history_keep_days), (100, 365));
    }
}

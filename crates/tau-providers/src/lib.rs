//! Capability-scoped source adapters and pluggable library backends (`D-027`, `D-030`).

pub mod lookup;
pub mod metadata;

pub mod discs;
pub mod intake;
pub mod transfer;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};
use tau_engine::{
    file_facts::{FileFacts, Reading},
    filetypes::{self, Catalog, Choices, Evidence},
    gamedb::Recorded,
    library_source::{
        LibraryItemSummary, LibrarySourceAdapter, LibrarySourceCapabilities, LibrarySourceConfig,
        LibrarySourceKind,
    },
    rom_header,
};

/// Sentinel error returned by `LocalVaultAdapter::list_items_with_progress` when cancelled.
pub const VAULT_SCAN_CANCELLED: &str = "VAULT_SCAN_CANCELLED";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultScanRunState {
    Running,
    Paused,
    Cancelled,
}

/// Cooperative Pause / Resume / Cancel synchronization handle for local vault scans.
#[derive(Debug)]
pub struct VaultScanControl {
    state: Mutex<VaultScanRunState>,
    cv: Condvar,
}

impl Default for VaultScanControl {
    fn default() -> Self {
        Self::new()
    }
}

impl VaultScanControl {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(VaultScanRunState::Running),
            cv: Condvar::new(),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == VaultScanRunState::Cancelled {
            return;
        }
        *guard = if paused {
            VaultScanRunState::Paused
        } else {
            VaultScanRunState::Running
        };
        self.cv.notify_all();
    }

    pub fn cancel(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *guard = VaultScanRunState::Cancelled;
        self.cv.notify_all();
    }

    pub fn is_paused(&self) -> bool {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *guard == VaultScanRunState::Paused
    }

    pub fn is_cancelled(&self) -> bool {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *guard == VaultScanRunState::Cancelled
    }

    /// Blocks while paused; returns `false` if cancelled and `true` to continue.
    pub fn wait_if_paused(&self) -> bool {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while *guard == VaultScanRunState::Paused {
            guard = self.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
        *guard != VaultScanRunState::Cancelled
    }
}

/// Live discovery counters reported while walking a local ROM vault directory tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalVaultWalkProgress {
    pub dirs_scanned: u64,
    pub files_seen: u64,
    pub roms_found: u64,
    pub bytes_found: u64,
    pub current_dir: String,
    pub current_file: Option<String>,
    pub top_dirs_done: u64,
    pub top_dirs_total: u64,
}

/// Capability trait for content identification (DATs, Hasheous, No-Intro / Redump).
pub trait IdentifySource: Send + Sync {
    fn provider_id(&self) -> &'static str;
}

/// Capability trait for structured game metadata (IGDB, ScreenScraper, Libretro DB).
pub trait DescribeSource: Send + Sync {
    fn provider_id(&self) -> &'static str;
}

/// Capability trait for artwork and media retrieval (Libretro Thumbnails, SteamGridDB).
pub trait MediaSource: Send + Sync {
    fn provider_id(&self) -> &'static str;
}

/// Summary of an external provider or source backend in Tau Omega's waterfall.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProviderDescriptor {
    pub id: String,
    pub label: String,
    pub capabilities: Vec<String>,
    pub configured: bool,
}

/// Returns built-in source adapter descriptors supported or planned in Architecture v3.
pub fn builtin_providers() -> Vec<ProviderDescriptor> {
    vec![
        ProviderDescriptor {
            id: "local-vault".into(),
            label: "Local Host Vault".into(),
            capabilities: vec!["list_user_content".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "libretro".into(),
            label: "Libretro Thumbnails & DB".into(),
            capabilities: vec!["identify".into(), "describe".into(), "find_media".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "homebrew-hub".into(),
            label: "Homebrew Hub".into(),
            capabilities: vec!["catalog".into(), "describe".into(), "find_media".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "romm".into(),
            label: "RomM Server (Adapter)".into(),
            capabilities: vec![
                "list_user_content".into(),
                "describe".into(),
                "find_media".into(),
            ],
            configured: false,
        },
        ProviderDescriptor {
            id: "hasheous".into(),
            label: "Hasheous Content Index".into(),
            capabilities: vec!["identify".into(), "describe".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "igdb".into(),
            label: "IGDB Metadata".into(),
            capabilities: vec!["describe".into()],
            configured: false,
        },
        ProviderDescriptor {
            id: "screenscraper".into(),
            label: "ScreenScraper".into(),
            capabilities: vec!["identify".into(), "describe".into(), "find_media".into()],
            configured: false,
        },
        ProviderDescriptor {
            id: "steamgriddb".into(),
            label: "SteamGridDB Artwork".into(),
            capabilities: vec!["find_media".into()],
            configured: false,
        },
    ]
}

/// Self-contained local host library adapter implementing [`LibrarySourceAdapter`].
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalVaultAdapter;

/// A file a scan saw and did not list, so nothing disappears without a word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unlisted {
    pub rel_path: String,
    /// None when an import kept it out of the list.
    pub left_out: Option<filetypes::LeftOut>,
}

/// What one look through a library folder found.
#[derive(Debug, Clone, Default)]
pub struct Walked {
    pub items: Vec<LibraryItemSummary>,
    pub unlisted: Vec<Unlisted>,
    /// What every opened file said, to hand to the next scan as [`ScanRules::facts`].
    pub facts: BTreeMap<String, FileFacts>,
}

impl LocalVaultAdapter {
    /// Streams live folder/file progress and supports cooperative Pause / Resume / Cancel.
    pub fn list_items_with_progress<F>(
        &self,
        config: &LibrarySourceConfig,
        control: Option<&VaultScanControl>,
        rules: &ScanRules,
        on_progress: F,
    ) -> Result<Vec<LibraryItemSummary>, String>
    where
        F: FnMut(&LocalVaultWalkProgress),
    {
        self.walk_source(config, control, rules, on_progress)
            .map(|walked| walked.items)
    }

    /// The same scan, also giving the files it did not list.
    pub fn walk_source<F>(
        &self,
        config: &LibrarySourceConfig,
        control: Option<&VaultScanControl>,
        rules: &ScanRules,
        mut on_progress: F,
    ) -> Result<Walked, String>
    where
        F: FnMut(&LocalVaultWalkProgress),
    {
        let root = Path::new(&config.location);
        if !root.is_dir() {
            return Err(format!(
                "local vault folder does not exist: {}",
                config.location
            ));
        }

        if let Some(ctrl) = control
            && !ctrl.wait_if_paused()
        {
            return Err(VAULT_SCAN_CANCELLED.into());
        }

        let entries = fs::read_dir(root).map_err(|e| e.to_string())?;
        let mut root_files = Vec::new();
        let mut top_dirs = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if !is_app_bundle(&name) {
                    top_dirs.push(path);
                }
            } else if meta.is_file() {
                root_files.push((path, name, meta));
            }
        }
        top_dirs.sort();

        let mut walk = WalkState {
            rules,
            root,
            source_id: &config.id,
            control,
            progress: LocalVaultWalkProgress {
                dirs_scanned: 1,
                current_dir: ".".into(),
                top_dirs_total: top_dirs.len() as u64,
                ..LocalVaultWalkProgress::default()
            },
            out: Vec::new(),
            unlisted: Vec::new(),
            facts: BTreeMap::new(),
            last_emit: Instant::now(),
            on_progress: &mut on_progress,
        };
        (walk.on_progress)(&walk.progress);

        for (path, name, meta) in root_files {
            walk.visit_file(&path, &name, &meta)?;
        }

        for dir in top_dirs {
            scan_dir_recursive(&dir, &mut walk)?;
            walk.progress.top_dirs_done += 1;
            walk.emit_force();
        }

        walk.out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        walk.unlisted.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        Ok(Walked {
            items: walk.out,
            unlisted: walk.unlisted,
            facts: walk.facts,
        })
    }
}

impl LibrarySourceAdapter for LocalVaultAdapter {
    fn kind(&self) -> LibrarySourceKind {
        LibrarySourceKind::LocalVault
    }

    fn capabilities(&self) -> LibrarySourceCapabilities {
        LibrarySourceCapabilities {
            offline_available: true,
            supports_collections: true,
            supports_saves_sync: true,
            requires_auth: false,
        }
    }

    fn list_items(&self, config: &LibrarySourceConfig) -> Result<Vec<LibraryItemSummary>, String> {
        self.list_items_with_progress(config, None, &ScanRules::default(), |_| {})
    }
}

/// What a scan files by: everything known about file types, and the user's choices for this source.
#[derive(Debug, Clone)]
pub struct ScanRules {
    pub catalog: Catalog,
    pub choices: Choices,
    /// What game databases have said about files of this source, by path (D-041).
    pub matches: BTreeMap<String, Recorded>,
    /// Files an import left out of a linked folder (D-042).
    pub kept_out: BTreeSet<String>,
    /// What earlier scans read, by path, so an unchanged file is not opened again (D-045). Empty reads everything.
    pub facts: BTreeMap<String, FileFacts>,
}

impl Default for ScanRules {
    /// What is declared, with no cores seen and no choices made.
    fn default() -> Self {
        Self {
            catalog: tau_modules::catalog(),
            choices: Choices::default(),
            matches: BTreeMap::new(),
            kept_out: BTreeSet::new(),
            facts: BTreeMap::new(),
        }
    }
}

/// When a file was last changed, in seconds; 0 when the disk does not say.
pub fn modified_unix(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

impl ScanRules {
    /// The database's word on a file, as long as the file is still the one it looked at.
    pub fn known(&self, rel: &str, path: &Path) -> Option<&Recorded> {
        let found = self.matches.get(rel)?;
        let meta = fs::metadata(path).ok()?;
        (meta.len() == found.bytes && modified_unix(&meta) == found.modified).then_some(found)
    }

    /// What was read from a file before, as long as it is still the same file.
    pub fn facts_for(&self, rel: &str, path: &Path) -> Option<&FileFacts> {
        let facts = self.facts.get(rel)?;
        let meta = fs::metadata(path).ok()?;
        facts
            .holds(meta.len(), modified_unix(&meta))
            .then_some(facts)
    }

    /// The names inside a ZIP, from memory where they are known.
    pub fn inside(&self, rel: &str, path: &Path) -> Option<Vec<String>> {
        match self.facts_for(rel, path).and_then(|f| f.reading.as_ref()) {
            Some(reading) => reading.inside.clone(),
            None => filetypes::archive_names(path),
        }
    }

    /// Whether a file could belong in a list of games, judged before opening it.
    fn may_list(&self, rel: &str) -> bool {
        // `.md` is looked into: only its folder or header can make it a game.
        if filetypes::extension_of(rel) == "md" {
            return true;
        }
        let verdict = self.catalog.resolve(rel, None, &self.choices);
        self.catalog.may_be_game(rel, &verdict)
    }
}

struct WalkState<'a, F: FnMut(&LocalVaultWalkProgress)> {
    rules: &'a ScanRules,
    root: &'a Path,
    source_id: &'a str,
    control: Option<&'a VaultScanControl>,
    progress: LocalVaultWalkProgress,
    out: Vec<LibraryItemSummary>,
    unlisted: Vec<Unlisted>,
    facts: BTreeMap<String, FileFacts>,
    last_emit: Instant,
    on_progress: &'a mut F,
}

impl<'a, F: FnMut(&LocalVaultWalkProgress)> WalkState<'a, F> {
    fn check_control(&self) -> Result<(), String> {
        if let Some(ctrl) = self.control
            && !ctrl.wait_if_paused()
        {
            return Err(VAULT_SCAN_CANCELLED.into());
        }
        Ok(())
    }

    fn emit_throttled(&mut self) {
        if self.last_emit.elapsed() >= Duration::from_millis(100) {
            self.emit_force();
        }
    }

    fn leave(&mut self, rel_path: String, left_out: Option<filetypes::LeftOut>) {
        self.unlisted.push(Unlisted { rel_path, left_out });
        self.emit_throttled();
    }

    fn emit_force(&mut self) {
        self.last_emit = Instant::now();
        (self.on_progress)(&self.progress);
    }

    fn visit_file(&mut self, path: &Path, name: &str, meta: &fs::Metadata) -> Result<(), String> {
        self.check_control()?;
        let (len, modified) = (meta.len(), modified_unix(meta));
        self.progress.files_seen += 1;
        let name_lc = name.to_ascii_lowercase();
        if matches!(name_lc.as_str(), "thumbs.db" | "desktop.ini") {
            self.emit_throttled();
            return Ok(());
        }
        let rel = path
            .strip_prefix(self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if self.rules.kept_out.contains(&rel) {
            // Enough to know it again when it moves; nothing is read.
            let known = self
                .rules
                .facts
                .get(&rel)
                .filter(|f| f.holds(len, modified));
            let facts = known.cloned().unwrap_or(FileFacts {
                bytes: len,
                modified,
                ..FileFacts::default()
            });
            self.facts.insert(rel.clone(), facts);
            self.leave(rel, None);
            return Ok(());
        }
        if !self.rules.may_list(&rel) {
            let by_name = self.rules.catalog.resolve(&rel, None, &self.rules.choices);
            let why = self.rules.catalog.left_out(&rel, &by_name, None);
            self.leave(rel, Some(why.unwrap_or(filetypes::LeftOut::Unused)));
            return Ok(());
        }
        self.progress.current_file = Some(rel.clone());

        let Evaluation {
            verdict,
            header: header_info,
            left_out,
            reading,
            ..
        } = evaluate_known(self.rules, &rel, path, len, Some(modified));
        if reading.is_some() {
            let known = self
                .rules
                .facts
                .get(&rel)
                .filter(|f| f.holds(len, modified));
            let facts = FileFacts {
                bytes: len,
                modified,
                reading,
                ..known.cloned().unwrap_or_default()
            };
            self.facts.insert(rel.clone(), facts);
        }
        if left_out.is_some() {
            self.leave(rel, left_out);
            return Ok(());
        }
        let resolved_plat = verdict.system;

        let is_recognized = resolved_plat.is_some();
        self.progress.roms_found += 1;
        self.progress.bytes_found += len;
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.to_string());
        self.out.push(LibraryItemSummary {
            source_id: self.source_id.to_string(),
            platform_id: resolved_plat,
            title,
            rel_path: rel,
            bytes: len,
            sha256: None,
            internal_id: header_info.as_ref().and_then(|h| h.internal_id.clone()),
            internal_title: header_info.and_then(|h| h.internal_title),
            is_recognized,
        });
        self.emit_throttled();
        Ok(())
    }
}

/// What reading a file says about it: the one step a library scan and an import share.
#[derive(Debug, Clone)]
pub struct Evaluation {
    pub verdict: filetypes::Verdict,
    pub header: Option<rom_header::RomHeaderInfo>,
    /// The names inside a ZIP.
    pub inside: Option<Vec<String>>,
    /// Why it is no game to list.
    pub left_out: Option<filetypes::LeftOut>,
    /// What was read, to keep; `None` when the file was not opened or could not be.
    pub reading: Option<Reading>,
}

/// Judges the file at `path`, known to the rules as `rel`.
pub fn evaluate(rules: &ScanRules, rel: &str, path: &Path, len: u64) -> Evaluation {
    evaluate_known(rules, rel, path, len, None)
}

/// Reads the start of a file and, for a ZIP, its list of contents.
fn read(path: &Path, len: u64, hint: Option<String>) -> std::io::Result<Reading> {
    let mut head = Vec::with_capacity(len.min(65536) as usize);
    // Up to 64 KiB identify internal codes and titles, and files their name cannot settle.
    fs::File::open(path)?.take(65536).read_to_end(&mut head)?;
    let header = if head.is_empty() {
        None
    } else {
        rom_header::inspect_rom_header(&head, hint.as_deref())
    };
    Ok(Reading {
        inside: filetypes::archive_names(path),
        header,
        hint,
    })
}

/// Judges a file, opening it only when what it said before no longer holds.
fn evaluate_known(
    rules: &ScanRules,
    rel: &str,
    path: &Path,
    len: u64,
    modified: Option<i64>,
) -> Evaluation {
    let by_name = rules.catalog.resolve(rel, None, &rules.choices);
    // Documents, pictures, saves and loose audio are not worth opening.
    if !rules.may_list(rel) {
        return Evaluation {
            left_out: rules.catalog.left_out(rel, &by_name, None),
            verdict: by_name,
            header: None,
            inside: None,
            reading: None,
        };
    }
    let hint = rules.catalog.header_hint(rel);
    let known = modified.and_then(|modified| {
        let facts = rules.facts.get(rel).filter(|f| f.holds(len, modified))?;
        facts.reading.clone().filter(|r| r.hint == hint)
    });
    let reading = known.or_else(|| read(path, len, hint).ok());
    let (header, inside) = reading
        .as_ref()
        .map(|r| (r.header.clone(), r.inside.clone()))
        .unwrap_or_default();
    let verdict = rules.catalog.resolve_with(
        rel,
        &Evidence {
            database: rules.known(rel, path).map(|m| m.system.as_str()),
            header: header.as_ref().and_then(|h| h.platform_id.as_deref()),
            inside: inside.as_deref(),
        },
        &rules.choices,
    );
    Evaluation {
        left_out: rules.catalog.left_out(rel, &verdict, inside.as_deref()),
        verdict,
        header,
        inside,
        reading,
    }
}

/// A Mac program is a folder; nothing inside it is a game.
fn is_app_bundle(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".app")
}

fn scan_dir_recursive<F: FnMut(&LocalVaultWalkProgress)>(
    dir: &Path,
    walk: &mut WalkState<'_, F>,
) -> Result<(), String> {
    walk.check_control()?;
    walk.progress.dirs_scanned += 1;
    walk.progress.current_dir = dir
        .strip_prefix(walk.root)
        .unwrap_or(dir)
        .to_string_lossy()
        .replace('\\', "/");
    walk.emit_throttled();

    let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        walk.check_control()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if !is_app_bundle(&name) {
                scan_dir_recursive(&path, walk)?;
            }
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        walk.visit_file(&path, &name, &meta)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::staging::ApprovedTempRoot;

    #[test]
    fn local_vault_scan_leaves_out_what_is_inside_mac_programs() {
        let root = ApprovedTempRoot::new_in_system_temp("vault-app").unwrap();
        for rel in [
            "Tool.app/Contents/a.nib",
            "zx/Other.APP/b.plist",
            "zx/Game.tzx",
        ] {
            let path = root.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        }
        let config: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v",
            "location": root.path().to_string_lossy(), "enabled": true,
            "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        let found: Vec<String> = LocalVaultAdapter
            .list_items(&config)
            .unwrap()
            .into_iter()
            .map(|i| i.rel_path)
            .collect();
        assert_eq!(found, ["zx/Game.tzx"]);
    }

    #[test]
    fn local_vault_scan_files_mega_drive_md_and_leaves_shared_extensions_unknown() {
        let root = ApprovedTempRoot::new_in_system_temp("vault-detect").unwrap();
        let at = |rel: &str, bytes: &[u8]| {
            let p = root.resolve_rel(Path::new(rel)).unwrap();
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, bytes).unwrap();
        };
        let mut rom = vec![0u8; 0x400];
        rom[0x100..0x110].copy_from_slice(b"SEGA MEGA DRIVE ");
        at("v/dumps/Sonic.md", &rom);
        at("v/Mega Drive/Homebrew.md", b"ROM");
        at("v/dumps/NOTES.md", b"# notes");
        at("v/dumps/unknown.bin", b"ROM");
        at("v/psx/game.bin", b"ROM");
        let cfg = LibrarySourceConfig {
            id: "local".into(),
            kind: LibrarySourceKind::LocalVault,
            name: "Vault".into(),
            location: root
                .resolve_rel(Path::new("v"))
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            enabled: true,
            capabilities: LocalVaultAdapter.capabilities(),
        };
        let mut got: Vec<(String, Option<String>)> = LocalVaultAdapter
            .list_items(&cfg)
            .unwrap()
            .into_iter()
            .map(|i| (i.rel_path, i.platform_id))
            .collect();
        got.sort();
        let want = |rel: &str, p: Option<&str>| (rel.to_string(), p.map(str::to_string));
        assert_eq!(
            got,
            vec![
                want("Mega Drive/Homebrew.md", Some("genesis")),
                want("dumps/Sonic.md", Some("genesis")),
                want("dumps/unknown.bin", None),
                want("psx/game.bin", Some("psx")),
            ]
        );
    }

    #[test]
    fn local_vault_adapter_scans_canonical_roms_and_ignores_hidden_files() {
        let root = ApprovedTempRoot::new_in_system_temp("vault-scan").unwrap();
        let vault = root.resolve_rel(Path::new("vault/gb")).unwrap();
        fs::create_dir_all(&vault).unwrap();
        fs::write(vault.join("Tetris.gb"), b"ROMDATA").unwrap();
        fs::write(vault.join("._Tetris.gb"), b"junk").unwrap();
        fs::write(vault.join("readme.txt"), b"ignore").unwrap();

        let cfg = LibrarySourceConfig {
            id: "local-main".into(),
            kind: LibrarySourceKind::LocalVault,
            name: "Main Vault".into(),
            location: root
                .resolve_rel(Path::new("vault"))
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            enabled: true,
            capabilities: LocalVaultAdapter.capabilities(),
        };

        let items = LocalVaultAdapter.list_items(&cfg).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].platform_id.as_deref(), Some("gb"));
        assert_eq!(items[0].title, "Tetris");
        assert_eq!(items[0].rel_path, "gb/Tetris.gb");
        assert_eq!(items[0].bytes, 7);
    }
}

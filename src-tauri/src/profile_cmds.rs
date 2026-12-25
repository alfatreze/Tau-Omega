//! What belongs on each card (D-048). Keeps the profiles and says how a connected card differs; sending goes through the
//! waiting list like any other change. Nothing here writes to a card.

use crate::{
    ErrorCode, JobRegistry, TauError, cards,
    host_cmds::HostState,
    known_files::KnownFiles,
    with_job,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::{Progress, ProgressObserver, Stage, ledger_host, storage::volume_space};
use tau_engine::{
    card_profile::{
        CardProfile, CardView, PatchedGame, ProfileBook, ProfileCard, ProfileCompare, ProfileReview, ProfileWant,
        SystemOnCard, WantedFile, WantedGame, compare,
    },
    layout::{DestRequest, library_dest},
    platforms,
};
use tau_host::store::{CardQuery, CardRecord};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn io(e: impl ToString) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: e.to_string(),
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn hardware(card: &CardRecord) -> String {
    card.binding
        .as_ref()
        .map_or_else(|| "analogue_pocket".into(), |b| b.hardware_id.clone())
}

/// The profiles, and the cards that can have one. `card` is the connected card, if there is one.
#[tauri::command(async)]
pub fn card_profiles(state: tauri::State<'_, HostState>, card: Option<String>) -> Result<ProfileBook, TauError> {
    let connected = card.and_then(|c| cards::connected(&state, &c).ok()).map(|c| c.id);
    book(&state, connected.as_deref())
}

fn book(state: &HostState, connected: Option<&str>) -> Result<ProfileBook, TauError> {
    let used = state.store.card_profile_cards().map_err(io)?;
    let known = state.store.cards(CardQuery::All).map_err(io)?;
    Ok(ProfileBook {
        profiles: state.store.card_profiles().map_err(io)?,
        cards: known
            .into_iter()
            .map(|c| ProfileCard {
                hardware_id: hardware(&c),
                profile_id: used.get(&c.id).cloned(),
                connected: connected == Some(c.id.as_str()),
                card_id: c.id,
                label: c.label,
                path: c.path,
            })
            .collect(),
    })
}

/// Keeps a profile; one without an id is new.
#[tauri::command(async)]
pub fn card_profile_save(state: tauri::State<'_, HostState>, profile: CardProfile) -> Result<CardProfile, TauError> {
    keep(&state, profile)
}

fn keep(state: &HostState, profile: CardProfile) -> Result<CardProfile, TauError> {
    let now = unix_now();
    let mut profile = CardProfile {
        updated_at: now,
        ..profile.tidy()
    };
    if profile.name.is_empty() {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Give the profile a name.".into(),
        });
    }
    if profile.id.is_empty() {
        profile.id = format!("profile-{now}-{}", SEQ.fetch_add(1, Ordering::Relaxed));
        profile.created_at = now;
    }
    state.store.card_profile_save(&profile).map_err(io)?;
    Ok(profile)
}

/// Forgets a profile. The cards keep their files.
#[tauri::command(async)]
pub fn card_profile_delete(state: tauri::State<'_, HostState>, id: String) -> Result<(), TauError> {
    state.store.card_profile_delete(&id).map_err(io)
}

/// Gives a card a profile, or none.
#[tauri::command(async)]
pub fn card_profile_use(
    state: tauri::State<'_, HostState>,
    card_id: String,
    profile_id: Option<String>,
) -> Result<(), TauError> {
    state.store.card_profile_use(&card_id, profile_id.as_deref()).map_err(io)
}

/// How the connected card differs from what the interface found its profile to ask for.
#[tauri::command(async)]
pub fn card_profile_review(
    window: tauri::Window,
    jobs: tauri::State<'_, JobRegistry>,
    state: tauri::State<'_, HostState>,
    card: String,
    wanted: Vec<ProfileWant>,
    recipe_ids: Vec<String>,
    job_id: String,
) -> Result<ProfileReview, TauError> {
    let card = cards::connected(&state, &card)?;
    let systems = systems_on(&card);
    with_job(&window, &jobs, job_id, |progress| review(&state, &card, &systems, &wanted, &recipe_ids, progress))
}

/// The systems the cores of a card are for, with the folder each uses. A core that is turned off does not count.
fn systems_on(card: &CardRecord) -> BTreeMap<String, SystemOnCard> {
    let root = Path::new(&card.path);
    let mut out: BTreeMap<String, SystemOnCard> = BTreeMap::new();
    match hardware(card).as_str() {
        "dspico" => {
            let nds = SystemOnCard { folder: "nds".into(), loads: BTreeSet::new() };
            out.insert("nds".into(), nds);
        }
        "game_bub" | "gamebub" => {
            for core in tau_core::gamebub::inspect_card(root).cores {
                let id = core.core.id;
                let system = platforms::canonical_id(id.strip_prefix("gamebub-").unwrap_or(&id));
                let on_card = SystemOnCard { folder: system.clone(), loads: BTreeSet::new() };
                out.insert(system, on_card);
            }
        }
        _ => {
            let nodes = tau_core::corehub::platform_tree(root).unwrap_or_default();
            // A system whose cores do not all say what they load takes anything.
            let mut silent = BTreeSet::new();
            for core in nodes.iter().flat_map(|n| &n.cores).filter(|c| !c.disabled) {
                let loads = tau_core::corehub::core_detail(root, &core.id).map_or_else(|_| Vec::new(), |d| d.loads);
                for folder in std::iter::once(&core.platform).chain(&core.platforms) {
                    if folder.is_empty() || folder == tau_core::corehub::NO_PLATFORM {
                        continue;
                    }
                    let system = platforms::canonical_id(folder);
                    let entry = out.entry(system.clone()).or_insert_with(|| SystemOnCard {
                        folder: folder.clone(),
                        ..SystemOnCard::default()
                    });
                    if *folder == system {
                        entry.folder.clone_from(folder);
                    }
                    entry.loads.extend(loads.iter().map(|e| e.to_ascii_lowercase()));
                    if loads.is_empty() {
                        silent.insert(system);
                    }
                }
            }
            for system in silent {
                if let Some(s) = out.get_mut(&system) {
                    s.loads.clear();
                }
            }
        }
    }
    out
}

/// The card, read through what is remembered of it. After Stop it answers nothing more, and the answer is thrown away.
struct Looking<'a, 'b, 'c> {
    root: PathBuf,
    known: &'a mut KnownFiles<'b>,
    progress: &'a mut Option<&'c mut dyn ProgressObserver>,
    done: u64,
    total: u64,
    stopped: bool,
}

impl Looking<'_, '_, '_> {
    fn go_on(&mut self, what: &str) -> bool {
        let step = Progress {
            stage: Stage::Hashing,
            done: self.done.min(self.total),
            total: self.total,
            path: Some(what.to_string()),
        };
        self.done += 1;
        self.stopped = self.stopped || !self.progress.as_mut().is_none_or(|p| p.report(step));
        !self.stopped
    }
}

impl CardView for Looking<'_, '_, '_> {
    fn file(&mut self, rel_path: &str) -> Option<(u64, String)> {
        if !self.go_on(rel_path) {
            return None;
        }
        let (_, bytes, sha256) = self.known.on_card(rel_path);
        sha256.map(|sha| (bytes, sha))
    }

    fn tracks(&mut self, rel_path: &str) -> Vec<String> {
        let (folder, name) = rel_path.rsplit_once('/').unwrap_or(("", rel_path));
        tau_providers::discs::parts_of(&self.root.join(folder), name)
            .into_iter()
            .map(|part| format!("{folder}/{}", part.rel_path).trim_start_matches('/').to_string())
            .collect()
    }
}

/// Every file under a card folder, by its place on the card.
fn files_under(root: &Path, rel: &str, depth: usize, out: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(rel)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let at = format!("{rel}/{name}");
        match entry.file_type() {
            Ok(t) if t.is_file() => out.push(at),
            Ok(t) if t.is_dir() && depth > 0 => files_under(root, &at, depth - 1, out),
            _ => {}
        }
    }
}

fn review(
    state: &HostState,
    card: &CardRecord,
    systems: &BTreeMap<String, SystemOnCard>,
    wants: &[ProfileWant],
    recipe_ids: &[String],
    progress: &mut Option<&mut dyn ProgressObserver>,
) -> Result<ProfileReview, TauError> {
    let stopped = || TauError {
        code: ErrorCode::Cancelled,
        message: "Stopped. Nothing was changed.".into(),
    };
    let root = PathBuf::from(&card.path);
    let hardware_id = hardware(card);
    let items: HashMap<(String, String), Option<String>> = state
        .store
        .vault_list_items(None, None)
        .map_err(io)?
        .into_iter()
        .map(|i| ((i.source_id, i.rel_path), i.platform_id))
        .collect();
    let folders: BTreeMap<String, String> = state
        .store
        .library_source_list()
        .map_err(io)?
        .into_iter()
        .map(|s| (s.id, s.location))
        .collect();
    let sent: BTreeMap<String, String> = if ledger_host::is_passing(&card.id) {
        BTreeMap::new()
    } else {
        let files = state.store.card_files(&card.id).map_err(io)?;
        files.into_iter().filter_map(|(rel, f)| Some((rel, f.sent_sha256?))).collect()
    };

    let mut known = KnownFiles::new(state, Some(card))?;
    let mut looking = Looking {
        root: root.clone(),
        known: &mut known,
        progress,
        done: 0,
        // Each game is looked up here and on the card.
        total: (wants.len() * 2 + sent.len()) as u64,
        stopped: false,
    };
    let mut wanted = Vec::with_capacity(wants.len());
    for want in wants {
        if !looking.go_on(&want.title) {
            break;
        }
        let key = (want.source_id.clone(), want.rel_path.clone());
        // Gone from the library since the page was shown.
        let Some(platform) = items.get(&key) else { continue };
        let Some(folder) = folders.get(&want.source_id) else { continue };
        let source = Path::new(folder).join(&want.rel_path);
        let mut files = Vec::new();
        let mut read = |path: &Path, name: String| match looking.known.here(path) {
            (true, bytes, Some(sha256)) => {
                files.push(WantedFile { name, bytes, sha256 });
                true
            }
            _ => false,
        };
        let own = want.rel_path.rsplit('/').next().unwrap_or(&want.rel_path).to_string();
        let mut whole = read(&source, own);
        if let (Some(dir), Some(name)) = (source.parent(), source.file_name().and_then(|n| n.to_str())) {
            // The same tracks, under the same names, that the waiting list adds to a disc.
            for part in tau_providers::discs::parts_of(dir, name) {
                whole &= read(&dir.join(&part.rel_path), part.rel_path);
            }
        }
        if !whole {
            files.clear();
        }
        wanted.push(WantedGame {
            title: want.title.clone(),
            platform: platform.clone(),
            source_path: source.to_string_lossy().into_owned(),
            entry: want.entry,
            files,
        });
    }

    let mut patched = Vec::new();
    for id in recipe_ids {
        if let Some(r) = state.store.sync_patch_recipe_get(id).map_err(io)? {
            let base = items.get(&(r.source_id, r.base_rel_path)).cloned().flatten();
            patched.push(PatchedGame { title: r.title, platform: base.or(r.platform_id), file_name: r.output_filename });
        }
    }

    let mut in_folders = Vec::new();
    let used: BTreeSet<String> = wanted
        .iter()
        .filter_map(|g| g.platform.as_deref())
        .map(platforms::canonical_id)
        .collect();
    for (system, on_card) in systems.iter().filter(|(system, _)| used.contains(*system)) {
        let place = library_dest(&DestRequest {
            hardware_id: &hardware_id,
            core_platform: Some(&on_card.folder),
            item_platform: Some(system),
            file_name: "x",
            folder: None,
        });
        if let Some((folder, _)) = place.as_deref().and_then(|p| p.rsplit_once('/')) {
            files_under(&root, folder, 8, &mut in_folders);
        }
    }

    let what = ProfileCompare {
        hardware_id: &hardware_id,
        systems,
        wanted: &wanted,
        patched: &patched,
        sent: &sent,
        in_folders: &in_folders,
    };
    let found = compare(&what, &mut looking);
    let was_stopped = looking.stopped;
    // What was read is kept even after Stop, so the next look goes on from there.
    known.save();
    if was_stopped {
        return Err(stopped());
    }
    Ok(ProfileReview {
        free_bytes: volume_space(&root).ok().map(|s| s.available_bytes),
        ..found
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tau_engine::{
        card_profile::{ProfileEntry, ProfileEntryKind, ProfileGroup, ProfileVersions},
        staging::ApprovedTempRoot,
    };
    use tau_host::{HostStore, store::CardFile};

    struct Bench {
        root: ApprovedTempRoot,
        state: HostState,
        card: CardRecord,
    }

    impl Bench {
        fn new(names: &[&str]) -> Self {
            let root = ApprovedTempRoot::new_in_system_temp("profile").unwrap();
            for d in ["card/Assets/gb/common", "library"] {
                fs::create_dir_all(root.path().join(d)).unwrap();
            }
            let state = HostState::new(HostStore::open_in_memory().unwrap());
            let source = serde_json::json!({
                "id": "s", "kind": "local_vault", "name": "Games",
                "location": root.path().join("library").to_string_lossy(), "enabled": true,
                "capabilities": {"offline_available": true, "supports_collections": false,
                    "supports_saves_sync": false, "requires_auth": false}
            });
            state.store.library_source_upsert(&serde_json::from_value(source).unwrap()).unwrap();
            for name in names {
                fs::write(root.path().join("library").join(name), format!("game {name}")).unwrap();
                let item = serde_json::json!({
                    "source_id": "s", "rel_path": name, "platform_id": "gb", "title": name, "canonical_title": null,
                    "region": null, "bytes": 1, "hash_method": null, "raw_crc32": null, "raw_sha256": null,
                    "normalized_crc32": null, "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 1
                });
                state.store.vault_upsert_item(&serde_json::from_value(item).unwrap()).unwrap();
            }
            let path = cards::canonical_path(&root.path().join("card").to_string_lossy());
            let card = cards::connected_as(&state, path, "one".into()).unwrap();
            Self { root, state, card }
        }

        fn look(&self, names: &[&str], stop_at: Option<u64>) -> Result<ProfileReview, TauError> {
            let gb = SystemOnCard { folder: "gb".into(), loads: BTreeSet::new() };
            let wants: Vec<ProfileWant> = names
                .iter()
                .map(|n| ProfileWant { title: (*n).into(), source_id: "s".into(), rel_path: (*n).into(), entry: 0 })
                .collect();
            let mut watch = |p: Progress| Some(p.done) != stop_at;
            let systems = BTreeMap::from([("gb".to_string(), gb)]);
            review(&self.state, &self.card, &systems, &wants, &[], &mut Some(&mut watch))
        }

        fn on_card(&self, name: &str, text: &str, sent: bool) {
            let rel = format!("Assets/gb/common/{name}");
            let path = Path::new(&self.card.path).join(&rel);
            fs::write(&path, text).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(100))
                .unwrap();
            if sent {
                let (_, bytes, sha) = tau_engine::offline_intent::sha256_file_if_exists(&path);
                let sha256 = sha.unwrap();
                let file = CardFile { bytes, modified: 0, sent_sha256: Some(sha256.clone()), sha256, sent_at: Some(1) };
                self.state.store.card_files_save("one", [(&rel, &file)]).unwrap();
            }
        }
    }

    #[test]
    fn a_review_reads_the_library_and_the_card_and_writes_nothing() {
        let b = Bench::new(&["A.gb", "B.gb", "C.gb"]);
        b.on_card("A.gb", "game A.gb", false);
        b.on_card("B.gb", "older", true);
        b.on_card("Old.gb", "old", true);
        b.on_card("Mine.gb", "mine", false);
        let r = b.look(&["A.gb", "B.gb", "C.gb"], None).unwrap();
        let groups: Vec<_> = r.changes.iter().map(|c| (c.title.as_str(), c.group, c.ticked)).collect();
        assert_eq!(
            groups,
            [
                ("B.gb", ProfileGroup::Newer, true),
                ("C.gb", ProfileGroup::Add, true),
                ("Old", ProfileGroup::Leaving, false),
            ]
        );
        assert_eq!((r.in_place, r.left_alone), (1, 1));
        assert!(r.free_bytes.is_some());
        let left = fs::read_dir(b.root.path().join("card/Assets/gb/common")).unwrap().count();
        assert_eq!(left, 4);
    }

    #[test]
    fn a_library_that_is_away_does_not_make_games_leave_the_card() {
        let b = Bench::new(&["A.gb"]);
        b.on_card("A.gb", "game A.gb", true);
        fs::rename(b.root.path().join("library"), b.root.path().join("away")).unwrap();
        let r = b.look(&["A.gb"], None).unwrap();
        assert_eq!(r.changes.len(), 1);
        assert_eq!(r.changes[0].group, ProfileGroup::NeedsYou);
    }

    #[test]
    fn stop_ends_a_review_at_any_point() {
        let b = Bench::new(&["A.gb", "B.gb"]);
        for at in 0..4 {
            assert_eq!(b.look(&["A.gb", "B.gb"], Some(at)).unwrap_err().code, ErrorCode::Cancelled, "{at}");
        }
        assert!(b.look(&["A.gb", "B.gb"], Some(99)).is_ok());
    }

    #[test]
    fn profiles_are_kept_shared_and_forgotten() {
        let b = Bench::new(&[]);
        cards::connected_as(&b.state, "/Volumes/other".into(), "two".into()).unwrap();
        assert!(keep(&b.state, CardProfile::default()).is_err());
        let entry = ProfileEntry {
            kind: ProfileEntryKind::System,
            key: "gb".into(),
            title: "Game Boy".into(),
            versions: ProfileVersions::OnePerGame,
        };
        let new = CardProfile { name: "Trip".into(), entries: vec![entry], ..CardProfile::default() };
        let kept = keep(&b.state, new).unwrap();
        for card in ["one", "two"] {
            b.state.store.card_profile_use(card, Some(&kept.id)).unwrap();
        }
        let again = keep(&b.state, CardProfile { name: "Trips".into(), ..kept.clone() }).unwrap();
        assert_eq!(again.id, kept.id);
        let found = book(&b.state, Some("one")).unwrap();
        assert_eq!(found.profiles.len(), 1);
        assert_eq!((found.profiles[0].name.as_str(), &found.profiles[0].entries), ("Trips", &kept.entries));
        assert!(found.cards.iter().all(|c| c.profile_id.as_ref() == Some(&kept.id)));
        assert_eq!(found.cards.iter().filter(|c| c.connected).count(), 1);
        b.state.store.card_profile_delete(&kept.id).unwrap();
        let found = book(&b.state, None).unwrap();
        assert!(found.profiles.is_empty() && found.cards.iter().all(|c| c.profile_id.is_none()));
    }

    #[test]
    fn a_pocket_card_says_which_systems_it_takes() {
        let b = Bench::new(&[]);
        let root = Path::new(&b.card.path);
        for (id, platforms, data) in [
            ("me.GB", r#"["gb","gbc"]"#, r#"[{"id":0,"name":"Game","parameters":"0x01","extensions":["GB","gbc"]}]"#),
            ("me.Snes", r#"["snes"]"#, "[]"),
        ] {
            let dir = root.join("Cores").join(id);
            fs::create_dir_all(&dir).unwrap();
            let core = format!(
                r#"{{"core":{{"magic":"APF_VER_1","metadata":{{"platform_ids":{platforms},"shortname":"x","author":"me","version":"1"}}}}}}"#
            );
            fs::write(dir.join("core.json"), core).unwrap();
            fs::write(dir.join("data.json"), format!(r#"{{"data":{{"magic":"APF_VER_1","data_slots":{data}}}}}"#)).unwrap();
        }
        let found = systems_on(&b.card);
        assert_eq!(found.keys().collect::<Vec<_>>(), ["gb", "gbc", "snes"]);
        assert_eq!(found["gb"].folder, "gb");
        assert!(found["gb"].loads.contains("gb"), "{found:?}");
        assert!(found["snes"].loads.is_empty());
    }

    /// What a profile of whole systems would change on a real card. Reads the card and a COPY of the library database, writes
    /// neither card nor library: `TAU_DRY_RUN_CARD=/Volumes/Pock TAU_DRY_RUN_DB=/copy.sqlite TAU_DRY_RUN_SYSTEMS=gb,gba
    /// cargo test --locked dry_run -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads a real card"]
    fn a_dry_run() {
        use crate::library_scan::{ScanOptions, run};
        use tau_engine::library_source::LibrarySourceKind;
        use tau_providers::VaultScanControl;
        let need = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
        let (at, db, systems) = (need("TAU_DRY_RUN_CARD"), need("TAU_DRY_RUN_DB"), need("TAU_DRY_RUN_SYSTEMS"));
        assert!(!db.contains("Application Support"), "give it a copy of the database");
        let state = HostState::new(HostStore::open(Path::new(&db)).unwrap());
        for source in state.store.library_source_list().unwrap().iter().filter(|s| s.kind == LibrarySourceKind::LocalVault) {
            for round in ["first", "second"] {
                let options = ScanOptions { fingerprints: true, fresh: false, accept_fewer: false };
                let t = std::time::Instant::now();
                let found = run(&state, source, options, &VaultScanControl::default(), |_| {}).unwrap();
                println!("{round} scan of {}: {} games, {:.2?}", source.name, found.items.len(), t.elapsed());
            }
        }
        let t = std::time::Instant::now();
        let card = cards::connected(&state, &at).unwrap();
        let on = systems_on(&card);
        println!("card {} ({}), looked at in {:.2?}", card.label, card.id, t.elapsed());
        let wants: Vec<ProfileWant> = state
            .store
            .vault_list_items(None, None)
            .unwrap()
            .into_iter()
            .filter(|i| i.platform_id.as_deref().is_some_and(|p| systems.split(',').any(|s| s == p)))
            .map(|i| ProfileWant { title: i.title, source_id: i.source_id, rel_path: i.rel_path, entry: 0 })
            .collect();
        for _ in 0..2 {
            let t = std::time::Instant::now();
            let r = review(&state, &card, &on, &wants, &[], &mut None).unwrap();
            println!(
                "review of {}: {:.2?}, {} in place, {} left alone, {:?} bytes free",
                wants.len(), t.elapsed(), r.in_place, r.left_alone, r.free_bytes
            );
            for c in &r.changes {
                println!(
                    "  {:?} ticked={} {:?} | {} -> {} | {} bytes",
                    c.group, c.ticked, c.why, c.title, c.dest_rel_path.as_deref().unwrap_or("-"), c.bytes_to_write
                );
            }
        }
    }

    /// Everything from the profile to the card, on a volume formatted as cards are. Run by hand on a throwaway disk image
    /// called TAUTEST: `TAU_TEST_CARD=/path cargo test --locked real_volume -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a throwaway volume"]
    fn a_real_volume() {
        use crate::intent_cmds::{QueueFor, Send, build_reconcile_plan, queue, send};
        let at = std::env::var("TAU_TEST_CARD").expect("TAU_TEST_CARD");
        assert!(at.contains("TAUTEST"), "only a throwaway volume");
        const GAMES: usize = 200;
        let names: Vec<String> = (0..GAMES).map(|n| format!("Game {n}.gb")).collect();
        let list: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut b = Bench::new(&list);
        for name in &names {
            fs::write(b.root.path().join("library").join(name), name.repeat(8000)).unwrap();
        }
        let gb = Path::new(&at).join("Cores/me.GB");
        fs::create_dir_all(&gb).unwrap();
        fs::write(gb.join("core.json"), r#"{"core":{"magic":"APF_VER_1","metadata":{"platform_ids":["gb"],"shortname":"x","author":"me","version":"1"}}}"#).unwrap();
        b.card = cards::connected(&b.state, &at).unwrap();
        assert!(!ledger_host::is_passing(&b.card.id), "{}", b.card.id);
        println!("card {}", b.card.id);

        let look = |names: &[&str]| -> ProfileReview {
            let wants: Vec<ProfileWant> = names
                .iter()
                .map(|n| ProfileWant { title: (*n).into(), source_id: "s".into(), rel_path: (*n).into(), entry: 0 })
                .collect();
            let t = std::time::Instant::now();
            let r = review(&b.state, &b.card, &systems_on(&b.card), &wants, &[], &mut None).unwrap();
            println!("review of {}: {:.2?}, {} changes, {} in place", names.len(), t.elapsed(), r.changes.len(), r.in_place);
            r
        };
        let apply = |r: &ProfileReview, groups: &[ProfileGroup], stop_at: Option<u64>| {
            let requests: Vec<_> =
                r.changes.iter().filter(|c| groups.contains(&c.group)).flat_map(|c| c.requests.clone()).collect();
            let to = QueueFor { card_key: &at, card_label: "Test", target_id: "analogue_pocket" };
            queue(&b.state, &to, requests, &mut None).unwrap();
            let mut known = KnownFiles::new(&b.state, Some(&b.card)).unwrap();
            let plan = build_reconcile_plan(&b.state, &b.card, &mut known, &mut None).unwrap();
            let mut watch = |p: Progress| p.stage != Stage::Copying || Some(p.done) != stop_at;
            let what = Send { confirmation: plan.plan_id, include_conflicts: false, intent_ids: None };
            let t = std::time::Instant::now();
            let done = send(&b.state, &b.card, what, &b.root.path().join("kept"), &mut Some(&mut watch));
            println!("send: {:.2?}", t.elapsed());
            done
        };
        use ProfileGroup::{Add, Changed, Leaving, Newer};
        let count = |r: &ProfileReview, g: ProfileGroup| r.changes.iter().filter(|c| c.group == g).count();

        let r = look(&list);
        assert_eq!(count(&r, Add), GAMES);
        let done = apply(&r, &[Add], Some(80)).unwrap();
        assert_eq!((done.applied, done.stopped), (80, true));
        let r = look(&list);
        assert_eq!((r.in_place, count(&r, Add)), (80, GAMES - 80));
        assert_eq!(apply(&r, &[Add], None).unwrap().applied, GAMES - 80);
        assert_eq!(look(&list).in_place, GAMES);
        std::thread::sleep(Duration::from_secs(6));
        look(&list);
        assert_eq!(look(&list).in_place, GAMES);

        // One edited on the card, one changed in the library, three no longer wanted, one that is not from Omega.
        let folder = Path::new(&at).join("Assets/gb/common");
        fs::write(folder.join("Game 5.gb"), "played").unwrap();
        fs::write(folder.join("Mine.gb"), "mine").unwrap();
        fs::write(b.root.path().join("library/Game 6.gb"), "a better dump").unwrap();
        let fewer = &list[..GAMES - 3];
        let r = look(fewer);
        assert_eq!((count(&r, Changed), count(&r, Newer), count(&r, Leaving), r.left_alone), (1, 1, 3, 1));
        assert_eq!(apply(&r, &[Leaving, Newer], None).unwrap().applied, 4);
        assert_eq!(fs::read_to_string(folder.join("Game 5.gb")).unwrap(), "played");
        assert_eq!(fs::read_to_string(folder.join("Mine.gb")).unwrap(), "mine");
        assert_eq!(fs::read_to_string(folder.join("Game 6.gb")).unwrap(), "a better dump");
        assert!(!folder.join("Game 199.gb").exists());
        let mut kept = Vec::new();
        files_under(b.root.path(), "kept", 8, &mut kept);
        assert_eq!(kept.len(), 4, "{kept:?}");

        // More than the card can take: refused as a whole.
        fs::write(b.root.path().join("library/Game 7.gb"), vec![7u8; 60 << 20]).unwrap();
        let r = look(fewer);
        let e = apply(&r, &[Newer], None).unwrap_err();
        assert_eq!(e.code, ErrorCode::InsufficientSpace);
        assert_eq!(fs::read_to_string(folder.join("Game 7.gb")).unwrap(), "Game 7.gb".repeat(8000));
    }
}

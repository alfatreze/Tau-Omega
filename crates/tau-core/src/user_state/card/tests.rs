use super::super::tests::{file, fixture, value};
use super::*;
use crate::{changes, core_add, core_remove, inspect_card, refresh, remove, tagedit, workbench};

const CORE: &str = "alfatreze.TAU";
const SONGS: [&str; 4] = [
    "A/One/01.mp3",
    "B/Two/01.mp3",
    "B/Two/02.mp3",
    "C/Three/01.mp3",
];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "tau-user-{name}-{}",
        u128::from(std::process::id()) + crate::test_uniq()
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(path: &Path, data: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn install(card: &Path, core: &str, platforms: &str, parameters: &str) {
    let dir = card.join("Cores").join(core);
    write(
        &dir.join("core.json"),
        format!(
            r#"{{"core":{{"magic":"APF_VER_1","metadata":{{"platform_ids":[{platforms}],"shortname":"TAU","author":"alfatreze","version":"0.9.0","date_release":"2026-12-25"}}}}}}"#
        ),
    );
    write(
        &dir.join("data.json"),
        format!(
            r#"{{"data":{{"magic":"APF_VER_1","data_slots":[{{"id":5,"filename":"tau-library.tdb","parameters":"{parameters}"}}]}}}}"#
        ),
    );
}

struct Card {
    root: PathBuf,
    common: PathBuf,
    user: PathBuf,
    library: PathBuf,
    store: PathBuf,
}

impl Card {
    /// A card with four songs, its library, and a TAU that has favorites and plays for each of them.
    fn new(name: &str) -> Card {
        let root = tmp(name);
        let store = tmp(&format!("{name}-store"));
        let library = tmp(&format!("{name}-library"));
        TEST_STORE.set(Some(Some(store.clone())));
        let common = root.join("Assets/tau/common");
        install(&root, CORE, r#""tau""#, "0x0");
        for song in SONGS {
            write(&common.join(song), format!("audio {song}"));
            write(&library.join(song), format!("audio {song}"));
        }
        let c = Card {
            user: root.join(format!("Saves/tau/{CORE}/{FILE_NAME}")),
            root,
            common,
            library,
            store,
        };
        c.rebuild();
        c.play();
        c
    }

    fn rebuild(&self) {
        sync::rebuild_index(
            &self.common,
            "/Assets/tau/common/",
            "x",
            &mut Vec::new(),
            &mut None,
        )
        .unwrap();
    }

    fn index(&self) -> Index {
        parse(fs::read(self.common.join(sync::LIVE_INDEX)).unwrap()).unwrap()
    }

    fn songs(&self) -> Vec<String> {
        let ix = self.index();
        (0..ix.counts.tracks)
            .map(|i| crate::track_path(&ix, i).unwrap()["/Assets/tau/common/".len()..].to_string())
            .collect()
    }

    /// What the player would save: every song is told apart by its own number of plays.
    fn play(&self) {
        let values: Vec<_> = self
            .songs()
            .iter()
            .enumerate()
            .map(|(i, song)| {
                let n = SONGS.iter().position(|s| s == song).unwrap() as u8;
                (i, n.is_multiple_of(2), n + 1, 100 + u16::from(n))
            })
            .collect();
        write(&self.user, file(self.index().build_id, &values, &[], &[]));
    }

    fn data(&self) -> Vec<u8> {
        fs::read(&self.user).unwrap()
    }

    /// The file belongs to the library that is on the card, and every song still in it has what it had.
    #[track_caller]
    fn followed(&self, songs: &[&str]) {
        let mut have = self.songs();
        have.sort();
        assert_eq!(have, songs, "the library");
        let data = self.data();
        assert_eq!(build_of(&data), self.index().build_id, "the file's library");
        for (i, song) in self.songs().iter().enumerate() {
            let Some(n) = SONGS.iter().position(|s| s == song) else {
                assert_eq!(value(&data, i), (false, 0, 0), "{song} is new");
                continue;
            };
            let n = n as u8;
            assert_eq!(
                value(&data, i),
                (n.is_multiple_of(2), n + 1, 100 + u16::from(n)),
                "{song}"
            );
        }
        assert!(take_messages(self).is_empty());
    }

    fn sync(&self, songs: &[&str], mirror: bool) -> sync::SyncPlan {
        for song in songs {
            write(&self.library.join(song), format!("audio {song}"));
        }
        let options = sync::PlanOptions {
            mirror,
            ..Default::default()
        };
        sync::plan(
            std::slice::from_ref(&self.library),
            &self.common,
            "/Assets/tau/common/",
            options,
            &mut None,
        )
        .unwrap()
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        STOP_AT.set(None);
        TEST_STORE.set(None);
        for dir in [&self.root, &self.store, &self.library] {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

fn take_messages(c: &Card) -> Vec<String> {
    check(&c.common).messages()
}

#[test]
fn the_example_files_come_out_byte_for_byte_on_a_card() {
    let c = Card::new("example");
    fs::write(c.common.join(sync::LIVE_INDEX), fixture("old.tdb")).unwrap();
    fs::write(&c.user, fixture("before.bin")).unwrap();
    let temp = c.common.join("new.tmp");
    fs::write(&temp, fixture("new.tdb")).unwrap();
    sync::swap_in_index(&temp, &c.common.join(sync::LIVE_INDEX)).unwrap();
    assert!(!c.common.join(sync::PREVIOUS_INDEX).exists());
    assert!(c.data() == fixture("before.bin"), "not before it is asked");
    assert_eq!(check(&c.common).moved(), 1);
    assert_eq!(settle(&c.common).moved(), 1);
    assert!(c.data() == fixture("after.bin"));
    assert_eq!(settle(&c.common), Settled::default(), "a second run");
    assert!(c.data() == fixture("after.bin"));
}

#[test]
fn a_card_pulled_at_any_write_keeps_the_old_state_and_the_next_run_finishes() {
    let c = Card::new("pulled");
    let before = fixture("before.bin");
    let after = fixture("after.bin");
    let old = parse_file(&before);
    let mut at = 0;
    loop {
        fs::write(c.common.join(sync::LIVE_INDEX), fixture("old.tdb")).unwrap();
        fs::write(&c.user, &before).unwrap();
        let temp = c.common.join("new.tmp");
        fs::write(&temp, fixture("new.tdb")).unwrap();
        sync::swap_in_index(&temp, &c.common.join(sync::LIVE_INDEX)).unwrap();
        STOP_AT.set(Some(at));
        let first = settle(&c.common);
        STOP_AT.set(None);
        if first.moved() == 1 {
            break;
        }
        assert!(matches!(first.cores[0].1, Outcome::Failed(_)));
        assert_eq!(parse_file(&c.data()), old, "stopped at write {at}");
        // Half of the next write reached the card.
        let Rebase::Write {
            bank, generation, ..
        } = rebase(
            &before,
            Some(&index_keys(&parse(fixture("old.tdb")).unwrap()).unwrap()),
            &index_keys(&c.index()).unwrap(),
            c.index().build_id,
        )
        else {
            panic!()
        };
        let steps = steps(bank, &generation);
        let (offset, bytes) = steps[at];
        let mut torn = c.data();
        let half = offset as usize..offset as usize + bytes.len() / 2;
        torn[half].copy_from_slice(&bytes[..bytes.len() / 2]);
        fs::write(&c.user, &torn).unwrap();
        assert_eq!(parse_file(&torn), old, "torn at write {at}");
        // The next run, whatever it is, starts by finishing this.
        begin(&c.common).unwrap();
        assert!(c.data() == after, "finished after write {at}");
        at += 1;
    }
    assert_eq!(at, steps(0, &after[..BANK]).len(), "every write was tried");
}

#[test]
fn a_run_stopped_between_the_library_and_the_favorites_is_finished_later() {
    let c = Card::new("between");
    // Another Omega process: the index is swapped, the program ends.
    fs::remove_dir_all(c.common.join("A")).unwrap();
    STOP_AT.set(Some(0));
    c.rebuild();
    STOP_AT.set(None);
    assert_ne!(build_of(&c.data()), c.index().build_id);
    // Refresh says so, instead of "nothing to do".
    let plan = refresh::plan_refresh(&c.common).unwrap();
    assert!(!plan.nothing_to_do);
    assert_eq!(plan.favorites_to_move, 1);
    let backup = tmp("between-refresh");
    let done = refresh::execute_refresh(&c.common, &plan, &plan.id, &backup).unwrap();
    assert!(!done.nothing_to_do);
    c.followed(&SONGS[1..]);
    assert!(refresh::plan_refresh(&c.common).unwrap().nothing_to_do);
    fs::remove_dir_all(backup).unwrap();
}

#[test]
fn a_sync_and_a_mirror_keep_them() {
    let c = Card::new("sync");
    let plan = c.sync(&["A/One/00 New.mp3", "Z/Last/01.mp3"], false);
    sync::execute(&plan, &plan.id, &mut None).unwrap();
    let mut all = vec!["A/One/00 New.mp3"];
    all.extend(SONGS);
    all.push("Z/Last/01.mp3");
    c.followed(&all);

    fs::remove_dir_all(c.library.join("B")).unwrap();
    let plan = c.sync(&[], true);
    let backup = tmp("sync-backup");
    sync::execute_with_mirror(&plan, &plan.id, Some(&plan.id), Some(&backup), &mut None).unwrap();
    c.followed(&["A/One/00 New.mp3", SONGS[0], SONGS[3], "Z/Last/01.mp3"]);
    // They come back with the songs.
    let plan = c.sync(&SONGS, false);
    sync::execute(&plan, &plan.id, &mut None).unwrap();
    c.followed(&all);
    fs::remove_dir_all(backup).unwrap();
}

#[test]
fn a_run_writes_one_half_and_the_players_last_save_stays_in_the_other() {
    let c = Card::new("once");
    let songs = c.songs();
    let first = songs.iter().position(|s| s == SONGS[0]).unwrap();
    // The player noted one more play of a song it could not match.
    let key = index_keys(&c.index()).unwrap()[first];
    let noted = file(
        c.index().build_id,
        &[(first, true, 4, 9)],
        &[(key, 1, 0x80, 0)],
        &[],
    );
    fs::write(&c.user, &noted).unwrap();
    let plan = c.sync(&["A/One/00 New.mp3"], false);
    sync::execute(&plan, &plan.id, &mut None).unwrap();
    let after = c.data();
    assert!(after[..BANK] == noted[..BANK], "the player's last save");
    let at = c.songs().iter().position(|s| s == SONGS[0]).unwrap();
    assert_eq!(value(&after, at), (true, 5, 9));
}

#[test]
fn a_change_set_a_tag_edit_and_a_removal_keep_them() {
    let c = Card::new("changes");
    write(&c.library.join("N/New/01.mp3"), "audio new");
    let request = changes::ChangeRequest {
        library_root: Some(c.library.clone()),
        add_albums: vec!["N/New".into()],
        remove_albums: vec!["A/One".into()],
        edits: vec![tagedit::EditRequest {
            album_id: "C/Three".into(),
            fields: tagedit::FieldEdits {
                album: Some("AAA".into()),
                artist: Some("AAA".into()),
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    };
    let plan = changes::plan_changes(&c.common, &request, &mut None).unwrap();
    changes::execute_changes(&plan, &plan.id, None, &mut None).unwrap();
    c.followed(&[SONGS[1], SONGS[2], SONGS[3], "N/New/01.mp3"]);

    let edit = tagedit::plan_edit(
        &c.common,
        &[tagedit::EditRequest {
            album_id: "B/Two".into(),
            fields: tagedit::FieldEdits {
                album: Some("ZZZ".into()),
                ..Default::default()
            },
            ..Default::default()
        }],
    )
    .unwrap();
    tagedit::execute_edit(&edit, &edit.id, "/Assets/tau/common/", &mut None).unwrap();
    c.followed(&[SONGS[1], SONGS[2], SONGS[3], "N/New/01.mp3"]);

    let gone = workbench::plan_removal(&c.common, &["N/New".to_string()]).unwrap();
    workbench::execute_removal(&gone, &gone.id, None, "/Assets/tau/common/", &mut None).unwrap();
    c.followed(&SONGS[1..]);
}

#[test]
fn a_refresh_and_its_undo_keep_them() {
    let c = Card::new("refresh");
    write(&c.common.join("A/One/00.mp3"), "audio new");
    let plan = refresh::plan_refresh(&c.common).unwrap();
    let backup = tmp("refresh-backup");
    let report = refresh::execute_refresh(&c.common, &plan, &plan.id, &backup).unwrap();
    c.followed(&["A/One/00.mp3", SONGS[0], SONGS[1], SONGS[2], SONGS[3]]);
    refresh::rollback_refresh(&c.common, &report.backup_dir).unwrap();
    c.followed(&SONGS);
    fs::remove_dir_all(backup).unwrap();
}

#[test]
fn covers_a_hand_added_library_and_the_command_line_keep_them() {
    let c = Card::new("others");
    let jpg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/images/cover455.jpg");
    fs::copy(&jpg, c.common.join("A/One/cover.jpg")).unwrap();
    fs::remove_dir_all(c.common.join("C")).unwrap();
    let plan = sync::plan_cover_files(&c.common).unwrap();
    assert_eq!(sync::execute_cover_files(&c.common, &plan, &plan.id), Ok(1));
    c.followed(&SONGS[..3]);

    // An index made elsewhere, put on the card from the Files tab.
    let live = c.common.join(sync::LIVE_INDEX);
    let made = |songs: &[&str]| {
        let folder = tmp("made").join("Assets/tau/common");
        for song in songs {
            write(&folder.join(song), format!("audio {song}"));
        }
        let scan = crate::scan_dir(&folder, true).unwrap();
        crate::build_index(&scan.entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap()
    };
    let file = tmp("picked").join(sync::LIVE_INDEX);
    fs::write(&file, made(&SONGS[1..])).unwrap();
    let (backup, sources) = (tmp("others-backup"), [file]);
    let to = core_add::Destination::Shared;
    let plan = core_add::plan_add(&c.root, CORE, "tau", to.clone(), &sources, true).unwrap();
    core_add::execute_add(
        &c.root,
        CORE,
        "tau",
        to,
        &sources,
        true,
        &plan.id,
        Some(&backup),
    )
    .unwrap();
    c.followed(&SONGS[1..]);

    assert!(is_live_index(&live) && !is_live_index(&backup.join(sync::LIVE_INDEX)));
    replace_index(&c.common, &made(&SONGS)).unwrap();
    c.followed(&SONGS);
    fs::remove_dir_all(backup).unwrap();
}

#[test]
fn a_move_between_cores_keeps_both_sides_apart() {
    let c = Card::new("move");
    let other = c.root.join("Assets/tau-test/common");
    fs::create_dir_all(&other).unwrap();
    install(&c.root, "x.Other", r#""tau-test""#, "0x0");
    let theirs = c.root.join(format!("Saves/tau-test/x.Other/{FILE_NAME}"));
    let kept = file(0x1234, &[(0, true, 1, 1)], &[], &[]);
    write(&theirs, &kept);
    let plan = sync::plan_core_copy(&c.common, &other, "/Assets/tau-test/common/", &mut None);
    let plan = plan.unwrap();
    let backup = tmp("move-backup");
    sync::execute_core_move(
        &plan,
        &plan.id,
        &plan.id,
        &c.common,
        "/Assets/tau/common/",
        &backup,
        &mut None,
    )
    .unwrap();
    // The source library is empty now: its values wait in the file for the songs.
    assert_eq!(build_of(&c.data()), c.index().build_id);
    // The other core's file belongs to a library nobody knows: untouched, and said.
    assert!(fs::read(&theirs).unwrap() == kept);
    let said = check(&other).messages();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("x.Other") && said[0].contains("older library"));
    assert!(take_messages(&c).is_empty(), "not this library's business");
    let plan = c.sync(&[], false);
    sync::execute(&plan, &plan.id, &mut None).unwrap();
    c.followed(&SONGS);
    fs::remove_dir_all(backup).unwrap();
}

#[test]
fn removing_the_library_keeps_what_is_needed_to_match_them_again() {
    let c = Card::new("removed");
    let plan = remove::plan_remove(&inspect_card(&c.root).unwrap(), CORE).unwrap();
    remove::execute_remove(&plan, &plan.id).unwrap();
    assert!(!c.common.exists() && c.user.is_file());
    install(&c.root, CORE, r#""tau""#, "0x0");
    fs::create_dir_all(&c.common).unwrap();
    let plan = c.sync(&["0/New/01.mp3"], false);
    sync::execute(&plan, &plan.id, &mut None).unwrap();
    let mut all = vec!["0/New/01.mp3"];
    all.extend(SONGS);
    c.followed(&all);

    // The same from the Files tab, with only the index chosen.
    let rel = vec![format!("Assets/tau/common/{}", sync::LIVE_INDEX)];
    let plan = core_remove::plan_remove_files(&c.root, CORE, &rel).unwrap();
    let backup = tmp("removed-backup");
    fs::remove_dir_all(c.store.join("indexes")).unwrap();
    core_remove::execute_remove_files(&c.root, CORE, &rel, &plan.id, &backup).unwrap();
    assert!(!c.common.join(sync::LIVE_INDEX).exists());
    fs::remove_dir_all(c.common.join("0")).unwrap();
    c.rebuild();
    c.followed(&SONGS);
    fs::remove_dir_all(backup).unwrap();
}

#[test]
fn an_older_copy_put_back_follows_the_library_that_is_there_now() {
    use crate::core_save_copies::{self as copies, SaveLayout};
    let c = Card::new("restore");
    let root = tmp("restore-copies");
    let layout = SaveLayout::Pocket;
    let id = copies::back_up(&c.root, CORE, layout, "Pock", &root, 100)
        .unwrap()
        .copy
        .id;
    fs::remove_dir_all(c.common.join("A")).unwrap();
    c.rebuild();
    // Long after, the library's own copy is gone: the one kept with the save is used.
    fs::write(&c.user, vec![0; FILE_SIZE]).unwrap();
    fs::remove_dir_all(&c.store).unwrap();
    let plan = copies::plan_restore(&c.root, CORE, layout, &root, &id).unwrap();
    let all: Vec<_> = plan.items.iter().map(|i| i.rel_path.clone()).collect();
    copies::execute_restore(
        &c.root, CORE, layout, "Pock", &root, &id, &all, &plan.id, 200,
    )
    .unwrap();
    c.followed(&SONGS[1..]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_interrupted_swap_is_repaired_without_losing_the_old_library() {
    let c = Card::new("crash");
    // The new index is in place, the old one was not cleaned up, and nothing was moved.
    let old = fs::read(c.common.join(sync::LIVE_INDEX)).unwrap();
    let data = c.data();
    fs::remove_dir_all(c.common.join("A")).unwrap();
    c.rebuild();
    fs::write(&c.user, &data).unwrap();
    fs::remove_dir_all(&c.store).unwrap();
    fs::write(c.common.join(sync::PREVIOUS_INDEX), &old).unwrap();
    sync::recover_index(&c.common).unwrap();
    assert!(!c.common.join(sync::PREVIOUS_INDEX).exists());
    settle(&c.common);
    c.followed(&SONGS[1..]);
}

#[test]
fn nothing_is_written_when_the_copies_cannot_be_made() {
    let c = Card::new("nocopy");
    let everything = || {
        fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else {
                    out.push((path.clone(), fs::read(path).unwrap()));
                }
            }
        }
        let mut all = Vec::new();
        walk(&c.root, &mut all);
        all.sort();
        all
    };
    write(&c.common.join("A/One/00.mp3"), "audio new");
    write(&c.library.join("New/New/01.mp3"), "audio new");
    let before = everything();
    let blocked = tmp("blocked").join("a file, not a folder");
    fs::write(&blocked, b"").unwrap();
    // A folder that cannot be made, one on the card itself, and none at all.
    for store in [Some(blocked), Some(c.root.join("Copies")), None] {
        TEST_STORE.set(Some(store));
        let refused = |r: Result<(), TauError>| {
            let e = r.unwrap_err();
            assert_eq!(e.code(), ErrorCode::UnsafeBackupLocation);
            assert!(e.message.contains("nothing was changed"), "{}", e.message);
        };
        let backup = tmp("nocopy-backup");
        let plan = c.sync(&[], false);
        refused(sync::execute(&plan, &plan.id, &mut None).map(drop));
        let plan = refresh::plan_refresh(&c.common).unwrap();
        refused(refresh::execute_refresh(&c.common, &plan, &plan.id, &backup).map(drop));
        let request = changes::ChangeRequest {
            remove_albums: vec!["C/Three".into()],
            ..Default::default()
        };
        let plan = changes::plan_changes(&c.common, &request, &mut None).unwrap();
        refused(changes::execute_changes(&plan, &plan.id, None, &mut None).map(drop));
        let gone = workbench::plan_removal(&c.common, &["C/Three".to_string()]).unwrap();
        refused(
            workbench::execute_removal(&gone, &gone.id, None, "/Assets/tau/common/", &mut None)
                .map(drop),
        );
        let plan = remove::plan_remove(&inspect_card(&c.root).unwrap(), CORE).unwrap();
        refused(remove::execute_remove(&plan, &plan.id).map(drop));
        refused(replace_index(&c.common, &fixture("new.tdb")));
        fs::remove_dir_all(backup).unwrap();
    }
    assert!(everything() == before, "the card changed");
}

#[test]
fn a_card_without_favorites_needs_no_folder_and_gets_none() {
    let c = Card::new("without");
    TEST_STORE.set(Some(None));
    fs::remove_file(&c.user).unwrap();
    c.rebuild();
    fs::write(&c.user, vec![0; FILE_SIZE]).unwrap();
    c.rebuild();
    assert!(c.data() == vec![0; FILE_SIZE]);
    assert!(names(&c.store).is_empty());
}

#[test]
fn a_core_on_its_own_platform_that_reads_taus_library_is_moved_and_an_uninstalled_one_too() {
    let c = Card::new("preview");
    // A Preview core: its own platform first, the library from TAU's (bits 25:24 of the slot).
    install(
        &c.root,
        "alfatreze.TAU Preview",
        r#""tau_preview","tau""#,
        "0x1000000",
    );
    let save = |platform: &str, core: &str| {
        let path = c.root.join(format!("Saves/{platform}/{core}/{FILE_NAME}"));
        write(&path, c.data());
        path
    };
    let preview = save("tau_preview", "alfatreze.TAU Preview");
    let removed = save("tau", "alfatreze.TAU Old");
    // The same library's number, but this core reads another folder.
    install(&c.root, "x.Elsewhere", r#""tau_dev""#, "0x0");
    let elsewhere = save("tau_dev", "x.Elsewhere");
    let before = c.data();
    fs::remove_dir_all(c.common.join("A")).unwrap();
    c.rebuild();
    c.followed(&SONGS[1..]);
    assert!(fs::read(preview).unwrap() == c.data());
    assert!(fs::read(removed).unwrap() == c.data());
    assert!(fs::read(elsewhere).unwrap() == before);
}

#[test]
fn a_refusal_is_told_once_until_something_changes() {
    let c = Card::new("told");
    let mut data = file(0x99, &[(0, true, 1, 1)], &[], &[]);
    fs::write(&c.user, &data).unwrap();
    assert!(!settle(&c.common).messages().is_empty());
    let (_, seen) = work(&c.common, Pass::Check);
    assert!(!first_time(&seen), "told already");
    assert!(!take_messages(&c).is_empty(), "the review always says it");
    data = file(0x98, &[(0, true, 1, 1)], &[], &[]);
    fs::write(&c.user, &data).unwrap();
    assert!(first_time(&work(&c.common, Pass::Check).1));
}

#[test]
fn copies_are_kept_for_a_while_and_so_is_every_library_they_need() {
    let c = Card::new("prune");
    let found = |build: u32| Found {
        path: c.user.clone(),
        platform: "tau".into(),
        core: CORE.into(),
        data: file(build, &[(0, true, 1, 1)], &[], &[]),
    };
    let dir = files_dir(&c.store, "tau", CORE);
    let _ = fs::remove_dir_all(&c.store);
    let day = 86_400;
    // Three a day for 40 days, each for its own library.
    for i in 0..120u32 {
        let f = found(1000 + i);
        let when = now() - u64::from(119 - i) / 3 * day;
        let name = format!("{when:012}-{:08x}-{}.bin", 1000 + i, short_sha(&f.data));
        write(&dir.join(name), &f.data);
        write(
            &c.store.join(format!("indexes/{:08x}-aa.tdb", 1000 + i)),
            b"x",
        );
    }
    write(&dir.join("notes.txt"), b"not ours");
    prune(&c.store, &[found(1000)]);
    let kept = names(&dir);
    // The newest 20 are of 7 days; 23 older days within the month keep one each.
    assert_eq!(kept.len(), 20 + 23 + 1, "{kept:?}");
    assert!(dir.join("notes.txt").is_file());
    let indexes = names(&c.store.join("indexes"));
    assert_eq!(indexes.len(), 20 + 23 + 1, "and the one the card needs");
    assert!(indexes[0].starts_with(&format!("{:08x}", 1000)));
    // The same content again is one copy, marked as the newest.
    let f = found(1119);
    keep_file(&c.store, &f).unwrap();
    assert_eq!(names(&dir).len(), kept.len());
}

#[test]
fn only_a_removal_that_takes_a_library_counts() {
    let c = Card::new("under");
    let roots = |rel: &str| media_roots_under(&c.root, rel).len();
    for rel in [
        "Assets",
        "Assets/tau",
        "Assets/tau/common",
        "Assets/tau/common/tau-library.tdb",
    ] {
        assert_eq!(roots(rel), 1, "{rel}");
    }
    for rel in [
        "",
        "Cores/alfatreze.TAU",
        "Assets/tau/alfatreze.TAU",
        "Assets/tau/common/a.mp3",
        "Platforms/tau.json",
    ] {
        assert_eq!(roots(rel), 0, "{rel}");
    }
}

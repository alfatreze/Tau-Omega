use super::*;
use crate::user_state::card::{TEST_STORE, take_notices};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/lyrics")
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let (from, to) = (e.path(), to.join(e.file_name()));
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(from, to).unwrap();
        }
    }
}

/// A made-up card with the example music. `slot` = the core has the player's own file, as TAU 0.9 does.
fn card(tag: &str, slot: bool) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("tau-lyrics-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let common = root.join("Assets/tau/common");
    copy(&fixture().join("music"), &common);
    let core = root.join("Cores/alfatreze.TAU");
    fs::create_dir_all(&core).unwrap();
    let file = if slot {
        "tau-user.bin"
    } else {
        "tau-other.bin"
    };
    let data = format!(
        r#"{{"data":{{"data_slots":[{{"id":1,"filename":"tau.rom"}},{{"id":11,"filename":"{file}"}}]}}}}"#
    );
    fs::write(core.join("data.json"), data).unwrap();
    (root, common)
}

fn expected() -> Vec<u8> {
    fs::read(fixture().join(FILE_NAME)).unwrap()
}

#[test]
fn the_example_music_gives_the_example_file_byte_for_byte() {
    let music = fixture().join("music");
    let found = collect(&music, &library(&music).unwrap());
    assert!(
        found.file == expected(),
        "the file differs from Tau Alpha's"
    );
    assert_eq!(
        found.timed + found.plain,
        u32::from_le_bytes(found.file[8..12].try_into().unwrap()) as usize
    );
    assert_eq!(
        found.unshowable,
        ["Files/06 japanese.lrc".replace(".lrc", ".mp3")]
    );
}

#[test]
fn only_a_card_with_tau_0_9_gets_the_file_and_a_second_run_changes_nothing() {
    let (old, common) = card("old", false);
    assert!(!wanted(&common) && !needs_write(&common));
    assert_eq!(write_for_library(&common), Notes::default());
    assert!(!common.join(FILE_NAME).exists());
    fs::remove_dir_all(old).unwrap();

    let (new, common) = card("new", true);
    assert!(needs_write(&common));
    let notes = write_for_library(&common);
    assert_eq!(notes.failed, None);
    assert!(notes.left_out.unwrap().contains("06 japanese.mp3"));
    assert!(fs::read(common.join(FILE_NAME)).unwrap() == expected());
    assert!(!needs_write(&common));
    assert!(!common.join(TEMP).exists() && !common.join(PREVIOUS).exists());
    fs::remove_dir_all(new).unwrap();
}

#[test]
fn a_file_that_is_there_stays_when_no_words_are_found() {
    let (root, common) = card("keep", true);
    for dir in ["Files", "Flac", "Tags"] {
        for e in fs::read_dir(common.join(dir)).unwrap().flatten() {
            if e.path()
                .extension()
                .is_some_and(|x| x != "mp3" && x != "flac")
            {
                fs::remove_file(e.path()).unwrap();
            } else {
                fs::write(e.path(), b"no tag").unwrap();
            }
        }
    }
    fs::write(common.join(FILE_NAME), b"from another tool").unwrap();
    assert_eq!(write_for_library(&common), Notes::default());
    assert_eq!(
        fs::read(common.join(FILE_NAME)).unwrap(),
        b"from another tool"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_failed_write_is_reported_and_leaves_the_library() {
    let (root, common) = card("fail", true);
    let library = fs::read(common.join(sync::LIVE_INDEX)).unwrap();
    // A folder in the way of the temporary file.
    fs::create_dir_all(common.join(TEMP).join("x")).unwrap();
    TEST_STORE.with(|s| *s.borrow_mut() = Some(None));
    take_notices();
    crate::user_state::card::settle(&common);
    let notices = take_notices();
    assert!(
        notices
            .iter()
            .any(|n| n.starts_with("The library is fine, but the lyrics")),
        "{notices:?}"
    );
    assert_eq!(fs::read(common.join(sync::LIVE_INDEX)).unwrap(), library);
    assert!(!common.join(FILE_NAME).exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_refresh_writes_them_and_knows_when_only_they_are_missing() {
    let (root, common) = card("refresh", true);
    let backups = root.with_extension("backups");
    TEST_STORE.with(|s| *s.borrow_mut() = Some(Some(root.with_extension("store"))));
    let run = |lyrics: bool| {
        let plan = crate::refresh::plan_refresh(&common).unwrap();
        assert_eq!(plan.lyrics_to_write, lyrics);
        crate::refresh::execute_refresh(&common, &plan, &plan.id, &backups).unwrap()
    };
    run(true);
    let first = fs::read(common.join(FILE_NAME)).unwrap();
    assert!(run(false).nothing_to_do);
    // Words that came later, with the music unchanged.
    fs::write(
        common.join("Files/05 none.lrc"),
        "[00:01.00]Now there are\n",
    )
    .unwrap();
    assert!(!run(true).nothing_to_do);
    assert!(fs::read(common.join(FILE_NAME)).unwrap().len() > first.len());
    assert!(run(false).nothing_to_do);
    for dir in [root.clone(), backups, root.with_extension("store")] {
        let _ = fs::remove_dir_all(dir);
    }
}

#[test]
fn a_sync_takes_the_words_next_to_a_song_along_only_for_tau_0_9() {
    for slot in [true, false] {
        let (root, common) = card(if slot { "sync9" } else { "sync8" }, slot);
        for dir in ["Files", "Flac", "Tags", "Cue"] {
            fs::remove_dir_all(common.join(dir)).unwrap();
        }
        fs::remove_file(common.join(sync::LIVE_INDEX)).unwrap();
        let from = root.with_extension("music");
        let _ = fs::remove_dir_all(&from);
        copy(&fixture().join("music/Files"), &from.join("Album"));
        fs::rename(
            from.join("Album/01 lrc.mp3"),
            from.join("Album/01 Песня.mp3"),
        )
        .unwrap();
        fs::rename(
            from.join("Album/01 lrc.lrc"),
            from.join("Album/01 Песня.lrc"),
        )
        .unwrap();
        fs::write(from.join("Album/notes.txt"), "not a song's words").unwrap();
        TEST_STORE.with(|s| *s.borrow_mut() = Some(Some(root.with_extension("store"))));
        let sources = [from.join("Album")];
        let plan = sync::plan(
            &sources,
            &common,
            "/Assets/tau/common/",
            Default::default(),
            &mut None,
        )
        .unwrap();
        let words: Vec<String> = plan
            .items
            .iter()
            .filter(|i| !sync::audio_file(&i.source))
            .map(|i| {
                i.destination
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(!words.is_empty(), slot, "{words:?}");
        assert!(!words.iter().any(|w| w == "notes.txt"));
        sync::execute(&plan, &plan.id, &mut None).unwrap();
        assert_eq!(common.join(FILE_NAME).is_file(), slot);
        if slot {
            // Under the song's own card name, so the writer finds them.
            let ix = library(&common).unwrap();
            let found = collect(&common, &ix);
            let on_computer = fs::read_dir(from.join("Album"))
                .unwrap()
                .flatten()
                .filter(|e| sync::audio_file(&e.path()) && file_beside(&e.path()).is_some())
                .count();
            // One is Japanese and one is blank.
            assert_eq!(found.timed + found.plain, on_computer - 2);
            assert!(found.timed > 0);
        }
        for dir in [root.clone(), from, root.with_extension("store")] {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

#[test]
fn damaged_tags_and_odd_times_never_stop_the_run() {
    assert_eq!(
        read_lines("[ar:X]\n[00:01]a\nno time\n"),
        (true, vec![(1000, "a".into())])
    );
    assert!(!read_lines("[99999:99]a").0);
    assert_eq!(offset(" [OFFSET: +250 ]"), Some(250));
    assert_eq!(comment(&[5, 0, 0, 0, 1]), None);
    assert_eq!(
        comment(&[0, 0, 0, 0, 1, 0, 0, 0, 255, 255, 255, 255, b'L']),
        None
    );
    let dir = std::env::temp_dir().join(format!("tau-lyrics-tags-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let whole = fs::read(fixture().join("music/Tags/1 utf16.mp3")).unwrap();
    for cut in 0..whole.len().min(400) {
        fs::write(dir.join("a.mp3"), &whole[..cut]).unwrap();
        let _ = text_of(&dir.join("a.mp3"));
    }
    fs::remove_dir_all(dir).unwrap();
}

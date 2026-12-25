use super::super::{STOP_AT, TEST_STORE};
use super::*;
use crate::user_state::{FILE_SIZE, edit::contents};

const CORE: &str = "alfatreze.TAU";

struct Card {
    root: PathBuf,
    file: PathBuf,
    store: PathBuf,
}

impl Card {
    /// Tau Alpha's example library and file, on a made-up card with TAU 0.9.
    fn new(name: &str, user: &str) -> Card {
        let root = std::env::temp_dir().join(format!(
            "tau-mine-{name}-{}-{}",
            std::process::id(),
            crate::test_uniq()
        ));
        let store = root.with_extension("store");
        TEST_STORE.set(Some(Some(store.clone())));
        let c = Card {
            file: root.join(format!("Saves/tau/{CORE}/{FILE_NAME}")),
            root,
            store,
        };
        let core = c.root.join("Cores").join(CORE);
        for dir in [
            &core,
            c.file.parent().unwrap(),
            &c.root.join("Assets/tau/common"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(
            core.join("core.json"),
            r#"{"core":{"metadata":{"platform_ids":["tau"]}}}"#,
        )
        .unwrap();
        fs::write(
            core.join("data.json"),
            r#"{"data":{"data_slots":[{"id":5,"filename":"tau-library.tdb","parameters":"0x0"},{"id":11,"filename":"tau-user.bin"}]}}"#,
        )
        .unwrap();
        c.library("new.tdb");
        if !user.is_empty() {
            fs::write(&c.file, fixture(user)).unwrap();
        }
        c
    }

    fn library(&self, name: &str) {
        fs::write(
            self.root.join("Assets/tau/common").join(sync::LIVE_INDEX),
            fixture(name),
        )
        .unwrap();
    }

    fn data(&self) -> Vec<u8> {
        fs::read(&self.file).unwrap()
    }

    fn open(&self) -> Mine {
        open(&self.root, CORE).unwrap()
    }

    fn edit(&self, edit: &Edit) -> Result<Mine, TauError> {
        change(&self.root, CORE, &self.open().seen, edit)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        STOP_AT.set(None);
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(&self.store);
    }
}

fn fixture(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/user_state");
    fs::read(dir.join(name)).unwrap()
}

fn star(track: u16, on: bool) -> Edit {
    Edit::Favorite {
        tracks: vec![track],
        on,
    }
}

fn create(tracks: Vec<u16>) -> Edit {
    Edit::Create { name: None, tracks }
}

#[test]
fn a_card_shows_what_the_player_keeps_and_an_edit_is_copied_first() {
    let c = Card::new("show", "after.bin");
    let state = cores(&c.root);
    assert_eq!((state.len(), &state[0].problem), (1, &None));
    let mine = c.open();
    let ix = parse(fixture("new.tdb")).unwrap();
    assert_eq!(mine.library.len(), usize::from(ix.counts.tracks));
    assert!(
        mine.library
            .iter()
            .all(|t| !t.title.is_empty() && !t.artist.is_empty())
    );
    assert_eq!(mine.playlists[0].name, "Mine");
    assert!(
        mine.playlists[0].tracks.contains(&None),
        "a missing track is shown"
    );
    assert!(!mine.plays.is_empty() && mine.copies.is_empty());

    let before = c.data();
    let after = c.edit(&star(0, true)).unwrap();
    assert!(after.favorites.contains(&0) && after.library.is_empty());
    assert_eq!(after.plays, mine.plays);
    assert_eq!(after.copies.len(), 1);
    let kept = files_dir(&c.store, "tau", CORE).join(&after.copies[0].name);
    assert_eq!(fs::read(kept).unwrap(), before);
    // The same state again writes nothing and copies nothing.
    let now = c.data();
    assert_eq!(c.edit(&star(0, true)).unwrap().copies.len(), 1);
    assert_eq!(c.data(), now);
}

#[test]
fn an_edit_for_a_state_that_is_gone_is_refused() {
    let c = Card::new("stale", "after.bin");
    let seen = c.open().seen;
    c.edit(&Edit::Delete { list: 0 }).unwrap();
    let before = c.data();
    let e = change(&c.root, CORE, &seen, &Edit::Delete { list: 0 }).unwrap_err();
    assert_eq!(e.code(), ErrorCode::SourceChangedSincePlan);
    let seen = c.open().seen;
    c.library("old.tdb");
    assert!(change(&c.root, CORE, &seen, &star(1, true)).is_err());
    assert_eq!(c.data(), before);
}

#[test]
fn a_file_of_an_earlier_library_is_moved_and_then_edited() {
    let c = Card::new("moved", "before.bin");
    c.library("old.tdb");
    super::super::protect(&c.root.join("Assets/tau/common")).unwrap();
    c.library("new.tdb");
    // Shown as it will be, with nothing written yet.
    let mine = c.open();
    assert_eq!(c.data(), fixture("before.bin"));
    let moved = contents(&fixture("after.bin"), mine.library.len()).unwrap();
    assert_eq!(
        (&mine.favorites, &mine.plays),
        (&moved.favorites, &moved.plays)
    );
    // An edit that is refused does not move it either.
    assert!(c.edit(&Edit::Delete { list: 9 }).is_err());
    assert_eq!(c.data(), fixture("before.bin"));
    let after = c.edit(&star(0, true)).unwrap();
    assert!(after.favorites.contains(&0));
    // Two generations, as the first example edit: the move, then the edit.
    let steps: serde_json::Value = serde_json::from_slice(&fixture("edits/steps.json")).unwrap();
    assert_eq!(
        sync::sha256_bytes(&c.data()),
        steps["steps"][0]["after"]["sha256"]
    );
    assert_eq!(after.copies.len(), 2);

    // Not known which library it belongs to: nothing can be edited.
    let c = Card::new("unknown", "before.bin");
    assert!(
        open(&c.root, CORE)
            .unwrap_err()
            .message
            .contains("older library")
    );
    assert!(cores(&c.root)[0].problem.is_some());
}

#[test]
fn plays_and_marks_the_player_noted_meanwhile_go_in_before_an_edit() {
    use crate::user_state::{FAVORITE, SOVF, USED, build_bank, key_bytes};
    let c = Card::new("waiting", "after.bin");
    let ix = parse(fixture("new.tdb")).unwrap();
    let keys = index_keys(&ix).unwrap();
    let mine = c.open();
    let track = (0..keys.len() as u16)
        .find(|t| !mine.favorites.contains(t))
        .unwrap();
    let Parsed::Valid(mut g) = parse_file(&c.data()) else {
        panic!()
    };
    let overflow = &mut g.sections.iter_mut().find(|(id, _)| *id == SOVF).unwrap().1;
    overflow.fill(0);
    overflow[..6].copy_from_slice(&key_bytes(keys[usize::from(track)]));
    overflow[6..10].copy_from_slice(&[2, USED | FAVORITE, 0, 0]);
    let bank = build_bank(g.seq, g.build, &g.sections).unwrap();
    let mut data = c.data();
    data[g.bank * BANK..(g.bank + 1) * BANK].copy_from_slice(&bank);
    fs::write(&c.file, data).unwrap();
    // The page shows the mark; taking it away is not undone by the record later.
    let shown = c.open();
    assert!(shown.favorites.contains(&track));
    let after = c.edit(&star(track, false)).unwrap();
    assert!(!after.favorites.contains(&track));
    assert_eq!(after.plays, shown.plays);
    super::super::settle(&c.root.join("Assets/tau/common"));
    assert!(!c.open().favorites.contains(&track));
}

#[test]
fn a_new_file_can_be_filled_and_a_missing_one_is_never_made() {
    let c = Card::new("first", "");
    let e = open(&c.root, CORE).unwrap_err();
    assert!(
        e.message.contains("Start TAU on the Pocket once"),
        "{}",
        e.message
    );
    assert!(restore(&c.root, CORE, "x").is_err() && !c.file.exists());
    fs::write(&c.file, vec![0; FILE_SIZE]).unwrap();
    let mine = c.open();
    assert_eq!((mine.next_number, mine.playlists.len()), (1, 0));
    let after = c.edit(&create(vec![0, 1])).unwrap();
    assert_eq!(after.playlists[0].name, "Playlist 1");
    assert_eq!(after.playlists[0].tracks, [Some(0), Some(1)]);
    // A core without the file in its list (TAU 0.8) is not offered.
    fs::write(c.root.join("Cores").join(CORE).join("data.json"), "{}").unwrap();
    assert!(cores(&c.root).is_empty() && open(&c.root, CORE).is_err());
    assert!(open(&c.root, "../Cores/alfatreze.TAU").is_err());
}

#[test]
fn a_copy_can_be_put_back_even_when_the_file_is_damaged() {
    let c = Card::new("restore", "after.bin");
    let first = c.open();
    c.edit(&Edit::Delete { list: 0 }).unwrap();
    let now = c.edit(&star(0, true)).unwrap();
    assert_eq!(now.copies.len(), 2);
    let back = restore(&c.root, CORE, &now.copies[1].name).unwrap();
    assert_eq!(
        (&back.favorites, &back.playlists),
        (&first.favorites, &first.playlists)
    );
    assert_eq!(back.copies.len(), 3, "putting back can be undone too");

    let mut damaged = c.data();
    damaged[100] ^= 1;
    damaged[BANK + 100] ^= 1;
    fs::write(&c.file, &damaged).unwrap();
    let state = &cores(&c.root)[0];
    assert!(state.problem.as_ref().unwrap().contains("damaged"));
    assert!(change(&c.root, CORE, "x", &star(1, true)).is_err());
    let back = restore(&c.root, CORE, &state.copies[0].name).unwrap();
    assert!(back.playlists.is_empty() && back.favorites.contains(&0));
    assert!(restore(&c.root, CORE, "../../lock").is_err());
}

#[test]
fn a_copy_of_an_earlier_library_is_moved_when_it_is_put_back() {
    let c = Card::new("oldcopy", "before.bin");
    c.library("old.tdb");
    super::super::protect(&c.root.join("Assets/tau/common")).unwrap();
    c.library("new.tdb");
    super::super::settle(&c.root.join("Assets/tau/common"));
    let was = c.open();
    c.edit(&Edit::Delete { list: 0 }).unwrap();
    let old = c.open().copies.pop().unwrap();
    assert_eq!(
        fs::read(files_dir(&c.store, "tau", CORE).join(&old.name)).unwrap(),
        fixture("before.bin")
    );
    let back = restore(&c.root, CORE, &old.name).unwrap();
    assert_eq!(
        (back.favorites, back.plays, back.playlists),
        (was.favorites, was.plays, was.playlists)
    );
}

#[test]
fn a_card_pulled_at_any_point_keeps_the_last_good_state() {
    let steps = 2 + (BANK - 4).div_ceil(8192);
    for stop in 0..steps {
        let c = Card::new("pulled", "after.bin");
        let before = c.open();
        STOP_AT.set(Some(stop));
        assert!(c.edit(&create(vec![1])).is_err());
        STOP_AT.set(None);
        let after = c.open();
        assert_eq!(
            (&after.favorites, &after.playlists),
            (&before.favorites, &before.playlists),
            "stopped at {stop}"
        );
        assert_eq!(
            c.edit(&create(vec![1])).unwrap().playlists.len(),
            before.playlists.len() + 1
        );
    }
}

#[test]
fn nothing_is_written_without_a_copy_on_this_computer() {
    let c = Card::new("nocopy", "after.bin");
    let before = c.data();
    TEST_STORE.set(Some(None));
    assert!(c.edit(&star(0, true)).is_err());
    TEST_STORE.set(Some(Some(c.root.join("on-the-card"))));
    assert!(c.edit(&star(0, true)).is_err());
    fs::create_dir_all(&c.store).unwrap();
    fs::write(c.store.join("files"), "in the way").unwrap();
    TEST_STORE.set(Some(Some(c.store.clone())));
    assert!(c.edit(&star(0, true)).is_err());
    assert_eq!(c.data(), before);
}

#[test]
fn m3u_files_go_in_and_out_and_none_is_overwritten() {
    let c = Card::new("m3u", "after.bin");
    let mine = c.open();
    let out = c.root.with_extension("m3u");
    let left_out = write_m3u(&c.root, CORE, &mine.seen, 0, &out).unwrap();
    let missing = mine.playlists[0]
        .tracks
        .iter()
        .filter(|t| t.is_none())
        .count();
    assert!(left_out >= missing);
    let again = write_m3u(&c.root, CORE, &mine.seen, 0, &out).unwrap_err();
    assert_eq!(again.code(), ErrorCode::NameCollision);
    let back = read_m3u(&c.root, CORE, &out).unwrap();
    assert_eq!(back.tracks.len() + left_out, mine.playlists[0].tracks.len());
    assert_eq!(back.left_out, 0);
    fs::remove_file(out).unwrap();
}

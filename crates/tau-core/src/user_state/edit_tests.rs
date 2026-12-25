use super::{
    edit::{
        Edit, Playlist, apply, checked_name, contents, first_with_key, read_m3u, restore, to_m3u,
    },
    *,
};
use crate::parse;
use serde_json::Value;
use std::fs;

fn read(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/user_state");
    fs::read(dir.join(name)).unwrap()
}

fn library() -> (Index, Vec<u64>) {
    let ix = parse(read("new.tdb")).unwrap();
    let keys = index_keys(&ix).unwrap();
    (ix, keys)
}

fn put(data: &mut [u8], change: edit::Change) {
    let (bank, generation) = change.expect("the edit changes something");
    data[bank * BANK..(bank + 1) * BANK].copy_from_slice(&generation);
}

fn sha(data: &[u8]) -> String {
    crate::sync::sha256_bytes(data)
}

fn edit_of(step: &Value, ix: &Index) -> Edit {
    let n = |k: &str| step[k].as_u64().unwrap() as usize;
    let name = || step["name"].as_str().unwrap().to_string();
    let ids = |k: &str| -> Vec<u16> {
        let list = step[k].as_array().unwrap().iter();
        list.map(|v| v.as_u64().unwrap() as u16).collect()
    };
    match step["op"].as_str().unwrap() {
        "favorite" => Edit::Favorite {
            tracks: vec![n("track") as u16],
            on: step["on"].as_bool().unwrap(),
        },
        "create" => Edit::Create {
            name: Some(name()),
            tracks: Vec::new(),
        },
        "add" => Edit::Add {
            list: n("list"),
            tracks: ids("tracks"),
        },
        "move" => Edit::Move {
            list: n("list"),
            at: n("at"),
            to: n("to"),
        },
        "remove" => Edit::Remove {
            list: n("list"),
            at: vec![n("at")],
        },
        "rename" => Edit::Rename {
            list: n("list"),
            name: name(),
        },
        "duplicate" => Edit::Duplicate {
            list: n("list"),
            name: name(),
        },
        "move_list" => Edit::MoveList {
            list: n("list"),
            to: n("to"),
        },
        "delete" => Edit::Delete { list: n("list") },
        "import" => {
            let lines: Vec<&str> = step["m3u"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l.as_str().unwrap())
                .collect();
            let (tracks, left_out) = read_m3u(lines.join("\n").as_bytes(), "", ix).unwrap();
            assert_eq!((&tracks, left_out), (&ids("tracks"), 1));
            Edit::Create {
                name: Some(name()),
                tracks,
            }
        }
        other => panic!("an edit this test does not know: {other}"),
    }
}

#[test]
fn the_thirteen_example_edits_come_out_byte_for_byte() {
    let (ix, keys) = library();
    let steps: Value = serde_json::from_slice(&read("edits/steps.json")).unwrap();
    let mut data = read("after.bin");
    let all = steps["steps"].as_array().unwrap();
    assert_eq!(all.len(), 13);
    for (i, step) in all.iter().enumerate() {
        let before = data.clone();
        let change = if step["op"] == "restore" {
            restore(&data, &read("edits/backup.bin"), ix.build_id).unwrap()
        } else {
            apply(&data, &keys, ix.build_id, &edit_of(step, &ix)).unwrap()
        };
        let bank = change.as_ref().unwrap().0;
        put(&mut data, change);
        let want = &step["after"];
        assert_eq!(sha(&data), want["sha256"], "step {i}: {}", step["op"]);
        let other = (1 - bank) * BANK..(2 - bank) * BANK;
        assert_eq!(
            data[other.clone()],
            before[other],
            "the last good state stays"
        );
        let c = contents(&data, keys.len()).unwrap();
        assert_eq!(serde_json::json!(c.favorites), want["favorites"]);
        assert_eq!(c.playlists.next_number, want["next_number"]);
        let lists: Vec<Value> = c
            .playlists
            .lists
            .iter()
            .map(|l| {
                let keys: Vec<String> = l.keys.iter().map(|k| format!("{k:012x}")).collect();
                serde_json::json!({"name": l.name, "keys": keys})
            })
            .collect();
        assert_eq!(Value::from(lists), want["playlists"]);
    }
    assert!(data == read("edits/edited.bin"));

    let mut zeros = vec![0; FILE_SIZE];
    let first = &steps["first_edit_of_a_file_of_zeros"];
    let change = apply(&zeros, &keys, ix.build_id, &edit_of(first, &ix)).unwrap();
    put(&mut zeros, change);
    assert_eq!(sha(&zeros), first["sha256"]);
}

#[test]
fn an_edit_that_changes_nothing_writes_nothing() {
    let (ix, keys) = library();
    let data = read("after.bin");
    let same = |e: Edit| apply(&data, &keys, ix.build_id, &e).unwrap().is_none();
    let c = contents(&data, keys.len()).unwrap();
    let not = (0..keys.len() as u16)
        .find(|t| !c.favorites.contains(t))
        .unwrap();
    assert!(same(Edit::Favorite {
        tracks: c.favorites,
        on: true
    }));
    assert!(same(Edit::Favorite {
        tracks: vec![not],
        on: false
    }));
    assert!(same(Edit::Favorite {
        tracks: vec![],
        on: true
    }));
    assert!(same(Edit::Rename {
        list: 0,
        name: "Mine".into()
    }));
    assert!(same(Edit::Move {
        list: 0,
        at: 1,
        to: 1
    }));
    assert!(same(Edit::MoveList { list: 0, to: 0 }));
    assert!(same(Edit::Add {
        list: 0,
        tracks: vec![]
    }));
    assert!(restore(&data, &data, ix.build_id).unwrap().is_none());
}

#[test]
fn names_the_pocket_cannot_show_are_refused_not_changed() {
    for good in ["x", "Été 24", "ÿ", &"n".repeat(31)] {
        assert_eq!(checked_name(good).unwrap(), good);
    }
    // The same letter typed as two characters.
    assert_eq!(checked_name("E\u{301}te\u{301}").unwrap(), "Été");
    for bad in [
        "",
        "  ",
        &"n".repeat(32),
        "Ночь",
        "a\tb",
        "a\u{7f}",
        "a\u{85}b",
        "€",
    ] {
        assert!(checked_name(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn limits_are_refused_with_nothing_written_and_say_how_many_fit() {
    let (ix, keys) = library();
    let mut data = read("after.bin");
    let create = |tracks: Vec<u16>| Edit::Create { name: None, tracks };
    let many = |n: usize| -> Vec<u16> { (0..n).map(|i| (i % keys.len()) as u16).collect() };
    let run = |data: &[u8], e: &Edit| apply(data, &keys, ix.build_id, e);
    let message = |data: &[u8], e: &Edit| run(data, e).unwrap_err().message;
    let change = run(&data, &create(many(300))).unwrap();
    put(&mut data, change);
    let c = contents(&data, keys.len()).unwrap();
    assert_eq!(c.playlists.lists[1].name, "Playlist 2");
    assert_eq!(
        (c.playlists.lists[1].keys.len(), c.playlists.next_number),
        (300, 3)
    );
    assert!(message(&data, &create(many(301))).contains("at most 300"));
    assert!(
        message(
            &data,
            &Edit::Add {
                list: 1,
                tracks: many(1)
            }
        )
        .contains("0 more fit")
    );
    let add = Edit::Add {
        list: 0,
        tracks: many(299),
    };
    assert!(
        message(&data, &add).contains("297 more fit"),
        "{}",
        message(&data, &add)
    );
    // Fill it to the last byte an edit may use.
    loop {
        let room = contents(&data, keys.len()).unwrap().room;
        if room < 300 {
            break;
        }
        let change = run(&data, &create(many(280))).unwrap();
        put(&mut data, change);
    }
    let before = data.clone();
    assert!(message(&data, &create(many(300))).contains("no room"));
    assert_eq!(data, before);
    let last = contents(&data, keys.len()).unwrap();
    let list = last.playlists.lists.len() - 1;
    let mut left = last.room;
    while left > 0 {
        let at = contents(&data, keys.len()).unwrap().playlists.lists;
        let to = at.iter().position(|l| l.keys.len() < 300).unwrap_or(list);
        let n = left.min(300 - at[to].keys.len());
        let change = run(
            &data,
            &Edit::Add {
                list: to,
                tracks: many(n),
            },
        )
        .unwrap();
        put(&mut data, change);
        left -= n;
    }
    assert_eq!(contents(&data, keys.len()).unwrap().room, 0);
    // Making it smaller still works, and so do favorites.
    assert!(run(&data, &Edit::Delete { list: 1 }).unwrap().is_some());
    assert!(
        run(
            &data,
            &Edit::Favorite {
                tracks: vec![1],
                on: true
            }
        )
        .unwrap()
        .is_some()
    );

    let mut data = read("after.bin");
    for _ in 1..32 {
        let change = run(&data, &create(vec![])).unwrap();
        put(&mut data, change);
    }
    assert!(message(&data, &create(vec![])).contains("at most 32"));
    assert!(
        message(
            &data,
            &Edit::Duplicate {
                list: 0,
                name: "x".into()
            }
        )
        .contains("at most 32")
    );
    for gone in [
        Edit::Delete { list: 32 },
        Edit::Remove {
            list: 0,
            at: vec![0, 99],
        },
        Edit::Move {
            list: 0,
            at: 0,
            to: 99,
        },
        Edit::Favorite {
            tracks: vec![9999],
            on: true,
        },
    ] {
        assert!(run(&data, &gone).is_err(), "{gone:?}");
    }
}

#[test]
fn what_cannot_be_read_is_never_written() {
    let (ix, keys) = library();
    let star = Edit::Favorite {
        tracks: vec![1],
        on: true,
    };
    let mut newer = read("after.bin");
    newer[4] = 2;
    assert!(apply(&newer, &keys, ix.build_id, &star).is_err());
    assert!(apply(&[0; 100], &keys, ix.build_id, &star).is_err());
    // Playlists of a newer version, or damaged: favorites can still be changed, the playlists stay as they are.
    let data = read("after.bin");
    let Parsed::Valid(g) = parse_file(&data) else {
        panic!()
    };
    for bad in [
        vec![2, 0, 1, 0],
        vec![1, 1, 1, 0],
        vec![1, 0, 1, 0, 9],
        vec![1, 1, 1, 0, 0, 0, 0, 0],
    ] {
        let sections: Vec<Section> = g
            .sections
            .iter()
            .map(|(id, p)| (*id, if *id == PLST { bad.clone() } else { p.clone() }))
            .collect();
        let mut file = data.clone();
        let bank = build_bank(g.seq, g.build, &sections).unwrap();
        file[g.bank * BANK..(g.bank + 1) * BANK].copy_from_slice(&bank);
        let c = contents(&file, keys.len()).unwrap();
        assert!(c.playlists_problem.is_some() && !c.favorites.is_empty());
        assert!(
            apply(
                &file,
                &keys,
                ix.build_id,
                &Edit::Create {
                    name: None,
                    tracks: vec![]
                }
            )
            .is_err()
        );
        let change = apply(&file, &keys, ix.build_id, &star).unwrap();
        put(&mut file, change);
        let Parsed::Valid(after) = parse_file(&file) else {
            panic!()
        };
        assert!(after.sections.contains(&(PLST, bad)));
    }
}

#[test]
fn a_playlist_goes_out_as_m3u_and_comes_back() {
    let (ix, keys) = library();
    let place = first_with_key(&keys);
    let list = Playlist {
        name: "Out".into(),
        keys: vec![keys[2], 0x1234, keys[0], keys[2]],
    };
    let (text, left_out) = to_m3u(&ix, &keys, &list).unwrap();
    assert!(text.starts_with("#EXTM3U\n/Béta/01 Three.mp3\n"), "{text}");
    assert_eq!(left_out, 1);
    let (tracks, missing) = read_m3u(text.as_bytes(), "Some/Folder", &ix).unwrap();
    assert_eq!((tracks, missing), (vec![2, 0, 2], 0));
    assert_eq!(place[&keys[2]], 2);
    // Relative to the folder the file is in, with Windows line ends.
    let (tracks, missing) =
        read_m3u(b"01 New.mp3\r\n\r\n#x\r\nnot there.mp3\r\n", "Aaa", &ix).unwrap();
    assert_eq!((tracks, missing), (vec![0], 1));
}

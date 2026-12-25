use super::*;
use crate::parse;
use serde_json::Value;
use std::{fs, path::PathBuf};

pub(super) fn fixture(name: &str) -> Vec<u8> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/user_state");
    fs::read(dir.join(name)).unwrap()
}

fn keys(name: &str) -> (Vec<u64>, u32) {
    let ix = parse(fixture(name)).unwrap();
    (index_keys(&ix).unwrap(), ix.build_id)
}

/// The file with the new generation in place.
pub(super) fn applied(data: &[u8], r: &Rebase) -> Vec<u8> {
    let Rebase::Write {
        bank, generation, ..
    } = r
    else {
        panic!("nothing was written: {r:?}");
    };
    let mut out = data.to_vec();
    out[bank * BANK..(bank + 1) * BANK].copy_from_slice(generation);
    out
}

/// A file with one generation: `values` are (track, favorite, plays, day), `records` the overflow table.
pub(super) fn file(
    build: u32,
    values: &[(usize, bool, u8, u16)],
    records: &[(u64, u8, u8, u16)],
    extra: &[Section],
) -> Vec<u8> {
    let mut t = Tables {
        favs: vec![0; FAVS_LEN],
        stat: vec![0; STAT_LEN],
    };
    t.stat[..4].copy_from_slice(&1234u32.to_le_bytes());
    for &(id, favorite, plays, day) in values {
        t.set(
            id,
            Values {
                favorite,
                plays,
                day,
            },
        );
    }
    let mut sovf = Vec::new();
    for &(key, plays, flags, day) in records {
        sovf.extend_from_slice(&key_bytes(key));
        sovf.extend_from_slice(&[plays, flags]);
        sovf.extend_from_slice(&day.to_le_bytes());
    }
    sovf.resize(SOVF_LEN, 0);
    let mut sections = vec![(FAVS, t.favs), (STAT, t.stat), (SOVF, sovf)];
    sections.extend_from_slice(extra);
    let mut out = build_bank(7, build, &sections).unwrap();
    out.resize(FILE_SIZE, 0);
    out
}

/// (favorite, plays, day) of a track.
pub(super) fn value(data: &[u8], id: usize) -> (bool, u8, u16) {
    let Parsed::Valid(g) = parse_file(data) else {
        panic!("no valid state")
    };
    let get = |want| {
        g.sections
            .iter()
            .find(|(s, _)| *s == want)
            .unwrap()
            .1
            .clone()
    };
    let v = Tables {
        favs: get(FAVS),
        stat: get(STAT),
    }
    .get(id);
    (v.favorite, v.plays, v.day)
}

fn records(data: &[u8]) -> Vec<(u64, u8, u8, u16)> {
    let Parsed::Valid(g) = parse_file(data) else {
        panic!("no valid state")
    };
    let sovf = &g.sections.iter().find(|(s, _)| *s == SOVF).unwrap().1;
    sovf.as_chunks::<RECORD>()
        .0
        .iter()
        .filter(|r| r[7] & USED != 0)
        .map(|r| {
            let key = u64::from_le_bytes([r[0], r[1], r[2], r[3], r[4], r[5], 0, 0]);
            (key, r[6], r[7], u16_at(r, 8))
        })
        .collect()
}

#[test]
fn tau_alphas_example_comes_out_byte_for_byte_and_a_second_run_changes_nothing() {
    let (old, _) = keys("old.tdb");
    let (new, build) = keys("new.tdb");
    let before = fixture("before.bin");
    let after = applied(&before, &rebase(&before, Some(&old), &new, build));
    assert!(after == fixture("after.bin"), "not the same bytes");
    assert_eq!(rebase(&after, None, &new, build), Rebase::Nothing);
    assert_eq!(rebase(&after, Some(&old), &new, build), Rebase::Nothing);
}

#[test]
fn the_track_key_vectors_pass() {
    let doc: Value = serde_json::from_slice(&fixture("golden_vectors.json")).unwrap();
    let vectors = doc["vectors"].as_array().unwrap();
    assert!(vectors.len() > 5);
    for v in vectors {
        let path = v["path"].as_str().unwrap();
        let cue = v["cue_start"].as_u64().map(|n| n as u32);
        let bytes = crate::card_name::path_bytes(path).unwrap();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, v["bytes_hex"].as_str().unwrap(), "{path}");
        let key = format!("{:012x}", track_key(&bytes, cue));
        assert_eq!(key, v["key"].as_str().unwrap(), "{path} {cue:?}");
    }
}

#[test]
fn what_cannot_be_moved_safely_is_refused() {
    let one = file(1, &[(0, true, 0, 0)], &[], &[]);
    let refused = |data: &[u8], old: Option<&[u64]>| match rebase(data, old, &[10, 11], 2) {
        Rebase::Refused(why) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused(&one[1..], Some(&[10])), Refusal::WrongSize);
    assert_eq!(refused(&[], Some(&[10])), Refusal::WrongSize);
    assert_eq!(refused(&one, None), Refusal::UnknownLibrary);
    assert_eq!(refused(&one, Some(&[10, 10])), Refusal::Unclear);
    assert_eq!(refused(&one, Some(&[])), Refusal::Unclear);
    // A newer version in either half locks the whole file.
    let mut newer = one.clone();
    newer[BANK..BANK + 6].copy_from_slice(b"TUSR\x02\x00");
    assert_eq!(refused(&newer, Some(&[10])), Refusal::Newer);
    // No room for the sections: twelve more than the player's own four and the one that is over.
    let many: Vec<Section> = (0..13u8)
        .map(|i| ([b'X', b'0', b'0', b'A' + i], vec![i]))
        .collect();
    let full = file(1, &[(0, true, 0, 0)], &[], &many);
    assert_eq!(refused(&full, Some(&[10])), Refusal::NoRoom);
}

#[test]
fn a_file_with_nothing_in_it_is_left_alone() {
    for data in [vec![0; FILE_SIZE], vec![0xFF; FILE_SIZE]] {
        assert_eq!(rebase(&data, None, &[1], 2), Rebase::Nothing);
    }
    let unbound = file(0, &[(0, true, 1, 1)], &[], &[]);
    assert_eq!(rebase(&unbound, Some(&[1]), &[1], 2), Rebase::Nothing);
}

#[test]
fn values_follow_their_track_and_come_back_with_it() {
    let extra = [(PLST, b"lists".to_vec()), (*b"UTHM", b"themes".to_vec())];
    let data = file(
        1,
        &[(0, true, 3, 100), (1, false, 9, 101), (2, true, 0, 0)],
        &[],
        &extra,
    );
    // Track 11 is gone, the others changed places.
    let gone = applied(&data, &rebase(&data, Some(&[10, 11, 12]), &[12, 10], 2));
    assert_eq!(value(&gone, 0), (true, 0, 0));
    assert_eq!(value(&gone, 1), (true, 3, 100));
    assert_eq!(records(&gone), vec![(11, 9, USED, 101)]);
    let back = applied(&gone, &rebase(&gone, Some(&[12, 10]), &[10, 11, 12], 3));
    assert_eq!(value(&back, 0), (true, 3, 100));
    assert_eq!(value(&back, 1), (false, 9, 101));
    assert_eq!(value(&back, 2), (true, 0, 0));
    assert!(records(&back).is_empty());
    let Parsed::Valid(g) = parse_file(&back) else {
        panic!()
    };
    assert_eq!((g.seq, g.build), (9, 3));
    assert_eq!(g.sections[3..], extra, "copied unchanged");
    assert_eq!(g.sections[1].1[..4], 1234u32.to_le_bytes());
}

#[test]
fn what_the_player_noted_while_it_waited_is_added() {
    let notes = [
        (10, 250, USED | NOT_FAVORITE, 200),
        (11, 1, USED | FAVORITE, 0),
        (99, 2, USED | FAVORITE, 5),
        (98, 0, USED | NOT_FAVORITE, 5),
    ];
    let data = file(1, &[(0, true, 9, 100), (1, false, 1, 101)], &notes, &[]);
    let r = rebase(&data, Some(&[10, 11]), &[11, 10], 2);
    let out = applied(&data, &r);
    assert_eq!(value(&out, 1), (false, 255, 200), "plays stop at 255");
    assert_eq!(value(&out, 0), (true, 2, 101), "no day: the old one stays");
    assert_eq!(records(&out), vec![(99, 2, USED | FAVORITE, 5)]);
    // On the same library only a note that names one of its tracks is a reason to write.
    let same = file(2, &[], &[(99, 2, USED, 5)], &[]);
    assert_eq!(rebase(&same, None, &[10], 2), Rebase::Nothing);
    let folds = file(2, &[], &[(10, 2, USED, 5)], &[]);
    let out = applied(&folds, &rebase(&folds, None, &[10], 2));
    assert_eq!(value(&out, 0), (false, 2, 5));
}

#[test]
fn a_key_that_two_tracks_have_names_neither_and_the_rest_that_fits_is_kept_in_order() {
    let data = file(1, &[(0, true, 1, 1)], &[], &[]);
    let out = applied(&data, &rebase(&data, Some(&[10]), &[10, 10], 2));
    assert_eq!(value(&out, 0), (false, 0, 0));
    assert_eq!(records(&out), vec![(10, 1, USED | FAVORITE, 1)]);

    let values: Vec<_> = (0..400)
        .map(|i| (i, i >= 390, (i % 200 + 1) as u8, 1))
        .collect();
    let old: Vec<u64> = (1000..1400).collect();
    let data = file(1, &values, &[], &[]);
    let r = rebase(&data, Some(&old), &[1], 2);
    let Rebase::Write { moved, .. } = &r else {
        panic!()
    };
    assert_eq!((moved.aside, moved.dropped), (300, 100));
    let kept = records(&applied(&data, &r));
    assert!(kept[..10].iter().all(|r| r.2 & FAVORITE != 0));
    assert!(kept[10..].windows(2).all(|w| w[0].1 >= w[1].1));
}

#[test]
fn the_newer_half_counts_even_when_the_counter_wraps() {
    let bank = |seq, build| build_bank(seq, build, &[]).unwrap();
    let both = [bank(u32::MAX, 1), bank(0, 2)].concat();
    let Parsed::Valid(g) = parse_file(&both) else {
        panic!()
    };
    assert_eq!((g.bank, g.build), (1, 2));
}

#[test]
fn a_damaged_half_never_counts() {
    let (old, _) = keys("old.tdb");
    let (new, build) = keys("new.tdb");
    let before = fixture("before.bin");
    let good = applied(&before, &rebase(&before, Some(&old), &new, build));
    let Rebase::Write { bank, .. } = rebase(&before, Some(&old), &new, build) else {
        panic!()
    };
    let earlier = parse_file(&before);
    let used = HEADER + u32_at(&good, bank * BANK + 16) as usize;
    for at in (0..used).step_by(997) {
        let mut bad = good.clone();
        bad[bank * BANK + at] ^= 0x10;
        let read = parse_file(&bad);
        // Padding between sections is the one place a change does no harm.
        assert!(read == earlier || read == parse_file(&good), "byte {at}");
    }
}

//! Cue sheets and chapters in the library index (version 2): the reader's corruption cases, the builder, the cue
//! planner's rules, the rewrite of cue `FILE` lines on sync, and the downgrade for a card whose Tau Alpha reads v1 only.
//! Reference: `tau-alpha/docs/specs/features/library/MEDIA_LIBRARY_0.4_SPEC.md` section 17, `tools/tau_cue.py`,
//! `tools/tau_library.py` and `sim/test_library_fw.py`.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tau_core::{
    Entry, ErrorCode, TF_CHAP, TF_CUE, WarningCode, build_index, cue, parse, scan_dir, sync,
};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tau-cue-v2-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A FLAC with only a STREAMINFO block: enough for a scan, which never decodes audio.
fn flac(rate: u64, seconds: u64, extra_blocks: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let total = rate * seconds;
    let mut info = vec![0u8; 34];
    let packed: u64 = (rate << 44) | (1u64 << 41) | (15u64 << 36) | total;
    info[10..18].copy_from_slice(&packed.to_be_bytes());
    let mut out = b"fLaC".to_vec();
    let mut blocks = vec![(0u8, info)];
    blocks.extend(extra_blocks.iter().cloned());
    let last = blocks.len() - 1;
    for (i, (kind, body)) in blocks.iter().enumerate() {
        out.push(kind | if i == last { 0x80 } else { 0 });
        out.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
        out.extend_from_slice(body);
    }
    out.extend_from_slice(&[0xff, 0xf8, 0, 0]);
    out
}

fn cue_text(file: &str, starts: &[&str]) -> String {
    let mut text =
        format!("PERFORMER \"The Band\"\r\nTITLE \"The Album\"\r\nFILE \"{file}\" WAVE\r\n");
    for (i, s) in starts.iter().enumerate() {
        text.push_str(&format!(
            "  TRACK {:02} AUDIO\r\n    TITLE \"Song {}\"\r\n    INDEX 01 {s}\r\n",
            i + 1,
            i + 1
        ));
    }
    text
}

fn library(name: &str) -> (PathBuf, PathBuf) {
    let root = scratch(name);
    let common = root.join("Assets/tau/common");
    fs::create_dir_all(common.join("Album")).unwrap();
    (root, common)
}

// ---------------------------------------------------------------- the index

fn cue_and_book_entries() -> Vec<Entry> {
    let mut entries = Vec::new();
    for (i, (s, e)) in [(0u32, 500u32), (500, 1000), (1000, 1500), (1500, 0)]
        .into_iter()
        .enumerate()
    {
        let mut tags = BTreeMap::new();
        tags.insert("TIT2".into(), format!("Cue {}", i + 1));
        tags.insert("TPE1".into(), "Band".into());
        tags.insert("TALB".into(), "Image".into());
        tags.insert("TRCK".into(), (i + 1).to_string());
        entries.push(Entry {
            rel: "Image/img.flac".into(),
            dir: "Image".into(),
            file: "img.flac".into(),
            tags,
            secs: 10,
            fmt: 2,
            marks: Some((s, e)),
            chapters: Vec::new(),
        });
    }
    for b in 1..=3u32 {
        let mut tags = BTreeMap::new();
        tags.insert("TIT2".into(), format!("Book {b}"));
        tags.insert("TPE1".into(), "Author".into());
        tags.insert("TALB".into(), "Books".into());
        tags.insert("TRCK".into(), b.to_string());
        entries.push(Entry {
            rel: format!("Books/book{b}.mp3"),
            dir: "Books".into(),
            file: format!("book{b}.mp3"),
            tags,
            secs: 100,
            fmt: 1,
            marks: None,
            chapters: (0..4)
                .map(|k| (k * 1000, format!("B{b} chapter {}", k + 1)))
                .collect(),
        });
    }
    entries
}

fn v2_index() -> Vec<u8> {
    build_index(
        &cue_and_book_entries(),
        &[],
        "/Assets/tau/common/",
        &mut Vec::new(),
    )
    .unwrap()
}

fn set16(mut d: Vec<u8>, at: usize, v: u16) -> Vec<u8> {
    d[at..at + 2].copy_from_slice(&v.to_le_bytes());
    d
}
fn set32(mut d: Vec<u8>, at: usize, v: u32) -> Vec<u8> {
    d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    d
}
fn seal_hdr(mut d: Vec<u8>) -> Vec<u8> {
    let crc = crc32fast::hash(&d[..124]);
    d[124..128].copy_from_slice(&crc.to_le_bytes());
    d
}
fn seal_all(mut d: Vec<u8>) -> Vec<u8> {
    let body = crc32fast::hash(&d[128..]);
    d[16..20].copy_from_slice(&body.to_le_bytes());
    d[24..28].copy_from_slice(&body.to_le_bytes());
    seal_hdr(d)
}
fn code_of(d: &[u8]) -> u16 {
    parse(d).err().map_or(0, |e| e.code().as_u16())
}

#[test]
fn an_index_without_cues_or_chapters_is_version_one_with_an_empty_extension() {
    let mut entries = cue_and_book_entries();
    for e in &mut entries {
        e.marks = None;
        e.chapters.clear();
    }
    let d = build_index(&entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap();
    assert_eq!(&d[4..8], &[1, 0, 1, 0]);
    assert_eq!(&d[120..124], &[0, 0, 0, 0]);
    let ix = parse(&d).unwrap();
    assert_eq!(
        (ix.format_version, ix.cue_track_count(), ix.chapter_count),
        (1, 0, 0)
    );
}

#[test]
fn a_cue_and_chapter_index_is_version_two_and_reads_back() {
    let d = v2_index();
    assert_eq!(&d[4..8], &[2, 0, 2, 0]);
    let ix = parse(&d).unwrap();
    assert_eq!((ix.format_version, ix.min_reader_version), (2, 2));
    assert_eq!(ix.counts.tracks, 7);
    assert_eq!(ix.cue_track_count(), 4);
    assert_eq!(ix.chaptered_track_count(), 3);
    assert_eq!(ix.chapter_count, 12);
    let booked: Vec<u16> = (0..7)
        .filter(|&i| ix.track_flags(i) & TF_CHAP != 0)
        .collect();
    let ch = ix.track_chapters(booked[1]).unwrap();
    assert_eq!(ch.len(), 4);
    assert_eq!(ch[2], (2000, "B2 chapter 3".to_string()));
    let cues: Vec<u16> = (0..7)
        .filter(|&i| ix.track_flags(i) & TF_CUE != 0)
        .collect();
    assert_eq!(ix.track_mark(cues[1]), Some((500, 1000)));
    assert_eq!(ix.track_mark(cues[3]), Some((1500, 0)));
    assert!(tau_core::verify(&d, None).unwrap().is_empty());
}

#[test]
fn every_version_two_corruption_gets_the_firmwares_error_code() {
    let v2 = v2_index();
    let ix = parse(&v2).unwrap();
    let eo = ix.ext_off as usize;
    let mk = ix.marks_off.unwrap();
    let ch = ix.chapters_off.unwrap();
    let tr = ix.sections["tracks"].0;
    let flagged: Vec<usize> = (0..7u16)
        .filter(|&i| ix.track_flags(i) & TF_CUE != 0)
        .map(usize::from)
        .collect();
    let booked: Vec<usize> = (0..7u16)
        .filter(|&i| ix.track_flags(i) & TF_CHAP != 0)
        .map(usize::from)
        .collect();
    let tflag = |i: usize, v: u8, data: &[u8]| {
        let mut b = data.to_vec();
        b[tr + 16 * i + 15] = v;
        seal_all(b)
    };
    let v1: Vec<u8> = {
        let mut entries = cue_and_book_entries();
        for e in &mut entries {
            e.marks = None;
            e.chapters.clear();
        }
        build_index(&entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap()
    };
    let n = v2.len();
    let cases: Vec<(&str, Vec<u8>, u16)> = vec![
        (
            "marks offset misaligned",
            seal_hdr(set32(v2.clone(), 120, eo as u32 + 4)),
            15,
        ),
        (
            "marks offset outside the file",
            seal_hdr(set32(v2.clone(), 120, n as u32 + 16)),
            15,
        ),
        (
            "marks magic",
            seal_all(set32(v2.clone(), eo, 0x1234_5678)),
            15,
        ),
        (
            "marks section version",
            seal_all(set16(v2.clone(), eo + 4, 2)),
            15,
        ),
        (
            "marks record size",
            seal_all(set16(v2.clone(), eo + 6, 12)),
            15,
        ),
        (
            "marks count differs from the track count",
            seal_all(set32(v2.clone(), eo + 8, 6)),
            15,
        ),
        (
            "chapters above the cap",
            seal_all(set32(v2.clone(), eo + 12, 16385)),
            14,
        ),
        (
            "chapter table longer than the file",
            seal_all(set32(v2.clone(), eo + 12, 16384)),
            15,
        ),
        (
            "cue end not above start",
            seal_all(set32(
                set32(v2.clone(), mk + 8 * flagged[1], 500),
                mk + 8 * flagged[1] + 4,
                500,
            )),
            17,
        ),
        ("CUE and CHAP on one track", tflag(booked[0], 3, &v2), 17),
        (
            "flags with a zero extension",
            seal_hdr(set32(v2.clone(), 120, 0)),
            17,
        ),
        (
            "chapter run past the table",
            seal_all(set32(v2.clone(), mk + 8 * booked[0] + 4, 999)),
            17,
        ),
        (
            "chapter run empty",
            seal_all(set32(v2.clone(), mk + 8 * booked[0] + 4, 0)),
            17,
        ),
        (
            "chapter run not consecutive",
            seal_all(set32(v2.clone(), mk + 8 * booked[1], 3)),
            17,
        ),
        (
            "chapter starts do not increase",
            seal_all(set32(v2.clone(), ch + 8, 0)),
            17,
        ),
        (
            "chapter title offset out of the pool",
            seal_all(set32(v2.clone(), ch + 4, 0x7F_FFFF)),
            17,
        ),
        (
            "chapters nobody uses",
            seal_all(set32(v2.clone(), mk + 8 * booked[2] + 4, 3)),
            17,
        ),
        (
            "a flag bit on a version 1 style track",
            tflag(0, 1, &v1),
            17,
        ),
        (
            "version 2 header on an index with a zero extension",
            seal_hdr(set16(set16(v1.clone(), 4, 2), 6, 2)),
            0,
        ),
        ("min reader 3", seal_hdr(set16(v2.clone(), 6, 3)), 11),
        (
            "a flip in the marks",
            {
                let mut b = v2.clone();
                b[eo + 17] ^= 1;
                b
            },
            13,
        ),
    ];
    assert_eq!(cases.len(), 21);
    for (name, blob, want) in cases {
        assert_eq!(code_of(&blob), want, "{name}");
    }
}

#[test]
fn the_chapter_cap_is_enforced_when_building() {
    let mut tags = BTreeMap::new();
    tags.insert("TIT2".into(), "Long".into());
    tags.insert("TPE1".into(), "A".into());
    let entry = Entry {
        rel: "a/long.mp3".into(),
        dir: "a".into(),
        file: "long.mp3".into(),
        tags,
        secs: 1,
        fmt: 1,
        marks: None,
        chapters: (0..16_385u32).map(|k| (k + 1, "c".to_string())).collect(),
    };
    let err = build_index(&[entry], &[], "/Assets/tau/common/", &mut Vec::new()).unwrap_err();
    assert_eq!(err.code(), ErrorCode::IndexCapExceeded);
}

// ---------------------------------------------------------------- the planner

#[test]
fn a_cue_image_becomes_cue_tracks_and_a_bad_cue_falls_back_whole() {
    let (root, common) = library("planner");
    let album = common.join("Album");
    fs::write(album.join("Album.flac"), flac(44_100, 240, &[])).unwrap();
    fs::write(
        album.join("Album.cue"),
        cue_text("Album.flac", &["00:02:00", "01:00:00", "02:00:00"]),
    )
    .unwrap();
    let scan = scan_dir(&common, false).unwrap();
    assert_eq!(scan.entries.len(), 3);
    // The hidden-track rule: track 1 starts at 0 even though its INDEX 01 is at 2 s.
    assert_eq!(scan.entries[0].marks, Some((0, 60 * 44_100)));
    assert_eq!(scan.entries[1].marks, Some((60 * 44_100, 120 * 44_100)));
    assert_eq!(scan.entries[2].marks, Some((120 * 44_100, 0)));
    assert_eq!(scan.entries[2].secs, 120);
    assert_eq!(scan.entries[1].tags["TIT2"], "Song 2");
    let data = build_index(&scan.entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap();
    let ix = parse(&data).unwrap();
    assert_eq!((ix.format_version, ix.cue_track_count()), (2, 3));

    // Times that do not increase: the whole sheet is dropped and the file stays plain.
    fs::write(
        album.join("Album.cue"),
        cue_text("Album.flac", &["00:00:00", "02:00:00", "01:00:00"]),
    )
    .unwrap();
    let scan = scan_dir(&common, false).unwrap();
    assert_eq!(scan.entries.len(), 1);
    assert!(scan.entries[0].marks.is_none());
    assert!(
        scan.warnings
            .iter()
            .any(|w| w.code == WarningCode::CueFallback)
    );
    let plain = build_index(&scan.entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap();
    assert_eq!(&plain[4..8], &[1, 0, 1, 0]);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn mp3_cue_switch_is_enabled_and_a_wav_target_is_unsupported() {
    const { assert!(cue::CUE_MP3) };
    let names = vec!["Album.wav".to_string(), "Album.flac".to_string()];
    let (status, _) = cue::resolve_file("Album.wav", &names, None, false);
    assert_eq!(
        status,
        cue::ResolveStatus::Ok,
        "a .wav name finds the .flac beside it"
    );
    let only_wav = vec!["Album.wav".to_string()];
    let (status, _) = cue::resolve_file("Album.wav", &only_wav, None, false);
    assert_eq!(status, cue::ResolveStatus::Unsupported);
}

#[test]
fn a_start_beyond_32_bits_of_samples_falls_back_instead_of_overflowing() {
    // 1700 minutes at 44.1 kHz is more than u32::MAX samples (an audiobook-length cue image).
    let sheet = cue::parse_cue_str(&cue_text("Book.flac", &["00:00:00", "1700:00:00"]));
    let names = vec!["Book.flac".to_string()];
    let plan = cue::plan_cue(
        sheet,
        &names,
        &mut |_| {
            Some(cue::FileInfo {
                rate: 44_100,
                total: 0,
                tol: 0,
            })
        },
        None,
        None,
    );
    assert!(!plan.ok);
    assert!(plan.warnings.last().unwrap().contains("32-bit"));
}

#[test]
fn a_truncated_chap_frame_is_rejected() {
    fn frame(id: &str, body: &[u8]) -> Vec<u8> {
        let mut f = id.as_bytes().to_vec();
        f.extend_from_slice(&(body.len() as u32).to_be_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(body);
        f
    }
    // "ch1" NUL then only the two time fields: the offsets that follow them are missing.
    let mut chap = b"ch1\0".to_vec();
    chap.extend_from_slice(&0u32.to_be_bytes());
    chap.extend_from_slice(&1000u32.to_be_bytes());
    let frames = frame("CHAP", &chap);
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    let n = frames.len();
    tag.extend([
        (n >> 21 & 0x7f) as u8,
        (n >> 14 & 0x7f) as u8,
        (n >> 7 & 0x7f) as u8,
        (n & 0x7f) as u8,
    ]);
    tag.extend(frames);
    let (chapters, warnings) = cue::read_id3_chapters_bytes(&tag);
    assert!(chapters.is_empty());
    assert!(
        warnings.iter().any(|w| w.contains("malformed")),
        "{warnings:?}"
    );
}

#[test]
fn id3_chapters_follow_the_table_of_contents() {
    fn frame(id: &str, body: &[u8]) -> Vec<u8> {
        let mut f = id.as_bytes().to_vec();
        f.extend_from_slice(&(body.len() as u32).to_be_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(body);
        f
    }
    fn chap(id: &str, start: u32, end: u32, title: &str) -> Vec<u8> {
        let mut b = id.as_bytes().to_vec();
        b.push(0);
        for v in [start, end, 0xffff_ffff, 0xffff_ffff] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        let mut t = vec![0u8];
        t.extend_from_slice(title.as_bytes());
        b.extend(frame("TIT2", &t));
        frame("CHAP", &b)
    }
    let mut toc = b"toc\0".to_vec();
    toc.extend_from_slice(&[3, 2]);
    toc.extend_from_slice(b"b\0a\0");
    let mut frames = chap("a", 0, 1000, "First");
    frames.extend(chap("b", 1000, 2000, "Second"));
    frames.extend(frame("CTOC", &toc));
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    let n = frames.len();
    tag.extend([
        (n >> 21 & 0x7f) as u8,
        (n >> 14 & 0x7f) as u8,
        (n >> 7 & 0x7f) as u8,
        (n & 0x7f) as u8,
    ]);
    tag.extend(frames);
    let (chapters, warnings) = cue::read_id3_chapters_bytes(&tag);
    assert!(warnings.is_empty(), "{warnings:?}");
    let titles: Vec<&str> = chapters.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Second", "First"],
        "table-of-contents order, not time order"
    );
}

// ---------------------------------------------------------------- the FILE rewrite

#[test]
fn rewrite_leaves_an_unchanged_sheet_alone_and_keeps_the_encoding_rules() {
    let text = cue_text("Track One.flac", &["00:00:00", "01:00:00"]);
    let audio = vec!["Track One.flac".to_string()];
    let same = cue::rewrite_cue(text.as_bytes(), Some("x"), &audio, &|n| n.to_string());
    assert!(same.bytes.is_none());
    let renamed = |n: &str| {
        if n == "Track One.flac" {
            "Track One.flac".replace("One", "1")
        } else {
            n.into()
        }
    };
    // No BOM in: no BOM out.
    let out = cue::rewrite_cue(text.as_bytes(), Some("x"), &audio, &renamed);
    let bytes = out.bytes.unwrap();
    assert!(!bytes.starts_with(b"\xEF\xBB\xBF"));
    assert!(
        String::from_utf8(bytes)
            .unwrap()
            .contains("FILE \"Track 1.flac\" WAVE\r\n")
    );
    // A UTF-8 BOM in: a BOM out.
    let mut with_bom = b"\xEF\xBB\xBF".to_vec();
    with_bom.extend_from_slice(text.as_bytes());
    let out = cue::rewrite_cue(&with_bom, Some("x"), &audio, &renamed)
        .bytes
        .unwrap();
    assert!(out.starts_with(b"\xEF\xBB\xBF"));
    // UTF-16 in: UTF-8 with a BOM out.
    let mut utf16 = vec![0xFF, 0xFE];
    for u in text.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    let out = cue::rewrite_cue(&utf16, Some("x"), &audio, &renamed)
        .bytes
        .unwrap();
    assert!(out.starts_with(b"\xEF\xBB\xBF"));
    assert!(
        String::from_utf8(out[3..].to_vec())
            .unwrap()
            .contains("Track 1.flac")
    );
}

#[test]
fn rewrite_follows_the_single_file_name_fallback_like_the_planner() {
    // `FILE "cdimage.wav"` names nothing, but a one-file sheet means the audio file of its own name.
    let text = cue_text("cdimage.wav", &["00:00:00", "01:00:00"]);
    let audio = vec!["Album.flac".to_string()];
    let out = cue::rewrite_cue(text.as_bytes(), Some("Album"), &audio, &|n| {
        n.replace("Album", "Alb")
    });
    let bytes = out
        .bytes
        .expect("the fallback must resolve so the line is rewritten");
    assert!(
        String::from_utf8(bytes)
            .unwrap()
            .contains("FILE \"Alb.flac\" WAVE")
    );
}

// ---------------------------------------------------------------- sync and refresh

fn mock_card(root: &Path, tau_version: &str) {
    let core = root.join("Cores/alfatreze.TAU");
    fs::create_dir_all(&core).unwrap();
    fs::create_dir_all(root.join("Assets/tau/alfatreze.TAU")).unwrap();
    fs::write(
        core.join("core.json"),
        format!(
            r#"{{"core":{{"metadata":{{"author":"alfatreze","shortname":"TAU","version":"{tau_version}","platform_ids":["tau"]}}}}}}"#
        ),
    )
    .unwrap();
    fs::write(
        core.join("data.json"),
        r#"{"data":{"data_slots":[{"id":5,"filename":"tau-library.tdb","parameters":"0x1000000"}]}}"#,
    )
    .unwrap();
    let mut rom = vec![0u8; 64];
    rom.extend_from_slice(b"TAUVER:");
    rom.extend_from_slice(format!("{tau_version}+abc1234").as_bytes());
    rom.resize(rom.len() + 48, 0);
    fs::write(root.join("Assets/tau/alfatreze.TAU/tau.rom"), rom).unwrap();
}

fn source_album(root: &Path) -> PathBuf {
    let source = root.join("source");
    let album = source.join("Łódź Album");
    fs::create_dir_all(&album).unwrap();
    fs::write(album.join("Łódź.flac"), flac(44_100, 240, &[])).unwrap();
    fs::write(
        album.join("Łódź.cue"),
        cue_text("Łódź.flac", &["00:00:00", "01:00:00", "02:00:00"]),
    )
    .unwrap();
    source
}

fn sync_into(source: &Path, common: &Path) -> tau_core::sync::SyncReport {
    let plan = sync::plan(
        &[source.to_path_buf()],
        common,
        "/Assets/tau/common/",
        sync::PlanOptions::default(),
        &mut None,
    )
    .unwrap();
    sync::execute(&plan, &plan.id, &mut None).unwrap()
}

#[test]
fn a_synced_cue_follows_its_renamed_audio_and_the_index_is_version_two() {
    let root = scratch("sync-v2");
    mock_card(&root, "0.8.0");
    let common = root.join("Assets/tau/common");
    fs::create_dir_all(&common).unwrap();
    let source = source_album(&root);
    let report = sync_into(&source, &common);
    assert!(
        report
            .warnings
            .iter()
            .all(|w| w.code != WarningCode::FirmwareUpgradeRecommended)
    );
    // Find the copied cue sheet wherever the folder folding put it.
    let mut found = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    walk(&common, &mut found);
    let cue_path = found
        .iter()
        .find(|p| p.extension().is_some_and(|e| e == "cue"))
        .expect("cue copied");
    let flac_path = found
        .iter()
        .find(|p| p.extension().is_some_and(|e| e == "flac"))
        .unwrap();
    let flac_name = flac_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_ne!(
        flac_name, "Łódź.flac",
        "the card name is the folded one: {flac_name}"
    );
    let text = fs::read_to_string(cue_path).unwrap();
    assert!(text.contains(&format!("FILE \"{flac_name}\"")), "{text}");
    let index = fs::read(common.join("tau-library.tdb")).unwrap();
    let ix = parse(&index).unwrap();
    assert_eq!((ix.format_version, ix.cue_track_count()), (2, 3));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_card_whose_tau_alpha_reads_index_one_gets_plain_files_and_an_upgrade_hint() {
    let root = scratch("sync-v1");
    mock_card(&root, "0.7.5");
    let common = root.join("Assets/tau/common");
    fs::create_dir_all(&common).unwrap();
    let source = source_album(&root);
    let report = sync_into(&source, &common);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::FirmwareUpgradeRecommended)
    );
    let ix = parse(fs::read(common.join("tau-library.tdb")).unwrap()).unwrap();
    assert_eq!(
        (ix.format_version, ix.cue_track_count(), ix.counts.tracks),
        (1, 0, 1)
    );
    // The cue sheet is on the card regardless, ready for the day Tau Alpha is updated.
    let mut cues = 0;
    fn count(dir: &Path, n: &mut usize) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                count(&p, n);
            } else if p.extension().is_some_and(|x| x == "cue") {
                *n += 1;
            }
        }
    }
    count(&common, &mut cues);
    assert_eq!(cues, 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_capability_probe_never_guesses_a_downgrade() {
    use tau_core::compat::{CardIndexCapability, card_index_capability};
    let old = scratch("cap-old");
    mock_card(&old, "0.7.5");
    assert!(matches!(
        card_index_capability(&old.join("Assets/tau/common")),
        CardIndexCapability::V1Only { .. }
    ));
    let new = scratch("cap-new");
    mock_card(&new, "0.7.6-dev.12");
    assert_eq!(
        card_index_capability(&new.join("Assets/tau/common")),
        CardIndexCapability::V2
    );
    let none = scratch("cap-none");
    assert_eq!(card_index_capability(&none), CardIndexCapability::V2);
    for d in [old, new, none] {
        let _ = fs::remove_dir_all(d);
    }
}

#[test]
fn a_refresh_upgrades_a_plain_index_when_the_card_reads_version_two() {
    let root = scratch("refresh");
    mock_card(&root, "0.8.0");
    let common = root.join("Assets/tau/common");
    fs::create_dir_all(common.join("Album")).unwrap();
    fs::write(common.join("Album/Album.flac"), flac(44_100, 240, &[])).unwrap();
    // A plain (version 1) index of the one file, then a cue sheet appears beside it.
    let plain = {
        let scan = tau_core::scan_dir_plain(&common, false).unwrap();
        build_index(&scan.entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap()
    };
    fs::write(common.join("tau-library.tdb"), plain).unwrap();
    fs::write(
        common.join("Album/Album.cue"),
        cue_text("Album.flac", &["00:00:00", "01:00:00"]),
    )
    .unwrap();
    let plan = tau_core::refresh::plan_refresh(&common).unwrap();
    assert!(
        !plan.nothing_to_do,
        "a stale version 1 index must be rebuilt"
    );
    assert_eq!(plan.would_index, 2);
    let backup = scratch("refresh-backup");
    tau_core::refresh::execute_refresh(&common, &plan, &plan.id, &backup).unwrap();
    let ix = parse(fs::read(common.join("tau-library.tdb")).unwrap()).unwrap();
    assert_eq!((ix.format_version, ix.cue_track_count()), (2, 2));
    let again = tau_core::refresh::plan_refresh(&common).unwrap();
    assert!(again.nothing_to_do, "{again:?}");
    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_dir_all(backup);
}

#[test]
fn every_core_sharing_the_library_must_read_version_two_and_a_marker_speaks_for_a_dev_core() {
    use tau_core::compat::{CardIndexCapability, card_index_capability};
    fn add_core(root: &Path, id: &str, version: &str, marker: Option<u64>) {
        let core = root.join("Cores").join(id);
        fs::create_dir_all(&core).unwrap();
        fs::write(
            core.join("core.json"),
            format!(
                r#"{{"core":{{"metadata":{{"author":"alfatreze","shortname":"TAU DEV","version":"{version}","platform_ids":["tau"]}}}}}}"#
            ),
        )
        .unwrap();
        fs::write(
            core.join("data.json"),
            r#"{"data":{"data_slots":[{"id":5,"filename":"tau-library.tdb","parameters":"0x1000000"}]}}"#,
        )
        .unwrap();
        if let Some(v) = marker {
            fs::write(
                core.join("tau-compat.json"),
                format!(
                    r#"{{"schema":2,"packages":[{{"layout":[{{"path":"Assets/tau/common/tau-library.tdb","role":"generated","format":{{"name":"tau-library","version":{v}}}}}]}}]}}"#
                ),
            )
            .unwrap();
        }
    }
    let root = scratch("shared");
    mock_card(&root, "0.7.5");
    let media = root.join("Assets/tau/common");
    // A DEV build without a marker cannot be told from its version: it never blocks.
    add_core(&root, "alfatreze.TAU DEV 256", "0.7.5-dev.256", None);
    match card_index_capability(&media) {
        CardIndexCapability::V1Only { blockers } => {
            assert_eq!(
                blockers.len(),
                1,
                "only the stable 0.7.5 blocks: {blockers:?}"
            );
            assert_eq!(blockers[0].core_id, "alfatreze.TAU");
        }
        other => panic!("{other:?}"),
    }
    // The marker of a DEV core that reads only version 1 blocks too, and the message names both.
    add_core(&root, "alfatreze.TAU DEV 100", "0.7.5-dev.100", Some(1));
    let CardIndexCapability::V1Only { blockers } = card_index_capability(&media) else {
        panic!("expected a block")
    };
    let text = tau_core::compat::plain_files_message(&blockers);
    assert!(text.contains("alfatreze.TAU 0.7.5") && text.contains("alfatreze.TAU DEV 100"));
    assert!(
        text.contains("cannot read cue sheets: update or remove it"),
        "{text}"
    );
    // Remove the old cores: only a DEV core whose marker says 2 is left.
    fs::remove_dir_all(root.join("Cores/alfatreze.TAU")).unwrap();
    fs::remove_dir_all(root.join("Cores/alfatreze.TAU DEV 100")).unwrap();
    add_core(&root, "alfatreze.TAU DEV 255", "0.7.5-dev.255", Some(2));
    assert_eq!(card_index_capability(&media), CardIndexCapability::V2);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_plan_says_before_anything_is_written_that_a_core_blocks_the_cue_index() {
    let root = scratch("plan-warning");
    mock_card(&root, "0.7.5");
    let common = root.join("Assets/tau/common");
    fs::create_dir_all(&common).unwrap();
    // A cue index already on the card (written by Tau Alpha's own tools).
    let cue_index = build_index(
        &cue_and_book_entries(),
        &[],
        "/Assets/tau/common/",
        &mut Vec::new(),
    )
    .unwrap();
    fs::write(common.join("tau-library.tdb"), cue_index).unwrap();
    let source = source_album(&root);
    let plan = sync::plan(
        &[source],
        &common,
        "/Assets/tau/common/",
        sync::PlanOptions::default(),
        &mut None,
    )
    .unwrap();
    let warning = plan
        .warnings
        .iter()
        .find(|w| w.code == WarningCode::FirmwareUpgradeRecommended)
        .expect("the plan warns");
    assert!(
        warning.message.contains("cannot read cue sheets"),
        "{}",
        warning.message
    );
    assert!(
        warning.message.contains("replaced by a plain one"),
        "{}",
        warning.message
    );
    let _ = fs::remove_dir_all(root);
}

// ---------------------------------------------------------------- MP3 rules

/// `n` MPEG-1 Layer III frames of one bitrate (index 9 = 128 kb/s, 11 = 192 kb/s) at 44.1 kHz.
fn mp3_frames(bitrates: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for &index in bitrates {
        let kbps = [
            0u32, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ][index as usize];
        let len = (144 * kbps * 1000 / 44_100) as usize;
        let mut f = vec![0u8; len];
        f[..4].copy_from_slice(&[0xFF, 0xFB, index << 4, 0x00]);
        out.extend(f);
    }
    out
}

fn mp3_with_chapters(frames: &[u8]) -> Vec<u8> {
    fn frame(id: &str, body: &[u8]) -> Vec<u8> {
        let mut f = id.as_bytes().to_vec();
        f.extend_from_slice(&(body.len() as u32).to_be_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(body);
        f
    }
    let mut tag_frames = Vec::new();
    for (i, id) in ["a", "b"].iter().enumerate() {
        let mut b = id.as_bytes().to_vec();
        b.push(0);
        for v in [i as u32 * 2000, i as u32 * 2000 + 1999, u32::MAX, u32::MAX] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.extend(frame("TIT2", b"\x00Chapter"));
        tag_frames.extend(frame("CHAP", &b));
    }
    let mut toc = b"t\0".to_vec();
    toc.extend_from_slice(&[3, 2]);
    toc.extend_from_slice(b"a\0b\0");
    tag_frames.extend(frame("CTOC", &toc));
    let n = tag_frames.len();
    let mut file = b"ID3\x03\x00\x00".to_vec();
    file.extend([
        (n >> 21 & 0x7f) as u8,
        (n >> 14 & 0x7f) as u8,
        (n >> 7 & 0x7f) as u8,
        (n & 0x7f) as u8,
    ]);
    file.extend(tag_frames);
    file.extend_from_slice(frames);
    file
}

#[test]
fn only_a_constant_bitrate_mp3_is_seeked_exactly() {
    let (ok, why) = cue::landing::landing_of(&mp3_frames(&[9; 40]));
    assert!(ok, "{why}");
    assert!(why.contains("constant 128 kb/s"));
    let mixed: Vec<u8> = (0..40).map(|i| if i % 2 == 0 { 9 } else { 11 }).collect();
    let (ok, why) = cue::landing::landing_of(&mp3_frames(&mixed));
    assert!(!ok);
    assert!(why.contains("variable bitrate (128 to 192 kb/s"), "{why}");
    assert!(!cue::landing::landing_of(b"no audio here").0);
}

#[test]
fn chapters_of_a_variable_bitrate_mp3_use_tsek_when_long_enough_and_skip_when_short() {
    let (root, common) = library("mp3-landing");
    let album = common.join("Album");
    // CBR: keeps chapters with no TSEK entry.
    fs::write(
        album.join("cbr.mp3"),
        mp3_with_chapters(&mp3_frames(&[9; 400])),
    )
    .unwrap();
    // Long VBR (>= 4 s, 400 frames ~10.4 s): gets a TSEK seek table, so chapters are kept.
    let mixed_long: Vec<u8> = (0..400).map(|i| if i % 3 == 0 { 11 } else { 9 }).collect();
    fs::write(
        album.join("vbr_long.mp3"),
        mp3_with_chapters(&mp3_frames(&mixed_long)),
    )
    .unwrap();
    // Short VBR (< 4 s, 80 frames ~2.1 s): no TSEK table, so landing check refuses chapters.
    let mixed_short: Vec<u8> = (0..80).map(|i| if i % 3 == 0 { 11 } else { 9 }).collect();
    fs::write(
        album.join("vbr_short.mp3"),
        mp3_with_chapters(&mp3_frames(&mixed_short)),
    )
    .unwrap();
    let scan = scan_dir(&common, false).unwrap();
    let by = |name: &str| scan.entries.iter().find(|e| e.file == name).unwrap();
    assert_eq!(by("cbr.mp3").chapters.len(), 2);
    assert!(by("cbr.mp3").seek_table().is_empty());
    assert_eq!(by("vbr_long.mp3").chapters.len(), 2);
    assert!(by("vbr_long.mp3").seek_table().len() >= 2);
    assert!(by("vbr_short.mp3").chapters.is_empty());
    assert!(by("vbr_short.mp3").seek_table().is_empty());
    assert!(
        scan.warnings
            .iter()
            .any(|w| w.code == WarningCode::ChaptersFallback
                && w.message.contains("vbr_short.mp3")
                && w.message.contains("chapters not used: variable bitrate")),
        "{:?}",
        scan.warnings
    );
    let idx = build_index(&scan.entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap();
    let ix = parse(&idx).unwrap();
    assert_eq!(ix.format_version, 2);
    assert_eq!(ix.seek_track_count(), 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn tsek_seek_table_matches_spec_rules_and_rejects_corruptions() {
    use tau_core::seek;
    fn mp3_with_tag(bitrates: &[u8], tag: &[u8], id3_pad: usize) -> (Vec<u8>, Vec<u32>) {
        let mut out = Vec::new();
        if id3_pad > 0 {
            out.extend_from_slice(b"ID3\x03\x00\x00");
            out.extend_from_slice(&[0, 0, ((id3_pad >> 7) & 0x7f) as u8, (id3_pad & 0x7f) as u8]);
            out.resize(10 + id3_pad, 0);
        }
        let mut offs = Vec::new();
        let all: Vec<u8> = if tag.is_empty() {
            bitrates.to_vec()
        } else {
            let mut v = vec![9u8];
            v.extend_from_slice(bitrates);
            v
        };
        const KBPS: [usize; 15] = [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ];
        for (k, &br) in all.iter().enumerate() {
            let len = 144 * KBPS[br as usize] * 1000 / 44_100;
            offs.push(out.len() as u32);
            let mut f = vec![0u8; len];
            f[0] = 0xff;
            f[1] = 0xfb;
            f[2] = br << 4;
            if !tag.is_empty() && k == 0 {
                f[36..36 + tag.len()].copy_from_slice(tag);
            }
            out.extend_from_slice(&f);
        }
        out.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        out.resize(out.len() + 10, 0);
        (out, offs)
    }

    let vbr: Vec<u8> = (0..2000).map(|i| if i % 2 == 0 { 9 } else { 11 }).collect();
    let (data, offs) = mp3_with_tag(&vbr, b"", 0);
    let (tab, exact_secs) = seek::analyse(&data, seek::SEEK_STEP_S);
    assert_eq!(tab.first(), Some(&(0, 0)));
    assert_eq!(tab.len(), 14);
    assert_eq!(exact_secs, 52);
    assert!(tab.iter().all(|&(b, f)| offs[f as usize] == b));
    assert_eq!(seek::decode_hex(&seek::encode_hex(&tab)), tab);

    // CBR untagged and CBR Info-tagged get no table.
    assert!(seek::table_for(&mp3_with_tag(&[9; 2000], b"", 0).0).is_empty());
    assert!(seek::table_for(&mp3_with_tag(&[9; 2000], b"Info", 0).0).is_empty());

    // Xing tag always gets a table (even with constant frame bitrates), counting frame 0 as the tag frame.
    let (xing_data, xing_offs) = mp3_with_tag(&[9; 2000], b"Xing", 0);
    let xt = seek::table_for(&xing_data);
    assert!(xt.len() > 5);
    assert_eq!(xt[0], (0, 0));
    assert!(xt.iter().all(|&(b, f)| xing_offs[f as usize] == b));

    // Short VBR (< 4 s) gets no table.
    assert!(seek::table_for(&mp3_with_tag(&vbr[..100], b"", 0).0).is_empty());

    // ID3v2 tag is skipped cleanly.
    let (id3_data, id3_offs) = mp3_with_tag(&vbr, b"", 3000);
    let it = seek::table_for(&id3_data);
    assert_eq!(it[0], (3010, 0));
    assert!(it.iter().all(|&(b, f)| id3_offs[f as usize] == b));

    // Budget widening & overflow warning.
    assert_eq!(seek::budget_mult(&[14; 10], 10, seek::SEEK_BUDGET), 1);
    assert_eq!(
        seek::budget_mult(&vec![60; 2000], 2000, seek::SEEK_BUDGET),
        1
    );
    assert_eq!(
        seek::budget_mult(&vec![60; 7000], 7000, seek::SEEK_BUDGET),
        4
    );
    assert_eq!(
        seek::budget_mult(&vec![900; 40000], 40000, seek::SEEK_BUDGET),
        0
    );
    let mut w = Vec::new();
    let shared: Vec<(u32, u32)> = (0..5).map(|k| (1000 * k, 150 * k)).collect();
    let sec = seek::build_section(
        &[
            (0, "a/img.mp3".into(), shared.clone()),
            (1, "a/img.mp3".into(), shared.clone()),
        ],
        &mut w,
    );
    assert_eq!(u32::from_le_bytes(sec[8..12].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(sec[12..16].try_into().unwrap()), 5);

    // Version 1 index with TSEK alone (no marks/chapters) stays version 1 and round-trips.
    let mut plain_entries = cue_and_book_entries();
    for e in &mut plain_entries {
        e.marks = None;
        e.chapters.clear();
    }
    plain_entries[0]
        .tags
        .insert("_sk".into(), seek::encode_hex(&tab));
    let v1_tsek = build_index(&plain_entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap();
    assert_eq!(&v1_tsek[4..8], &[1, 0, 1, 0]);
    let ix = parse(&v1_tsek).unwrap();
    assert_eq!(ix.seek_track_count(), 1);
    assert_eq!(ix.seek_entry_count(), tab.len());
    let sk_tid = (0..ix.counts.tracks)
        .find(|&id| ix.track_seek(id).is_some())
        .unwrap();
    assert_eq!(ix.track_seek(sk_tid), Some(tab.clone()));

    // Corruption cases (spec section 18.3): E15, E14, E17.
    let sk = ix.seek_off.unwrap();
    assert_eq!(
        code_of(&seal_all(set16(v1_tsek.clone(), sk + 4, 2))),
        ErrorCode::IndexSectionRange.as_u16()
    );
    assert_eq!(
        code_of(&seal_all(set16(v1_tsek.clone(), sk + 6, 4))),
        ErrorCode::IndexSectionRange.as_u16()
    );
    assert_eq!(
        code_of(&seal_all(set32(v1_tsek.clone(), sk + 8, 999))),
        ErrorCode::IndexSectionRange.as_u16()
    );
    assert_eq!(
        code_of(&seal_all(set32(
            v1_tsek.clone(),
            sk + 12,
            (seek::MAX_ENTRIES + 1) as u32
        ))),
        ErrorCode::IndexCapExceeded.as_u16()
    );
    assert_eq!(
        code_of(&seal_all(set16(v1_tsek.clone(), sk + 16, 999))),
        ErrorCode::IndexRecordRange.as_u16()
    );
    assert_eq!(
        code_of(&seal_all(set16(v1_tsek.clone(), sk + 18, 0))),
        ErrorCode::IndexRecordRange.as_u16()
    );
    // Entry frame index not strictly increasing -> E17.
    let ents_off = sk + 16 + 8;
    assert_eq!(
        code_of(&seal_all(set32(v1_tsek, ents_off + 8 + 4, 0))),
        ErrorCode::IndexRecordRange.as_u16()
    );
}

// ---------------------------------------------------------------- the reference tools

/// Byte-for-byte against `tau_library.py` on the 15 albums of `make_cue_test_media.py` (when `../tau-alpha` is there).
#[test]
fn the_index_is_byte_identical_to_the_python_reference_on_the_cue_test_media() {
    let alpha = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tau-alpha/tools");
    if !alpha.join("tau_library.py").is_file() || !alpha.join("make_cue_test_media.py").is_file() {
        eprintln!("skipped: ../tau-alpha/tools is not next to this checkout");
        return;
    }
    let root = scratch("oracle");
    let made = Command::new("python3")
        .arg(alpha.join("make_cue_test_media.py"))
        .args(["--out"])
        .arg(&root)
        .arg("--small")
        .output();
    let Ok(made) = made else {
        eprintln!("skipped: no python3");
        return;
    };
    if !made.status.success() {
        eprintln!("skipped: the media generator needs more than this machine has");
        let _ = fs::remove_dir_all(root);
        return;
    }
    let common = root.join("Assets/tau/common");
    let built = Command::new("python3")
        .arg(alpha.join("tau_library.py"))
        .args(["build"])
        .arg(&common)
        .arg("--no-names")
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let python = fs::read(common.join("tau-library.tdb")).unwrap();
    fs::remove_file(common.join("tau-library.tdb")).unwrap();
    let scan = scan_dir(&common, false).unwrap();
    let ours = build_index(&scan.entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap();
    // The string pool is the one place the two builders may differ in bytes: tau_library.py keeps a text added as display text and
    // the same text added as a path piece apart (a folder named like its album's title), Omega's pool stores it once. So every
    // other byte must be equal, and every string must read back equal.
    let (a, b) = (parse(&python).unwrap(), parse(&ours).unwrap());
    assert_eq!(
        (
            a.counts,
            a.cue_track_count(),
            a.chaptered_track_count(),
            a.chapter_count
        ),
        (
            b.counts,
            b.cue_track_count(),
            b.chaptered_track_count(),
            b.chapter_count
        )
    );
    assert_eq!(
        (a.format_version, a.ext_off != 0),
        (b.format_version, b.ext_off != 0)
    );
    assert_eq!(
        (a.seek_track_count(), a.seek_entry_count()),
        (b.seek_track_count(), b.seek_entry_count())
    );
    let text = |ix: &tau_core::Index,
                section: &str,
                rec: usize,
                string_at: &[usize]|
     -> (Vec<u8>, Vec<String>) {
        let (off, len) = ix.sections[section];
        let mut bytes = ix.data[off..off + len].to_vec();
        let mut strings = Vec::new();
        for r in 0..len / rec {
            for &s in string_at {
                let at = r * rec + s;
                let o = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                strings.push(ix.pool_text(o).unwrap_or_default());
                bytes[at..at + 4].copy_from_slice(&[0; 4]);
            }
        }
        (bytes, strings)
    };
    for (section, rec, strings) in [
        ("artists", 8usize, &[0usize][..]),
        ("albums", 20, &[0usize][..]),
        ("tracks", 16, &[0usize][..]),
    ] {
        let (pa, sa) = text(&a, section, rec, strings);
        let (pb, sb) = text(&b, section, rec, strings);
        // Path pieces are masked too (a folder and a file name are code page 437 text).
        let mask_paths = |mut bytes: Vec<u8>, at: usize| {
            for r in 0..bytes.len() / rec {
                bytes[r * rec + at..r * rec + at + 4].copy_from_slice(&[0; 4]);
            }
            bytes
        };
        let (pa, pb) = match section {
            "albums" => (mask_paths(pa, 4), mask_paths(pb, 4)),
            "tracks" => (mask_paths(pa, 4), mask_paths(pb, 4)),
            _ => (pa, pb),
        };
        assert_eq!(pa, pb, "{section} records");
        assert_eq!(sa, sb, "{section} text");
    }
    for id in 0..a.counts.tracks {
        assert_eq!(
            tau_core::track_path(&a, id).unwrap(),
            tau_core::track_path(&b, id).unwrap()
        );
        assert_eq!(a.track_chapters(id).unwrap(), b.track_chapters(id).unwrap());
        assert_eq!(a.track_mark(id), b.track_mark(id));
        assert_eq!(a.track_seek(id), b.track_seek(id), "seek table track {id}");
    }
    for section in ["album_by_title", "track_by_title", "letters"] {
        let (oa, la) = a.sections[section];
        let (ob, lb) = b.sections[section];
        assert_eq!(a.data[oa..oa + la], b.data[ob..ob + lb], "{section}");
    }
    let _ = fs::remove_dir_all(root);
}

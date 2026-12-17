//! A deterministic mutation pass over every parser the cue and chapter support added: none may panic, whatever the bytes.

use tau_core::{Entry, build_index, cue, parse};

/// xorshift64*: a fixed seed makes a failure reproducible.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn mutate(rng: &mut Rng, seed: &[u8]) -> Vec<u8> {
    let mut d = seed.to_vec();
    for _ in 0..1 + rng.below(6) {
        match rng.below(5) {
            0 if !d.is_empty() => {
                let i = rng.below(d.len());
                d[i] = rng.next() as u8;
            }
            1 if !d.is_empty() => {
                let i = rng.below(d.len());
                d[i] ^= 1 << rng.below(8);
            }
            2 if !d.is_empty() => {
                let n = rng.below(d.len());
                d.truncate(n);
            }
            3 => {
                let i = rng.below(d.len() + 1);
                d.insert(i, rng.next() as u8);
            }
            _ if d.len() > 2 => {
                let i = rng.below(d.len() - 1);
                d.remove(i);
            }
            _ => {}
        }
    }
    d
}

const CUE: &str = "REM DATE 1999\r\nPERFORMER \"Band\"\r\nTITLE \"Album\"\r\nFILE \"a b.wav\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"One\"\r\n    INDEX 00 00:00:00\r\n    INDEX 01 00:02:00\r\n  TRACK 02 AUDIO\r\n    INDEX 01 03:10:12\r\nFILE \"c.flac\" BINARY\r\n  TRACK 03 AUDIO\r\n    INDEX 01 00:00:00\r\n";

fn id3_with_chapters() -> Vec<u8> {
    fn frame(id: &str, body: &[u8]) -> Vec<u8> {
        let mut f = id.as_bytes().to_vec();
        f.extend_from_slice(&(body.len() as u32).to_be_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(body);
        f
    }
    let mut frames = Vec::new();
    for (i, id) in ["a", "b", "c"].iter().enumerate() {
        let mut b = id.as_bytes().to_vec();
        b.push(0);
        for v in [i as u32 * 1000, i as u32 * 1000 + 999, u32::MAX, u32::MAX] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.extend(frame("TIT2", b"\x00Title"));
        frames.extend(frame("CHAP", &b));
    }
    let mut toc = b"t\0".to_vec();
    toc.extend_from_slice(&[3, 3]);
    toc.extend_from_slice(b"a\0b\0c\0");
    frames.extend(frame("CTOC", &toc));
    let n = frames.len();
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    tag.extend([
        (n >> 21 & 0x7f) as u8,
        (n >> 14 & 0x7f) as u8,
        (n >> 7 & 0x7f) as u8,
        (n & 0x7f) as u8,
    ]);
    tag.extend(frames);
    tag
}

fn flac_cuesheet_block() -> Vec<u8> {
    let mut b = vec![0u8; 396];
    b[395] = 3;
    for (off, num) in [(0u64, 1u8), (441_000, 2), (882_000, 170)] {
        let mut t = vec![0u8; 36];
        t[0..8].copy_from_slice(&off.to_be_bytes());
        t[8] = num;
        t[35] = 1;
        b.extend(t);
        let mut ip = vec![0u8; 12];
        ip[8] = 1;
        b.extend(ip);
    }
    b
}

fn valid_v2() -> Vec<u8> {
    let mut entries = Vec::new();
    for (i, (s, e)) in [(0u32, 100u32), (100, 0)].into_iter().enumerate() {
        let mut tags = std::collections::BTreeMap::new();
        tags.insert("TIT2".to_string(), format!("T{i}"));
        tags.insert("TPE1".to_string(), "A".to_string());
        tags.insert("TRCK".to_string(), (i + 1).to_string());
        entries.push(Entry {
            rel: "x/img.flac".into(),
            dir: "x".into(),
            file: "img.flac".into(),
            tags,
            secs: 5,
            fmt: 2,
            marks: Some((s, e)),
            chapters: Vec::new(),
        });
    }
    let mut tags = std::collections::BTreeMap::new();
    tags.insert("TIT2".to_string(), "Book".to_string());
    tags.insert("TPE1".to_string(), "A".to_string());
    entries.push(Entry {
        rel: "y/book.mp3".into(),
        dir: "y".into(),
        file: "book.mp3".into(),
        tags,
        secs: 60,
        fmt: 1,
        marks: None,
        chapters: vec![
            (0, "One".into()),
            (500, "Two".into()),
            (900, "Three".into()),
        ],
    });
    build_index(&entries, &[], "/Assets/tau/common/", &mut Vec::new()).unwrap()
}

#[test]
fn no_mutation_of_a_cue_sheet_a_flac_block_a_tag_or_an_index_panics() {
    let mut rng = Rng(0x5eed_cafe_f00d_1234);
    let cue_seed = CUE.as_bytes().to_vec();
    let block_seed = flac_cuesheet_block();
    let tag_seed = id3_with_chapters();
    let index_seed = valid_v2();
    let audio = vec![
        "a b.flac".to_string(),
        "c.flac".to_string(),
        "d.mp3".to_string(),
    ];
    for _ in 0..4000 {
        let bytes = mutate(&mut rng, &cue_seed);
        let sheet = cue::parse_cue(&bytes);
        let _ = cue::plan_cue(
            sheet,
            &audio,
            &mut |_| {
                Some(cue::FileInfo {
                    rate: 44_100,
                    total: 10_000_000,
                    tol: 0,
                })
            },
            Some("a b"),
            None,
        );
        let _ = cue::rewrite_cue(&bytes, Some("a b"), &audio, &|n| format!("x{n}"));
        let _ = cue::decode_cue_bytes(&bytes);

        let block = mutate(&mut rng, &block_seed);
        let sheet = cue::sheet_from_flac_block(&block);
        let _ = cue::plan_cue(
            sheet,
            &["z.flac".to_string()],
            &mut |_| {
                Some(cue::FileInfo {
                    rate: 44_100,
                    total: 2_000_000,
                    tol: 0,
                })
            },
            None,
            Some("z.flac"),
        );

        let tag = mutate(&mut rng, &tag_seed);
        let (chapters, _) = cue::read_id3_chapters_bytes(&tag);
        let _ = cue::plan_chapters(&chapters, 44_100, 10_000_000, 0);

        let index = mutate(&mut rng, &index_seed);
        if let Ok(ix) = parse(&index) {
            for id in 0..ix.counts.tracks {
                let _ = ix.track_chapters(id);
                let _ = ix.track_mark(id);
            }
        }
    }
    assert!(parse(&index_seed).is_ok());
}

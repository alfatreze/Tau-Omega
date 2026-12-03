//! Converters, checked by reading what they write back into pulses.

use tau_spectrum::convert::{CONVERTERS, Converted, Fidelity, converter};

/// Pulse lengths in ticks that a TZX tape made by this crate plays, with pauses as `Err(ms)`.
fn signal(tzx: &[u8]) -> Vec<Result<u16, u16>> {
    assert_eq!(&tzx[..8], b"ZXTape!\x1a");
    let word = |at: usize| u16::from_le_bytes([tzx[at], tzx[at + 1]]);
    let (mut at, mut out) = (10, Vec::new());
    while at < tzx.len() {
        let id = tzx[at];
        at += 1;
        match id {
            0x12 => {
                out.extend(std::iter::repeat_n(Ok(word(at)), usize::from(word(at + 2))));
                at += 4;
            }
            0x13 => {
                let n = usize::from(tzx[at]);
                out.extend((0..n).map(|i| Ok(word(at + 1 + 2 * i))));
                at += 1 + 2 * n;
            }
            0x14 => {
                let (zero, one, used) = (word(at), word(at + 2), usize::from(tzx[at + 4]));
                let len = usize::from(word(at + 7)) | usize::from(tzx[at + 9]) << 16;
                let data = &tzx[at + 10..at + 10 + len];
                for i in 0..(len - 1) * 8 + used {
                    let t = if data[i / 8] & (0x80 >> (i % 8)) != 0 {
                        one
                    } else {
                        zero
                    };
                    out.extend([Ok(t), Ok(t)]);
                }
                at += 10 + len;
            }
            0x20 => {
                out.push(Err(word(at)));
                at += 2;
            }
            0x2a => {
                out.push(Err(u16::MAX));
                at += 4;
            }
            0x30 => at += 1 + usize::from(tzx[at]),
            other => panic!("block {other:#x}, which the player may not know"),
        }
    }
    out
}

fn le16(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn pzx(blocks: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (tag, body) in std::iter::once(&("PZXT", vec![1, 0])).chain(blocks) {
        out.extend_from_slice(tag.as_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
    }
    out
}

fn full(id: &str, input: &[u8]) -> Converted {
    converter(id).unwrap().convert(input).unwrap().unwrap()
}

fn run(id: &str, input: &[u8]) -> Vec<u8> {
    full(id, input).bytes
}

#[test]
fn pzx_pulses_data_and_pauses_survive() {
    // A 100-pulse pilot, two sync pulses, then a pulse split by an empty one.
    let puls = le16(&[0x8000 | 100, 2168, 667, 735, 300, 0, 400, 900]);
    let mut data = Vec::new();
    data.extend_from_slice(&(11u32 | 0x8000_0000).to_le_bytes());
    data.extend(le16(&[945]));
    data.extend([2, 2]);
    data.extend(le16(&[855, 855, 1710, 1710]));
    data.extend([0b1010_0000, 0b0100_0000]);
    let mut paus = Vec::new();
    paus.extend_from_slice(&3_500_000u32.to_le_bytes());
    let tape = run(
        "pzx-tzx",
        &pzx(&[
            ("PULS", puls),
            ("DATA", data),
            ("PAUS", paus),
            ("STOP", le16(&[1])),
        ]),
    );
    let mut want: Vec<Result<u16, u16>> = vec![Ok(2168); 100];
    want.extend([667, 735, 700, 900].map(Ok));
    for bit in [1, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0] {
        let t = if bit == 1 { 1710 } else { 855 };
        want.extend([Ok(t), Ok(t)]);
    }
    want.extend([Ok(945), Err(1000), Err(u16::MAX)]);
    assert_eq!(signal(&tape), want);
}

#[test]
fn pzx_with_unusual_bit_coding_is_written_as_pulses() {
    let mut data = Vec::new();
    data.extend_from_slice(&2u32.to_le_bytes());
    data.extend(le16(&[0]));
    data.extend([1, 3]);
    data.extend(le16(&[500, 100, 200, 300]));
    data.push(0b0100_0000);
    let tape = run("pzx-tzx", &pzx(&[("DATA", data)]));
    assert_eq!(signal(&tape), [500, 100, 200, 300].map(Ok));
}

#[test]
fn csw_keeps_edge_positions_without_drift() {
    let mut csw = b"Compressed Square Wave\x1a\x01\x01".to_vec();
    csw.extend(le16(&[44100]));
    csw.extend([1, 0, 0, 0, 0]);
    csw.extend([27; 1000]);
    csw.push(0);
    csw.extend_from_slice(&44100u32.to_le_bytes());
    csw.push(27);
    let signal = signal(&run("csw-tzx", &csw));
    let ticks: u64 = signal[..1000].iter().map(|p| u64::from(p.unwrap())).sum();
    assert_eq!(ticks, (27_000u64 * 3_500_000 + 22_050) / 44_100);
    assert_eq!(signal[1000], Err(1000));
    assert_eq!(signal.len(), 1002);
}

#[test]
fn csw_version_2_unpacks_compressed_runs() {
    use std::io::Write;
    let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    packer.write_all(&[10, 20, 10]).unwrap();
    let mut csw = b"Compressed Square Wave\x1a\x02\x00".to_vec();
    csw.extend_from_slice(&35_000u32.to_le_bytes());
    csw.extend_from_slice(&3u32.to_le_bytes());
    csw.extend([2, 0, 0]);
    csw.extend([0; 16]);
    csw.extend(packer.finish().unwrap());
    assert_eq!(signal(&run("csw-tzx", &csw)), [1000, 2000, 1000].map(Ok));
}

fn scl(files: &[(&[u8; 8], u8)]) -> Vec<u8> {
    let mut out = b"SINCLAIR".to_vec();
    out.push(files.len() as u8);
    for (name, sectors) in files {
        out.extend_from_slice(*name);
        out.extend([b'C', 0, 0x80, 0, *sectors, *sectors]);
    }
    for (i, (_, sectors)) in files.iter().enumerate() {
        out.extend(std::iter::repeat_n(
            i as u8 + 1,
            usize::from(*sectors) * 256,
        ));
    }
    let sum: u32 = out.iter().map(|&b| u32::from(b)).sum();
    out.extend(sum.to_le_bytes());
    out
}

#[test]
fn scl_files_land_on_a_disk_in_order() {
    let disk = run("scl-trd", &scl(&[(b"first   ", 20), (b"second  ", 1)]));
    assert_eq!(disk.len(), 655_360);
    assert_eq!(&disk[..8], b"first   ");
    assert_eq!(&disk[14..16], [0, 1]);
    assert_eq!(&disk[30..32], [4, 2]);
    assert_eq!(disk[16 * 256], 1);
    assert_eq!(disk[36 * 256], 2);
    assert_eq!(&disk[0x8e1..0x8e8], [5, 2, 0x16, 2, 0xdb, 0x09, 0x10]);
}

#[test]
fn damaged_input_is_refused_without_panic() {
    let samples = [
        (
            "pzx-tzx",
            pzx(&[("PULS", le16(&[0x8002, 500])), ("PAUS", vec![1, 0, 0, 0])]),
        ),
        (
            "csw-tzx",
            [
                b"Compressed Square Wave\x1a\x01\x01".as_slice(),
                &[0x44, 0xac, 1, 0, 0, 0, 0, 5, 0, 1],
            ]
            .concat(),
        ),
        ("scl-trd", scl(&[(b"x       ", 2)])),
        ("tzx-flatten", tzx(&[(0x19, generalised())])),
        ("szx-z80", szx(1, &[5, 2, 0])),
        ("rzx-z80", rzx(0, b"z80\0", &[7; 40])),
        ("wav-tzx", wav(&square(400))),
    ];
    assert_eq!(samples.len(), CONVERTERS.len());
    for (id, good) in samples {
        let converter = converter(id).unwrap();
        for cut in 0..good.len() {
            let _ = converter.convert(&good[..cut]);
        }
        for at in 0..good.len().min(64) {
            for value in [0, 1, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[at] = value;
                let _ = converter.convert(&bad);
            }
        }
        assert!(
            converter.convert(b"nonsense that is long enough").is_err(),
            "{id}"
        );
    }
}

fn tzx(blocks: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"ZXTape!\x1a\x01\x14".to_vec();
    for (id, body) in blocks {
        out.push(*id);
        out.extend_from_slice(body);
    }
    out
}

fn tone(ticks: u16) -> (u8, Vec<u8>) {
    (0x12, le16(&[ticks, 1]))
}

fn long(body: Vec<u8>) -> Vec<u8> {
    [(body.len() as u32).to_le_bytes().to_vec(), body].concat()
}

/// A block of two pilot symbols and three data symbols, followed by a short pause.
fn generalised() -> Vec<u8> {
    let mut body = le16(&[5]);
    body.extend_from_slice(&2u32.to_le_bytes());
    body.extend([2, 2]);
    body.extend_from_slice(&3u32.to_le_bytes());
    body.extend([2, 2]);
    for (flags, pulses) in [(0u8, [1000u16, 0]), (1, [50, 60])] {
        body.push(flags);
        body.extend(le16(&pulses));
    }
    for (symbol, times) in [(0u8, 2u16), (1, 1)] {
        body.push(symbol);
        body.extend(le16(&[times]));
    }
    for pulses in [[400u16, 400], [800, 800]] {
        body.push(0);
        body.extend(le16(&pulses));
    }
    body.push(0b1010_0000);
    long(body)
}

#[test]
fn a_tape_the_player_can_follow_is_left_alone() {
    let flatten = converter("tzx-flatten").unwrap();
    let plain = tzx(&[
        (0x30, vec![1, b'x']),
        (0x24, le16(&[2])),
        tone(100),
        (0x25, vec![]),
    ]);
    assert_eq!(flatten.convert(&plain).unwrap(), None);
    let rewritten = run("tzx-flatten", &tzx(&[(0x19, generalised())]));
    assert_eq!(flatten.convert(&rewritten).unwrap(), None);
}

#[test]
fn jumps_loops_and_calls_are_played_out() {
    let tape = full(
        "tzx-flatten",
        &tzx(&[
            (0x30, vec![0]),
            (0x24, le16(&[3])),
            (0x13, vec![1, 100, 0]),
            (0x25, vec![]),
            (0x23, le16(&[2])),
            tone(999),
            (0x26, le16(&[2, 2, 2])),
            (0x23, le16(&[3])),
            tone(200),
            (0x27, vec![]),
            tone(300),
        ]),
    );
    assert_eq!(tape.fidelity, Fidelity::Lossless);
    assert_eq!(signal(&tape.bytes), [100, 100, 100, 200, 200, 300].map(Ok));
}

#[test]
fn generalised_and_recorded_blocks_become_the_same_signal() {
    let tape = full("tzx-flatten", &tzx(&[(0x19, generalised())]));
    assert_eq!(tape.fidelity, Fidelity::Lossless);
    let mut want: Vec<Result<u16, u16>> = [1000, 1050, 60, 800, 800, 400, 400, 800, 800]
        .map(Ok)
        .to_vec();
    want.push(Err(5));
    assert_eq!(signal(&tape.bytes), want);
    let mut recording = le16(&[0]);
    recording.extend([0xb8, 0x88, 0, 1]);
    recording.extend_from_slice(&3u32.to_le_bytes());
    recording.extend([10, 20, 10]);
    let tape = run("tzx-flatten", &tzx(&[(0x18, long(recording))]));
    assert_eq!(signal(&tape), [1000, 2000, 1000].map(Ok));
}

#[test]
fn what_cannot_be_kept_is_marked_for_review() {
    let level = |high: u8| tzx(&[tone(100), (0x2b, long(vec![high])), tone(100)]);
    assert_eq!(full("tzx-flatten", &level(1)).fidelity, Fidelity::Lossless);
    assert_eq!(
        full("tzx-flatten", &level(0)).fidelity,
        Fidelity::NeedsReview
    );
    let menu = tzx(&[
        (0x28, le16(&[1]).into_iter().chain([0]).collect()),
        tone(100),
    ]);
    assert_eq!(full("tzx-flatten", &menu).fidelity, Fidelity::NeedsReview);
    let flatten = converter("tzx-flatten").unwrap();
    assert!(
        flatten
            .convert(&tzx(&[tone(100), (0x23, le16(&[0]))]))
            .is_err()
    );
    assert!(flatten.convert(&tzx(&[(0x27, vec![])])).is_err());
}

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [id.to_vec(), long(body.to_vec())].concat()
}

/// An SZX snapshot holding the given memory pages, each filled with its number; page 5 is compressed.
fn szx(machine: u8, pages: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut out = b"ZXST\x01\x05".to_vec();
    out.extend([machine, 0]);
    let mut cpu: Vec<u8> = (1..=24).collect();
    cpu.extend([25, 0x85, 1, 1, 2]);
    cpu.resize(37, 0);
    out.extend(chunk(b"Z80R", &cpu));
    out.extend(chunk(b"SPCR", &[4, 0x13, 0x04, 0, 0, 0, 0, 0]));
    let mut ay = vec![0, 9];
    ay.extend(100..116);
    out.extend(chunk(b"AY\0\0", &ay));
    for &page in pages {
        let memory = vec![page; 16384];
        let body = if page == 5 {
            let mut packer =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            packer.write_all(&memory).unwrap();
            [vec![1, 0, page], packer.finish().unwrap()].concat()
        } else {
            [vec![0, 0, page], memory].concat()
        };
        out.extend(chunk(b"RAMP", &body));
    }
    out
}

/// The page numbers and first bytes of a version 3 Z80 snapshot with uncompressed pages.
fn z80_pages(z80: &[u8]) -> Vec<(u8, u8)> {
    let mut at = 32 + usize::from(z80[30]);
    let mut out = Vec::new();
    while at < z80.len() {
        assert_eq!(&z80[at..at + 2], [0xff, 0xff]);
        out.push((z80[at + 2], z80[at + 3]));
        at += 3 + 16384;
    }
    out
}

#[test]
fn szx_snapshots_keep_processor_ports_and_memory() {
    let made = full("szx-z80", &szx(1, &[5, 2, 0]));
    assert_eq!(made.fidelity, Fidelity::Lossy);
    let z = made.bytes;
    // A and F, BC, HL, no PC in the first header, SP.
    assert_eq!(&z[..10], [2, 1, 3, 4, 7, 8, 0, 0, 21, 22]);
    // I, R without its top bit, then that bit with the border.
    assert_eq!(&z[10..13], [25, 0x05, 1 | 4 << 1]);
    assert_eq!(&z[27..30], [1, 1, 2]);
    assert_eq!(&z[30..39], [54, 0, 23, 24, 0, 0, 0, 4, 9]);
    assert_eq!(&z[39..55], (100..116).collect::<Vec<u8>>());
    assert_eq!(z80_pages(&z), [(8, 5), (4, 2), (5, 0)]);

    let z = run("szx-z80", &szx(5, &[0, 1, 2, 3, 4, 5, 6, 7]));
    assert_eq!((z[30], z[34], z[35], z[86]), (55, 7, 0x13, 0x04));
    assert_eq!(
        z80_pages(&z),
        (0..8).map(|n| (n + 3, n)).collect::<Vec<_>>()
    );

    let z = run("szx-z80", &szx(0, &[5]));
    assert_eq!(z80_pages(&z), [(8, 5), (4, 0), (5, 0)]);
    let converter = converter("szx-z80").unwrap();
    assert!(converter.convert(&szx(1, &[5, 2])).is_err());
    assert!(converter.convert(&szx(9, &[5, 2, 0])).is_err());
}

fn rzx(flags: u32, kind: &[u8; 4], snapshot: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let data = if flags & 2 != 0 {
        let mut packer =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        packer.write_all(snapshot).unwrap();
        packer.finish().unwrap()
    } else {
        snapshot.to_vec()
    };
    let mut body = flags.to_le_bytes().to_vec();
    body.extend_from_slice(kind);
    body.extend_from_slice(&(snapshot.len() as u32).to_le_bytes());
    body.extend(data);
    let mut out = b"RZX!\x00\x0d\x00\x00\x00\x00".to_vec();
    out.push(0x10);
    out.extend_from_slice(&9u32.to_le_bytes());
    out.extend([0; 4]);
    out.push(0x30);
    out.extend_from_slice(&(body.len() as u32 + 5).to_le_bytes());
    out.extend(body);
    out
}

#[test]
fn rzx_replays_give_up_their_starting_snapshot() {
    let sna = vec![3; 49_179];
    let made = full("rzx-z80", &rzx(2, b"sna\0", &sna));
    assert_eq!((made.extension, made.bytes), ("sna", sna));
    let inner = szx(1, &[5, 2, 0]);
    let made = full("rzx-z80", &rzx(0, b"SZX\0", &inner));
    assert_eq!(
        (made.extension, made.bytes),
        ("z80", run("szx-z80", &inner))
    );
    let converter = converter("rzx-z80").unwrap();
    assert!(converter.convert(&rzx(1, b"z80\0", &[7; 40])).is_err());
}

/// Eight-bit mono sound at 35 kHz, where a sample lasts 100 processor ticks.
fn wav(samples: &[u8]) -> Vec<u8> {
    let mut format = le16(&[1, 1]);
    format.extend_from_slice(&35_000u32.to_le_bytes());
    format.extend_from_slice(&35_000u32.to_le_bytes());
    format.extend(le16(&[1, 8]));
    let body = [
        b"WAVE".to_vec(),
        chunk(b"fmt ", &format),
        chunk(b"data", samples),
    ]
    .concat();
    chunk(b"RIFF", &body)
}

fn square(halves: usize) -> Vec<u8> {
    (0..halves * 10)
        .map(|i| if i / 10 % 2 == 0 { 220 } else { 36 })
        .collect()
}

#[test]
fn a_clean_recording_gives_back_its_pulses() {
    let made = full("wav-tzx", &wav(&square(400)));
    assert_eq!(made.fidelity, Fidelity::NeedsReview);
    assert_eq!(signal(&made.bytes), vec![Ok(1000); 400]);
    let quiet = converter("wav-tzx").unwrap().convert(&wav(&[128; 4000]));
    assert!(quiet.is_err());
}

//! Converters, checked by reading what they write back into pulses.

use tau_spectrum::convert::{CONVERTERS, converter};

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

fn run(id: &str, input: &[u8]) -> Vec<u8> {
    converter(id).unwrap().convert(input).unwrap()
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

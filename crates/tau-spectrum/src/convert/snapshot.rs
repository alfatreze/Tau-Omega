//! Snapshots the core cannot read: SZX (zx-state) to Z80 version 3, and the starting snapshot of an RZX replay.

use std::io::Read;

use super::Reader;
use crate::{Error, Result, put16, require};

const PAGE: usize = 16 * 1024;
/// The largest snapshot taken out of a replay.
const MAX_SNAPSHOT: usize = 4 * 1024 * 1024;

fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| Error(format!("damaged compressed data: {e}")))?;
    require(out.len() <= limit, "the snapshot unpacks to too much")?;
    Ok(out)
}

struct Szx<'a> {
    machine: u8,
    cpu: &'a [u8],
    /// Border, 0x7ffd and 0x1ffd.
    ports: [u8; 3],
    sound: Option<&'a [u8]>,
    pages: [Option<Vec<u8>>; 8],
}

fn read_szx(input: &[u8]) -> Result<Szx<'_>> {
    let mut file = Reader::new(input);
    require(file.take(4)? == b"ZXST", "not an SZX snapshot")?;
    require(file.u8()? == 1, "unsupported SZX version")?;
    file.u8()?;
    let machine = file.u8()?;
    file.u8()?;
    let (mut cpu, mut ports, mut sound) = (None, [0; 3], None);
    let mut pages: [Option<Vec<u8>>; 8] = Default::default();
    while file.len() > 0 {
        let id = file.take(4)?;
        let length = file.u32()? as usize;
        let body = file.take(length)?;
        match id {
            b"Z80R" => {
                require(body.len() >= 29, "the processor state is cut short")?;
                cpu = Some(body);
            }
            b"SPCR" => {
                require(body.len() >= 3, "the port state is cut short")?;
                ports = [body[0], body[1], body[2]];
            }
            b"AY\0\0" => {
                require(body.len() >= 18, "the sound state is cut short")?;
                sound = Some(body);
            }
            b"RAMP" => {
                let mut b = Reader::new(body);
                let flags = b.u16()?;
                let number = usize::from(b.u8()?);
                let data = if flags & 1 != 0 {
                    inflate(b.rest(), PAGE)?
                } else {
                    b.rest().to_vec()
                };
                require(data.len() == PAGE, "a memory page of the wrong size")?;
                // Pages past the first eight belong to machines Z80 files cannot describe.
                require(number < 8, "the snapshot uses more memory than Z80 holds")?;
                pages[number] = Some(data);
            }
            _ => {}
        }
    }
    Ok(Szx {
        machine,
        cpu: cpu.ok_or_else(|| Error("the snapshot has no processor state".into()))?,
        ports,
        sound,
        pages,
    })
}

pub(super) fn szx_to_z80(input: &[u8]) -> Result<Vec<u8>> {
    let s = read_szx(input)?;
    // (Z80 hardware number, the machine has paged memory, it has the second paging port)
    let (hardware, paged, plus) = match s.machine {
        0 | 1 | 15 => (0, false, false),
        2 => (4, true, false),
        3 => (12, true, false),
        4 => (13, true, true),
        5 => (7, true, true),
        7 => (9, true, false),
        _ => return Err(Error("a machine Z80 snapshots cannot describe".into())),
    };
    // Z80R words are low byte first: AF, BC, DE, HL, the same again primed, IX, IY, SP, PC.
    let c = s.cpu;
    let pair = |at: usize| [c[at], c[at + 1]];
    let r = c[25];
    let mut out = Vec::new();
    out.extend([c[1], c[0]]);
    out.extend(pair(2));
    out.extend(pair(6));
    out.extend([0, 0]);
    out.extend(pair(20));
    out.extend([c[24], r & 0x7f, r >> 7 | (s.ports[0] & 7) << 1]);
    out.extend(pair(4));
    out.extend(pair(10));
    out.extend(pair(12));
    out.extend(pair(14));
    out.extend([c[9], c[8]]);
    out.extend(pair(18));
    out.extend(pair(16));
    out.extend([u8::from(c[26] != 0), u8::from(c[27] != 0), c[28] & 3]);
    let extra: u16 = if plus { 55 } else { 54 };
    put16(&mut out, extra);
    out.extend(pair(22));
    out.extend([hardware, if paged { s.ports[1] } else { 0 }, 0]);
    out.push(if s.sound.is_some() { 4 } else { 0 });
    match s.sound {
        // Flags, the selected register, then the sixteen registers.
        Some(ay) => out.extend_from_slice(&ay[1..18]),
        None => out.extend([0; 17]),
    }
    out.resize(32 + usize::from(extra), 0);
    if plus {
        out[86] = s.ports[2];
    }
    // (page in the snapshot, number in the Z80 file)
    let wanted: &[(usize, u8)] = if paged {
        &[
            (0, 3),
            (1, 4),
            (2, 5),
            (3, 6),
            (4, 7),
            (5, 8),
            (6, 9),
            (7, 10),
        ]
    } else {
        &[(5, 8), (2, 4), (0, 5)]
    };
    for &(page, number) in wanted {
        let data = match &s.pages[page] {
            Some(data) => data.as_slice(),
            // A 16K machine has only the first page.
            None if s.machine == 0 && page != 5 => &[0; PAGE],
            None => return Err(Error("the snapshot is missing memory".into())),
        };
        // A length of 0xffff marks a page stored as it is.
        put16(&mut out, 0xffff);
        out.push(number);
        out.extend_from_slice(data);
    }
    Ok(out)
}

/// The snapshot an RZX replay starts from, with its kind.
pub(super) fn from_rzx(input: &[u8]) -> Result<(Vec<u8>, &'static str)> {
    let mut file = Reader::new(input);
    require(file.take(4)? == b"RZX!", "not an RZX replay")?;
    file.take(6)?;
    while file.len() > 0 {
        let id = file.u8()?;
        let length = file.u32()? as usize;
        require(length >= 5, "a damaged block")?;
        let body = file.take(length - 5)?;
        if id != 0x30 {
            continue;
        }
        let mut b = Reader::new(body);
        let flags = b.u32()?;
        require(
            flags & 1 == 0,
            "the replay keeps its snapshot in another file",
        )?;
        let kind = b.take(4)?;
        let size = b.u32()? as usize;
        require(size <= MAX_SNAPSHOT, "the snapshot is too large")?;
        let snapshot = if flags & 2 != 0 {
            inflate(b.rest(), size)?
        } else {
            b.rest().to_vec()
        };
        require(snapshot.len() == size, "the snapshot is cut short")?;
        let kind = kind.split(|&c| c == 0).next().unwrap_or_default();
        return match kind.to_ascii_lowercase().as_slice() {
            b"z80" => {
                require(snapshot.len() > 30, "the snapshot is cut short")?;
                Ok((snapshot, "z80"))
            }
            b"sna" => {
                require(
                    matches!(snapshot.len(), 49_179 | 131_103 | 147_487),
                    "a damaged SNA snapshot",
                )?;
                Ok((snapshot, "sna"))
            }
            b"szx" => Ok((szx_to_z80(&snapshot)?, "z80")),
            _ => Err(Error("the replay starts from an unknown snapshot".into())),
        };
    }
    Err(Error("the replay holds no snapshot".into()))
}

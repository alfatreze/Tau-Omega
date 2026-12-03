//! PZX 1.x to TZX.

use super::{Reader, tzx::Writer};
use crate::{Result, require};

pub(super) fn to_tzx(input: &[u8]) -> Result<Vec<u8>> {
    let mut file = Reader::new(input);
    require(file.take(4)? == b"PZXT", "not a PZX file")?;
    let header = file.u32()? as usize;
    require(
        header >= 2 && file.take(header)?[0] == 1,
        "unsupported PZX version",
    )?;
    let mut tape = Writer::new();
    while file.len() > 0 {
        let tag = file.take(4)?;
        let size = file.u32()? as usize;
        let mut block = Reader::new(file.take(size)?);
        match tag {
            b"PULS" => pulses(&mut block, &mut tape)?,
            b"DATA" => data(&mut block, &mut tape)?,
            b"PAUS" => tape.pause(u64::from(block.u32()? & 0x7fff_ffff))?,
            b"STOP" => tape.stop(block.u16()? == 1),
            b"BRWS" => tape.description(block.take(size)?),
            // Further headers and blocks this version of the format does not define carry no signal.
            _ => {}
        }
    }
    tape.finish()
}

fn pulses(block: &mut Reader<'_>, tape: &mut Writer) -> Result<()> {
    // The pulse being built: a zero-length pulse joins the next one to it.
    let mut held: Option<u64> = None;
    let mut join = false;
    while block.len() > 0 {
        let mut count = 1u32;
        let mut ticks = u32::from(block.u16()?);
        if ticks > 0x8000 {
            count = ticks & 0x7fff;
            ticks = u32::from(block.u16()?);
        }
        if ticks >= 0x8000 {
            ticks = ((ticks & 0x7fff) << 16) | u32::from(block.u16()?);
        }
        let ticks = u64::from(ticks);
        if ticks == 0 {
            // An odd number of empty pulses swaps the level.
            if count % 2 == 1 {
                join = !join;
            }
            continue;
        }
        if join {
            join = false;
            if let Some(h) = held.as_mut() {
                *h += ticks;
                count -= 1;
            }
        }
        if count == 0 {
            continue;
        }
        if let Some(h) = held.take() {
            tape.pulse(h)?;
        }
        if count > 1 {
            tape.tone(ticks, count - 1)?;
        }
        held = Some(ticks);
    }
    held.map_or(Ok(()), |h| tape.pulse(h))
}

fn data(block: &mut Reader<'_>, tape: &mut Writer) -> Result<()> {
    let bits = (block.u32()? & 0x7fff_ffff) as usize;
    let tail = block.u16()?;
    let (n0, n1) = (usize::from(block.u8()?), usize::from(block.u8()?));
    let sequence = |block: &mut Reader<'_>, n: usize| -> Result<Vec<u16>> {
        (0..n).map(|_| block.u16()).collect()
    };
    let zero = sequence(block, n0)?;
    let one = sequence(block, n1)?;
    let bytes = block.take(bits.div_ceil(8))?;
    let plain = |s: &[u16]| s.len() == 2 && s[0] == s[1] && s[0] > 0;
    if plain(&zero) && plain(&one) {
        tape.data(zero[0], one[0], bits, bytes)?;
    } else {
        require(
            bits <= 8 * 0x20_0000 && !zero.contains(&0) && !one.contains(&0),
            "unsupported data coding",
        )?;
        for i in 0..bits {
            let set = bytes[i / 8] & (0x80 >> (i % 8)) != 0;
            for &ticks in if set { &one } else { &zero } {
                tape.pulse(u64::from(ticks))?;
            }
        }
    }
    tape.pulse(u64::from(tail))
}

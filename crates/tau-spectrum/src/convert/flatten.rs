//! TZX tapes that use blocks SpectrumDeck's player does not know, rewritten without them. Jumps, loops and calls are
//! played out, recorded and generalised blocks become pulses, and text blocks are dropped. Blocks the player does
//! know are copied as they are. A tape the player can already play is left alone.

use super::{
    Fidelity, Reader,
    csw::{self, Runs},
    tzx::{CLOCK, Writer},
};
use crate::{Error, Result, require};

const MAX_BLOCKS: usize = 100_000;
const MAX_STEPS: usize = 200_000;
const MAX_PULSES: u64 = 16_000_000;

struct Block<'a> {
    id: u8,
    /// Without the id.
    body: &'a [u8],
}

fn word(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
}

fn triple(b: &[u8], at: usize) -> usize {
    word(b, at) | usize::from(b[at + 2]) << 16
}

fn dword(b: &[u8], at: usize) -> usize {
    word(b, at) | word(b, at + 2) << 16
}

fn body_length(id: u8, rest: &[u8]) -> Result<usize> {
    let head = |n: usize| {
        if rest.len() >= n {
            Ok(rest)
        } else {
            Err(Error("the tape ends too soon".into()))
        }
    };
    Ok(match id {
        0x10 => 4 + word(head(4)?, 2),
        0x11 => 18 + triple(head(18)?, 15),
        0x12 => 4,
        0x13 => 1 + 2 * usize::from(head(1)?[0]),
        0x14 => 10 + triple(head(10)?, 7),
        0x15 => 8 + triple(head(8)?, 5),
        0x16..=0x19 | 0x2a | 0x2b => 4usize.saturating_add(dword(head(4)?, 0)),
        0x20 | 0x23 | 0x24 => 2,
        0x21 | 0x30 => 1 + usize::from(head(1)?[0]),
        0x22 | 0x25 | 0x27 => 0,
        0x26 => 2 + 2 * word(head(2)?, 0),
        0x28 | 0x32 => 2 + word(head(2)?, 0),
        0x31 => 2 + usize::from(head(2)?[1]),
        0x33 => 1 + 3 * usize::from(head(1)?[0]),
        0x34 => 8,
        0x35 => 20usize.saturating_add(dword(head(20)?, 16)),
        0x40 => 4 + triple(head(4)?, 1),
        0x5a => 9,
        _ => {
            return Err(Error(format!(
                "the tape has a block ({id:#04x}) Omega does not know"
            )));
        }
    })
}

fn blocks(tape: &[u8]) -> Result<Vec<Block<'_>>> {
    require(
        tape.len() > 10 && &tape[..8] == b"ZXTape!\x1a",
        "not a TZX tape",
    )?;
    let mut file = Reader::new(&tape[10..]);
    let mut out = Vec::new();
    while file.len() > 0 {
        let id = file.u8()?;
        let length = body_length(id, file.rest())?;
        out.push(Block {
            id,
            body: file.take(length)?,
        });
        require(out.len() <= MAX_BLOCKS, "the tape has too many blocks")?;
    }
    Ok(out)
}

/// The bytes of each block a loader reads, flag and check byte included.
pub(crate) fn data_blocks(tape: &[u8]) -> Result<Vec<&[u8]>> {
    Ok(blocks(tape)?
        .into_iter()
        .filter_map(|block| match block.id {
            0x10 => Some(&block.body[4..]),
            0x11 => Some(&block.body[18..]),
            0x14 => Some(&block.body[10..]),
            _ => None,
        })
        .collect())
}

/// True where the player would lose its place: a block it skips without reading, or an empty one it cannot count.
fn troubles(block: &Block<'_>) -> bool {
    let b = block.body;
    match block.id {
        0x16..=0x19 | 0x23 | 0x26..=0x28 | 0x2b | 0x34 | 0x40 => true,
        0x13 | 0x21 | 0x30 | 0x33 => b[0] == 0,
        0x31 => b[1] == 0,
        0x32 => word(b, 0) == 0 || b.get(2).copied().unwrap_or(0) == 0,
        0x14 => triple(b, 7) == 0,
        0x35 => dword(b, 16) == 0,
        _ => false,
    }
}

struct Tape {
    out: Writer,
    /// The level the signal is left at.
    high: bool,
    pulses: u64,
    fidelity: Fidelity,
}

impl Tape {
    fn pulse(&mut self, ticks: u64) -> Result<()> {
        self.pulses += 1;
        require(self.pulses <= MAX_PULSES, "the tape unpacks to too much")?;
        self.out.pulse(ticks)
    }

    fn pause_ms(&mut self, ms: usize) -> Result<()> {
        if ms > 0 {
            self.high = false;
            self.out.pause(ms as u64 * (CLOCK / 1000))?;
        }
        Ok(())
    }

    /// A block the player knows, as it is.
    fn keep(&mut self, block: &Block<'_>) -> Result<()> {
        let b = block.body;
        let (edges, pause) = match block.id {
            // The two sync pulses and the pairs of data pulses are even; only the pilot decides.
            0x10 => (
                if b.get(4).is_some_and(|&flag| flag >= 128) {
                    3223
                } else {
                    8063
                },
                word(b, 0),
            ),
            0x11 => (word(b, 10), word(b, 13)),
            0x12 => (word(b, 2), 0),
            0x13 => (usize::from(b[0]), 0),
            0x14 => (0, word(b, 5)),
            0x15 => {
                let (used, length) = (usize::from(b[4]).clamp(1, 8), triple(b, 5));
                if length > 0 {
                    self.high = b[8 + length - 1] & (0x80 >> (used - 1)) != 0;
                }
                (0, word(b, 2))
            }
            _ => (0, 0),
        };
        self.high ^= edges % 2 == 1;
        if pause > 0 {
            self.high = false;
        }
        if block.id == 0x20 && word(b, 0) > 0 {
            self.high = false;
        }
        self.out.raw(block.id, b)
    }

    /// Block 0x18: a compressed square wave.
    fn recording(&mut self, body: &[u8]) -> Result<()> {
        let mut b = Reader::new(body);
        b.u32()?;
        let pause = usize::from(b.u16()?);
        let rate = u32::from(b.u16()?) | u32::from(b.u8()?) << 16;
        let compression = b.u8()?;
        b.u32()?;
        let runs = Runs::new(rate, compression, b.rest())?;
        let edges = csw::play(&runs, |ticks| self.pulse(ticks))?;
        self.high ^= edges % 2 == 1;
        self.pause_ms(pause)
    }

    /// Block 0x19: pulses described by tables of symbols.
    fn generalised(&mut self, body: &[u8]) -> Result<()> {
        let mut b = Reader::new(body);
        b.u32()?;
        let pause = usize::from(b.u16()?);
        let pilot_total = b.u32()?;
        let pilot_pulses = usize::from(b.u8()?);
        let pilot_symbols = b.u8()?;
        let data_total = u64::from(b.u32()?);
        let data_pulses = usize::from(b.u8()?);
        let data_symbols = b.u8()?;
        let size = |n: u8| if n == 0 { 256 } else { usize::from(n) };
        let mut held = None;
        if pilot_total > 0 {
            let table = symbols(&mut b, size(pilot_symbols), pilot_pulses)?;
            for _ in 0..pilot_total {
                let symbol = usize::from(b.u8()?);
                let times = b.u16()?;
                let symbol = table
                    .get(symbol)
                    .ok_or_else(|| Error("a symbol outside its table".into()))?;
                for _ in 0..times {
                    self.symbol(symbol, &mut held)?;
                }
            }
        }
        if data_total > 0 {
            let count = size(data_symbols);
            let table = symbols(&mut b, count, data_pulses)?;
            let bits = count.next_power_of_two().trailing_zeros().max(1) as usize;
            let length = (data_total * bits as u64).div_ceil(8);
            require(length <= b.len() as u64, "the file ends too soon")?;
            let data = b.take(length as usize)?;
            for i in 0..data_total as usize {
                let symbol = (0..bits).fold(0, |n, k| {
                    let at = i * bits + k;
                    n << 1 | usize::from(data[at / 8] >> (7 - at % 8) & 1)
                });
                let symbol = table
                    .get(symbol)
                    .ok_or_else(|| Error("a symbol outside its table".into()))?;
                self.symbol(symbol, &mut held)?;
            }
        }
        if let Some(ticks) = held {
            self.pulse(ticks)?;
        }
        self.pause_ms(pause)
    }

    /// Adds a symbol's pulses. The last one is held back, since the next symbol may lengthen it.
    fn symbol(&mut self, symbol: &Symbol, held: &mut Option<u64>) -> Result<()> {
        for (i, &ticks) in symbol.pulses.iter().enumerate() {
            let level = match symbol.polarity {
                _ if i > 0 => !self.high,
                1 => self.high,
                2 => false,
                3 => true,
                _ => !self.high,
            };
            match held {
                Some(length) if level == self.high => *length += u64::from(ticks),
                _ => {
                    // Without a pulse to lengthen, an edge appears that the original does not have.
                    if level == self.high {
                        self.fidelity = Fidelity::NeedsReview;
                    }
                    if let Some(length) = held.replace(u64::from(ticks)) {
                        self.pulse(length)?;
                    }
                    self.high = level;
                }
            }
        }
        Ok(())
    }
}

struct Symbol {
    polarity: u8,
    pulses: Vec<u16>,
}

fn symbols(b: &mut Reader<'_>, count: usize, pulses: usize) -> Result<Vec<Symbol>> {
    (0..count)
        .map(|_| {
            let polarity = b.u8()? & 3;
            let mut all = Vec::with_capacity(pulses);
            for _ in 0..pulses {
                all.push(b.u16()?);
            }
            // A zero ends a shorter symbol.
            let used = all.iter().position(|&p| p == 0).unwrap_or(all.len());
            all.truncate(used);
            Ok(Symbol {
                polarity,
                pulses: all,
            })
        })
        .collect()
}

pub(super) fn flatten(input: &[u8]) -> Result<Option<(Vec<u8>, Fidelity)>> {
    let blocks = blocks(input)?;
    if !blocks.iter().any(troubles) {
        return Ok(None);
    }
    let mut tape = Tape {
        out: Writer::new(),
        high: false,
        pulses: 0,
        fidelity: Fidelity::Lossless,
    };
    let jump = |from: usize, offset: &[u8]| -> Result<usize> {
        let to = from as i64 + i64::from(i16::from_le_bytes([offset[0], offset[1]]));
        require(
            (0..=blocks.len() as i64).contains(&to),
            "a jump to outside the tape",
        )?;
        Ok(to as usize)
    };
    let (mut at, mut steps) = (0, 0);
    // (first block of the loop, plays left)
    let mut looping: Option<(usize, usize)> = None;
    // (the call block, calls made)
    let mut calling: Option<(usize, usize)> = None;
    while at < blocks.len() {
        steps += 1;
        require(steps <= MAX_STEPS, "the tape never ends")?;
        let block = &blocks[at];
        let b = block.body;
        let mut next = at + 1;
        match block.id {
            0x10..=0x15 | 0x20 | 0x2a => {
                if !troubles(block) {
                    tape.keep(block)?;
                } else if block.id == 0x14 {
                    tape.pause_ms(word(b, 5))?;
                }
            }
            0x18 => tape.recording(b)?,
            0x19 => tape.generalised(b)?,
            0x23 => next = jump(at, b)?,
            0x24 => looping = Some((next, word(b, 0))),
            0x25 => {
                if let Some((start, left)) = looping
                    && left > 1
                {
                    looping = Some((start, left - 1));
                    next = start;
                } else {
                    looping = None;
                }
            }
            0x26 => {
                require(calling.is_none(), "a call inside a call")?;
                if word(b, 0) > 0 {
                    calling = Some((at, 0));
                    next = jump(at, &b[2..])?;
                }
            }
            0x27 => {
                let (call, made) = calling
                    .take()
                    .ok_or_else(|| Error("a return without a call".into()))?;
                let list = blocks[call].body;
                if made + 1 < word(list, 0) {
                    calling = Some((call, made + 1));
                    next = jump(call, &list[2 + 2 * (made + 1)..])?;
                } else {
                    next = call + 1;
                }
            }
            // The tape plays straight on; the choice it offered is gone.
            0x28 => tape.fidelity = Fidelity::NeedsReview,
            // Setting the level without an edge cannot be written in blocks the player knows.
            0x2b => {
                if b.get(4).is_some_and(|&level| (level != 0) != tape.high) {
                    tape.fidelity = Fidelity::NeedsReview;
                }
            }
            0x16 | 0x17 | 0x34 | 0x40 => tape.fidelity = Fidelity::NeedsReview,
            _ => {}
        }
        at = next;
    }
    let fidelity = tape.fidelity;
    Ok(Some((tape.out.finish()?, fidelity)))
}

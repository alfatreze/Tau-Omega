//! Writing a TZX tape from pulses and data, using only blocks SpectrumDeck's tape player knows. Times are in 3.5 MHz
//! processor ticks. The player works from edges, so only the order and length of pulses matter.

use super::MAX_OUTPUT;
use crate::{Result, put16, require};

pub const CLOCK: u64 = 3_500_000;
const TICKS_PER_MS: u64 = CLOCK / 1000;
/// Runs of one length at least this long are written as a tone.
const TONE: usize = 16;

pub struct Writer {
    out: Vec<u8>,
    pending: Vec<u16>,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Writer {
    pub fn new() -> Self {
        Self {
            out: b"ZXTape!\x1a\x01\x14".to_vec(),
            pending: Vec::new(),
        }
    }

    fn room(&self) -> Result<()> {
        require(
            self.out.len() + self.pending.len() * 2 <= MAX_OUTPUT,
            "the converted tape would be too large",
        )
    }

    /// One pulse. A pulse too long for a pulse block is silence, and is written as a pause.
    pub fn pulse(&mut self, ticks: u64) -> Result<()> {
        match u16::try_from(ticks) {
            Ok(0) => Ok(()),
            Ok(t) => {
                self.pending.push(t);
                self.room()
            }
            Err(_) => self.pause(ticks),
        }
    }

    /// `count` pulses of the same length.
    pub fn tone(&mut self, ticks: u64, count: u32) -> Result<()> {
        match u16::try_from(ticks) {
            Ok(t) if t > 0 && count as usize >= TONE => {
                self.flush();
                let mut left = count;
                while left > 0 {
                    let now = left.min(u32::from(u16::MAX));
                    self.out.push(0x12);
                    put16(&mut self.out, t);
                    put16(&mut self.out, now as u16);
                    left -= now;
                    self.room()?;
                }
                Ok(())
            }
            _ => {
                require(count < 0x10_0000, "too many pulses")?;
                (0..count).try_for_each(|_| self.pulse(ticks))
            }
        }
    }

    /// Silence. Shorter than a millisecond, it stays a pulse.
    pub fn pause(&mut self, ticks: u64) -> Result<()> {
        if ticks == 0 {
            return Ok(());
        }
        if ticks < TICKS_PER_MS {
            return self.pulse(ticks);
        }
        self.flush();
        let mut ms = (ticks + TICKS_PER_MS / 2) / TICKS_PER_MS;
        require(ms <= 3_600_000, "a pause of over an hour")?;
        while ms > 0 {
            let now = ms.min(u64::from(u16::MAX));
            self.out.push(0x20);
            put16(&mut self.out, now as u16);
            ms -= now;
        }
        self.room()
    }

    /// A whole block, already in the tape's format.
    pub(super) fn raw(&mut self, id: u8, body: &[u8]) -> Result<()> {
        self.flush();
        self.out.push(id);
        self.out.extend_from_slice(body);
        self.room()
    }

    /// Bits sent as two equal pulses each, most significant first; `bits` of `data` are used.
    pub fn data(&mut self, zero: u16, one: u16, bits: usize, data: &[u8]) -> Result<()> {
        if bits == 0 {
            return Ok(());
        }
        let bytes = bits.div_ceil(8);
        require(bytes <= data.len() && bytes < 1 << 24, "invalid data block")?;
        self.flush();
        self.out.push(0x14);
        put16(&mut self.out, zero);
        put16(&mut self.out, one);
        self.out.push(((bits - 1) % 8 + 1) as u8);
        put16(&mut self.out, 0);
        self.out
            .extend_from_slice(&(bytes as u32).to_le_bytes()[..3]);
        self.out.extend_from_slice(&data[..bytes]);
        self.room()
    }

    /// Stops the tape until the user starts it again; `only_48k` stops it on the 48K machine alone.
    pub fn stop(&mut self, only_48k: bool) {
        self.flush();
        if only_48k {
            self.out.extend_from_slice(&[0x2a, 0, 0, 0, 0]);
        } else {
            self.out.extend_from_slice(&[0x20, 0, 0]);
        }
    }

    pub fn description(&mut self, text: &[u8]) {
        let text = &text[..text.len().min(255)];
        if !text.is_empty() {
            self.flush();
            self.out.push(0x30);
            self.out.push(text.len() as u8);
            self.out.extend_from_slice(text);
        }
    }

    fn flush(&mut self) {
        let mut at = 0;
        while at < self.pending.len() {
            // A long even run inside the sequence is shorter as a tone.
            let run = self.pending[at..]
                .iter()
                .take(usize::from(u16::MAX))
                .take_while(|&&p| p == self.pending[at])
                .count();
            if run >= TONE {
                self.out.push(0x12);
                put16(&mut self.out, self.pending[at]);
                put16(&mut self.out, run as u16);
                at += run;
                continue;
            }
            let mut end = at + 1;
            while end < self.pending.len()
                && end - at < 255
                && !(end + TONE <= self.pending.len()
                    && self.pending[end..end + TONE]
                        .iter()
                        .all(|&p| p == self.pending[end]))
            {
                end += 1;
            }
            self.out.push(0x13);
            self.out.push((end - at) as u8);
            for &p in &self.pending[at..end] {
                put16(&mut self.out, p);
            }
            at = end;
        }
        self.pending.clear();
    }

    pub fn finish(mut self) -> Result<Vec<u8>> {
        self.flush();
        require(self.out.len() > 10, "the tape holds no signal")?;
        Ok(self.out)
    }
}

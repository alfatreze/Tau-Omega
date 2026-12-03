//! CSW 1.01 and 2.0 (compressed square wave) to TZX.

use std::{borrow::Cow, io::Read};

use super::{
    MAX_OUTPUT, Reader,
    tzx::{CLOCK, Writer},
};
use crate::{Error, Result, require};

const MAGIC: &[u8] = b"Compressed Square Wave\x1a";

/// The run lengths of a square wave, unpacked.
pub(super) struct Runs<'a> {
    rate: u32,
    data: Cow<'a, [u8]>,
}

impl<'a> Runs<'a> {
    pub(super) fn new(rate: u32, compression: u8, data: &'a [u8]) -> Result<Self> {
        require(
            (4000..=3_500_000).contains(&rate),
            "unsupported sample rate",
        )?;
        let data = match compression {
            1 => Cow::Borrowed(data),
            2 => {
                let mut out = Vec::new();
                flate2::read::ZlibDecoder::new(data)
                    .take(MAX_OUTPUT as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| Error(format!("damaged compressed data: {e}")))?;
                require(out.len() <= MAX_OUTPUT, "the recording unpacks to too much")?;
                Cow::Owned(out)
            }
            _ => return Err(Error("unsupported CSW compression".into())),
        };
        Ok(Self { rate, data })
    }
}

/// Gives each pulse's length in processor ticks to `pulse`, and returns how many there were.
pub(super) fn play(runs: &Runs<'_>, mut pulse: impl FnMut(u64) -> Result<()>) -> Result<u64> {
    let rate = u64::from(runs.rate);
    let mut data = Reader::new(&runs.data);
    // Edges are placed from the start of the recording, so rounding never adds up.
    let (mut samples, mut ticks, mut count) = (0u64, 0u64, 0u64);
    while data.len() > 0 {
        let run = match data.u8()? {
            0 => data.u32()?,
            n => u32::from(n),
        };
        samples += u64::from(run);
        require(samples <= rate * 7200, "a recording of over two hours")?;
        let edge = (samples * CLOCK + rate / 2) / rate;
        pulse(edge - ticks)?;
        ticks = edge;
        count += 1;
    }
    Ok(count)
}

pub(super) fn to_tzx(input: &[u8]) -> Result<Vec<u8>> {
    let mut file = Reader::new(input);
    require(file.take(MAGIC.len())? == MAGIC, "not a CSW file")?;
    let major = file.u8()?;
    file.u8()?;
    let (rate, compression) = match major {
        1 => {
            let rate = u32::from(file.u16()?);
            let compression = file.u8()?;
            file.take(4)?;
            (rate, compression)
        }
        2 => {
            let rate = file.u32()?;
            file.u32()?;
            let compression = file.u8()?;
            file.u8()?;
            let extension = usize::from(file.u8()?);
            file.take(16 + extension)?;
            (rate, compression)
        }
        _ => return Err(Error("unsupported CSW version".into())),
    };
    let runs = Runs::new(rate, compression, file.rest())?;
    let mut tape = Writer::new();
    play(&runs, |ticks| tape.pulse(ticks))?;
    tape.finish()
}

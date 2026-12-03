//! CSW 1.01 and 2.0 (compressed square wave) to TZX.

use std::io::Read;

use super::{
    MAX_OUTPUT, Reader,
    tzx::{CLOCK, Writer},
};
use crate::{Error, Result, require};

const MAGIC: &[u8] = b"Compressed Square Wave\x1a";

pub(super) fn to_tzx(input: &[u8]) -> Result<Vec<u8>> {
    let mut file = Reader::new(input);
    require(file.take(MAGIC.len())? == MAGIC, "not a CSW file")?;
    let major = file.u8()?;
    file.u8()?;
    let (rate, compression, data) = match major {
        1 => {
            let rate = u32::from(file.u16()?);
            let compression = file.u8()?;
            file.take(4)?;
            (rate, compression, file.take(file.len())?)
        }
        2 => {
            let rate = file.u32()?;
            file.u32()?;
            let compression = file.u8()?;
            file.u8()?;
            let extension = usize::from(file.u8()?);
            file.take(16 + extension)?;
            (rate, compression, file.take(file.len())?)
        }
        _ => return Err(Error("unsupported CSW version".into())),
    };
    require(
        (4000..=3_500_000).contains(&rate),
        "unsupported sample rate",
    )?;
    let unpacked;
    let runs = match compression {
        1 => data,
        2 => {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(data)
                .take(MAX_OUTPUT as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|e| Error(format!("damaged compressed data: {e}")))?;
            require(out.len() <= MAX_OUTPUT, "the recording unpacks to too much")?;
            unpacked = out;
            &unpacked
        }
        _ => return Err(Error("unsupported CSW compression".into())),
    };
    let mut runs = Reader::new(runs);
    let mut tape = Writer::new();
    // Edges are placed from the start of the recording, so rounding never adds up.
    let (mut samples, mut ticks) = (0u64, 0u64);
    while runs.len() > 0 {
        let run = match runs.u8()? {
            0 => runs.u32()?,
            n => u32::from(n),
        };
        samples += u64::from(run);
        require(
            samples <= u64::from(rate) * 7200,
            "a recording of over two hours",
        )?;
        let edge = (samples * CLOCK + u64::from(rate) / 2) / u64::from(rate);
        tape.pulse(edge - ticks)?;
        ticks = edge;
    }
    tape.finish()
}

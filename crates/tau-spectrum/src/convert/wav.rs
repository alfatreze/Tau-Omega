//! A WAV recording of a tape to TZX, by finding where the signal changes side. This is judgement: noise, level and
//! tape speed all matter, so the result may not load.

use super::{
    Reader,
    tzx::{CLOCK, Writer},
};
use crate::{Error, Result, require};

/// Fewer edges than this is not a tape.
const MIN_EDGES: usize = 256;

struct Sound<'a> {
    rate: u64,
    channels: usize,
    wide: bool,
    data: &'a [u8],
}

fn open(input: &[u8]) -> Result<Sound<'_>> {
    let mut file = Reader::new(input);
    require(file.take(4)? == b"RIFF", "not a WAV file")?;
    file.u32()?;
    require(file.take(4)? == b"WAVE", "not a WAV file")?;
    let mut format = None;
    while file.len() >= 8 {
        let id = file.take(4)?;
        let length = file.u32()? as usize;
        let body = file.take(length.min(file.len()))?;
        // Chunks start on even offsets.
        if length % 2 == 1 && file.len() > 0 {
            file.u8()?;
        }
        match id {
            b"fmt " => {
                let mut f = Reader::new(body);
                let kind = f.u16()?;
                let channels = usize::from(f.u16()?);
                let rate = u64::from(f.u32()?);
                f.take(6)?;
                let bits = f.u16()?;
                require(matches!(kind, 1 | 0xfffe), "only plain PCM sound is read")?;
                require((1..=2).contains(&channels), "only mono and stereo are read")?;
                require(matches!(bits, 8 | 16), "only 8 and 16 bit sound is read")?;
                require((8000..=192_000).contains(&rate), "unsupported sample rate")?;
                format = Some((rate, channels, bits == 16));
            }
            b"data" => {
                let (rate, channels, wide) =
                    format.ok_or_else(|| Error("the sound has no format".into()))?;
                return Ok(Sound {
                    rate,
                    channels,
                    wide,
                    data: body,
                });
            }
            _ => {}
        }
    }
    Err(Error("the file holds no sound".into()))
}

pub(super) fn to_tzx(input: &[u8]) -> Result<Vec<u8>> {
    let sound = open(input)?;
    let width = if sound.wide { 2 } else { 1 };
    let frame = width * sound.channels;
    let sample = |f: &[u8]| -> i32 {
        let one = |c: usize| {
            if sound.wide {
                i32::from(i16::from_le_bytes([f[c * 2], f[c * 2 + 1]]))
            } else {
                (i32::from(f[c]) - 128) << 8
            }
        };
        (0..sound.channels).map(one).sum::<i32>() / sound.channels as i32
    };
    let frames = sound.data.len() / frame;
    require(
        frames > 0 && frames as u64 <= sound.rate * 7200,
        "the recording is empty or over two hours",
    )?;
    let samples = || sound.data.chunks_exact(frame).map(sample);
    let middle = (samples().map(i64::from).sum::<i64>() / frames as i64) as i32;
    let peak = samples().map(|s| (s - middle).abs()).max().unwrap_or(0);
    // Changes smaller than this are noise.
    let margin = (peak / 8).max(512);
    let mut tape = Writer::new();
    let (mut high, mut ticks, mut edges) = (false, 0u64, 0usize);
    for (i, s) in samples().enumerate() {
        let now = if s - middle > margin {
            true
        } else if s - middle < -margin {
            false
        } else {
            high
        };
        if now != high {
            let edge = (i as u64 * CLOCK + sound.rate / 2) / sound.rate;
            tape.pulse(edge - ticks)?;
            (high, ticks) = (now, edge);
            edges += 1;
        }
    }
    require(edges >= MIN_EDGES, "no tape signal was found in the sound")?;
    let end = (frames as u64 * CLOCK + sound.rate / 2) / sound.rate;
    tape.pulse(end - ticks)?;
    tape.finish()
}

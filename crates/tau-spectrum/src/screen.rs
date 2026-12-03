//! The picture a game shows while loading, found inside its tape or snapshot, for use as a cover. A Spectrum screen is
//! 6144 bytes of pixels and 768 of colours. Games that load through their own protected routines give nothing here.

use crate::{artwork::Tile, convert, cover};

pub const SCREEN_BYTES: usize = 6912;
pub(crate) const WIDTH: usize = 256;
pub(crate) const HEIGHT: usize = 192;
const PAGE: usize = 16 * 1024;
/// All of a 48K machine's memory, which begins with the screen.
const MEMORY: usize = 3 * PAGE;
/// A screen with fewer pixels than this unlike the rest is as good as blank.
const LEAST_DRAWN: usize = WIDTH * HEIGHT / 50;

/// A cover tile from a file's loading screen. `extension` is lower case; `scr` is a bare screen.
pub fn tile(bytes: &[u8], extension: &str) -> Option<Tile> {
    let rgb = render(&find(bytes, extension)?)?;
    cover::tile_from_rgb(WIDTH as u32, HEIGHT as u32, &rgb).ok()
}

/// The screen held in a file, if there is one to be found.
pub fn find(bytes: &[u8], extension: &str) -> Option<Vec<u8>> {
    match extension {
        "scr" => (bytes.len() == SCREEN_BYTES).then(|| bytes.to_vec()),
        "tap" => from_blocks(&tap_blocks(bytes)),
        "tzx" => from_blocks(&convert::tzx_data(bytes).ok()?),
        // The screen is the first thing in a 48K snapshot's memory, and in the 128K kind's.
        "sna" => matches!(bytes.len(), 49_179 | 131_103 | 147_487)
            .then(|| bytes[27..27 + SCREEN_BYTES].to_vec()),
        "z80" => from_z80(bytes),
        _ => None,
    }
}

fn tap_blocks(mut bytes: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    while bytes.len() >= 2 {
        let length = usize::from(u16::from_le_bytes([bytes[0], bytes[1]]));
        let Some(block) = bytes.get(2..2 + length) else {
            break;
        };
        out.push(block);
        bytes = &bytes[2 + length..];
    }
    out
}

/// Each block is a flag byte, the payload and a check byte, as the machine's own loader saves them.
fn from_blocks(blocks: &[&[u8]]) -> Option<Vec<u8>> {
    // Set by a header naming code that loads where the screen is.
    let mut announced = false;
    for block in blocks {
        if block.len() == 19 && block[0] == 0 {
            let word = |at: usize| usize::from(u16::from_le_bytes([block[at], block[at + 1]]));
            announced = block[1] == 3 && word(14) == 16_384 && word(12) >= SCREEN_BYTES;
            continue;
        }
        let payload = block.len().checked_sub(2).map(|n| &block[1..1 + n])?;
        let sized = matches!(payload.len(), SCREEN_BYTES | MEMORY);
        let sound = sized && block.iter().fold(0, |x, b| x ^ b) == 0;
        if sound || (announced && payload.len() >= SCREEN_BYTES) {
            return Some(payload[..SCREEN_BYTES].to_vec());
        }
        announced = false;
    }
    None
}

/// Z80 files pack runs as `ED ED count value`.
fn unpack(data: &[u8], wanted: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(wanted);
    let mut at = 0;
    while out.len() < wanted {
        match data.get(at..)? {
            [0xed, 0xed, count, value, ..] => {
                out.extend(std::iter::repeat_n(*value, usize::from(*count)));
                at += 4;
            }
            [byte, ..] => {
                out.push(*byte);
                at += 1;
            }
            [] => return None,
        }
    }
    out.truncate(wanted);
    Some(out)
}

fn from_z80(bytes: &[u8]) -> Option<Vec<u8>> {
    let header = bytes.get(..30)?;
    if header[6] != 0 || header[7] != 0 {
        // The first version: all of memory follows, from the screen on.
        let packed = header[12] != 0xff && header[12] & 0x20 != 0;
        let data = &bytes[30..];
        return if packed {
            unpack(data, SCREEN_BYTES)
        } else {
            data.get(..SCREEN_BYTES).map(<[u8]>::to_vec)
        };
    }
    let extra = usize::from(u16::from_le_bytes([*bytes.get(30)?, *bytes.get(31)?]));
    let mut at = 32 + extra;
    loop {
        let head = bytes.get(at..at + 3)?;
        let length = u16::from_le_bytes([head[0], head[1]]);
        let size = if length == 0xffff {
            PAGE
        } else {
            usize::from(length)
        };
        let data = bytes.get(at + 3..at + 3 + size)?;
        // Page 8 is the memory at 0x4000, on both machines.
        if head[2] == 8 {
            return if length == 0xffff {
                Some(data[..SCREEN_BYTES].to_vec())
            } else {
                unpack(data, SCREEN_BYTES)
            };
        }
        at += 3 + size;
    }
}

/// The screen as 256x192 RGB, or nothing when it is as good as blank. Flashing is shown in its first state.
pub fn render(screen: &[u8]) -> Option<Vec<u8>> {
    if screen.len() != SCREEN_BYTES {
        return None;
    }
    let mut colours = Vec::with_capacity(WIDTH * HEIGHT);
    for y in 0..HEIGHT {
        // The lines of the screen are stored in three bands, interleaved.
        let line = (y & 0xc0) << 5 | (y & 7) << 8 | (y & 0x38) << 2;
        for column in 0..WIDTH / 8 {
            let attribute = screen[6144 + y / 8 * 32 + column];
            let level = if attribute & 0x40 != 0 { 0xff } else { 0xd7 };
            for bit in 0..8 {
                let ink = screen[line + column] & (0x80 >> bit) != 0;
                let n = if ink { attribute } else { attribute >> 3 } & 7;
                let channel = |mask: u8| if n & mask != 0 { level } else { 0 };
                colours.push([channel(2), channel(4), channel(1)]);
            }
        }
    }
    let mut counts = std::collections::BTreeMap::new();
    for colour in &colours {
        *counts.entry(*colour).or_insert(0usize) += 1;
    }
    let most = counts.values().copied().max().unwrap_or(0);
    (colours.len() - most >= LEAST_DRAWN).then(|| colours.concat())
}

//! `artwork.bin`, version 1.1: a 40-byte header, a 768-byte base palette and one 9008-byte tile per cover. A tile
//! holds its own 224 colours (indices 32 to 255) and up to 80x104 pixels.

use crate::{Error, MAX_BYTES, Result, put16, put32, require, u16_at, u32_at};

const MAGIC: &[u8; 8] = b"SDEKART1";
const HEADER: usize = 40;
pub const BASE_PALETTE: usize = 768;
pub const TILE_PALETTE: usize = 672;
pub const WIDTH: u16 = 80;
pub const HEIGHT: u16 = 104;
const PIXELS: usize = WIDTH as usize * HEIGHT as usize;
const TILE_HEADER: usize = 16;
pub const TILE_STRIDE: usize = TILE_HEADER + TILE_PALETTE + PIXELS;
/// Palette indices below this belong to the core's own screens.
pub const FIRST_COLOUR: u8 = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub width: u16,
    pub height: u16,
    /// 224 RGB colours, for indices 32 to 255.
    pub palette: Vec<u8>,
    /// `width * height` palette indices.
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artwork {
    pub palette: Vec<u8>,
    pub tiles: Vec<Tile>,
}

/// Where a tile starts in the file, as `index.bin` refers to it.
pub(crate) fn tile_offset(tile: u32) -> Result<u32> {
    u64::from(tile)
        .checked_mul(TILE_STRIDE as u64)
        .map(|v| v + (HEADER + BASE_PALETTE) as u64)
        .filter(|v| v + TILE_STRIDE as u64 <= MAX_BYTES as u64)
        .map(|v| v as u32)
        .ok_or_else(|| Error("cover out of range".into()))
}

/// The tile a catalog's offset and length stand for.
pub(crate) fn tile_at(offset: u32, length: u32) -> Result<Option<u32>> {
    if offset == 0 && length == 0 {
        return Ok(None);
    }
    let start = (HEADER + BASE_PALETTE) as u32;
    require(
        length as usize == TILE_STRIDE
            && offset >= start
            && (offset - start).is_multiple_of(TILE_STRIDE as u32),
        "unsupported cover reference",
    )?;
    Ok(Some((offset - start) / TILE_STRIDE as u32))
}

fn check_tile(tile: &Tile) -> Result<()> {
    require(
        (1..=WIDTH).contains(&tile.width) && (1..=HEIGHT).contains(&tile.height),
        "invalid cover size",
    )?;
    require(
        tile.palette.len() == TILE_PALETTE
            && tile.pixels.len() == usize::from(tile.width) * usize::from(tile.height),
        "invalid cover data",
    )?;
    require(
        tile.pixels.iter().all(|&p| p >= FIRST_COLOUR),
        "cover uses a reserved colour",
    )
}

pub fn encode(art: &Artwork) -> Result<Vec<u8>> {
    require(art.palette.len() == BASE_PALETTE, "invalid palette")?;
    let total = HEADER + BASE_PALETTE + art.tiles.len().saturating_mul(TILE_STRIDE);
    require(total <= MAX_BYTES, "too many covers")?;
    let mut payload = art.palette.clone();
    for tile in &art.tiles {
        check_tile(tile)?;
        let mut body = tile.palette.clone();
        body.extend_from_slice(&tile.pixels);
        body.resize(TILE_PALETTE + PIXELS, 0);
        payload.extend_from_slice(b"TILE");
        for v in [tile.width, tile.height, tile.width, 1] {
            put16(&mut payload, v);
        }
        put32(&mut payload, crc32fast::hash(&body));
        payload.extend(body);
    }
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(MAGIC);
    for v in [1, 1, WIDTH, HEIGHT, WIDTH, 256] {
        put16(&mut out, v);
    }
    for v in [
        2,
        art.tiles.len() as u32,
        total as u32,
        crc32fast::hash(&payload),
        0,
    ] {
        put32(&mut out, v);
    }
    let header_crc = crc32fast::hash(&out);
    out[36..40].copy_from_slice(&header_crc.to_le_bytes());
    out.extend(payload);
    Ok(out)
}

/// Reads version 1.1. The earlier version, with one shared palette, is refused: Omega does not rewrite it.
pub fn decode(data: &[u8]) -> Result<Artwork> {
    require(
        (HEADER + BASE_PALETTE..=MAX_BYTES).contains(&data.len()),
        "invalid artwork length",
    )?;
    let shape: Vec<u16> = (0..6).map(|i| u16_at(data, 8 + 2 * i)).collect();
    require(
        &data[..8] == MAGIC && shape == [1, 1, WIDTH, HEIGHT, WIDTH, 256] && u32_at(data, 20) == 2,
        "unsupported artwork version",
    )?;
    let count = u32_at(data, 24) as usize;
    require(
        u32_at(data, 28) as usize == data.len()
            && count as u64 * TILE_STRIDE as u64 == (data.len() - HEADER - BASE_PALETTE) as u64,
        "artwork length mismatch",
    )?;
    let mut header = data[..HEADER].to_vec();
    header[36..40].fill(0);
    require(
        crc32fast::hash(&header) == u32_at(data, 36)
            && crc32fast::hash(&data[HEADER..]) == u32_at(data, 32),
        "artwork checksum mismatch",
    )?;
    let mut tiles = Vec::with_capacity(count);
    for block in data[HEADER + BASE_PALETTE..].as_chunks::<TILE_STRIDE>().0 {
        let (width, height) = (u16_at(block, 4), u16_at(block, 6));
        require(
            &block[..4] == b"TILE" && u16_at(block, 8) == width && u16_at(block, 10) == 1,
            "invalid cover header",
        )?;
        let body = &block[TILE_HEADER..];
        require(
            crc32fast::hash(body) == u32_at(block, 12),
            "cover checksum mismatch",
        )?;
        let used = usize::from(width) * usize::from(height);
        require(used <= PIXELS, "invalid cover size")?;
        require(
            body[TILE_PALETTE + used..].iter().all(|&b| b == 0),
            "unexpected cover padding",
        )?;
        let tile = Tile {
            width,
            height,
            palette: body[..TILE_PALETTE].to_vec(),
            pixels: body[TILE_PALETTE..TILE_PALETTE + used].to_vec(),
        };
        check_tile(&tile)?;
        tiles.push(tile);
    }
    Ok(Artwork {
        palette: data[HEADER..HEADER + BASE_PALETTE].to_vec(),
        tiles,
    })
}

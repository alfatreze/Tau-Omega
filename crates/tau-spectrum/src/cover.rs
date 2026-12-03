//! Makes a cover tile from a picture: fitted inside 80x104 without cropping, reduced to its own 224 colours by median
//! cut and dithered. Takes plain RGB; reading picture files is the caller's job.

use std::collections::BTreeMap;

use crate::{
    Result,
    artwork::{FIRST_COLOUR, HEIGHT, TILE_PALETTE, Tile, WIDTH},
    require,
};

const COLOURS: usize = TILE_PALETTE / 3;
/// Larger pictures are refused rather than processed.
const MAX_SIDE: u32 = 8192;

type Rgb = [u8; 3];

/// `rgb` holds `width * height` pixels of three bytes.
pub fn tile_from_rgb(width: u32, height: u32, rgb: &[u8]) -> Result<Tile> {
    require(
        (1..=MAX_SIDE).contains(&width)
            && (1..=MAX_SIDE).contains(&height)
            && rgb.len() as u64 == u64::from(width) * u64::from(height) * 3,
        "invalid cover picture",
    )?;
    let scale = (f64::from(WIDTH) / f64::from(width)).min(f64::from(HEIGHT) / f64::from(height));
    let fit =
        |side: u32, limit: u16| ((f64::from(side) * scale + 0.5) as u32).clamp(1, limit.into());
    let (w, h) = (fit(width, WIDTH), fit(height, HEIGHT));
    let small = resize(rgb, width as usize, height as usize, w as usize, h as usize);
    let colours = palette_for(&small);
    let pixels = dither(&small, w as usize, &colours);
    let mut palette = vec![0; TILE_PALETTE];
    for (slot, colour) in palette.chunks_mut(3).zip(&colours) {
        slot.copy_from_slice(colour);
    }
    Ok(Tile {
        width: w as u16,
        height: h as u16,
        palette,
        pixels,
    })
}

/// For each target position, the source positions it covers and how much of each.
fn spans(from: usize, to: usize) -> Vec<Vec<(usize, f64)>> {
    let step = from as f64 / to as f64;
    (0..to)
        .map(|i| {
            let (start, end) = (i as f64 * step, (i + 1) as f64 * step);
            (start as usize..from.min(end.ceil() as usize))
                .map(|s| (s, end.min((s + 1) as f64) - start.max(s as f64)))
                .filter(|&(_, weight)| weight > 0.0)
                .collect()
        })
        .collect()
}

/// Area averaging: every source pixel counts by how much of the target pixel it covers.
fn resize(rgb: &[u8], width: usize, height: usize, w: usize, h: usize) -> Vec<Rgb> {
    let (across, down) = (spans(width, w), spans(height, h));
    let mut out = Vec::with_capacity(w * h);
    for rows in &down {
        for columns in &across {
            let mut sum = [0.0; 3];
            let mut total = 0.0;
            for &(y, wy) in rows {
                for &(x, wx) in columns {
                    let weight = wx * wy;
                    let at = (y * width + x) * 3;
                    for (s, &v) in sum.iter_mut().zip(&rgb[at..at + 3]) {
                        *s += f64::from(v) * weight;
                    }
                    total += weight;
                }
            }
            out.push(sum.map(|s| (s / total).round().clamp(0.0, 255.0) as u8));
        }
    }
    out
}

/// The channel along which a box of colours is widest, and how wide.
fn widest(colours: &[(Rgb, u32)]) -> (usize, u8) {
    (0..3)
        .map(|c| {
            let values = colours.iter().map(|(rgb, _)| rgb[c]);
            let (low, high) = values.fold((255, 0), |(l, h), v| (v.min(l), v.max(h)));
            (c, high.saturating_sub(low))
        })
        .max_by_key(|&(_, range)| range)
        .unwrap_or((0, 0))
}

fn palette_for(pixels: &[Rgb]) -> Vec<Rgb> {
    let mut counted: BTreeMap<Rgb, u32> = BTreeMap::new();
    for &p in pixels {
        *counted.entry(p).or_default() += 1;
    }
    if counted.len() <= COLOURS {
        return counted.into_keys().collect();
    }
    let mut boxes: Vec<Vec<(Rgb, u32)>> = vec![counted.into_iter().collect()];
    while boxes.len() < COLOURS {
        let Some((index, (channel, _))) = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .map(|(i, b)| (i, widest(b)))
            .max_by_key(|&(i, (_, range))| {
                u64::from(range) * boxes[i].iter().map(|&(_, n)| u64::from(n)).sum::<u64>()
            })
        else {
            break;
        };
        let mut lower = boxes.swap_remove(index);
        lower.sort_by_key(|&(rgb, _)| (rgb[channel], rgb));
        let total: u64 = lower.iter().map(|&(_, n)| u64::from(n)).sum();
        let mut seen = 0;
        let cut = lower
            .iter()
            .position(|&(_, n)| {
                seen += u64::from(n);
                seen * 2 >= total
            })
            .map_or(1, |i| (i + 1).min(lower.len() - 1));
        let upper = lower.split_off(cut);
        boxes.extend([lower, upper]);
    }
    boxes
        .iter()
        .map(|b| {
            let total: u64 = b.iter().map(|&(_, n)| u64::from(n)).sum();
            std::array::from_fn(|c| {
                let sum: u64 = b
                    .iter()
                    .map(|&(rgb, n)| u64::from(rgb[c]) * u64::from(n))
                    .sum();
                ((sum + total / 2) / total) as u8
            })
        })
        .collect()
}

fn nearest(colours: &[Rgb], want: [i32; 3]) -> usize {
    colours
        .iter()
        .enumerate()
        .min_by_key(|(_, c)| {
            (0..3)
                .map(|i| (i32::from(c[i]) - want[i]).pow(2))
                .sum::<i32>()
        })
        .map_or(0, |(i, _)| i)
}

/// Floyd-Steinberg: the error of each pixel is shared with those not yet drawn.
fn dither(pixels: &[Rgb], width: usize, colours: &[Rgb]) -> Vec<u8> {
    let mut error = vec![[0i32; 3]; pixels.len()];
    let mut out = Vec::with_capacity(pixels.len());
    for (i, pixel) in pixels.iter().enumerate() {
        let want: [i32; 3] =
            std::array::from_fn(|c| (i32::from(pixel[c]) + error[i][c] / 16).clamp(0, 255));
        let pick = nearest(colours, want);
        out.push(FIRST_COLOUR + pick as u8);
        let x = i % width;
        let below = i + width;
        for (at, share, fits) in [
            (i + 1, 7, x + 1 < width),
            (below.wrapping_sub(1), 3, x > 0),
            (below, 5, true),
            (below + 1, 1, x + 1 < width),
        ] {
            if fits && at < error.len() {
                for c in 0..3 {
                    error[at][c] += (want[c] - i32::from(colours[pick][c])) * share;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artwork::{Artwork, BASE_PALETTE, decode, encode};

    fn picture(w: u32, h: u32, colour: impl Fn(u32, u32) -> Rgb) -> Vec<u8> {
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .flat_map(|(x, y)| colour(x, y))
            .collect()
    }

    #[test]
    fn keeps_the_shape_and_exact_colours_of_simple_pictures() {
        let wide = picture(
            320,
            200,
            |x, _| if x < 160 { [255, 0, 0] } else { [0, 0, 255] },
        );
        let tile = tile_from_rgb(320, 200, &wide).unwrap();
        assert_eq!((tile.width, tile.height), (80, 50));
        let colour = |i: usize| {
            let at = usize::from(tile.pixels[i] - FIRST_COLOUR) * 3;
            tile.palette[at..at + 3].to_vec()
        };
        assert_eq!(colour(0), [255, 0, 0]);
        assert_eq!(colour(79), [0, 0, 255]);
        let tall = tile_from_rgb(2, 400, &picture(2, 400, |_, _| [9, 9, 9])).unwrap();
        assert_eq!((tall.width, tall.height), (1, 104));
    }

    #[test]
    fn reduces_a_rich_picture_to_a_tile_the_device_accepts() {
        let rich = picture(160, 208, |x, y| {
            [(x * 3 % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8]
        });
        let tile = tile_from_rgb(160, 208, &rich).unwrap();
        assert!(tile.pixels.iter().all(|&p| p >= FIRST_COLOUR));
        let mean = |data: &mut dyn Iterator<Item = u8>| {
            let all: Vec<u8> = data.collect();
            all.iter().map(|&v| u64::from(v)).sum::<u64>() / all.len() as u64
        };
        let shown = mean(
            &mut tile
                .pixels
                .iter()
                .map(|&p| tile.palette[usize::from(p - FIRST_COLOUR) * 3 + 1]),
        );
        let wanted = mean(&mut rich.iter().skip(1).step_by(3).copied());
        assert!(
            shown.abs_diff(wanted) <= 4,
            "green drifted: {shown} for {wanted}"
        );
        let art = Artwork {
            palette: vec![0; BASE_PALETTE],
            tiles: vec![tile],
        };
        assert_eq!(decode(&encode(&art).unwrap()).unwrap(), art);
        assert_eq!(tile_from_rgb(160, 208, &rich).unwrap(), art.tiles[0]);
        assert!(tile_from_rgb(160, 208, &rich[3..]).is_err());
    }
}

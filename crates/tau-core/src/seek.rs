//! MP3 seek table (`TSEK`) for the Tau library index
//! (`tau-alpha/docs/specs/features/library/MEDIA_LIBRARY_0.4_SPEC.md` section 18,
//! reference `tau-alpha/tools/tau_seek.py`).
//!
//! A variable-bitrate MP3 cannot be seeked exactly from its Xing TOC or file length.
//! The host walks every MPEG Layer III frame once and writes a coarse table of real
//! frames (`byte_off`, `frame_idx`, with any Info/Xing frame at index 0), spaced by
//! [`SEEK_STEP_S`] seconds (widened up to [`SEEK_MAX_STEP_S`] s so the whole section
//! stays within [`SEEK_BUDGET`] bytes).

use crate::{Warning, WarningCode};
use std::collections::BTreeMap;

/// Seconds between seek-table entries at the finest step.
pub const SEEK_STEP_S: u64 = 4;
/// Maximum byte size of the entire `TSEK` section; the step doubles for every file until it fits.
pub const SEEK_BUDGET: usize = 1 << 20;
/// Maximum step width in seconds before giving up and writing no table.
pub const SEEK_MAX_STEP_S: u64 = 64;
/// Hard cap on total seek-table entries across the index.
pub const MAX_ENTRIES: usize = 262_144;
/// Section magic (`"TSEK"` in little-endian).
pub const MAGIC: u32 = 0x4B45_5354;

const BR_MPEG1: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const BR_LSF: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

/// Whether the first MPEG frame carries a LAME `Info` tag, a VBR `Xing` tag, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mp3Tag {
    None,
    Info,
    Xing,
}

/// Result of walking every confirmed MPEG Layer III frame in an MP3 buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    pub offs: Vec<u32>,
    pub kbps: Vec<u32>,
    pub spf: u64,
    pub rate: u32,
    pub tag: Mp3Tag,
}

/// `(frame_bytes, kbit/s, sample_rate)` of the MPEG Layer III frame header at `i`.
pub(crate) fn header(b: &[u8], i: usize) -> Option<(usize, u32, u32)> {
    let h = b.get(i..i + 4)?;
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 {
        return None;
    }
    let (version, layer) = ((h[1] >> 3) & 3, (h[1] >> 1) & 3);
    if version == 1 || layer != 1 {
        return None;
    }
    let (bitrate, rate_index, pad) = ((h[2] >> 4) & 15, (h[2] >> 2) & 3, (h[2] >> 1) & 1);
    if bitrate == 0 || bitrate == 15 || rate_index == 3 {
        return None;
    }
    let mpeg1 = version == 3;
    let kbps = if mpeg1 { BR_MPEG1 } else { BR_LSF }[bitrate as usize];
    let rate = match version {
        3 => [44_100, 48_000, 32_000],
        2 => [22_050, 24_000, 16_000],
        _ => [11_025, 12_000, 8_000],
    }[rate_index as usize];
    let len = (if mpeg1 { 144 } else { 72 }) * kbps as usize * 1000 / rate as usize + pad as usize;
    Some((len, kbps, rate))
}

fn frame_tag(b: &[u8], i: usize, mono: bool, version: u8) -> Mp3Tag {
    let side = if version == 3 {
        if mono { 17 } else { 32 }
    } else if mono {
        9
    } else {
        17
    };
    let at = i + 4 + side;
    match b.get(at..at + 4) {
        Some(b"Xing") => Mp3Tag::Xing,
        Some(b"Info") => Mp3Tag::Info,
        _ => Mp3Tag::None,
    }
}

/// Walks every confirmed MPEG Layer III frame in `data`, skipping ID3v2 (+ footer) and trailing ID3v1.
/// Mirrors `tau_seek.walk` / `mp3_landing.frames`.
pub fn walk(data: &[u8]) -> Walk {
    let mut i = 0usize;
    if data.len() >= 10 && &data[..3] == b"ID3" {
        i = 10
            + ((usize::from(data[6]) << 21)
                | (usize::from(data[7]) << 14)
                | (usize::from(data[8]) << 7)
                | usize::from(data[9]))
            + if data[5] & 0x10 != 0 { 10 } else { 0 };
    }
    let end = if data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG" {
        data.len() - 128
    } else {
        data.len()
    };
    let mut offs = Vec::new();
    let mut kbps = Vec::new();
    let mut spf = 0u64;
    let mut rate = 0u32;
    let mut tag = Mp3Tag::None;

    while i + 4 <= end {
        let h = header(data, i);
        let next = h.and_then(|h| {
            (i + h.0 + 4 <= data.len())
                .then(|| header(data, i + h.0))
                .flatten()
        });
        match h {
            Some(h) if next.is_some_and(|n| n.2 == h.2) || i + h.0 >= end => {
                let Ok(off32) = u32::try_from(i) else {
                    break;
                };
                if offs.is_empty() {
                    let ver = (data[i + 1] >> 3) & 3;
                    let mono = (data[i + 3] >> 6) == 3;
                    rate = h.2;
                    spf = if ver == 3 { 1152 } else { 576 };
                    tag = frame_tag(data, i, mono, ver);
                }
                offs.push(off32);
                kbps.push(h.1);
                i += h.0;
            }
            _ => i += 1,
        }
    }

    Walk {
        offs,
        kbps,
        spf,
        rate,
        tag,
    }
}

/// Returns `(table, exact_secs)`:
/// - `table`: `[(byte_off, frame_idx)]` at `step_s`, or empty when none is needed (CBR `Info` tag,
///   untagged CBR, no frames found, or too short for a second entry). A `Xing` tag always gets a
///   table because the firmware seeks it through its TOC.
/// - `exact_secs`: true length in whole seconds for an untagged variable-bitrate MP3 (whose
///   first-frame CBR estimate is wildly wrong), else `0`.
pub fn analyse(data: &[u8], step_s: u64) -> (Vec<(u32, u32)>, u32) {
    let w = walk(data);
    if w.offs.is_empty() || w.rate == 0 {
        return (Vec::new(), 0);
    }
    let variable = w.kbps.iter().min() != w.kbps.iter().max();
    let exact_secs = if w.tag == Mp3Tag::None && variable {
        ((w.offs.len() as u128 * u128::from(w.spf)) / u128::from(w.rate)).min(u128::from(u32::MAX))
            as u32
    } else {
        0
    };
    if w.tag == Mp3Tag::Info || (w.tag == Mp3Tag::None && !variable) {
        return (Vec::new(), exact_secs);
    }
    let step_samples = u128::from(step_s) * u128::from(w.rate);
    if step_samples == 0 {
        return (Vec::new(), exact_secs);
    }
    let mut out = Vec::new();
    let mut n = 0u128;
    for (k, &o) in w.offs.iter().enumerate() {
        let pos = k as u128 * u128::from(w.spf);
        if pos >= n * step_samples {
            let Ok(k32) = u32::try_from(k) else {
                break;
            };
            out.push((o, k32));
            n = pos / step_samples + 1;
        }
    }
    if out.len() > 1 {
        (out, exact_secs)
    } else {
        (Vec::new(), exact_secs)
    }
}

/// Convenience wrapper for `analyse(data, SEEK_STEP_S).0`.
pub fn table_for(data: &[u8]) -> Vec<(u32, u32)> {
    analyse(data, SEEK_STEP_S).0
}

/// Every `mult`-th entry (same grid as walking at `mult * step_s`).
pub fn thin(entries: &[(u32, u32)], mult: usize) -> Vec<(u32, u32)> {
    if mult <= 1 {
        return entries.to_vec();
    }
    entries.iter().step_by(mult).copied().collect()
}

/// Smallest power-of-two multiplier `m` (`step = SEEK_STEP_S * m <= SEEK_MAX_STEP_S`) such that
/// `16 + 8 * (n_files + sum(ceil(c / m))) <= budget`, or `0` when even the widest step does not fit.
pub fn budget_mult(counts: &[usize], n_files: usize, budget: usize) -> usize {
    let mut m = 1usize;
    while SEEK_STEP_S.saturating_mul(m as u64) <= SEEK_MAX_STEP_S {
        let tot = counts
            .iter()
            .try_fold(0usize, |acc, &c| acc.checked_add(c.div_ceil(m)));
        let total_bytes = tot
            .and_then(|t| n_files.checked_add(t))
            .and_then(|n| n.checked_mul(8))
            .and_then(|b| b.checked_add(16));
        if total_bytes.is_some_and(|b| b <= budget) {
            return m;
        }
        m *= 2;
    }
    0
}

/// Encodes `entries` as compact lowercase hex (`byte_off` u32 LE + `frame_idx` u32 LE per entry).
pub fn encode_hex(entries: &[(u32, u32)]) -> String {
    if entries.is_empty() {
        return String::new();
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(entries.len() * 16);
    for &(byte_off, frame_idx) in entries {
        for word in [byte_off, frame_idx] {
            for b in word.to_le_bytes() {
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0F) as usize] as char);
            }
        }
    }
    out
}

/// One track's finest-step seek table: `(track_id, rel_path, [(byte_off, frame_idx)])`.
pub type SeekFile = (u16, String, Vec<(u32, u32)>);

/// Decodes a string produced by [`encode_hex`]; returns empty on malformed input.
pub fn decode_hex(hex: &str) -> Vec<(u32, u32)> {
    let bytes = hex.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(16) {
        return Vec::new();
    }
    let nibble = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    let mut out = Vec::with_capacity(bytes.len() / 16);
    for chunk in bytes.as_chunks::<16>().0 {
        let mut raw = [0u8; 8];
        for (i, pair) in chunk.as_chunks::<2>().0.iter().enumerate() {
            let (Some(hi), Some(lo)) = (nibble(pair[0]), nibble(pair[1])) else {
                return Vec::new();
            };
            raw[i] = (hi << 4) | lo;
        }
        let byte_off = u32::from_le_bytes(raw[0..4].try_into().unwrap());
        let frame_idx = u32::from_le_bytes(raw[4..8].try_into().unwrap());
        out.push((byte_off, frame_idx));
    }
    out
}

/// Packs a raw `TSEK` section (unaligned) from sorted directory records and entries.
pub fn pack_section(dirs: &[(u16, u16, u32)], entries: &[(u32, u32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + (dirs.len() + entries.len()) * 8);
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    out.extend_from_slice(&(dirs.len() as u32).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for &(track, count, first) in dirs {
        out.extend_from_slice(&track.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&first.to_le_bytes());
    }
    for &(byte_off, frame_idx) in entries {
        out.extend_from_slice(&byte_off.to_le_bytes());
        out.extend_from_slice(&frame_idx.to_le_bytes());
    }
    out
}

/// Builds the `TSEK` section for `files = [(track_id, rel_path, finest_step_entries)]`, sorted by
/// `track_id`. Virtual cue tracks sharing the same `rel_path` share one copy of their entries.
/// Returns an empty `Vec` (with a warning) when even [`SEEK_MAX_STEP_S`] cannot fit [`SEEK_BUDGET`].
pub fn build_section(files: &[SeekFile], warnings: &mut Vec<Warning>) -> Vec<u8> {
    let counts: Vec<usize> = files.iter().map(|(_, _, t)| t.len()).collect();
    let m = budget_mult(&counts, files.len(), SEEK_BUDGET);
    if m == 0 {
        warnings.push(Warning::new(
            WarningCode::SeekTable,
            format!(
                "seek table: {} variable-bitrate files do not fit {SEEK_BUDGET} bytes even at {SEEK_MAX_STEP_S} s; none written",
                files.len()
            ),
        ));
        return Vec::new();
    }
    if m > 1 {
        warnings.push(Warning::new(
            WarningCode::SeekTable,
            format!(
                "seek table: step widened to {} s to fit {SEEK_BUDGET} bytes ({} variable-bitrate files)",
                SEEK_STEP_S * m as u64,
                files.len()
            ),
        ));
    }
    let mut dirs = Vec::with_capacity(files.len());
    let mut ents = Vec::new();
    let mut shared: BTreeMap<&str, (u32, u16)> = BTreeMap::new();
    for (tid, rel, tab) in files {
        let (first, count) = *shared.entry(rel.as_str()).or_insert_with(|| {
            let thinned = thin(tab, m);
            let first = ents.len() as u32;
            let count = thinned.len().min(u16::MAX as usize) as u16;
            ents.extend_from_slice(&thinned[..count as usize]);
            (first, count)
        });
        dirs.push((*tid, count, first));
    }
    pack_section(&dirs, &ents)
}

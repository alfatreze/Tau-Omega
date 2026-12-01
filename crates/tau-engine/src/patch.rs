//! Non-destructive binary ROM patching (`IPS`, `BPS`, `UPS`, with `xdelta` format detection, `D-027`).
//!
//! Original clean ROM bytes are never mutated in place; patches yield verified derived artifacts.

use crc32fast::hash as crc32;
use sha2::{Digest, Sha256};
use std::fmt;

const MAX_PATCH_OUTPUT_BYTES: usize = 128 * 1024 * 1024;

/// Supported patch container formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum PatchFormat {
    Ips,
    Bps,
    Ups,
    Xdelta,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchError(pub String);

impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PatchError {}

/// Read-only inspection summary returned before creating a derived patched ROM.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PatchPreview {
    pub format: PatchFormat,
    pub supported: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub base_bytes: u64,
    pub base_crc32: String,
    pub base_sha256: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub patch_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub expected_output_bytes: Option<u64>,
    pub suggested_output_name: String,
    pub warning: Option<String>,
}

/// Persisted provenance linking a non-destructive patched output back to its clean base ROM.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct DerivationRecipe {
    pub id: String,
    pub base_rel: String,
    pub base_sha256: String,
    pub patch_name: String,
    pub patch_format: PatchFormat,
    pub output_rel: String,
    pub output_sha256: String,
    pub output_crc32: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub output_bytes: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at_unix: i64,
}

/// Detects patch container format strictly by header magic bytes.
pub fn detect_patch_format(bytes: &[u8]) -> PatchFormat {
    if bytes.starts_with(b"PATCH") {
        PatchFormat::Ips
    } else if bytes.starts_with(b"BPS1") {
        PatchFormat::Bps
    } else if bytes.starts_with(b"UPS1") {
        PatchFormat::Ups
    } else if bytes.len() >= 3 && bytes[0..3] == [0xD6, 0xC3, 0xC4] {
        PatchFormat::Xdelta
    } else {
        PatchFormat::Unknown
    }
}

fn hex_crc32(bytes: &[u8]) -> String {
    format!("{:08x}", crc32(bytes))
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn suggest_output_filename(base_filename: &str, patch_filename: &str) -> String {
    let base_ext = base_filename
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or("bin");
    let patch_stem = patch_filename
        .rsplit('/')
        .next()
        .unwrap_or(patch_filename)
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or("patched");
    let clean_patch = patch_stem.trim();
    if clean_patch.is_empty() {
        format!("patched.{base_ext}")
    } else {
        format!("{clean_patch}.{base_ext}")
    }
}

/// Inspects base ROM bytes and patch bytes without writing anything to disk.
pub fn preview_patch(
    base_bytes: &[u8],
    base_filename: &str,
    patch_bytes: &[u8],
    patch_filename: &str,
) -> PatchPreview {
    let format = detect_patch_format(patch_bytes);
    let mut warning = None;
    let mut expected_output_bytes = None;

    match format {
        PatchFormat::Ips => match apply_ips(base_bytes, patch_bytes) {
            Ok(v) => expected_output_bytes = Some(v.len() as u64),
            Err(e) => warning = Some(e.0),
        },
        PatchFormat::Bps => {
            if let Ok((_, target_len, _)) = parse_bps_header(patch_bytes) {
                expected_output_bytes = Some(target_len as u64);
            }
            if let Err(e) = validate_bps_header_and_source(base_bytes, patch_bytes) {
                warning = Some(e.0);
            }
        }
        PatchFormat::Ups => {
            if let Ok((out_len, _)) = parse_ups_sizes(patch_bytes) {
                expected_output_bytes = Some(out_len as u64);
            }
            if let Err(e) = validate_ups_crcs(base_bytes, patch_bytes) {
                warning = Some(e.0);
            }
        }
        PatchFormat::Xdelta => {
            warning = Some("xdelta3 patches require an external VCDIFF tool and are not supported built-in yet.".into());
        }
        PatchFormat::Unknown => {
            warning = Some("Unrecognized patch file format (expected IPS, BPS1, or UPS1).".into());
        }
    }

    let supported = matches!(
        format,
        PatchFormat::Ips | PatchFormat::Bps | PatchFormat::Ups
    ) && warning.is_none();

    PatchPreview {
        format,
        supported,
        base_bytes: base_bytes.len() as u64,
        base_crc32: hex_crc32(base_bytes),
        base_sha256: hex_sha256(base_bytes),
        patch_bytes: patch_bytes.len() as u64,
        expected_output_bytes,
        suggested_output_name: suggest_output_filename(base_filename, patch_filename),
        warning,
    }
}

/// Applies IPS, BPS, or UPS patches to `base_bytes`, returning verified new output bytes.
pub fn apply_patch_bytes(base_bytes: &[u8], patch_bytes: &[u8]) -> Result<Vec<u8>, PatchError> {
    match detect_patch_format(patch_bytes) {
        PatchFormat::Ips => apply_ips(base_bytes, patch_bytes),
        PatchFormat::Bps => apply_bps(base_bytes, patch_bytes),
        PatchFormat::Ups => apply_ups(base_bytes, patch_bytes),
        PatchFormat::Xdelta => Err(PatchError(
            "xdelta patches are not yet supported by the built-in patcher".into(),
        )),
        PatchFormat::Unknown => Err(PatchError("unrecognized patch format".into())),
    }
}

/// Applies a standard IPS patch (including RLE records and optional 3-byte post-EOF truncation).
pub fn apply_ips(base: &[u8], patch: &[u8]) -> Result<Vec<u8>, PatchError> {
    if !patch.starts_with(b"PATCH") {
        return Err(PatchError(
            "not a valid IPS patch (missing PATCH header)".into(),
        ));
    }
    let mut out = base.to_vec();
    let mut pos = 5usize;
    while pos + 3 <= patch.len() {
        if &patch[pos..pos + 3] == b"EOF" {
            pos += 3;
            if pos + 3 == patch.len() {
                let trunc_len = ((patch[pos] as usize) << 16)
                    | ((patch[pos + 1] as usize) << 8)
                    | (patch[pos + 2] as usize);
                if trunc_len > MAX_PATCH_OUTPUT_BYTES {
                    return Err(PatchError(
                        "IPS truncated length exceeds maximum allowed ROM size".into(),
                    ));
                }
                if trunc_len < out.len() {
                    out.truncate(trunc_len);
                } else {
                    out.resize(trunc_len, 0);
                }
            }
            return Ok(out);
        }
        if pos + 5 > patch.len() {
            return Err(PatchError("truncated IPS record header".into()));
        }
        let offset = ((patch[pos] as usize) << 16)
            | ((patch[pos + 1] as usize) << 8)
            | (patch[pos + 2] as usize);
        let size = ((patch[pos + 3] as usize) << 8) | (patch[pos + 4] as usize);
        pos += 5;

        if size == 0 {
            if pos + 3 > patch.len() {
                return Err(PatchError("truncated IPS RLE record".into()));
            }
            let rle_len = ((patch[pos] as usize) << 8) | (patch[pos + 1] as usize);
            let value = patch[pos + 2];
            pos += 3;
            let end = offset
                .checked_add(rle_len)
                .ok_or_else(|| PatchError("IPS RLE offset overflow".into()))?;
            if end > MAX_PATCH_OUTPUT_BYTES {
                return Err(PatchError("IPS output exceeds max ROM size".into()));
            }
            if end > out.len() {
                out.resize(end, 0);
            }
            out[offset..end].fill(value);
        } else {
            if pos + size > patch.len() {
                return Err(PatchError("truncated IPS payload".into()));
            }
            let end = offset
                .checked_add(size)
                .ok_or_else(|| PatchError("IPS offset overflow".into()))?;
            if end > MAX_PATCH_OUTPUT_BYTES {
                return Err(PatchError("IPS output exceeds max ROM size".into()));
            }
            if end > out.len() {
                out.resize(end, 0);
            }
            out[offset..end].copy_from_slice(&patch[pos..pos + size]);
            pos += size;
        }
    }
    Err(PatchError("IPS patch ended without EOF marker".into()))
}

fn read_vlq(bytes: &[u8], cursor: &mut usize) -> Result<usize, PatchError> {
    let mut data: u64 = 0;
    let mut shift: u64 = 1;
    loop {
        let b = *bytes
            .get(*cursor)
            .ok_or_else(|| PatchError("unexpected end of VLQ integer".into()))?;
        *cursor += 1;
        data = data
            .checked_add(u64::from(b & 0x7F).saturating_mul(shift))
            .ok_or_else(|| PatchError("VLQ integer overflow".into()))?;
        if (b & 0x80) != 0 {
            break;
        }
        shift = shift
            .checked_shl(7)
            .ok_or_else(|| PatchError("VLQ shift overflow".into()))?;
        data = data
            .checked_add(shift)
            .ok_or_else(|| PatchError("VLQ offset overflow".into()))?;
    }
    usize::try_from(data).map_err(|_| PatchError("VLQ exceeds addressable size".into()))
}

fn read_u32_le(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn parse_bps_header(patch: &[u8]) -> Result<(usize, usize, usize), PatchError> {
    if patch.len() < 16 || !patch.starts_with(b"BPS1") {
        return Err(PatchError("not a valid BPS1 patch".into()));
    }
    let mut cursor = 4usize;
    let source_size = read_vlq(patch, &mut cursor)?;
    let target_size = read_vlq(patch, &mut cursor)?;
    let meta_size = read_vlq(patch, &mut cursor)?;
    cursor = cursor
        .checked_add(meta_size)
        .ok_or_else(|| PatchError("BPS metadata size overflow".into()))?;
    if cursor + 12 > patch.len() {
        return Err(PatchError("truncated BPS patch body".into()));
    }
    if target_size > MAX_PATCH_OUTPUT_BYTES {
        return Err(PatchError("BPS target ROM exceeds max size".into()));
    }
    Ok((source_size, target_size, cursor))
}

fn validate_bps_header_and_source(base: &[u8], patch: &[u8]) -> Result<(), PatchError> {
    let (source_size, _, _) = parse_bps_header(patch)?;
    let footer = &patch[patch.len() - 12..];
    let expected_src_crc = read_u32_le(&footer[0..4]);
    let expected_patch_crc = read_u32_le(&footer[8..12]);
    let actual_patch_crc = crc32(&patch[..patch.len() - 4]);
    if actual_patch_crc != expected_patch_crc {
        return Err(PatchError(
            "BPS patch file checksum mismatch (file is corrupted)".into(),
        ));
    }
    if base.len() != source_size || crc32(base) != expected_src_crc {
        return Err(PatchError(
            "selected base ROM does not match the ROM expected by this BPS patch".into(),
        ));
    }
    Ok(())
}

/// Applies a BPS1 binary patch with strict patch, source, and target CRC32 verification.
pub fn apply_bps(base: &[u8], patch: &[u8]) -> Result<Vec<u8>, PatchError> {
    let (_, target_size, mut cursor) = parse_bps_header(patch)?;
    validate_bps_header_and_source(base, patch)?;

    let body_end = patch.len() - 12;
    let footer = &patch[body_end..];
    let expected_target_crc = read_u32_le(&footer[4..8]);

    let mut target = Vec::with_capacity(target_size);
    let mut source_rel: isize = 0;
    let mut target_rel: isize = 0;

    while cursor < body_end {
        let cmd = read_vlq(patch, &mut cursor)?;
        let action = cmd & 3;
        let length = (cmd >> 2) + 1;
        match action {
            0 => {
                // SourceRead
                let start = target.len();
                let end = start + length;
                let slice = base
                    .get(start..end)
                    .ok_or_else(|| PatchError("BPS SourceRead out of bounds".into()))?;
                target.extend_from_slice(slice);
            }
            1 => {
                // TargetRead
                let end = cursor + length;
                let slice = patch
                    .get(cursor..end)
                    .ok_or_else(|| PatchError("BPS TargetRead out of bounds".into()))?;
                target.extend_from_slice(slice);
                cursor = end;
            }
            2 => {
                // SourceCopy
                let raw_off = read_vlq(patch, &mut cursor)?;
                let delta = (raw_off >> 1) as isize;
                source_rel += if (raw_off & 1) != 0 { -delta } else { delta };
                if source_rel < 0 {
                    return Err(PatchError("BPS SourceCopy negative offset".into()));
                }
                let start = source_rel as usize;
                let end = start + length;
                let slice = base
                    .get(start..end)
                    .ok_or_else(|| PatchError("BPS SourceCopy out of bounds".into()))?;
                target.extend_from_slice(slice);
                source_rel += length as isize;
            }
            3 => {
                // TargetCopy (must copy byte-by-byte to support overlapping runs)
                let raw_off = read_vlq(patch, &mut cursor)?;
                let delta = (raw_off >> 1) as isize;
                target_rel += if (raw_off & 1) != 0 { -delta } else { delta };
                for _ in 0..length {
                    if target_rel < 0 || (target_rel as usize) >= target.len() {
                        return Err(PatchError("BPS TargetCopy out of bounds".into()));
                    }
                    let b = target[target_rel as usize];
                    target.push(b);
                    target_rel += 1;
                }
            }
            _ => unreachable!(),
        }
    }

    if target.len() != target_size {
        return Err(PatchError("BPS patched output size mismatch".into()));
    }
    if crc32(&target) != expected_target_crc {
        return Err(PatchError("BPS patched output checksum mismatch".into()));
    }
    Ok(target)
}

fn parse_ups_sizes(patch: &[u8]) -> Result<(usize, usize), PatchError> {
    if patch.len() < 18 || !patch.starts_with(b"UPS1") {
        return Err(PatchError("not a valid UPS1 patch".into()));
    }
    let mut cursor = 4usize;
    let _in_size = read_vlq(patch, &mut cursor)?;
    let out_size = read_vlq(patch, &mut cursor)?;
    if out_size > MAX_PATCH_OUTPUT_BYTES {
        return Err(PatchError("UPS target ROM exceeds max size".into()));
    }
    Ok((out_size, cursor))
}

fn validate_ups_crcs(base: &[u8], patch: &[u8]) -> Result<(), PatchError> {
    if patch.len() < 18 || !patch.starts_with(b"UPS1") {
        return Err(PatchError("not a valid UPS1 patch".into()));
    }
    let footer = &patch[patch.len() - 12..];
    let expected_src_crc = read_u32_le(&footer[0..4]);
    let expected_patch_crc = read_u32_le(&footer[8..12]);
    if crc32(&patch[..patch.len() - 4]) != expected_patch_crc {
        return Err(PatchError("UPS patch checksum mismatch".into()));
    }
    if crc32(base) != expected_src_crc {
        return Err(PatchError(
            "selected base ROM does not match the ROM expected by this UPS patch".into(),
        ));
    }
    Ok(())
}

/// Applies a UPS1 binary patch with strict patch, source, and target CRC32 verification.
pub fn apply_ups(base: &[u8], patch: &[u8]) -> Result<Vec<u8>, PatchError> {
    let (out_size, mut cursor) = parse_ups_sizes(patch)?;
    validate_ups_crcs(base, patch)?;
    let body_end = patch.len() - 12;
    let expected_target_crc = read_u32_le(&patch[body_end + 4..body_end + 8]);

    let mut out = base.to_vec();
    out.resize(out_size, 0);

    let mut offset = 0usize;
    while cursor < body_end {
        let skip = read_vlq(patch, &mut cursor)?;
        offset = offset
            .checked_add(skip)
            .ok_or_else(|| PatchError("UPS offset overflow".into()))?;
        loop {
            let xor_byte = *patch
                .get(cursor)
                .ok_or_else(|| PatchError("unexpected end of UPS XOR block".into()))?;
            cursor += 1;
            if xor_byte == 0 {
                offset += 1;
                break;
            }
            let slot = out
                .get_mut(offset)
                .ok_or_else(|| PatchError("UPS XOR write out of bounds".into()))?;
            *slot ^= xor_byte;
            offset += 1;
        }
    }

    if crc32(&out) != expected_target_crc {
        return Err(PatchError("UPS patched output checksum mismatch".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_vlq(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let x = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(0x80 | x);
                break;
            }
            out.push(x);
            v -= 1;
        }
    }

    #[test]
    fn ips_patch_normal_rle_and_truncate() {
        let base = b"ABCDEFGHIJ".to_vec();
        let mut patch = Vec::from(*b"PATCH");
        // Write "XY" at offset 1
        patch.extend_from_slice(&[0, 0, 1, 0, 2, b'X', b'Y']);
        // RLE write 'Z' x 3 at offset 4
        patch.extend_from_slice(&[0, 0, 4, 0, 0, 0, 3, b'Z']);
        patch.extend_from_slice(b"EOF");
        patch.extend_from_slice(&[0, 0, 8]); // truncate to 8 bytes

        let prev = preview_patch(&base, "Game.gb", &patch, "Translation v1.0.ips");
        assert_eq!(prev.format, PatchFormat::Ips);
        assert!(prev.supported);
        assert_eq!(prev.expected_output_bytes, Some(8));
        assert_eq!(prev.suggested_output_name, "Translation v1.0.gb");

        let out = apply_patch_bytes(&base, &patch).unwrap();
        assert_eq!(&out, b"AXYDZZZH");
    }

    #[test]
    fn bps_and_ups_round_trip_with_crc_checks() {
        let base = b"HELLO_ROM_BASE".to_vec();
        let expected = b"HELLO_ROM_PATCHED".to_vec();

        // Build synthetic BPS1 using TargetRead for full string
        let mut bps = Vec::from(*b"BPS1");
        encode_vlq(base.len() as u64, &mut bps);
        encode_vlq(expected.len() as u64, &mut bps);
        encode_vlq(0, &mut bps);
        let cmd = ((expected.len() as u64 - 1) << 2) | 1; // TargetRead
        encode_vlq(cmd, &mut bps);
        bps.extend_from_slice(&expected);
        bps.extend_from_slice(&crc32(&base).to_le_bytes());
        bps.extend_from_slice(&crc32(&expected).to_le_bytes());
        let bps_crc = crc32(&bps);
        bps.extend_from_slice(&bps_crc.to_le_bytes());

        assert_eq!(apply_bps(&base, &bps).unwrap(), expected);
        assert!(apply_bps(b"WRONG_BASE", &bps).is_err());

        // Build synthetic UPS1 flipping index 1 ('E' ^ 0x20 = 'e')
        let ups_target = b"HeLLO_ROM_BASE".to_vec();
        let mut ups = Vec::from(*b"UPS1");
        encode_vlq(base.len() as u64, &mut ups);
        encode_vlq(ups_target.len() as u64, &mut ups);
        encode_vlq(1, &mut ups); // skip 1 byte
        ups.push(0x20);
        ups.push(0x00);
        ups.extend_from_slice(&crc32(&base).to_le_bytes());
        ups.extend_from_slice(&crc32(&ups_target).to_le_bytes());
        let ups_crc = crc32(&ups);
        ups.extend_from_slice(&ups_crc.to_le_bytes());

        assert_eq!(apply_ups(&base, &ups).unwrap(), ups_target);
        assert!(apply_ups(b"WRONG_BASE", &ups).is_err());
    }
}

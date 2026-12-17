//! Cue-sheet and ID3-chapter parsing and planning for the Tau library index v2
//! (`tau-alpha/docs/specs/features/library/MEDIA_LIBRARY_0.4_SPEC.md` section 17,
//! reference `tau-alpha/tools/tau_cue.py` and `tau-alpha/tools/tau_library.py`).
//!
//! Source precedence per audio file:
//! 1. External `.cue` files in the folder (sorted by file name; first owner wins)
//! 2. FLAC `CUESHEET=` Vorbis comment
//! 3. FLAC `CUESHEET` metadata block (type 5)
//! 4. MP3 ID3v2 `CHAP` / `CTOC` chapters (only when not claimed by a cue sheet)

use crate::{
    Entry, MAX_CHAPTERS, TauError, Warning, WarningCode, card_name::latin1_text, details, tags,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use unicode_normalization::UnicodeNormalization;

/// Single toggle gating cue sheets targeting MP3 files (seek-landing calibration pending in firmware).
/// ID3 chapters on MP3 files are never held back by this switch.
pub const CUE_MP3: bool = false;

const FRAME_RATE: u64 = 75;
const MAX_CUE_BYTES: usize = 1 << 20;
const MAX_LINE: usize = 4096;
const MAX_TRACKS_IN_SHEET: usize = 1023;
const MAX_TAG_FRAME: usize = 1 << 16;

const FILE_TYPES: &[&str] = &[
    "WAVE", "MP3", "AIFF", "BINARY", "MOTOROLA", "FLAC", "APE", "WAV", "OGG", "AAC", "WMA", "TTA",
    "WV",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueEncoding {
    Str,
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Cp1252,
}

impl CueEncoding {
    pub fn had_bom_or_utf16(self) -> bool {
        matches!(self, Self::Utf8Bom | Self::Utf16Le | Self::Utf16Be)
    }
}

fn cp1252_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        _ => char::from(b),
    }
}

fn decode_cp1252(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| cp1252_char(b)).collect()
}

fn decode_utf16_lossy(bytes: &[u8], big_endian: bool) -> String {
    let mut out = String::new();
    let pairs = bytes.len() / 2;
    let units: Vec<u16> = (0..pairs)
        .map(|i| {
            let p = [bytes[2 * i], bytes[2 * i + 1]];
            if big_endian {
                u16::from_be_bytes(p)
            } else {
                u16::from_le_bytes(p)
            }
        })
        .collect();
    for r in std::char::decode_utf16(units) {
        out.push(r.unwrap_or('\u{FFFD}'));
    }
    if !bytes.len().is_multiple_of(2) {
        out.push('\u{FFFD}');
    }
    out
}

/// Decodes raw `.cue` bytes using BOM detection, UTF-16 heuristics, strict UTF-8, then CP1252/Latin-1.
pub fn decode_cue_bytes(data: &[u8]) -> (String, CueEncoding) {
    if let Some(rest) = data.strip_prefix(b"\xEF\xBB\xBF") {
        return (
            String::from_utf8_lossy(rest).into_owned(),
            CueEncoding::Utf8Bom,
        );
    }
    if let Some(rest) = data.strip_prefix(b"\xFF\xFE") {
        return (decode_utf16_lossy(rest, false), CueEncoding::Utf16Le);
    }
    if let Some(rest) = data.strip_prefix(b"\xFE\xFF") {
        return (decode_utf16_lossy(rest, true), CueEncoding::Utf16Be);
    }
    if data.len() >= 8 {
        let quarter = data.len() / 4;
        let even_zeros = data.iter().step_by(2).filter(|&&b| b == 0).count();
        let odd_zeros = data.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        if odd_zeros > quarter && quarter > even_zeros {
            return (decode_utf16_lossy(data, false), CueEncoding::Utf16Le);
        }
        if even_zeros > quarter && quarter > odd_zeros {
            return (decode_utf16_lossy(data, true), CueEncoding::Utf16Be);
        }
    }
    if let Ok(text) = std::str::from_utf8(data) {
        return (text.to_string(), CueEncoding::Utf8);
    }
    (decode_cp1252(data), CueEncoding::Cp1252)
}

fn decode_id3_cue_text(enc: u8, bytes: &[u8]) -> String {
    match enc {
        0 => {
            if bytes.iter().all(|&b| b < 0x80) {
                bytes.iter().map(|&b| char::from(b)).collect()
            } else if let Ok(s) = std::str::from_utf8(bytes) {
                s.to_string()
            } else {
                decode_cp1252(bytes)
            }
        }
        1 => {
            if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
                decode_utf16_lossy(rest, false)
            } else if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
                decode_utf16_lossy(rest, true)
            } else if !bytes.len().is_multiple_of(2) {
                bytes.iter().map(|&b| char::from(b)).collect()
            } else {
                decode_utf16_lossy(bytes, false)
            }
        }
        2 => {
            if !bytes.len().is_multiple_of(2) {
                bytes.iter().map(|&b| char::from(b)).collect()
            } else {
                decode_utf16_lossy(bytes, true)
            }
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if let Some(inner) = s.strip_prefix('"') {
        if let Some(end) = inner.rfind('"') {
            inner[..end].to_string()
        } else {
            inner.to_string()
        }
    } else {
        s.to_string()
    }
}

fn rsplit_once_ws(s: &str) -> Option<(&str, &str)> {
    let s = s.trim();
    let idx = s.rfind(char::is_whitespace)?;
    let right = s[idx..].trim_start();
    let left = s[..idx].trim_end();
    if left.is_empty() || right.is_empty() {
        None
    } else {
        Some((left, right))
    }
}

fn file_arg(rest: &str) -> (String, String) {
    let rest = rest.trim();
    if let Some(inner) = rest.strip_prefix('"') {
        if let Some(end) = inner.rfind('"') {
            return (
                inner[..end].to_string(),
                inner[end + 1..].trim().to_ascii_uppercase(),
            );
        }
        return (inner.to_string(), String::new());
    }
    if let Some((left, right)) = rsplit_once_ws(rest) {
        let up = right.to_ascii_uppercase();
        if FILE_TYPES.contains(&up.as_str()) {
            return (left.to_string(), up);
        }
    }
    (rest.to_string(), String::new())
}

pub fn parse_msf(s: &str) -> Option<u64> {
    let s = s.trim();
    let mut parts = s.split(':');
    let (m_s, sec_s, fr_s) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some()
        || !(1..=4).contains(&m_s.len())
        || !(1..=2).contains(&sec_s.len())
        || !(1..=2).contains(&fr_s.len())
        || !m_s.bytes().all(|b| b.is_ascii_digit())
        || !sec_s.bytes().all(|b| b.is_ascii_digit())
        || !fr_s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mm: u64 = m_s.parse().ok()?;
    let ss: u64 = sec_s.parse().ok()?;
    let ff: u64 = fr_s.parse().ok()?;
    if ss > 59 || ff >= FRAME_RATE {
        return None;
    }
    Some((mm * 60 + ss) * FRAME_RATE + ff)
}

pub fn frames_to_samples(frames: u64, rate: u32) -> Option<u32> {
    let samples = (u128::from(frames) * u128::from(rate) + u128::from(FRAME_RATE / 2))
        / u128::from(FRAME_RATE);
    u32::try_from(samples).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetUnits {
    Frames,
    Samples,
}

#[derive(Debug, Clone)]
pub struct CueTrack {
    pub number: u32,
    pub kind: String,
    pub file_idx: Option<usize>,
    pub line: usize,
    pub title: String,
    pub performer: String,
    pub songwriter: String,
    pub isrc: String,
    pub idx: BTreeMap<u32, u64>,
    pub idx_samples: BTreeMap<u32, u64>,
    pub rem: BTreeMap<String, String>,
}

impl CueTrack {
    fn new(number: u32, kind: String, file_idx: Option<usize>, line: usize) -> Self {
        Self {
            number,
            kind,
            file_idx,
            line,
            title: String::new(),
            performer: String::new(),
            songwriter: String::new(),
            isrc: String::new(),
            idx: BTreeMap::new(),
            idx_samples: BTreeMap::new(),
            rem: BTreeMap::new(),
        }
    }

    pub fn is_audio(&self) -> bool {
        self.kind == "AUDIO"
    }
}

#[derive(Debug, Clone)]
pub struct Sheet {
    pub files: Vec<(String, String)>,
    pub tracks: Vec<CueTrack>,
    pub title: String,
    pub performer: String,
    pub songwriter: String,
    pub catalog: String,
    pub rem: BTreeMap<String, String>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    pub encoding: CueEncoding,
    pub units: SheetUnits,
    pub lead_out: u64,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            tracks: Vec::new(),
            title: String::new(),
            performer: String::new(),
            songwriter: String::new(),
            catalog: String::new(),
            rem: BTreeMap::new(),
            warnings: Vec::new(),
            errors: Vec::new(),
            notes: Vec::new(),
            encoding: CueEncoding::Utf8,
            units: SheetUnits::Frames,
            lead_out: 0,
        }
    }
}

pub fn parse_cue(data: &[u8]) -> Sheet {
    if data.len() > MAX_CUE_BYTES {
        return Sheet {
            errors: vec![format!("cue sheet over {MAX_CUE_BYTES} bytes")],
            ..Default::default()
        };
    }
    let (text, encoding) = decode_cue_bytes(data);
    parse_cue_inner(&text, encoding)
}

pub fn parse_cue_str(text: &str) -> Sheet {
    parse_cue_inner(text, CueEncoding::Str)
}

fn split_once_ws(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim_start()),
        None => (s, ""),
    }
}

fn parse_cue_inner(text: &str, encoding: CueEncoding) -> Sheet {
    let mut sh = Sheet {
        encoding,
        ..Default::default()
    };
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut cur: Option<CueTrack> = None;
    let mut file_idx: Option<usize> = None;
    let mut unknown = BTreeSet::new();

    for (n, raw) in normalized.split('\n').enumerate() {
        let line_no = n + 1;
        let cleaned = raw
            .replace('\0', "")
            .trim_matches(|c: char| c == '\u{FEFF}' || c == ' ' || c == '\t')
            .to_string();
        let line: String = cleaned.chars().take(MAX_LINE).collect();
        if line.is_empty() {
            continue;
        }
        let (cmd_raw, rest) = split_once_ws(&line);
        let cmd = cmd_raw.to_ascii_uppercase();
        match cmd.as_str() {
            "REM" => {
                let (k, v) = split_once_ws(rest);
                if !k.is_empty() {
                    let val = if v.is_empty() {
                        String::new()
                    } else {
                        unquote(v)
                    };
                    let map = match cur.as_mut() {
                        Some(t) => &mut t.rem,
                        None => &mut sh.rem,
                    };
                    map.insert(k.to_ascii_uppercase(), val);
                }
            }
            "FILE" => {
                let (name, typ) = file_arg(rest);
                if name.is_empty() {
                    sh.errors
                        .push(format!("line {line_no}: FILE without a name"));
                }
                sh.files.push((name, typ));
                file_idx = Some(sh.files.len() - 1);
            }
            "TRACK" => {
                if let Some(prev) = cur.take() {
                    sh.tracks.push(prev);
                }
                let (num_s, kind_s) = split_once_ws(rest.trim());
                let kind_word = split_once_ws(kind_s).0;
                let parsed = (!num_s.is_empty()
                    && num_s.bytes().all(|b| b.is_ascii_digit())
                    && !kind_word.is_empty())
                .then(|| num_s.parse::<u32>().ok())
                .flatten()
                .filter(|&num| (1..=99_999).contains(&num));
                cur = Some(match parsed {
                    Some(num) => {
                        CueTrack::new(num, kind_word.to_ascii_uppercase(), file_idx, line_no)
                    }
                    None => {
                        sh.errors.push(format!("line {line_no}: bad TRACK line"));
                        CueTrack::new(0, "BAD".into(), file_idx, line_no)
                    }
                });
                if sh.tracks.len() + 1 > MAX_TRACKS_IN_SHEET {
                    if let Some(last) = cur.take() {
                        sh.tracks.push(last);
                    }
                    sh.errors
                        .push(format!("more than {MAX_TRACKS_IN_SHEET} tracks"));
                    return sh;
                }
            }
            "INDEX" => {
                let (idx_s, time_s) = split_once_ws(rest.trim());
                let time_word = split_once_ws(time_s).0;
                let idx_num = (!idx_s.is_empty() && idx_s.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| idx_s.parse::<u32>().ok())
                    .flatten();
                match cur.as_mut() {
                    None => sh
                        .errors
                        .push(format!("line {line_no}: INDEX before any TRACK")),
                    Some(t) => match (idx_num, (!time_word.is_empty()).then_some(time_word)) {
                        (Some(inum), Some(tw)) => match parse_msf(tw) {
                            None => sh.errors.push(format!(
                                "line {line_no}: track {}: bad time {tw:?}",
                                t.number
                            )),
                            Some(fr) => {
                                if let std::collections::btree_map::Entry::Vacant(v) =
                                    t.idx.entry(inum)
                                {
                                    v.insert(fr);
                                } else {
                                    sh.warnings.push(format!(
                                        "line {line_no}: track {}: INDEX {inum} repeated, first kept",
                                        t.number
                                    ));
                                }
                            }
                        },
                        _ => sh.errors.push(format!("line {line_no}: bad INDEX line")),
                    },
                }
            }
            "TITLE" => {
                let v = unquote(rest);
                match cur.as_mut() {
                    Some(t) => t.title = v,
                    None => sh.title = v,
                }
            }
            "PERFORMER" => {
                let v = unquote(rest);
                match cur.as_mut() {
                    Some(t) => t.performer = v,
                    None => sh.performer = v,
                }
            }
            "SONGWRITER" => {
                let v = unquote(rest);
                match cur.as_mut() {
                    Some(t) => t.songwriter = v,
                    None => sh.songwriter = v,
                }
            }
            "ISRC" => {
                if let Some(t) = cur.as_mut() {
                    t.isrc = unquote(rest);
                }
            }
            "CATALOG" => {
                sh.catalog = unquote(rest);
            }
            "PREGAP" | "POSTGAP" => {
                sh.notes.push(format!(
                    "line {line_no}: {cmd} ignored (silence that is not in the file)"
                ));
            }
            "FLAGS" | "CDTEXTFILE" => {}
            _ => {
                if unknown.insert(cmd.clone()) {
                    let short: String = cmd.chars().take(16).collect();
                    sh.warnings
                        .push(format!("line {line_no}: unknown command {short:?} ignored"));
                }
            }
        }
    }
    if let Some(last) = cur.take() {
        sh.tracks.push(last);
    }
    if sh.tracks.is_empty() {
        sh.errors.push("no TRACK in the cue sheet".into());
    }
    sh
}

/// Parses a FLAC `CUESHEET` metadata block (type 5) into a `Sheet` with sample units.
pub fn sheet_from_flac_block(block: &[u8]) -> Sheet {
    let mut sh = Sheet {
        units: SheetUnits::Samples,
        ..Default::default()
    };
    sh.files.push((String::new(), "FLAC".into()));
    if block.len() < 396 {
        sh.errors.push("the CUESHEET block is truncated".into());
        return sh;
    }
    let cat_raw = block[..128].split(|&b| b == 0).next().unwrap_or(&[]);
    sh.catalog = cat_raw.iter().map(|&b| char::from(b)).collect();
    let n = block[395] as usize;
    let mut pos = 396usize;
    for _ in 0..n {
        let Some(tr) = block.get(pos..pos + 36) else {
            sh.errors.push("the CUESHEET block is truncated".into());
            return sh;
        };
        let off = u64::from_be_bytes(tr[0..8].try_into().unwrap());
        let num = tr[8];
        let isrc_raw = tr[9..21].split(|&b| b == 0).next().unwrap_or(&[]);
        let flags = tr[21];
        let ni = tr[35] as usize;
        pos += 36;
        let kind = if flags & 0x80 != 0 { "OTHER" } else { "AUDIO" };
        let mut t = CueTrack::new(u32::from(num), kind.into(), Some(0), 0);
        t.isrc = isrc_raw.iter().map(|&b| char::from(b)).collect();
        for _ in 0..ni {
            let Some(ip) = block.get(pos..pos + 12) else {
                sh.errors.push("the CUESHEET block is truncated".into());
                return sh;
            };
            let ioff = u64::from_be_bytes(ip[0..8].try_into().unwrap());
            let inum = u32::from(ip[8]);
            pos += 12;
            if let Some(abs) = off.checked_add(ioff) {
                t.idx_samples.entry(inum).or_insert(abs);
            } else {
                sh.errors
                    .push("the CUESHEET block has an overflowing offset".into());
                return sh;
            }
        }
        if t.idx_samples.is_empty() {
            t.idx_samples.insert(1, off);
        }
        if num == 170 || num == 255 {
            sh.lead_out = off;
        } else {
            sh.tracks.push(t);
        }
    }
    if sh.tracks.is_empty() && sh.errors.is_empty() {
        sh.errors.push("no track in the CUESHEET block".into());
    }
    if sh.tracks.len() > MAX_TRACKS_IN_SHEET {
        sh.errors
            .push(format!("more than {MAX_TRACKS_IN_SHEET} tracks"));
    }
    sh
}

fn fold_name(s: &str) -> String {
    s.nfc().collect::<String>().to_lowercase()
}

fn is_audio_ext(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.ends_with(".flac") || low.ends_with(".mp3")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveStatus {
    Ok,
    Unsupported,
    Missing,
}

/// Resolves a `FILE` line target against a folder's directory entries, matching
/// `tau_cue.py::resolve_file`.
pub fn resolve_file(
    name: &str,
    names: &[String],
    cue_stem: Option<&str>,
    single_file: bool,
) -> (ResolveStatus, String) {
    let replaced = name.replace('\\', "/");
    let base = replaced.rsplit('/').next().unwrap_or(&replaced);
    let fb = fold_name(base);
    let stem = fb.rsplit_once('.').map(|(s, _)| s).unwrap_or(&fb);

    let mut sorted = names.to_vec();
    sorted.sort();
    let mut folded: BTreeMap<String, String> = BTreeMap::new();
    for n in sorted {
        folded.entry(fold_name(&n)).or_insert(n);
    }

    if let Some(hit) = folded.get(&fb)
        && is_audio_ext(hit)
    {
        return (ResolveStatus::Ok, hit.clone());
    }
    for ext in [".flac", ".mp3"] {
        if let Some(hit) = folded.get(&format!("{stem}{ext}")) {
            return (ResolveStatus::Ok, hit.clone());
        }
    }
    if let Some(hit) = folded.get(&fb) {
        return (ResolveStatus::Unsupported, hit.clone());
    }
    if single_file && let Some(cs) = cue_stem {
        let cs_fold = fold_name(cs);
        for ext in [".flac", ".mp3"] {
            if let Some(hit) = folded.get(&format!("{cs_fold}{ext}")) {
                return (ResolveStatus::Ok, hit.clone());
            }
        }
    }
    (ResolveStatus::Missing, base.to_string())
}

#[derive(Debug, Clone, Copy)]
pub struct FileInfo {
    pub rate: u32,
    pub total: u64,
    pub tol: u64,
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub file: String,
    pub number: u32,
    pub title: String,
    pub performer: String,
    pub songwriter: String,
    pub isrc: String,
    pub rem: BTreeMap<String, String>,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Default)]
pub struct CuePlan {
    pub ok: bool,
    pub segments: Vec<Segment>,
    pub files: Vec<String>,
    pub metadata_only: bool,
    pub warnings: Vec<String>,
    pub unsupported: Vec<String>,
    pub sheet: Sheet,
}

impl CuePlan {
    fn fail(mut self, msg: impl Into<String>) -> Self {
        self.ok = false;
        self.segments.clear();
        self.files.clear();
        self.warnings.push(msg.into());
        self
    }
}

pub fn plan_cue<'a>(
    sheet: Sheet,
    names: &[String],
    info_for: &mut dyn FnMut(&str) -> Option<FileInfo>,
    cue_stem: Option<&str>,
    only: Option<&'a str>,
) -> CuePlan {
    let mut p = CuePlan {
        ok: false,
        warnings: sheet.warnings.clone(),
        sheet,
        ..Default::default()
    };
    if !p.sheet.errors.is_empty() {
        let head = p.sheet.errors[..p.sheet.errors.len().min(3)].join("; ");
        let extra = if p.sheet.errors.len() > 3 {
            format!(" (+{} more)", p.sheet.errors.len() - 3)
        } else {
            String::new()
        };
        return p.fail(format!("{head}{extra}"));
    }
    if only.is_some() && p.sheet.files.len() > 1 {
        let count = p.sheet.files.len();
        return p.fail(format!(
            "the embedded sheet names {count} files; it is not used"
        ));
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for (ti, t) in p.sheet.tracks.iter().enumerate() {
        if t.file_idx.is_none() && only.is_none() {
            return p.fail("a track before any FILE");
        }
        let key = if only.is_none() {
            t.file_idx.unwrap()
        } else {
            0
        };
        if let Some(last) = groups.last_mut()
            && last.0 == key
        {
            last.1.push(ti);
        } else {
            groups.push((key, vec![ti]));
        }
    }
    let mut seen_keys = BTreeSet::new();
    for (key, _) in &groups {
        if !seen_keys.insert(*key) {
            return p.fail("the same FILE appears in two separate places");
        }
    }
    let n_audio_files = groups
        .iter()
        .filter(|(_, idxs)| idxs.iter().any(|&ti| p.sheet.tracks[ti].is_audio()))
        .count();
    let numbers: Vec<u32> = p
        .sheet
        .tracks
        .iter()
        .filter(|t| t.is_audio())
        .map(|t| t.number)
        .collect();
    let mut sorted_unique = numbers.clone();
    sorted_unique.sort_unstable();
    sorted_unique.dedup();
    let renumber = numbers != sorted_unique;
    if renumber {
        p.warnings
            .push("track numbers do not increase: numbered in order".into());
    }

    let mut order = 0u32;
    let single_file = p.sheet.files.len() == 1;
    let units = p.sheet.units;
    let lead_out = p.sheet.lead_out;

    for (key, track_indices) in groups {
        if !track_indices
            .iter()
            .any(|&ti| p.sheet.tracks[ti].is_audio())
        {
            continue;
        }
        let (status, fname) = if let Some(only_name) = only {
            (ResolveStatus::Ok, only_name.to_string())
        } else {
            resolve_file(&p.sheet.files[key].0, names, cue_stem, single_file)
        };
        match status {
            ResolveStatus::Unsupported => {
                p.unsupported.push(fname.clone());
                return p.fail(format!(
                    "{fname}: not a .flac or .mp3, a cue on it cannot be played (the file is left as it is)"
                ));
            }
            ResolveStatus::Missing => {
                return p.fail(format!(
                    "{fname}: the FILE of the cue sheet is not in the folder"
                ));
            }
            ResolveStatus::Ok => {}
        }
        if p.files.contains(&fname) {
            return p.fail(format!("{fname}: named by two FILE lines"));
        }
        let Some(info) = info_for(&fname).filter(|i| i.rate > 0) else {
            return p.fail(format!("{fname}: sample rate unknown"));
        };
        let mut starts: Vec<u32> = Vec::with_capacity(track_indices.len());
        for &ti in &track_indices {
            let t_number = p.sheet.tracks[ti].number;
            let t_is_audio = p.sheet.tracks[ti].is_audio();
            let t_bad = p.sheet.tracks[ti].kind == "BAD";
            if t_bad {
                return p.fail("a TRACK line is unusable");
            }
            let pos = if units == SheetUnits::Samples {
                let s = p.sheet.tracks[ti]
                    .idx_samples
                    .get(&1)
                    .or_else(|| p.sheet.tracks[ti].idx_samples.get(&0))
                    .copied();
                match s {
                    Some(v) => match u32::try_from(v) {
                        Ok(u) => Some(u),
                        Err(_) => {
                            return p.fail(format!(
                                "{fname}: track {t_number} starts past 32-bit sample limit"
                            ));
                        }
                    },
                    None => None,
                }
            } else {
                let f = p.sheet.tracks[ti].idx.get(&1).copied();
                match f {
                    Some(fr) => match frames_to_samples(fr, info.rate) {
                        Some(u) => Some(u),
                        None => {
                            return p.fail(format!(
                                "{fname}: track {t_number} starts past 32-bit sample limit"
                            ));
                        }
                    },
                    None => None,
                }
            };
            let pos = match pos {
                Some(v) => v,
                None => {
                    if t_is_audio {
                        return p.fail(format!("track {t_number}: no INDEX 01"));
                    }
                    match starts.last().and_then(|s| s.checked_add(1)) {
                        Some(v) => v,
                        None if starts.is_empty() => 0,
                        None => return p.fail(format!("{fname}: track boundary overflow")),
                    }
                }
            };
            if units == SheetUnits::Frames
                && t_is_audio
                && let (Some(&i0), Some(&i1)) = (
                    p.sheet.tracks[ti].idx.get(&0),
                    p.sheet.tracks[ti].idx.get(&1),
                )
                && i0 > i1
            {
                p.warnings.push(format!(
                    "track {t_number}: INDEX 00 after INDEX 01, ignored"
                ));
            }
            starts.push(pos);
        }
        // Hidden-track rule: audio before the first track's INDEX 01 belongs to track 1.
        starts[0] = 0;
        for i in 1..starts.len() {
            if starts[i] <= starts[i - 1] {
                let cur_n = p.sheet.tracks[track_indices[i]].number;
                let prev_n = p.sheet.tracks[track_indices[i - 1]].number;
                return p.fail(format!(
                    "{fname}: track {cur_n} starts at or before track {prev_n} (times do not increase)"
                ));
            }
        }
        let last_start = *starts.last().unwrap();
        let last_num = p.sheet.tracks[*track_indices.last().unwrap()].number;
        if info.total > 0 && u64::from(last_start) >= info.total.saturating_add(info.tol) {
            return p.fail(format!(
                "{fname}: track {last_num} starts at {last_start} samples, past the end of the file ({})",
                info.total
            ));
        }
        if units == SheetUnits::Samples
            && lead_out > 0
            && info.total > 0
            && lead_out > info.total.saturating_add(info.tol)
        {
            return p.fail(format!(
                "{fname}: the CUESHEET lead-out is past the end of the file"
            ));
        }
        p.files.push(fname.clone());
        for (i, &ti) in track_indices.iter().enumerate() {
            let t = &p.sheet.tracks[ti];
            if !t.is_audio() {
                continue;
            }
            order += 1;
            let end = if i + 1 < track_indices.len() {
                starts[i + 1]
            } else {
                0
            };
            p.segments.push(Segment {
                file: fname.clone(),
                number: if renumber { order } else { t.number },
                title: t.title.clone(),
                performer: t.performer.clone(),
                songwriter: t.songwriter.clone(),
                isrc: t.isrc.clone(),
                rem: t.rem.clone(),
                start: starts[i],
                end,
            });
        }
    }

    if p.segments.is_empty() {
        return p.fail("no audio track");
    }
    p.metadata_only =
        p.segments.iter().all(|s| s.start == 0 && s.end == 0) && p.segments.len() == n_audio_files;
    p.ok = true;
    p
}

// ------------------------------------------------------------------ ID3v2 chapters

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawChapter {
    pub id: String,
    pub start_ms: u32,
    pub end_ms: u32,
    pub title: String,
}

fn syncsafe(b: &[u8]) -> usize {
    ((b[0] as usize) << 21) | ((b[1] as usize) << 14) | ((b[2] as usize) << 7) | (b[3] as usize)
}

fn un_unsync(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        out.push(bytes[i]);
        if bytes[i] == 0xFF && bytes.get(i + 1) == Some(&0x00) {
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

fn frame_body(data: &[u8], flags: u16, pos: usize, size: usize, ver: u8) -> Option<Vec<u8>> {
    let slice = data.get(pos..pos + size)?;
    if ver == 4 {
        if flags & 0x000C != 0 {
            return None;
        }
        let body = if flags & 0x0001 != 0 {
            slice.get(4..)?
        } else {
            slice
        };
        Some(if flags & 0x0002 != 0 {
            un_unsync(body)
        } else {
            body.to_vec()
        })
    } else {
        if flags & 0x00C0 != 0 {
            return None;
        }
        Some(slice.to_vec())
    }
}

fn cstr_latin1(bytes: &[u8], pos: usize) -> Option<(String, usize)> {
    let rel = bytes.get(pos..)?.iter().position(|&b| b == 0)?;
    let s = bytes[pos..pos + rel]
        .iter()
        .map(|&b| char::from(b))
        .collect();
    Some((s, pos + rel + 1))
}

fn subframe_text(bytes: &[u8], ver: u8) -> String {
    let mut tit2: Option<String> = None;
    let mut tit3: Option<String> = None;
    let mut pos = 0usize;
    while pos + 10 <= bytes.len() {
        let fh = &bytes[pos..pos + 10];
        if fh[0] == 0 || !fh[..4].iter().all(u8::is_ascii) {
            break;
        }
        let size = if ver == 4 {
            syncsafe(&fh[4..8])
        } else {
            u32::from_be_bytes(fh[4..8].try_into().unwrap()) as usize
        };
        if size == 0 || pos + 10 + size > bytes.len() {
            break;
        }
        let flags = u16::from_be_bytes([fh[8], fh[9]]);
        let fid = &fh[..4];
        if (fid == b"TIT2" || fid == b"TIT3")
            && size >= 1
            && let Some(body) = frame_body(bytes, flags, pos + 10, size, ver)
            && let Some((&enc, rest)) = body.split_first()
        {
            let decoded = decode_id3_cue_text(enc, rest);
            let clean = decoded.split('\0').next().unwrap_or("").trim().to_string();
            if fid == b"TIT2" && tit2.is_none() {
                tit2 = Some(clean);
            } else if fid == b"TIT3" && tit3.is_none() {
                tit3 = Some(clean);
            }
        }
        pos += 10 + size;
    }
    tit2.or(tit3).unwrap_or_default()
}

/// Reads ID3v2 `CHAP` and `CTOC` frames from `path`, returning ordered chapters and warnings.
pub fn read_id3_chapters(path: &Path) -> Result<(Vec<RawChapter>, Vec<String>), TauError> {
    let mut f = fs::File::open(path)?;
    use std::io::{Read, Seek, SeekFrom};
    let mut h = [0u8; 10];
    if f.read_exact(&mut h).is_err() || &h[..3] != b"ID3" || !matches!(h[3], 3 | 4) {
        return Ok((Vec::new(), Vec::new()));
    }
    let tag_size = syncsafe(&h[6..10]);
    // Bound tag read to actual tag header + 10 (or cap cleanly at file size).
    let file_len = f.metadata()?.len() as usize;
    let total = (10usize.saturating_add(tag_size)).min(file_len);
    f.seek(SeekFrom::Start(0))?;
    let mut buf = vec![0u8; total];
    f.read_exact(&mut buf)?;
    Ok(read_id3_chapters_bytes(&buf))
}

/// Pure ID3v2 `CHAP` / `CTOC` parser over bytes (exposed for fuzzing and unit tests).
pub fn read_id3_chapters_bytes(data: &[u8]) -> (Vec<RawChapter>, Vec<String>) {
    let mut warns = Vec::new();
    if data.len() < 10 || &data[..3] != b"ID3" || !matches!(data[3], 3 | 4) {
        return (Vec::new(), warns);
    }
    let ver = data[3];
    let flags = data[5];
    let end = (10 + syncsafe(&data[6..10])).min(data.len());
    let mut pos = 10usize;
    if flags & 0x40 != 0 {
        pos = if let Some(eh) = data.get(pos..pos + 4) {
            let n = if ver == 4 {
                syncsafe(eh)
            } else {
                u32::from_be_bytes(eh.try_into().unwrap()) as usize + 4
            };
            pos.saturating_add(n)
        } else {
            end
        };
    }
    let unsync_all = (flags & 0x80 != 0) && ver == 3;

    struct Toc {
        id: String,
        top: bool,
        kids: Vec<String>,
    }

    let mut chaps_vec: Vec<RawChapter> = Vec::new();
    let mut chap_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut tocs: Vec<Toc> = Vec::new();

    while pos + 10 <= end {
        let fh = &data[pos..pos + 10];
        if fh[0] == 0 || !fh[..4].iter().all(u8::is_ascii) {
            break;
        }
        let fid = &fh[..4];
        let size = if ver == 4 {
            syncsafe(&fh[4..8])
        } else {
            u32::from_be_bytes(fh[4..8].try_into().unwrap()) as usize
        };
        if size == 0 || pos + 10 + size > end {
            break;
        }
        let frame_flags = u16::from_be_bytes([fh[8], fh[9]]);
        let bpos = pos + 10;
        pos += 10 + size;

        if (fid != b"CHAP" && fid != b"CTOC") || size > MAX_TAG_FRAME {
            continue;
        }
        let Some(mut body) = frame_body(data, frame_flags, bpos, size, ver) else {
            continue;
        };
        if unsync_all {
            body = un_unsync(&body);
        }
        if fid == b"CHAP" {
            let Some((eid, p)) = cstr_latin1(&body, 0) else {
                warns.push("a CHAP frame is malformed and was skipped".into());
                continue;
            };
            // Fix #3: require full 16-byte CHAP header (start_ms, end_ms, start_off, end_off)
            if p + 16 > body.len() {
                warns.push("a CHAP frame is malformed and was skipped".into());
                continue;
            }
            let start_ms = u32::from_be_bytes(body[p..p + 4].try_into().unwrap());
            let end_ms = u32::from_be_bytes(body[p + 4..p + 8].try_into().unwrap());
            let title = subframe_text(&body[p + 16..], ver);
            if !chap_idx.contains_key(&eid) {
                let idx = chaps_vec.len();
                chap_idx.insert(eid.clone(), idx);
                chaps_vec.push(RawChapter {
                    id: eid,
                    start_ms,
                    end_ms,
                    title,
                });
            }
        } else {
            let Some((eid, p)) = cstr_latin1(&body, 0) else {
                warns.push("a CTOC frame is malformed and was skipped".into());
                continue;
            };
            let Some(&cflags) = body.get(p) else {
                warns.push("a CTOC frame is malformed and was skipped".into());
                continue;
            };
            let Some(&cnt) = body.get(p + 1) else {
                warns.push("a CTOC frame is malformed and was skipped".into());
                continue;
            };
            let mut cur_p = p + 2;
            let mut kids = Vec::with_capacity(cnt as usize);
            let mut ok = true;
            for _ in 0..cnt {
                if let Some((k, np)) = cstr_latin1(&body, cur_p) {
                    kids.push(k);
                    cur_p = np;
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                warns.push("a CTOC frame is malformed and was skipped".into());
                continue;
            }
            tocs.push(Toc {
                id: eid,
                top: (cflags & 2) != 0,
                kids,
            });
        }
    }

    let mut order = Vec::new();
    if !tocs.is_empty() {
        tocs.sort_by_key(|t| !t.top);
        let byid: BTreeMap<&str, &Toc> = tocs.iter().map(|t| (t.id.as_str(), t)).collect();
        let mut seen = BTreeSet::new();
        #[allow(clippy::too_many_arguments)]
        fn walk(
            toc: &Toc,
            depth: usize,
            byid: &BTreeMap<&str, &Toc>,
            chap_idx: &BTreeMap<String, usize>,
            chaps_vec: &[RawChapter],
            seen: &mut BTreeSet<String>,
            order: &mut Vec<RawChapter>,
        ) {
            for k in &toc.kids {
                if let Some(&idx) = chap_idx.get(k)
                    && seen.insert(k.clone())
                {
                    order.push(chaps_vec[idx].clone());
                } else if let Some(&child) = byid.get(k.as_str())
                    && depth < 8
                    && seen.insert(k.clone())
                {
                    walk(child, depth + 1, byid, chap_idx, chaps_vec, seen, order);
                }
            }
        }
        seen.insert(tocs[0].id.clone());
        walk(
            &tocs[0], 0, &byid, &chap_idx, &chaps_vec, &mut seen, &mut order,
        );
        if order.len() < chaps_vec.len() {
            warns.push(format!(
                "{} CHAP frame(s) are not in the table of contents and are ignored",
                chaps_vec.len() - order.len()
            ));
        }
    }
    if order.is_empty() && !chaps_vec.is_empty() {
        order = chaps_vec;
        order.sort_by_key(|c| c.start_ms);
    }
    (order, warns)
}

pub fn plan_chapters(
    chapters: &[RawChapter],
    rate: u32,
    total: u64,
    tol: u64,
) -> (Vec<(u32, String)>, Vec<String>) {
    if chapters.len() < 2 || rate == 0 {
        return (Vec::new(), Vec::new());
    }
    if chapters.len() > MAX_CHAPTERS {
        return (
            Vec::new(),
            vec![format!(
                "{} chapters, over the limit of {MAX_CHAPTERS}: none used",
                chapters.len()
            )],
        );
    }
    let mut out: Vec<(u32, String)> = Vec::with_capacity(chapters.len());
    for c in chapters {
        let s_u128 = (u128::from(c.start_ms) * u128::from(rate) + 500) / 1000;
        let Ok(s) = u32::try_from(s_u128) else {
            return (
                Vec::new(),
                vec![format!(
                    "chapter {} starts past 32-bit sample limit: chapters not used",
                    out.len() + 1
                )],
            );
        };
        if let Some((prev, _)) = out.last()
            && s <= *prev
        {
            return (
                Vec::new(),
                vec![format!(
                    "chapter {} does not start after chapter {}: chapters not used",
                    out.len() + 1,
                    out.len()
                )],
            );
        }
        if total > 0 && u64::from(s) >= total.saturating_add(tol) {
            return (
                Vec::new(),
                vec![format!(
                    "chapter {} starts past the end of the file: chapters not used",
                    out.len() + 1
                )],
            );
        }
        out.push((s, c.title.clone()));
    }
    (out, Vec::new())
}

// ------------------------------------------------------------------ MP3 seek landing (tau-alpha tools/mp3_landing.py)

/// Whether a seek into an MP3 lands exactly on a cue or chapter mark. The firmware plans a seek from the file's length and the
/// first frame's bitrate, which is exact for a constant-bitrate file and wrong for any other (measured: up to 2 s off with a Xing
/// table, tens of seconds with no tag). A copy of `mp3_landing.py`; the two builders must agree on every file.
pub mod landing {
    const BR_MPEG1: [u32; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const BR_LSF: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

    /// (frame bytes, kbit/s, sample rate) of the MPEG Layer III frame header at `i`.
    fn header(b: &[u8], i: usize) -> Option<(usize, u32, u32)> {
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
        let len =
            (if mpeg1 { 144 } else { 72 }) * kbps as usize * 1000 / rate as usize + pad as usize;
        Some((len, kbps, rate))
    }

    fn is_info_frame(b: &[u8], i: usize, mono: bool, version: u8) -> bool {
        let side = if version == 3 {
            if mono { 17 } else { 32 }
        } else if mono {
            9
        } else {
            17
        };
        let at = i + 4 + side;
        matches!(b.get(at..at + 4), Some(t) if t == b"Xing" || t == b"Info")
    }

    /// kbit/s of every audio frame and whether the first frame is an Info/Xing tag frame. Only a frame followed by another valid
    /// frame of the same rate counts (so junk and a trailing ID3v1 tag are skipped), like the ground truth.
    fn frames(data: &[u8]) -> (Vec<u32>, bool) {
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
        let (mut kbps, mut tag) = (Vec::new(), false);
        while i + 4 <= end {
            let h = header(data, i);
            let next = h.and_then(|h| {
                (i + h.0 + 4 <= data.len())
                    .then(|| header(data, i + h.0))
                    .flatten()
            });
            match h {
                Some(h) if next.is_some_and(|n| n.2 == h.2) || i + h.0 >= end => {
                    if kbps.is_empty() {
                        tag =
                            is_info_frame(data, i, (data[i + 3] >> 6) == 3, (data[i + 1] >> 3) & 3);
                    }
                    kbps.push(h.1);
                    i += h.0;
                }
                _ => i += 1,
            }
        }
        (kbps, tag)
    }

    /// `(ok, reason)`: ok when every audio frame has the same bitrate (the Info/Xing tag frame is not an audio frame). A variable
    /// or free-format bitrate, an unreadable file or one with no frame is refused.
    pub fn landing_ok(path: &std::path::Path) -> (bool, String) {
        match std::fs::read(path) {
            Ok(data) => landing_of(&data),
            Err(e) => (false, format!("unreadable ({e})")),
        }
    }

    pub fn landing_of(data: &[u8]) -> (bool, String) {
        let (kbps, tag) = frames(data);
        let audio = if tag {
            kbps.get(1..).unwrap_or(&[])
        } else {
            &kbps[..]
        };
        let (Some(&lo), Some(&hi)) = (audio.iter().min(), audio.iter().max()) else {
            return (false, "no MP3 frame found".into());
        };
        if lo == hi {
            (true, format!("constant {lo} kb/s"))
        } else {
            (
                false,
                format!(
                    "variable bitrate ({lo} to {hi} kb/s over {} frames): a seek into it would land off",
                    audio.len()
                ),
            )
        }
    }
}

// ------------------------------------------------------------------ apply_cues (matching tau_library.py)

fn file_info_for(entry: &Entry, folder: &Path) -> Option<FileInfo> {
    if entry.fmt == 2 {
        let m = tags::read_flac_cue_meta(&folder.join(&entry.file)).ok()??;
        return Some(FileInfo {
            rate: m.rate,
            total: m.total,
            tol: 0,
        });
    }
    let mut rate = entry
        .tags
        .get("_det")
        .and_then(|hex| details::Details::from_hex(hex, ""))
        .map_or(0, |d| d.rate);
    if rate == 0 && entry.fmt == 1 {
        rate = tags::read_mp3_rate(&folder.join(&entry.file)).unwrap_or(0);
    }
    if rate == 0 {
        return None;
    }
    let total = u64::from(entry.secs) * u64::from(rate);
    Some(FileInfo {
        rate,
        total,
        tol: 10 * u64::from(rate) + total / 4,
    })
}

fn cue_tags(base: &Entry, sh: &Sheet, seg: &Segment, own: bool) -> BTreeMap<String, String> {
    let ft = &base.tags;
    let get = |k: &str| ft.get(k).map(String::as_str).unwrap_or("");
    let pick = |a: &str, b: &str, c: &str| -> String {
        if !a.is_empty() {
            a.to_string()
        } else if !b.is_empty() {
            b.to_string()
        } else {
            c.to_string()
        }
    };
    fn rem_get<'a>(m: &'a BTreeMap<String, String>, k: &str) -> &'a str {
        m.get(k).map(String::as_str).unwrap_or("")
    }
    let pairs = [
        (
            "TIT2",
            if seg.title.is_empty() {
                format!("Track {}", seg.number)
            } else {
                seg.title.clone()
            },
        ),
        ("TPE1", pick(&seg.performer, &sh.performer, get("TPE1"))),
        ("TPE2", pick(&sh.performer, get("TPE2"), "")),
        ("TALB", pick(&sh.title, get("TALB"), "")),
        ("TRCK", seg.number.to_string()),
        (
            "TPOS",
            pick(rem_get(&sh.rem, "DISCNUMBER"), get("TPOS"), ""),
        ),
        ("TYER", pick(rem_get(&sh.rem, "DATE"), get("TYER"), "")),
    ];
    let mut out = BTreeMap::new();
    for (k, v) in pairs {
        if !v.is_empty() {
            out.insert(k.to_string(), v);
        }
    }
    if own {
        for (k, v) in ft {
            if !v.is_empty() {
                out.insert(k.clone(), v.clone());
            }
        }
    } else {
        // Carry non-text metadata keys (_det, _denc) if present; details are refreshed in cue_det below.
        for k in ["_det", "_denc", "_sil", "_silx"] {
            if let Some(v) = ft.get(k) {
                out.insert(k.to_string(), v.clone());
            }
        }
    }
    out
}

fn cue_det_into_tags(tags: &mut BTreeMap<String, String>, sh: &Sheet, seg: &Segment) {
    let Some(hex) = tags.get("_det") else {
        return;
    };
    let denc = tags.get("_denc").cloned().unwrap_or_default();
    let Some(mut d) = details::Details::from_hex(hex, &denc) else {
        return;
    };
    fn get_opt<'a>(m: &'a BTreeMap<String, String>, k: &str) -> Option<&'a str> {
        m.get(k).map(String::as_str)
    }
    details::apply_replaygain(
        &mut d,
        get_opt(&seg.rem, "REPLAYGAIN_TRACK_GAIN"),
        get_opt(&sh.rem, "REPLAYGAIN_ALBUM_GAIN"),
        get_opt(&seg.rem, "REPLAYGAIN_TRACK_PEAK"),
        get_opt(&sh.rem, "REPLAYGAIN_ALBUM_PEAK"),
    );
    tags.insert("_det".into(), d.to_hex());
}

fn cue_entries(base: &Entry, plan: &CuePlan, total_samples: u64, rate: u32) -> Vec<Entry> {
    let segs: Vec<&Segment> = plan
        .segments
        .iter()
        .filter(|s| s.file == base.file)
        .collect();
    if plan.metadata_only {
        let mut e = base.clone();
        e.tags = cue_tags(base, &plan.sheet, segs[0], true);
        return vec![e];
    }
    segs.into_iter()
        .map(|s| {
            let mut tags = cue_tags(base, &plan.sheet, s, false);
            cue_det_into_tags(&mut tags, &plan.sheet, s);
            let secs_u64 = if s.end > 0 && rate > 0 {
                u64::from(s.end.saturating_sub(s.start)) / u64::from(rate)
            } else if total_samples > 0 && rate > 0 {
                total_samples.saturating_sub(u64::from(s.start)) / u64::from(rate)
            } else {
                0
            };
            Entry {
                rel: base.rel.clone(),
                dir: base.dir.clone(),
                file: base.file.clone(),
                tags,
                secs: secs_u64.min(u64::from(u16::MAX)) as u16,
                fmt: base.fmt,
                marks: Some((s.start, s.end)),
                chapters: Vec::new(),
            }
        })
        .collect()
}

/// Applies cue sheets and ID3 chapters to scanned entries under `common`, expanding cue sheets into
/// virtual tracks and attaching ID3 chapters to MP3 entries. If any cue or chapter set is invalid,
/// it falls back completely to plain files with a warning.
pub fn apply_cues(common: &Path, entries: Vec<Entry>, warnings: &mut Vec<Warning>) -> Vec<Entry> {
    let mut by_dir: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        by_dir
            .entry(e.dir.clone())
            .or_default()
            .insert(e.file.clone(), i);
    }

    let mut replacements: BTreeMap<usize, Vec<Entry>> = BTreeMap::new();
    let mut ch_total = 0usize;

    for (dir, files) in by_dir {
        let folder = if dir.is_empty() {
            common.to_path_buf()
        } else {
            common.join(&dir)
        };
        let Ok(rd) = fs::read_dir(&folder) else {
            continue;
        };
        let mut names: Vec<String> = rd
            .flatten()
            .filter_map(|de| {
                let is_file = de.file_type().ok().is_some_and(|t| t.is_file());
                let name = de.file_name().to_string_lossy().into_owned();
                (is_file && !name.starts_with("._")).then_some(name)
            })
            .collect();
        names.sort();

        let mut infos: BTreeMap<String, Option<FileInfo>> = BTreeMap::new();
        let mut claimed: BTreeSet<String> = BTreeSet::new();

        let cue_files: Vec<String> = names
            .iter()
            .filter(|n| n.to_ascii_lowercase().ends_with(".cue"))
            .cloned()
            .collect();

        for cue_name in cue_files {
            let label = if dir.is_empty() {
                cue_name.clone()
            } else {
                format!("{dir}/{cue_name}")
            };
            let bytes = match fs::read(folder.join(&cue_name)) {
                Ok(b) => b,
                Err(ex) => {
                    warnings.push(Warning::new(
                        WarningCode::CueFallback,
                        format!("{label}: unreadable ({ex})"),
                    ));
                    continue;
                }
            };
            let sheet = parse_cue(&bytes);
            let stem = cue_name
                .rsplit_once('.')
                .map(|(s, _)| s)
                .unwrap_or(&cue_name);
            let plan = plan_cue(
                sheet,
                &names,
                &mut |fname| {
                    let idx = *files.get(fname)?;
                    *infos
                        .entry(fname.to_string())
                        .or_insert_with(|| file_info_for(&entries[idx], &folder))
                },
                Some(stem),
                None,
            );
            take_plan(
                &label,
                plan,
                &files,
                &infos,
                &entries,
                &mut claimed,
                &mut replacements,
                warnings,
            );
        }

        for (file_name, &idx) in &files {
            if claimed.contains(file_name) {
                continue;
            }
            let e = &entries[idx];
            let label = if dir.is_empty() {
                file_name.clone()
            } else {
                format!("{dir}/{file_name}")
            };
            if e.fmt == 2 {
                let Ok(Some(meta)) = tags::read_flac_cue_meta(&folder.join(file_name)) else {
                    continue;
                };
                let (sheet, what) = if let Some(txt) = meta.cuesheet_text {
                    (parse_cue_str(&txt), "CUESHEET comment")
                } else if let Some(blk) = meta.cuesheet_block {
                    (sheet_from_flac_block(&blk), "CUESHEET block")
                } else {
                    continue;
                };
                let single = [file_name.clone()];
                let plan = plan_cue(
                    sheet,
                    &single,
                    &mut |fname| {
                        let idx = *files.get(fname)?;
                        *infos
                            .entry(fname.to_string())
                            .or_insert_with(|| file_info_for(&entries[idx], &folder))
                    },
                    None,
                    Some(file_name.as_str()),
                );
                take_plan(
                    &format!("{label} ({what})"),
                    plan,
                    &files,
                    &infos,
                    &entries,
                    &mut claimed,
                    &mut replacements,
                    warnings,
                );
            } else if e.fmt == 1 {
                let Ok((chaps, cw)) = read_id3_chapters(&folder.join(file_name)) else {
                    continue;
                };
                for w in cw {
                    warnings.push(Warning::new(
                        WarningCode::ChaptersFallback,
                        format!("{label}: {w}"),
                    ));
                }
                let inf = *infos
                    .entry(file_name.clone())
                    .or_insert_with(|| file_info_for(e, &folder));
                // Only a constant-bitrate MP3 is seeked exactly: any other keeps its chapters out (all of them, like the reference).
                if !chaps.is_empty() {
                    let (ok, why) = landing::landing_ok(&folder.join(file_name));
                    if !ok {
                        warnings.push(Warning::new(
                            WarningCode::ChaptersFallback,
                            format!(
                                "{label}: chapters not used: {why}; {} chapters not used",
                                chaps.len()
                            ),
                        ));
                        continue;
                    }
                }
                let (marks, w2) = plan_chapters(
                    &chaps,
                    inf.map_or(0, |i| i.rate),
                    inf.map_or(0, |i| i.total),
                    inf.map_or(0, |i| i.tol),
                );
                for w in w2 {
                    warnings.push(Warning::new(
                        WarningCode::ChaptersFallback,
                        format!("{label}: {w}"),
                    ));
                }
                if !marks.is_empty() {
                    if ch_total + marks.len() > MAX_CHAPTERS {
                        warnings.push(Warning::new(
                            WarningCode::ChaptersFallback,
                            format!(
                                "{label}: {} chapters would pass the limit of {MAX_CHAPTERS} for the whole index; not used",
                                marks.len()
                            ),
                        ));
                    } else {
                        ch_total += marks.len();
                        let mut e2 = e.clone();
                        e2.chapters = marks
                            .into_iter()
                            .enumerate()
                            .map(|(k, (s, t))| {
                                let clean = latin1_text(&t, 63);
                                (
                                    s,
                                    if clean.is_empty() {
                                        format!("Chapter {}", k + 1)
                                    } else {
                                        clean
                                    },
                                )
                            })
                            .collect();
                        replacements.insert(idx, vec![e2]);
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(entries.len() + replacements.len() * 4);
    for (i, e) in entries.into_iter().enumerate() {
        if let Some(rep) = replacements.remove(&i) {
            out.extend(rep);
        } else {
            out.push(e);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn take_plan(
    label: &str,
    plan: CuePlan,
    files: &BTreeMap<String, usize>,
    infos: &BTreeMap<String, Option<FileInfo>>,
    entries: &[Entry],
    claimed: &mut BTreeSet<String>,
    replacements: &mut BTreeMap<usize, Vec<Entry>>,
    warnings: &mut Vec<Warning>,
) -> bool {
    if !plan.ok {
        let reason = plan
            .warnings
            .last()
            .map(String::as_str)
            .unwrap_or("invalid cue");
        let code = if plan.unsupported.is_empty() {
            WarningCode::CueFallback
        } else {
            WarningCode::CueUnsupportedTarget
        };
        warnings.push(Warning::new(
            code,
            format!("{label}: cue not used ({reason}); the files stay plain"),
        ));
        return false;
    }
    if plan.files.iter().any(|f| claimed.contains(f)) {
        warnings.push(Warning::new(
            WarningCode::CueFallback,
            format!("{label}: names a file another cue sheet already cuts up; ignored"),
        ));
        return false;
    }
    if !CUE_MP3
        && !plan.metadata_only
        && plan
            .files
            .iter()
            .any(|f| files.get(f).is_some_and(|&i| entries[i].fmt == 1))
    {
        warnings.push(Warning::new(
            WarningCode::CueUnsupportedTarget,
            format!(
                "{label}: a cue on an MP3 file is not enabled yet (seek-landing measurement pending); the files stay plain"
            ),
        ));
        return false;
    }
    for w in &plan.warnings {
        warnings.push(Warning::new(
            WarningCode::CueFallback,
            format!("{label}: {w}"),
        ));
    }
    for f in &plan.files {
        claimed.insert(f.clone());
        let idx = files[f];
        let inf = infos.get(f).and_then(|x| *x);
        let total = inf.map_or(0, |i| i.total);
        let rate = inf.map_or(0, |i| i.rate);
        replacements.insert(idx, cue_entries(&entries[idx], &plan, total, rate));
    }
    true
}

// ------------------------------------------------------------------ rewrite_cue (matching sync_media.py)

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RewriteResult {
    /// `Some(utf8_bytes)` when at least one `FILE` line changed; `None` means copy source byte-for-byte.
    pub bytes: Option<Vec<u8>>,
    /// How many `FILE` lines were renamed.
    pub changed: usize,
    pub warnings: Vec<String>,
}

fn split_lines_keepends(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            if bytes.get(i + 1) == Some(&b'\n') {
                out.push(&text[start..i + 2]);
                i += 2;
            } else {
                out.push(&text[start..i + 1]);
                i += 1;
            }
            start = i;
        } else if bytes[i] == b'\n' {
            out.push(&text[start..i + 1]);
            i += 1;
            start = i;
        } else {
            i += 1;
        }
    }
    if start < bytes.len() {
        out.push(&text[start..]);
    }
    out
}

fn match_file_line(ln: &str) -> Option<(&str, &str, &str)> {
    let mut body = ln;
    let ending = if let Some(stripped) = ln.strip_suffix("\r\n") {
        body = stripped;
        "\r\n"
    } else if let Some(stripped) = ln.strip_suffix('\n') {
        body = stripped;
        "\n"
    } else if let Some(stripped) = ln.strip_suffix('\r') {
        body = stripped;
        "\r"
    } else {
        ""
    };
    let trimmed_start = body.trim_start();
    if !trimmed_start
        .get(..4)
        .is_some_and(|s| s.eq_ignore_ascii_case("FILE"))
    {
        return None;
    }
    let after_kw = &trimmed_start[4..];
    let after_ws = after_kw.trim_start();
    if after_ws.len() == after_kw.len() {
        return None;
    }
    let prefix_len = body.len() - after_ws.len();
    Some((&body[..prefix_len], after_ws, ending))
}

/// Rewrites `FILE` lines in `data` so renamed/converted audio files still match on the Pocket card.
/// Fix #1: uses `single_file` + `cue_stem` consistently with `plan_cue`.
pub fn rewrite_cue(
    data: &[u8],
    cue_stem: Option<&str>,
    audio_orig: &[String],
    to_card: &dyn Fn(&str) -> String,
) -> RewriteResult {
    let (text, enc) = decode_cue_bytes(data);
    let lines = split_lines_keepends(&text);
    let file_line_count = lines
        .iter()
        .filter(|ln| match_file_line(ln).is_some())
        .count();
    let single_file = file_line_count == 1;

    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut changed_lines = 0usize;
    let mut warnings = Vec::new();

    for ln in lines {
        let Some((prefix, rest, ending)) = match_file_line(ln) else {
            out.push_str(ln);
            continue;
        };
        let (name, typ) = file_arg(rest);
        let (status, entry) = resolve_file(&name, audio_orig, cue_stem, single_file);
        if status != ResolveStatus::Ok {
            let reason = if status == ResolveStatus::Unsupported {
                "is not a .flac or .mp3"
            } else {
                "is not in the folder"
            };
            warnings.push(format!(
                "FILE {name:?}: {reason}; the library builder leaves a cue on it unused"
            ));
            out.push_str(ln);
            continue;
        }
        let new = to_card(&entry);
        if new == entry {
            out.push_str(ln);
            continue;
        }
        changed = true;
        changed_lines += 1;
        out.push_str(prefix);
        out.push('"');
        out.push_str(&new);
        out.push('"');
        if !typ.is_empty() {
            out.push(' ');
            out.push_str(&typ);
        }
        out.push_str(ending);
    }

    if !changed {
        return RewriteResult {
            bytes: None,
            changed: 0,
            warnings,
        };
    }

    let mut bytes = if enc.had_bom_or_utf16() {
        b"\xEF\xBB\xBF".to_vec()
    } else {
        Vec::new()
    };
    bytes.extend_from_slice(out.as_bytes());
    RewriteResult {
        bytes: Some(bytes),
        changed: changed_lines,
        warnings,
    }
}

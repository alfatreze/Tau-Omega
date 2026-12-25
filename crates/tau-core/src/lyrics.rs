//! The words of the songs: `tau-lyrics.bin`, one file beside the library, which the LYRICS meter of TAU 0.9 shows.
//!
//! Written from Tau Alpha's `LYRICS_FILE.md` (version 1) and checked byte for byte against its example files in `testdata/lyrics`.
//! The words come only from what is on the card: `<name>.lrc`, then `<name>.txt`, next to a song, then the song's own tag. Nothing
//! is downloaded.
//!
//! [`write_for_library`] runs after every write of the library index. It does nothing on a card without TAU 0.9, leaves a file alone
//! when no words are found, and never undoes the library when it fails.

use crate::{Index, TF_CUE, parse, sync, track_path, user_state};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

pub const FILE_NAME: &str = "tau-lyrics.bin";
const TEMP: &str = ".tau-lyrics.bin.tmp";
const PREVIOUS: &str = ".tau-lyrics.bin.prev";

const TIMED: u16 = 1;
const HEADER: usize = 16;
const MAX_ENTRIES: usize = 16_384;
/// Limits for one song.
const MAX_WORDS: usize = 16_384;
const MAX_LINES: usize = 400;
const MAX_LINE: usize = 120;
/// How much of a text file is read, and the largest tag.
const MAX_TEXT: u64 = 1 << 17;
const MAX_TAG: u64 = 1 << 24;

/// The words found for a library.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lyrics {
    /// The file as it should be; empty when no song has words.
    pub file: Vec<u8>,
    pub timed: usize,
    pub plain: usize,
    /// Songs whose words use letters the Pocket cannot show.
    pub unshowable: Vec<String>,
}

/// When a line starts, in milliseconds (0 when the words have no times), and the line.
type Line = (u32, String);

/// Whether a core on this card shows lyrics (TAU 0.9). It is known by its slot for the player's own data; the version number of a test
/// build does not say it.
pub fn wanted(media_root: &Path) -> bool {
    let Some(card) = media_root.ancestors().nth(3) else {
        return false;
    };
    fs::read_dir(card.join("Cores"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|core| user_state::core_uses_it(&core.path()))
}

/// Whether the words on the card are not those the library should have.
pub fn needs_write(media_root: &Path) -> bool {
    wanted(media_root)
        && library(media_root).is_some_and(|ix| differs(media_root, &collect(media_root, &ix)))
}

/// What the user should know after a write, in plain sentences.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    pub failed: Option<String>,
    pub left_out: Option<String>,
}

/// Writes the lyrics of the library that is on the card now.
pub fn write_for_library(media_root: &Path) -> Notes {
    let mut notes = Notes::default();
    if !wanted(media_root) {
        return notes;
    }
    let Some(ix) = library(media_root) else {
        return notes;
    };
    let found = collect(media_root, &ix);
    if differs(media_root, &found)
        && let Err(why) = put(media_root, &found.file)
    {
        notes.failed = Some(format!(
            "The library is fine, but the lyrics could not be written: {why}. Refresh the library to try again."
        ));
    }
    if !found.unshowable.is_empty() {
        let n = found.unshowable.len();
        notes.left_out = Some(format!(
            "The lyrics of {} use letters the Pocket cannot show, so they were left out: {}{}",
            if n == 1 {
                "one song".into()
            } else {
                format!("{n} songs")
            },
            found.unshowable[..n.min(3)].join(", "),
            if n > 3 { " and more." } else { "." }
        ));
    }
    notes
}

fn library(media_root: &Path) -> Option<Index> {
    parse(&fs::read(media_root.join(sync::LIVE_INDEX)).ok()?).ok()
}

/// With no words found, a file that is there stays: it may come from another tool.
fn differs(media_root: &Path, found: &Lyrics) -> bool {
    !found.file.is_empty()
        && fs::read(media_root.join(FILE_NAME)).ok().as_deref() != Some(&found.file[..])
}

fn put(media_root: &Path, data: &[u8]) -> Result<(), String> {
    let temp = media_root.join(TEMP);
    let done = sync::write_durable(&temp, data)
        .map_err(|e| e.message)
        .and_then(|()| match sync::read_back_bytes(&temp) {
            Ok(back) if back == data => Ok(()),
            Ok(_) => Err("the file did not read back the same".into()),
            Err(e) => Err(e.to_string()),
        })
        .and_then(|()| {
            sync::swap_in_file(&temp, &media_root.join(FILE_NAME), PREVIOUS).map_err(|e| e.message)
        });
    if done.is_err() {
        let _ = fs::remove_file(&temp);
    }
    done
}

/// Looks for the words of every song of `ix`, whose files are under `media_root`.
pub fn collect(media_root: &Path, ix: &Index) -> Lyrics {
    let mut out = Lyrics::default();
    let Ok(keys) = user_state::index_keys(ix) else {
        return out;
    };
    let root = crate::string_at(ix, ix.root).unwrap_or_default();
    let mut entries: BTreeMap<u64, (u16, Vec<u8>)> = BTreeMap::new();
    let mut times: BTreeMap<u64, usize> = BTreeMap::new();
    for (id, key) in (0..ix.counts.tracks).zip(keys) {
        // One text for a whole cue sheet cannot be shared out over its tracks.
        if ix.track_flags(id) & TF_CUE != 0 {
            continue;
        }
        *times.entry(key).or_default() += 1;
        let Ok(path) = track_path(ix, id) else {
            continue;
        };
        let rel = path.strip_prefix(root.as_str()).unwrap_or(&path);
        let text = text_of(&media_root.join(rel));
        if text.trim().is_empty() {
            continue;
        }
        let (timed, lines) = read_lines(&text);
        match stored(&lines) {
            Some(words) => {
                entries.insert(key, (if timed { TIMED } else { 0 }, words));
            }
            None => out.unshowable.push(rel.to_string()),
        }
    }
    // With two songs on one key the player could not tell which is meant.
    entries.retain(|key, _| times[key] == 1);
    while entries.len() > MAX_ENTRIES {
        entries.pop_last();
    }
    out.timed = entries.values().filter(|(f, _)| f & TIMED != 0).count();
    out.plain = entries.len() - out.timed;
    if !entries.is_empty() {
        out.file = pack(&entries);
    }
    out
}

fn pack(entries: &BTreeMap<u64, (u16, Vec<u8>)>) -> Vec<u8> {
    let words = HEADER + 16 * entries.len();
    let size = words + entries.values().map(|(_, w)| w.len()).sum::<usize>();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"TLYR");
    out.extend_from_slice(&[1, 0, 0, 0]);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend_from_slice(&(size as u32).to_le_bytes());
    let mut at = words;
    for (key, (flags, w)) in entries {
        out.extend_from_slice(&key.to_le_bytes()[..6]);
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(at as u32).to_le_bytes());
        out.extend_from_slice(&(w.len() as u32).to_le_bytes());
        at += w.len();
    }
    for (_, w) in entries.values() {
        out.extend_from_slice(w);
    }
    out
}

/// A line in the Pocket's font (Latin-1), and how many characters it has no letter for.
fn in_font(line: &str) -> (Vec<u8>, usize) {
    let (mut out, mut lost) = (Vec::with_capacity(line.len()), 0);
    for c in line.nfc() {
        let plain = match c {
            ' '..='~' | '\u{a0}'..='\u{ff}' => {
                out.push(c as u8);
                continue;
            }
            '\t' | '\u{2009}' | '\u{202f}' | '\u{3000}' => " ",
            '\u{2018}'..='\u{201a}' | '\u{2032}' => "'",
            '\u{201c}'..='\u{201e}' => "\"",
            '\u{2013}' | '\u{2014}' | '\u{2212}' | '\u{2022}' => "-",
            '\u{2026}' => "...",
            '\u{152}' => "OE",
            '\u{153}' => "oe",
            '\u{200b}' | '\u{feff}' => "",
            _ if c.is_control() || canonical_combining_class(c) != 0 => "",
            _ => {
                let base: String = c
                    .nfkd()
                    .filter(|b| canonical_combining_class(*b) == 0)
                    .collect();
                if base.is_empty() || !base.chars().all(|b| (' '..='~').contains(&b)) {
                    out.push(b'?');
                    lost += 1;
                } else {
                    out.extend_from_slice(base.as_bytes());
                }
                continue;
            }
        };
        out.extend_from_slice(plain.as_bytes());
    }
    (out, lost)
}

/// The lines as the file holds them. `None` when there is nothing to show, or when more than 30% is outside the font.
fn stored(lines: &[Line]) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let (mut count, mut total, mut lost) = (0, 0, 0);
    for (ms, line) in lines {
        let (bytes, missing) = in_font(line);
        total += bytes.len();
        lost += missing;
        let mut rest = &bytes[..];
        loop {
            let len = if rest.len() <= MAX_LINE {
                rest.len()
            } else {
                // At the last space that fits, else in the word.
                (1..=MAX_LINE)
                    .rev()
                    .find(|i| rest[*i] == b' ')
                    .unwrap_or(MAX_LINE)
            };
            if count == MAX_LINES || out.len() + 5 + len > MAX_WORDS {
                break;
            }
            out.extend_from_slice(&ms.to_le_bytes());
            out.push(len as u8);
            out.extend_from_slice(&rest[..len]);
            count += 1;
            rest = &rest[len..];
            while let Some(after) = rest.strip_prefix(b" ") {
                rest = after;
            }
            if rest.is_empty() {
                break;
            }
        }
    }
    (total > 0 && lost * 10 <= total * 3).then_some(out)
}

/// Between one and `most` digits at the start of `s`, and the rest.
fn number(s: &str, most: usize) -> Option<(i64, usize, &str)> {
    let n = s.bytes().take(most).take_while(u8::is_ascii_digit).count();
    let (digits, rest) = s.split_at(n);
    Some((digits.parse().ok()?, n, rest))
}

/// `[mm:ss.xxx]` (or with other brackets) at the start of `s`: the time in milliseconds, and the rest.
fn stamp(s: &str, open: char, close: char) -> Option<(i64, &str)> {
    let (minutes, _, s) = number(s.strip_prefix(open)?, 3)?;
    let (seconds, _, s) = number(s.strip_prefix(':')?, 2)?;
    let (part, s) = match s.strip_prefix(['.', ':']) {
        Some(s) => {
            let (n, digits, s) = number(s, 3)?;
            (n * [100, 10, 1][digits - 1], s)
        }
        None => (0, s),
    };
    Some((
        minutes * 60_000 + seconds * 1000 + part,
        s.strip_prefix(close)?,
    ))
}

fn without_word_stamps(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if let Some((_, after)) = stamp(rest, '<', '>') {
            rest = after;
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// The number of an `[offset:N]` line.
fn offset(line: &str) -> Option<i64> {
    let s = line.trim_start().strip_prefix('[')?;
    let (name, s) = s.split_once(':')?;
    if !name.eq_ignore_ascii_case("offset") {
        return None;
    }
    let s = s.trim_start();
    let (sign, s) = match s.strip_prefix('-') {
        Some(s) => (-1, s),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    let (n, _, s) = number(s, 9)?;
    s.trim_start().starts_with(']').then_some(sign * n)
}

/// `[ar:Someone]` and the like: about the song, not in it.
fn about_the_song(line: &str) -> bool {
    line.trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .and_then(|s| s.split_once(':'))
        .is_some_and(|(name, _)| {
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'#')
        })
}

/// Reads LRC or plain text. A text with any time in it is timed, and its lines without one are left out.
fn read_lines(text: &str) -> (bool, Vec<Line>) {
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut sooner = 0;
    let mut timed: Vec<(i64, String)> = Vec::new();
    let mut plain: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if let Some(n) = offset(line) {
            sooner = n;
            continue;
        }
        let (mut times, mut rest) = (Vec::new(), line);
        while let Some((ms, after)) = stamp(rest.trim_start(), '[', ']') {
            times.push(ms);
            rest = after;
        }
        if !times.is_empty() {
            let words = without_word_stamps(rest).trim().to_string();
            timed.extend(times.into_iter().map(|ms| (ms, words.clone())));
        } else if !about_the_song(line) {
            plain.push(line.trim());
        }
    }
    if !timed.is_empty() {
        let mut lines: Vec<Line> = timed
            .into_iter()
            .map(|(ms, words)| {
                let ms = (ms - sooner).max(0);
                (u32::try_from(ms).unwrap_or(u32::MAX), words)
            })
            .collect();
        // Stable: lines at the same moment stay in the order of the file.
        lines.sort_by_key(|(ms, _)| *ms);
        return (true, lines);
    }
    let text = |line: &&str| !line.is_empty();
    let lines = match (plain.iter().position(text), plain.iter().rposition(text)) {
        (Some(first), Some(last)) => &plain[first..=last],
        _ => &[],
    };
    (false, lines.iter().map(|l| (0, (*l).to_string())).collect())
}

/// The lyrics file next to a song.
pub fn file_beside(audio: &Path) -> Option<PathBuf> {
    ["lrc", "LRC", "txt"]
        .iter()
        .map(|ext| audio.with_extension(ext))
        .find(|p| p.is_file())
}

/// The text that belongs to a song, empty when it has none.
fn text_of(audio: &Path) -> String {
    if let Some(file) = file_beside(audio).and_then(|p| fs::File::open(p).ok()) {
        let mut bytes = Vec::new();
        if file.take(MAX_TEXT).read_to_end(&mut bytes).is_ok() {
            return decode_text(&bytes);
        }
    }
    let kind = audio
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    match kind.as_deref() {
        Some("mp3") => mp3_tag(audio),
        Some("flac") => flac_tag(audio),
        _ => None,
    }
    .unwrap_or_default()
}

fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        return utf16_marked(bytes);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|b| windows_1252(*b)).collect(),
    }
}

/// UTF-16 with a byte order mark; without one, little-endian.
fn utf16_marked(bytes: &[u8]) -> String {
    match bytes {
        [0xfe, 0xff, text @ ..] => utf16(text, u16::from_be_bytes),
        [0xff, 0xfe, text @ ..] => utf16(text, u16::from_le_bytes),
        text => utf16(text, u16::from_le_bytes),
    }
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| unit(*b)).collect();
    String::from_utf16_lossy(&units)
}

/// Old Windows text files.
fn windows_1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž',
        '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{fffd}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

/// The first `USLT` frame of an ID3v2.3 or v2.4 tag. The other frames (a cover can be megabytes) are stepped over.
fn mp3_tag(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut head = [0; 10];
    f.read_exact(&mut head).ok()?;
    let version = head[3];
    if &head[..3] != b"ID3" || !matches!(version, 3 | 4) || head[5] & 0x80 != 0 {
        return None;
    }
    let seven_bits = |b: &[u8]| b.iter().fold(0u64, |n, x| n << 7 | u64::from(x & 0x7f));
    let eight_bits = |b: &[u8]| b.iter().fold(0u64, |n, x| n << 8 | u64::from(*x));
    let size = |b: &[u8]| {
        if version == 3 {
            eight_bits(b)
        } else {
            seven_bits(b)
        }
    };
    let end = 10 + seven_bits(&head[6..10]).min(MAX_TAG);
    let mut at = 10;
    if head[5] & 0x40 != 0 {
        // An extended header; the size of a v2.3 one leaves out its own four bytes.
        let mut b = [0; 4];
        f.read_exact(&mut b).ok()?;
        at += size(&b) + if version == 3 { 4 } else { 0 };
    }
    while at + 10 <= end {
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut head).ok()?;
        if head[0] == 0 {
            return None;
        }
        let len = size(&head[4..8]);
        at += 10 + len;
        // Compressed or encrypted frames are not read.
        if &head[..4] != b"USLT" || len < 5 || head[9] != 0 {
            continue;
        }
        let mut body = Vec::new();
        (&mut f)
            .take(len.min(MAX_TAG))
            .read_to_end(&mut body)
            .ok()?;
        // Encoding, three letters of language, a description up to its zero, then the words.
        let (encoding, rest) = (*body.first()?, body.get(4..)?);
        let words = match encoding {
            1 | 2 => {
                let zero = rest.as_chunks::<2>().0.iter().position(|b| *b == [0, 0])?;
                let words = &rest[2 * zero + 2..];
                if encoding == 1 {
                    utf16_marked(words)
                } else {
                    utf16(words, u16::from_be_bytes)
                }
            }
            _ => {
                let zero = rest.iter().position(|b| *b == 0)?;
                let words = &rest[zero + 1..];
                if encoding == 3 {
                    String::from_utf8_lossy(words).into_owned()
                } else {
                    words.iter().map(|b| char::from(*b)).collect()
                }
            }
        };
        return Some(words.trim_end_matches('\0').to_string());
    }
    None
}

/// The `LYRICS` or `UNSYNCEDLYRICS` comment of a FLAC file.
fn flac_tag(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut head = [0; 4];
    f.read_exact(&mut head).ok()?;
    if &head != b"fLaC" {
        return None;
    }
    loop {
        f.read_exact(&mut head).ok()?;
        let len = u32::from_be_bytes([0, head[1], head[2], head[3]]);
        if head[0] & 0x7f == 4 {
            let mut block = Vec::new();
            f.take(u64::from(len)).read_to_end(&mut block).ok()?;
            return comment(&block);
        }
        if head[0] & 0x80 != 0 {
            return None;
        }
        f.seek(SeekFrom::Current(i64::from(len))).ok()?;
    }
}

fn comment(block: &[u8]) -> Option<String> {
    fn size<'a>(b: &mut &'a [u8]) -> Option<usize> {
        let (n, rest): (&'a [u8; 4], &'a [u8]) = b.split_first_chunk()?;
        *b = rest;
        Some(u32::from_le_bytes(*n) as usize)
    }
    let mut b = block;
    let vendor = size(&mut b)?;
    b = b.get(vendor..)?;
    for _ in 0..size(&mut b)? {
        let len = size(&mut b)?;
        let text = String::from_utf8_lossy(&b[..len.min(b.len())]).into_owned();
        b = b.get(len..).unwrap_or_default();
        if let Some((name, words)) = text.split_once('=')
            && (name.eq_ignore_ascii_case("LYRICS") || name.eq_ignore_ascii_case("UNSYNCEDLYRICS"))
            && !words.trim().is_empty()
        {
            return Some(words.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests;

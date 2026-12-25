//! Split out of the parent module unchanged (see the parent's docs).

use super::*;

#[derive(Debug, Clone)]
pub struct Index {
    pub data: Vec<u8>,
    pub format_version: u16,
    pub min_reader_version: u16,
    pub flags: u32,
    pub build_id: u32,
    pub counts: Counts,
    pub sections: BTreeMap<String, (usize, usize)>,
    pub root: u32,
    /// Offset of the `TMRK` extension section (header bytes `120..124`, 0 when absent).
    pub ext_off: u32,
    /// Byte offset in `data` of the first 8-byte mark record (`n_tracks` records), when `TMRK` is present.
    pub marks_off: Option<usize>,
    /// Byte offset in `data` of the first 8-byte chapter record (`chapter_count` records), when `TMRK` is present.
    pub chapters_off: Option<usize>,
    pub chapter_count: u16,
    /// Byte offset in `data` of the optional `TSEK` section header (spec section 18), when present.
    pub seek_off: Option<usize>,
    pub seek_files: u32,
    pub seek_entries: u32,
}

impl Index {
    /// A string-pool entry as display text (Latin-1), for the title, artist and chapter text the index shows.
    pub fn pool_text(&self, offset: u32) -> Result<String, TauError> {
        latin1_at(self, offset)
    }

    pub fn track_flags(&self, id: u16) -> u8 {
        if id >= self.counts.tracks {
            return 0;
        }
        let tracks = self.sections["tracks"].0;
        self.data[tracks + id as usize * 16 + 15]
    }

    pub fn track_mark(&self, id: u16) -> Option<(u32, u32)> {
        let marks = self.marks_off?;
        if id >= self.counts.tracks {
            return None;
        }
        let at = marks + id as usize * 8;
        Some((u32_at(&self.data, at), u32_at(&self.data, at + 4)))
    }

    pub fn track_chapters(&self, id: u16) -> Result<Vec<(u32, String)>, TauError> {
        if id >= self.counts.tracks {
            return Err(TauError::e(ErrorCode::IndexRecordRange, "track id"));
        }
        if self.track_flags(id) & TF_CHAP == 0 {
            return Ok(Vec::new());
        }
        let (Some(marks), Some(chaps)) = (self.marks_off, self.chapters_off) else {
            return Ok(Vec::new());
        };
        let at = marks + id as usize * 8;
        let first = u32_at(&self.data, at) as usize;
        let count = u32_at(&self.data, at + 4) as usize;
        let mut out = Vec::with_capacity(count);
        for k in 0..count {
            let rec = chaps + (first + k) * 8;
            let start = u32_at(&self.data, rec);
            let title_off = u32_at(&self.data, rec + 4);
            let title = latin1_at(self, title_off)?;
            out.push((start, title));
        }
        Ok(out)
    }

    pub fn cue_track_count(&self) -> usize {
        let tracks = self.sections["tracks"].0;
        (0..self.counts.tracks as usize)
            .filter(|&i| self.data[tracks + i * 16 + 15] & TF_CUE != 0)
            .count()
    }

    pub fn chaptered_track_count(&self) -> usize {
        let tracks = self.sections["tracks"].0;
        (0..self.counts.tracks as usize)
            .filter(|&i| self.data[tracks + i * 16 + 15] & TF_CHAP != 0)
            .count()
    }

    pub fn seek_track_count(&self) -> usize {
        self.seek_files as usize
    }

    pub fn seek_entry_count(&self) -> usize {
        self.seek_entries as usize
    }

    /// Binary-searches the optional `TSEK` directory for `id` and returns its `(byte_off, frame_idx)` entries.
    pub fn track_seek(&self, id: u16) -> Option<Vec<(u32, u32)>> {
        let sk = self.seek_off?;
        let n_files = self.seek_files as usize;
        let dirs = sk + 16;
        let ents = dirs + n_files * 8;
        let (mut lo, mut hi) = (0usize, n_files);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let t = u16_at(&self.data, dirs + mid * 8);
            match t.cmp(&id) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    let count = u16_at(&self.data, dirs + mid * 8 + 2) as usize;
                    let first = u32_at(&self.data, dirs + mid * 8 + 4) as usize;
                    let mut out = Vec::with_capacity(count);
                    for k in 0..count {
                        let rec = ents + (first + k) * 8;
                        out.push((u32_at(&self.data, rec), u32_at(&self.data, rec + 4)));
                    }
                    return Some(out);
                }
            }
        }
        None
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Counts {
    pub artists: u16,
    pub albums: u16,
    pub tracks: u16,
    pub playlists: u16,
}
pub(super) fn u16_at(data: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(data[off..off + 2].try_into().unwrap())
}
pub(super) fn u32_at(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(data[off..off + 4].try_into().unwrap())
}

/// Parses using the same validation order and E-codes as the firmware loader.
pub fn parse(data: impl AsRef<[u8]>) -> Result<Index, TauError> {
    let data = data.as_ref();
    if data.len() < HEADER {
        return Err(TauError::e(ErrorCode::IndexHeader, "shorter than header"));
    }
    let format_version = u16_at(data, 4);
    let min_reader_version = u16_at(data, 6);
    if u32_at(data, 0) != MAGIC
        || min_reader_version > LIB_VERSION_MAX
        || u32_at(data, 8) != HEADER as u32
        || crc32(&data[..124]) != u32_at(data, 124)
    {
        return Err(TauError::e(ErrorCode::IndexHeader, "bad header"));
    }
    if u32_at(data, 20) as usize != data.len() {
        return Err(TauError::e(
            ErrorCode::IndexSize,
            "size differs from header",
        ));
    }
    if crc32(&data[HEADER..]) != u32_at(data, 24) {
        return Err(TauError::e(ErrorCode::IndexBodyCrc, "body CRC"));
    }
    let counts = Counts {
        artists: u16_at(data, 32),
        albums: u16_at(data, 34),
        tracks: u16_at(data, 36),
        playlists: u16_at(data, 38),
    };
    if counts.tracks as usize > MAX_TRACKS
        || counts.albums as usize > MAX_ALBUMS
        || counts.artists as usize > MAX_ARTISTS
        || counts.playlists as usize > MAX_PLAYLISTS
        || data.len() > MAX_FILE
    {
        return Err(TauError::e(ErrorCode::IndexCapExceeded, "count above cap"));
    }
    let mut sections = BTreeMap::new();
    for (i, name) in SECTIONS.iter().enumerate() {
        let (off, len) = (
            u32_at(data, 48 + i * 8) as usize,
            u32_at(data, 52 + i * 8) as usize,
        );
        if off % 16 != 0 || off < HEADER || off.checked_add(len).is_none_or(|end| end > data.len())
        {
            return Err(TauError::e(
                ErrorCode::IndexSectionRange,
                format!("section {name} out of range"),
            ));
        }
        sections.insert((*name).to_string(), (off, len));
    }
    for (name, want) in [
        ("artists", counts.artists as usize * 8),
        ("albums", counts.albums as usize * 20),
        ("tracks", counts.tracks as usize * 16),
        ("album_by_title", counts.albums as usize * 2),
        ("track_by_title", counts.tracks as usize * 2),
        ("letters", 162),
    ] {
        if sections[name].1 != want {
            return Err(TauError::e(
                ErrorCode::IndexSectionRange,
                format!("section {name} length"),
            ));
        }
    }
    if sections["strings"].1 > MAX_STRINGS {
        return Err(TauError::e(ErrorCode::IndexCapExceeded, "string cap"));
    }
    let raw_ext_off = u32_at(data, 120);
    let ext_off = if format_version >= 2 { raw_ext_off } else { 0 };
    let (marks_off, chapters_off, chapter_count, seek_cand) = if ext_off != 0 {
        let eo = ext_off as usize;
        if !eo.is_multiple_of(16)
            || eo < HEADER
            || eo.checked_add(16).is_none_or(|end| end > data.len())
        {
            return Err(TauError::e(
                ErrorCode::IndexSectionRange,
                "marks section out of range",
            ));
        }
        let magic = u32_at(data, eo);
        let sec_ver = u16_at(data, eo + 4);
        let rec_size = u16_at(data, eo + 6);
        let n_marks = u32_at(data, eo + 8);
        let n_chapters = u32_at(data, eo + 12);
        if magic != TMRK_MAGIC || sec_ver != 1 || rec_size != 8 || n_marks != counts.tracks as u32 {
            return Err(TauError::e(
                ErrorCode::IndexSectionRange,
                "bad marks header",
            ));
        }
        if n_chapters as usize > MAX_CHAPTERS {
            return Err(TauError::e(
                ErrorCode::IndexCapExceeded,
                "chapter count above cap",
            ));
        }
        let total_records = (n_marks as usize).checked_add(n_chapters as usize);
        let body_bytes = total_records.and_then(|n| n.checked_mul(8));
        if body_bytes
            .and_then(|b| eo.checked_add(16 + b))
            .is_none_or(|end| end > data.len())
        {
            return Err(TauError::e(
                ErrorCode::IndexSectionRange,
                "marks section truncated",
            ));
        }
        let mk = eo + 16;
        let ch = mk + n_marks as usize * 8;
        let after = (eo + 16 + 8 * (n_marks as usize + n_chapters as usize) + 15) & !15;
        (Some(mk), Some(ch), n_chapters as u16, after)
    } else {
        (None, None, 0, raw_ext_off as usize)
    };
    let (seek_off, seek_files, seek_entries) = if seek_cand != 0
        && seek_cand + 4 <= data.len()
        && u32_at(data, seek_cand) == crate::seek::MAGIC
    {
        if !seek_cand.is_multiple_of(16)
            || seek_cand < HEADER
            || seek_cand.checked_add(16).is_none_or(|end| end > data.len())
        {
            return Err(TauError::e(
                ErrorCode::IndexSectionRange,
                "seek section out of range",
            ));
        }
        let sec_ver = u16_at(data, seek_cand + 4);
        let rec_size = u16_at(data, seek_cand + 6);
        let n_files = u32_at(data, seek_cand + 8);
        let n_entries = u32_at(data, seek_cand + 12);
        if sec_ver != 1 || rec_size != 8 || n_files > counts.tracks as u32 {
            return Err(TauError::e(ErrorCode::IndexSectionRange, "bad seek header"));
        }
        if n_entries as usize > crate::seek::MAX_ENTRIES {
            return Err(TauError::e(
                ErrorCode::IndexCapExceeded,
                "seek entry count above cap",
            ));
        }
        let body_bytes = (n_files as usize)
            .checked_add(n_entries as usize)
            .and_then(|n| n.checked_mul(8));
        if body_bytes
            .and_then(|b| seek_cand.checked_add(16 + b))
            .is_none_or(|end| end > data.len())
        {
            return Err(TauError::e(
                ErrorCode::IndexSectionRange,
                "seek section truncated",
            ));
        }
        let dirs = seek_cand + 16;
        let ents = dirs + n_files as usize * 8;
        let mut prev_track: Option<u16> = None;
        for i in 0..n_files as usize {
            let d_at = dirs + i * 8;
            let t = u16_at(data, d_at);
            let count = u16_at(data, d_at + 2);
            let first = u32_at(data, d_at + 4);
            if prev_track.is_some_and(|p| t <= p)
                || t >= counts.tracks
                || count == 0
                || first
                    .checked_add(u32::from(count))
                    .is_none_or(|end| end > n_entries)
            {
                return Err(TauError::e(
                    ErrorCode::IndexRecordRange,
                    "invalid seek directory record",
                ));
            }
            prev_track = Some(t);
            let mut prev_pair: Option<(u32, u32)> = None;
            for k in 0..count as usize {
                let e_at = ents + (first as usize + k) * 8;
                let byte_off = u32_at(data, e_at);
                let frame_idx = u32_at(data, e_at + 4);
                if prev_pair.is_some_and(|(pb, pf)| byte_off <= pb || frame_idx <= pf) {
                    return Err(TauError::e(
                        ErrorCode::IndexRecordRange,
                        "seek entries do not strictly increase",
                    ));
                }
                prev_pair = Some((byte_off, frame_idx));
            }
        }
        (Some(seek_cand), n_files, n_entries)
    } else {
        (None, 0, 0)
    };
    let ix = Index {
        data: data.to_vec(),
        format_version,
        min_reader_version,
        flags: u32_at(data, 12),
        build_id: u32_at(data, 16),
        counts,
        sections,
        root: u32_at(data, 40),
        ext_off,
        marks_off,
        chapters_off,
        chapter_count,
        seek_off,
        seek_files,
        seek_entries,
    };
    walk(&ix)?;
    Ok(ix)
}
/// A pool string as a path piece: the index stores folder and file names as
/// code page 437 bytes (the root and every name are plain ASCII or cp437).
pub(super) fn string_at(ix: &Index, offset: u32) -> Result<String, TauError> {
    let (off, len) = ix.sections["strings"];
    let start = off + offset as usize;
    if offset as usize >= len {
        return Err(TauError::e(ErrorCode::IndexRecordRange, "string offset"));
    }
    let bytes = &ix.data[start..off + len];
    let end = bytes.iter().position(|x| *x == 0).unwrap_or(bytes.len());
    Ok(crate::card_name::from_cp437(&bytes[..end]))
}

/// Display text from the string pool (Latin-1, matching chapter titles and track display text).
pub(super) fn latin1_at(ix: &Index, offset: u32) -> Result<String, TauError> {
    let (off, len) = ix.sections["strings"];
    let start = off + offset as usize;
    if offset as usize >= len {
        return Err(TauError::e(ErrorCode::IndexRecordRange, "string offset"));
    }
    let bytes = &ix.data[start..off + len];
    let end = bytes.iter().position(|x| *x == 0).unwrap_or(bytes.len());
    Ok(bytes[..end].iter().map(|&b| char::from(b)).collect())
}

pub(super) fn walk(ix: &Index) -> Result<(), TauError> {
    let strings = ix.sections["strings"].1;
    if ix.root as usize >= strings {
        return Err(TauError::e(ErrorCode::IndexRecordRange, "root string"));
    }
    let (tracks, _) = ix.sections["tracks"];
    let mut next_chap = 0u32;
    let n_chapters = u32::from(ix.chapter_count);
    for i in 0..ix.counts.tracks as usize {
        let r = tracks + i * 16;
        if (i < 256 || i.is_multiple_of(64))
            && (u32_at(&ix.data, r) as usize >= strings
                || u32_at(&ix.data, r + 4) as usize >= strings
                || u16_at(&ix.data, r + 12) >= ix.counts.albums)
        {
            return Err(TauError::e(ErrorCode::IndexRecordRange, "track record"));
        }
        let fl = ix.data[r + 15] & (TF_CUE | TF_CHAP);
        if fl == 0 {
            continue;
        }
        if fl == (TF_CUE | TF_CHAP) || ix.marks_off.is_none() {
            return Err(TauError::e(
                ErrorCode::IndexRecordRange,
                "track flags without marks section",
            ));
        }
        let marks_off = ix.marks_off.unwrap();
        let m = marks_off + i * 8;
        let (a, b) = (u32_at(&ix.data, m), u32_at(&ix.data, m + 4));
        if fl == TF_CUE {
            if b != 0 && b <= a {
                return Err(TauError::e(ErrorCode::IndexRecordRange, "cue mark range"));
            }
        } else {
            let ch_off = ix.chapters_off.unwrap();
            if b == 0 || a != next_chap || a.checked_add(b).is_none_or(|e| e > n_chapters) {
                return Err(TauError::e(
                    ErrorCode::IndexRecordRange,
                    "chapter run invalid",
                ));
            }
            let mut prev_start = 0u32;
            for k in 0..b {
                let rec = ch_off + (a + k) as usize * 8;
                let c_start = u32_at(&ix.data, rec);
                if k > 0 && c_start <= prev_start {
                    return Err(TauError::e(
                        ErrorCode::IndexRecordRange,
                        "chapter starts do not increase",
                    ));
                }
                prev_start = c_start;
            }
            next_chap += b;
        }
    }
    if let Some(ch_off) = ix.chapters_off {
        if next_chap != n_chapters {
            return Err(TauError::e(
                ErrorCode::IndexRecordRange,
                "unused trailing chapters",
            ));
        }
        for k in 0..n_chapters as usize {
            let rec = ch_off + k * 8;
            if u32_at(&ix.data, rec + 4) as usize >= strings {
                return Err(TauError::e(
                    ErrorCode::IndexRecordRange,
                    "chapter title offset",
                ));
            }
        }
    }
    let (albums, _) = ix.sections["albums"];
    for i in 0..ix.counts.albums as usize {
        let r = albums + i * 20;
        if u32_at(&ix.data, r) as usize >= strings
            || u32_at(&ix.data, r + 4) as usize >= strings
            || u16_at(&ix.data, r + 8) >= ix.counts.artists
            || usize::from(u16_at(&ix.data, r + 12)) + usize::from(u16_at(&ix.data, r + 14))
                > ix.counts.tracks as usize
        {
            return Err(TauError::e(ErrorCode::IndexRecordRange, "album record"));
        }
    }
    let (lists, len) = ix.sections["playlists"];
    if len < 8 * ix.counts.playlists as usize
        || !(len - 8 * ix.counts.playlists as usize).is_multiple_of(2)
    {
        return Err(TauError::e(ErrorCode::IndexSectionRange, "playlist range"));
    }
    let items = (len - 8 * ix.counts.playlists as usize) / 2;
    for i in 0..ix.counts.playlists as usize {
        let r = lists + i * 8;
        if u32_at(&ix.data, r) as usize >= strings
            || usize::from(u16_at(&ix.data, r + 4)) + usize::from(u16_at(&ix.data, r + 6)) > items
            || u16_at(&ix.data, r + 6) as usize > MAX_TRACKS
        {
            return Err(TauError::e(ErrorCode::IndexRecordRange, "playlist record"));
        }
    }
    for i in 0..items {
        if i >= 256 && i % 64 != 0 {
            continue;
        }
        if u16_at(&ix.data, lists + 8 * ix.counts.playlists as usize + i * 2) >= ix.counts.tracks {
            return Err(TauError::e(ErrorCode::IndexRecordRange, "playlist item"));
        }
    }
    Ok(())
}
/// The playlists of an index, by name and number of tracks.
pub(crate) fn playlist_names(ix: &Index) -> Result<Vec<(String, usize)>, TauError> {
    let at = ix.sections["playlists"].0;
    (0..usize::from(ix.counts.playlists))
        .map(|i| {
            let name = string_at(ix, u32_at(&ix.data, at + i * 8))?;
            Ok((name, usize::from(u16_at(&ix.data, at + i * 8 + 6))))
        })
        .collect()
}
pub fn track_path(ix: &Index, id: u16) -> Result<String, TauError> {
    if id >= ix.counts.tracks {
        return Err(TauError::e(ErrorCode::IndexRecordRange, "track id"));
    }
    let (t, _) = ix.sections["tracks"];
    let (a, _) = ix.sections["albums"];
    let r = t + id as usize * 16;
    let album = u16_at(&ix.data, r + 12) as usize;
    let ar = a + album * 20;
    let root = string_at(ix, ix.root)?;
    let dir = string_at(ix, u32_at(&ix.data, ar + 4))?;
    let file = string_at(ix, u32_at(&ix.data, r + 4))?;
    Ok(if dir.is_empty() {
        format!("{root}{file}")
    } else {
        format!("{root}{dir}/{file}")
    })
}
pub fn verify(data: impl AsRef<[u8]>, root: Option<&Path>) -> Result<Vec<String>, TauError> {
    let ix = parse(data)?;
    let mut issues = Vec::new();
    let tracks_off = ix.sections["tracks"].0;
    for i in 0..ix.counts.tracks {
        let raw_flags = ix.data[tracks_off + i as usize * 16 + 15];
        if raw_flags & !(TF_CUE | TF_CHAP) != 0 {
            issues.push(format!("track {i}: reserved flag bits {raw_flags:#x}"));
        }
        if raw_flags & (TF_CUE | TF_CHAP) == 0
            && let Some((a, b)) = ix.track_mark(i)
            && (a, b) != (0, 0)
        {
            issues.push(format!("track {i}: a mark without a CUE or CHAP flag"));
        }
    }
    if let Some(root) = root {
        for id in 0..ix.counts.tracks {
            let path = track_path(&ix, id)?;
            let relative = path
                .strip_prefix(string_at(&ix, ix.root)?.as_str())
                .unwrap_or(&path);
            if !root.join(relative).is_file() {
                issues.push(format!("file missing: {relative}"));
            }
        }
    }
    Ok(issues)
}

pub fn synth(tracks: usize, albums: usize, artists: usize) -> Vec<Entry> {
    (0..tracks)
        .map(|i| {
            let album = i * albums / tracks;
            let artist = album * artists / albums;
            let mut tags = BTreeMap::new();
            tags.insert("TIT2".into(), format!("Track {:05}", i + 1));
            tags.insert("TPE1".into(), format!("Artist {:04}", artist + 1));
            tags.insert("TALB".into(), format!("Album {:04}", album + 1));
            tags.insert("TRCK".into(), format!("{}", (i % 12) + 1));
            Entry {
                rel: format!(
                    "Artist {:04}/Album {:04}/{:02} Track {:05}.mp3",
                    artist + 1,
                    album + 1,
                    (i % 12) + 1,
                    i + 1
                ),
                dir: format!("Artist {:04}/Album {:04}", artist + 1, album + 1),
                file: format!("{:02} Track {:05}.mp3", (i % 12) + 1, i + 1),
                tags,
                secs: 180,
                fmt: 1,
                ..Default::default()
            }
        })
        .collect()
}

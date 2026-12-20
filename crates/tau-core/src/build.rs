//! Split out of the parent module unchanged (see the parent's docs).

use super::*;
use crate::details;

pub(super) fn num(value: Option<&String>, hi: u16) -> u16 {
    value
        .and_then(|v| v.trim().split('/').next()?.parse::<u16>().ok())
        .map(|v| v.min(hi))
        .unwrap_or(0)
}
pub(super) fn year(tags: &BTreeMap<String, String>) -> u16 {
    tags.get("TDRC")
        .or_else(|| tags.get("TYER"))
        .and_then(|v| {
            v.as_bytes()
                .windows(4)
                .find_map(|w| std::str::from_utf8(w).ok()?.parse().ok())
        })
        .unwrap_or(0)
}

/// Reads the `_tno` (track/disc ordering) tag `build_index` itself just wrote
/// on every entry, defaulting to `0` instead of indexing-and-unwrapping. The
/// normal path always sets a valid value here first, but `Entry::tags` is a
/// public field: a host that constructs its own `Entry` values directly
/// (P1-2) must get an ordering fallback, not a panic, if it happens to pass
/// one in with that tag already missing or non-numeric.
pub(super) fn tno_of(entry: &Entry) -> u16 {
    entry
        .tags
        .get("_tno")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Reads the `_title` tag the same way, for the same reason: falls back to a
/// generic label instead of panicking on a hand-built `Entry`.
pub(super) fn title_of(entry: &Entry) -> &str {
    entry
        .tags
        .get("_title")
        .map(String::as_str)
        .unwrap_or("Track")
}
pub(super) fn push_u16(out: &mut Vec<u8>, n: u16) {
    out.extend_from_slice(&n.to_le_bytes());
}
pub(super) fn push_u32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}
pub(super) fn put_u16(out: &mut [u8], at: usize, n: u16) {
    out[at..at + 2].copy_from_slice(&n.to_le_bytes());
}
pub(super) fn put_u32(out: &mut [u8], at: usize, n: u32) {
    out[at..at + 4].copy_from_slice(&n.to_le_bytes());
}
pub(super) fn align(out: &mut Vec<u8>) {
    out.resize((out.len() + 15) & !15, 0);
}

#[derive(Default)]
pub(super) struct Pool {
    buffer: Vec<u8>,
    offsets: BTreeMap<Vec<u8>, u32>,
}
impl Pool {
    fn new() -> Self {
        let mut out = Self::default();
        out.buffer.push(0);
        out.offsets.insert(Vec::new(), 0);
        out
    }
    /// Display text: Latin-1, one byte per character (anything above U+00FF is `?`).
    fn add(&mut self, text: &str) -> u32 {
        let bytes = text
            .chars()
            .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
            .collect();
        self.add_bytes(bytes)
    }
    /// A folder or file name as the Pocket opens it: code page 437 bytes of the
    /// NFC form. The caller has checked that the path is reachable.
    fn add_path(&mut self, text: &str) -> u32 {
        let bytes = crate::card_name::path_bytes(text).unwrap_or_else(|| text.as_bytes().to_vec());
        self.add_bytes(bytes)
    }
    fn add_bytes(&mut self, bytes: Vec<u8>) -> u32 {
        if let Some(offset) = self.offsets.get(&bytes) {
            return *offset;
        }
        let offset = self.buffer.len() as u32;
        self.buffer.extend_from_slice(&bytes);
        self.buffer.push(0);
        self.offsets.insert(bytes, offset);
        offset
    }
}

#[derive(Clone)]
pub(super) struct Album {
    dir: String,
    /// The original (unfolded) tag text the index text was made from, for the name sidecar.
    artist_raw: Option<String>,
    title_raw: Option<String>,
    ids: Vec<usize>,
    artist: String,
    title: String,
    year: u16,
}

/// Encodes exactly the Tau v1 index layout. The input describes files already
/// laid out under the destination common directory; it does not copy or rename them.
pub fn build_index(
    entries: &[Entry],
    playlists: &[Playlist],
    root_prefix: &str,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<u8>, TauError> {
    build_index_inner(entries, playlists, root_prefix, warnings, None)
}

/// [`build_index`] that also returns the original text behind everything the
/// index displays, by index id, for the name sidecar (`name_sidecar`).
pub fn build_index_with_names(
    entries: &[Entry],
    playlists: &[Playlist],
    root_prefix: &str,
    warnings: &mut Vec<Warning>,
) -> Result<(Vec<u8>, crate::name_sidecar::NameSide), TauError> {
    let mut side = crate::name_sidecar::NameSide::default();
    let index = build_index_inner(entries, playlists, root_prefix, warnings, Some(&mut side))?;
    Ok((index, side))
}

fn build_index_inner(
    entries: &[Entry],
    playlists: &[Playlist],
    root_prefix: &str,
    warnings: &mut Vec<Warning>,
    side: Option<&mut crate::name_sidecar::NameSide>,
) -> Result<Vec<u8>, TauError> {
    let mut entries = entries.to_vec();
    let mut grouped: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, e) in entries.iter_mut().enumerate() {
        let title =
            crate::card_name::latin1_text(e.tags.get("TIT2").map(String::as_str).unwrap_or(""), 63);
        e.tags.insert(
            "_title".into(),
            if title.is_empty() {
                let stem = e.file.rsplit_once('.').map(|x| x.0).unwrap_or(&e.file);
                let fallback = ascii_text(
                    stem.trim_start_matches(|c: char| {
                        c.is_ascii_digit()
                            || c.is_ascii_whitespace()
                            || matches!(c, '.' | '_' | '-')
                    }),
                    63,
                );
                if fallback.is_empty() {
                    "Track".into()
                } else {
                    fallback
                }
            } else {
                title
            },
        );
        let tno = (num(e.tags.get("TPOS"), 63) << 10) | num(e.tags.get("TRCK"), 1023);
        e.tags.insert("_tno".into(), tno.to_string());
        // The Pocket reads a path as code page 437, one byte per character.
        let Some(path_len) = crate::card_name::path_bytes(&e.rel).map(|b| b.len()) else {
            return Err(TauError::e(
                ErrorCode::InvalidPathReference,
                format!(
                    "the Pocket cannot open this name (a character outside code page 437): {}",
                    e.rel
                ),
            ));
        };
        if (root_prefix.len() + path_len) > MAX_PATH {
            return Err(TauError::e(
                ErrorCode::IndexCapExceeded,
                format!("path over {MAX_PATH} bytes: {}", e.rel),
            ));
        }
        if !(e.tags.contains_key("TIT2")
            && (e.tags.contains_key("TPE1") || e.tags.contains_key("TPE2")))
        {
            warnings.push(Warning::new(
                WarningCode::MissingTag,
                format!("{}: missing title/artist tag, using names", e.rel),
            ));
        }
        grouped.entry(e.dir.clone()).or_default().push(i);
    }
    let mut albums = Vec::new();
    for (dir, mut ids) in grouped {
        ids.sort_by_key(|&i| {
            let tno = tno_of(&entries[i]);
            (tno >> 10, tno & 1023, natural(&entries[i].file))
        });
        let first = &entries[ids[0]];
        let (artist, artist_raw) = ids
            .iter()
            .find_map(|&i| {
                let tags = &entries[i].tags;
                let text = |key: &str| {
                    crate::card_name::latin1_text(
                        tags.get(key).map(String::as_str).unwrap_or(""),
                        63,
                    )
                };
                let (t2, t1) = (text("TPE2"), text("TPE1"));
                let (t, raw) = if t2.is_empty() {
                    (t1, "TPE1")
                } else {
                    (t2, "TPE2")
                };
                (!t.is_empty()).then(|| (t, tags.get(raw).cloned()))
            })
            .unwrap_or_else(|| ("Unknown Artist".into(), None));
        let title = crate::card_name::latin1_text(
            first.tags.get("TALB").map(String::as_str).unwrap_or(""),
            63,
        );
        let title = if title.is_empty() {
            let fallback = ascii_text(dir.rsplit('/').next().unwrap_or(""), 63);
            if fallback.is_empty() {
                "Unknown Album".into()
            } else {
                fallback
            }
        } else {
            title
        };
        let album_year = ids
            .iter()
            .map(|&i| year(&entries[i].tags))
            .find(|v| *v != 0)
            .unwrap_or(0);
        albums.push(Album {
            dir,
            ids,
            artist,
            title,
            year: album_year,
            artist_raw,
            title_raw: first.tags.get("TALB").filter(|t| !t.is_empty()).cloned(),
        });
    }
    let mut artist_names: Vec<_> = albums.iter().map(|a| a.artist.clone()).collect();
    artist_names.sort_by_key(|n| (sort_key(n), n.clone()));
    artist_names.dedup();
    let artist_ids: BTreeMap<_, _> = artist_names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.clone(), i))
        .collect();
    albums.sort_by_key(|a| {
        (
            artist_ids[&a.artist],
            a.year,
            sort_key(&a.title),
            a.dir.clone(),
        )
    });
    if let Some(side) = side {
        use crate::name_sidecar::{AlbumSide, ArtistSide, TrackSide};
        side.tracks = albums
            .iter()
            .flat_map(|a| {
                a.ids.iter().map(|&i| {
                    let e = &entries[i];
                    TrackSide {
                        rel: e.rel.clone(),
                        file: e.file.clone(),
                        title: e.tags.get("TIT2").filter(|t| !t.is_empty()).cloned(),
                        artist: a.artist_raw.clone(),
                        album: a.title_raw.clone(),
                        idx_title: title_of(e).to_string(),
                        idx_artist: a.artist.clone(),
                        idx_album: a.title.clone(),
                    }
                })
            })
            .collect();
        side.albums = albums
            .iter()
            .map(|a| AlbumSide {
                title: a.title_raw.clone(),
                artist: a.artist_raw.clone(),
                idx_title: a.title.clone(),
                idx_artist: a.artist.clone(),
            })
            .collect();
        let mut first_raw: BTreeMap<&str, Option<String>> = BTreeMap::new();
        for a in &albums {
            first_raw
                .entry(a.artist.as_str())
                .or_insert_with(|| a.artist_raw.clone());
        }
        side.artists = artist_names
            .iter()
            .map(|n| ArtistSide {
                name: first_raw.get(n.as_str()).cloned().flatten(),
                idx_name: n.clone(),
            })
            .collect();
    }
    if entries.len() > MAX_TRACKS
        || albums.len() > MAX_ALBUMS
        || artist_names.len() > MAX_ARTISTS
        || playlists.len() > MAX_PLAYLISTS
    {
        return Err(TauError::e(
            ErrorCode::IndexCapExceeded,
            "library exceeds a hard cap",
        ));
    }
    let mut pool = Pool::new();
    let root = pool.add(root_prefix);
    let (mut tracks, mut albums_b, mut first_album, mut track_new) =
        (Vec::new(), Vec::new(), BTreeMap::new(), BTreeMap::new());
    let mut details_b: Vec<u8> = Vec::new();
    let mut marks_b: Vec<u8> = Vec::new();
    let mut chap_b: Vec<u8> = Vec::new();
    let mut seek_files: Vec<crate::seek::SeekFile> = Vec::new();
    let mut any_flag = false;
    let mut album_titles = Vec::new();
    let mut track_titles = Vec::new();
    for (ai, a) in albums.iter().enumerate() {
        let artist = artist_ids[&a.artist];
        let item = first_album.entry(artist).or_insert((ai, 0usize));
        item.1 += 1;
        push_u32(&mut albums_b, pool.add(&a.title));
        push_u32(&mut albums_b, pool.add_path(&a.dir));
        push_u16(&mut albums_b, artist as u16);
        push_u16(&mut albums_b, a.year);
        push_u16(&mut albums_b, (tracks.len() / 16) as u16);
        push_u16(&mut albums_b, a.ids.len() as u16);
        push_u16(&mut albums_b, u16::MAX);
        push_u16(&mut albums_b, 0);
        album_titles.push(a.title.clone());
        for &i in &a.ids {
            let e = &entries[i];
            let track_id = tracks.len() / 16;
            track_new.insert(i, track_id);
            let tab = e.seek_table();
            if !tab.is_empty() {
                seek_files.push((track_id as u16, e.rel.clone(), tab));
            }
            // String pool order matches tau_library.py lines 601-611:
            // chapter titles before track title and track file.
            let (tflags, mark) = if let Some((s, end)) = e.marks {
                (TF_CUE, (s, end))
            } else if !e.chapters.is_empty() {
                let first = (chap_b.len() / 8) as u32;
                let count = e.chapters.len() as u32;
                for (cs, ct) in &e.chapters {
                    push_u32(&mut chap_b, *cs);
                    push_u32(&mut chap_b, pool.add(ct));
                }
                (TF_CHAP, (first, count))
            } else {
                (0u8, (0u32, 0u32))
            };
            push_u32(&mut marks_b, mark.0);
            push_u32(&mut marks_b, mark.1);
            any_flag |= tflags != 0;
            let title = title_of(e).to_string();
            track_titles.push(title.clone());
            push_u32(&mut tracks, pool.add(&title));
            push_u32(&mut tracks, pool.add_path(&e.file));
            push_u16(&mut tracks, e.secs);
            push_u16(&mut tracks, tno_of(e));
            push_u16(&mut tracks, ai as u16);
            tracks.push(e.fmt);
            tracks.push(tflags);
            if let Some(det) = e.tags.get("_det").and_then(|hex| {
                details::Details::from_hex(
                    hex,
                    &ascii_text(e.tags.get("_denc").map(String::as_str).unwrap_or(""), 40),
                )
            }) {
                let offset = if det.encoder.is_empty() {
                    0
                } else {
                    pool.add(&det.encoder)
                };
                details_b.extend(det.pack(offset));
            }
        }
    }
    let mut artists_b = Vec::new();
    for (i, name) in artist_names.iter().enumerate() {
        let (first, count) = first_album[&i];
        push_u32(&mut artists_b, pool.add(name));
        push_u16(&mut artists_b, first as u16);
        push_u16(&mut artists_b, count as u16);
    }
    let mut albums_order: Vec<_> = (0..albums.len()).collect();
    albums_order.sort_by_key(|&i| (sort_key(&album_titles[i]), i));
    let mut tracks_order: Vec<_> = (0..entries.len()).collect();
    tracks_order.sort_by_key(|&i| (sort_key(&track_titles[i]), i));
    let make_letters = |names: Vec<String>| -> Vec<u16> {
        let classes: Vec<_> = names.iter().map(|n| sort_key(n).0).collect();
        (0..27)
            .map(|c| {
                classes
                    .iter()
                    .position(|&cls| cls >= c)
                    .unwrap_or(classes.len()) as u16
            })
            .collect()
    };
    let mut letter_values = make_letters(artist_names.clone());
    letter_values.extend(make_letters(
        albums_order
            .iter()
            .map(|&i| album_titles[i].clone())
            .collect(),
    ));
    letter_values.extend(make_letters(
        tracks_order
            .iter()
            .map(|&i| track_titles[i].clone())
            .collect(),
    ));
    let (mut playlists_b, mut items) = (Vec::new(), Vec::new());
    for playlist in playlists {
        push_u32(&mut playlists_b, pool.add(&playlist.name));
        push_u16(&mut playlists_b, (items.len() / 2) as u16);
        push_u16(&mut playlists_b, playlist.rel_ids.len() as u16);
        for old in &playlist.rel_ids {
            let new = track_new.get(old).ok_or_else(|| {
                TauError::e(
                    ErrorCode::IndexRecordRange,
                    "playlist references a missing track",
                )
            })?;
            push_u16(&mut items, *new as u16);
        }
    }
    let mut bodies = vec![
        artists_b,
        albums_b,
        tracks,
        pool.buffer.clone(),
        albums_order
            .iter()
            .flat_map(|i| (*i as u16).to_le_bytes())
            .collect(),
        tracks_order
            .iter()
            .flat_map(|i| (*i as u16).to_le_bytes())
            .collect(),
        letter_values.iter().flat_map(|i| i.to_le_bytes()).collect(),
        [playlists_b, items].concat(),
    ];
    let mut out = vec![0; HEADER];
    let mut sections = Vec::new();
    for body in bodies.drain(..) {
        align(&mut out);
        sections.push((out.len(), body.len()));
        out.extend(body);
    }
    align(&mut out);
    // The optional track details section (header bytes 112..119): only when every track has a record.
    let mut details_entry = (0usize, 0usize);
    if !entries.is_empty() && details_b.len() == entries.len() * details::RECORD {
        details_entry = (out.len(), 16 + details_b.len());
        out.extend(details::section(&details_b));
        align(&mut out);
    }
    let n_chapters = chap_b.len() / 8;
    if n_chapters > MAX_CHAPTERS {
        return Err(TauError::e(
            ErrorCode::IndexCapExceeded,
            format!("{n_chapters} chapters, over the limit of {MAX_CHAPTERS}"),
        ));
    }
    let (mut ext_off, mut version) = (0u32, 1u16);
    if any_flag {
        ext_off = out.len() as u32;
        version = 2;
        push_u32(&mut out, TMRK_MAGIC);
        push_u16(&mut out, 1);
        push_u16(&mut out, 8);
        push_u32(&mut out, entries.len() as u32);
        push_u32(&mut out, n_chapters as u32);
        out.extend_from_slice(&marks_b);
        out.extend_from_slice(&chap_b);
        align(&mut out);
    }
    if !seek_files.is_empty() {
        let seek_sec = crate::seek::build_section(&seek_files, warnings);
        if !seek_sec.is_empty() {
            if ext_off == 0 {
                ext_off = out.len() as u32;
            }
            out.extend_from_slice(&seek_sec);
            align(&mut out);
        }
    }
    if out.len() > MAX_FILE || pool.buffer.len() > MAX_STRINGS {
        return Err(TauError::e(
            ErrorCode::IndexCapExceeded,
            "index exceeds a size cap",
        ));
    }
    let body_crc = crc32(&out[HEADER..]);
    let file_size = out.len() as u32;
    put_u32(&mut out, 0, MAGIC);
    put_u16(&mut out, 4, version);
    put_u16(&mut out, 6, version);
    put_u32(&mut out, 8, HEADER as u32);
    put_u32(&mut out, 12, if playlists.is_empty() { 0 } else { 2 });
    put_u32(&mut out, 16, body_crc);
    put_u32(&mut out, 20, file_size);
    put_u32(&mut out, 24, body_crc);
    put_u32(&mut out, 28, 0);
    put_u16(&mut out, 32, artist_names.len() as u16);
    put_u16(&mut out, 34, albums.len() as u16);
    put_u16(&mut out, 36, entries.len() as u16);
    put_u16(&mut out, 38, playlists.len() as u16);
    put_u32(&mut out, 40, root);
    put_u32(&mut out, 44, 0);
    for (i, (off, len)) in sections.iter().enumerate() {
        put_u32(&mut out, 48 + i * 8, *off as u32);
        put_u32(&mut out, 52 + i * 8, *len as u32);
    }
    put_u32(&mut out, 112, details_entry.0 as u32);
    put_u32(&mut out, 116, details_entry.1 as u32);
    put_u32(&mut out, 120, ext_off);
    let header_crc = crc32(&out[..124]);
    put_u32(&mut out, 124, header_crc);
    Ok(out)
}

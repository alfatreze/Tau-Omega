//! `index.bin`, version 1: a 64-byte header, 64-byte game records, 80-byte release records, a table of NUL-ended
//! strings, (from 1.1) a navigation block, and (from 1.2) an optional `CTL1` per-game controls table.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::{
    Error, MAX_BYTES, Result, artwork,
    controls::{self, CTL_ENTRY_BYTES, CTL_HEADER_BYTES, CTL_MAGIC, CTL_VERSION, GameControls},
    put16, put32, require, u16_at, u32_at,
};

const MAGIC: &[u8; 8] = b"SDEKIDX1";
const HEADER: usize = 64;
const GAME: usize = 64;
const RELEASE: usize = 80;
const NAV: usize = 248;
const FLAG_NAV: u32 = 1;
const FLAG_CTL: u32 = 2;
const NONE: u32 = u32::MAX;
const MAX_GAMES: usize = 100_000;
const MAX_TEXT: usize = 4096;
const MAX_TITLE: usize = 255;
/// What the version 1.1 reader on the device can hold for `common`-relative paths (`Games/...`).
pub const MAX_DEVICE_PATH: usize = 227;
/// Legacy `common/` or `alfatreze.SpectrumDeck/` prefixed paths accepted by `fw_open_release_slot`.
pub const MAX_LEGACY_PREFIXED_PATH: usize = 234;
/// Longest path a catalog from elsewhere may carry.
const MAX_PATH: usize = 255;
pub const MAX_COLLECTIONS: u8 = 32;
const MAX_COLLECTION_NAME: usize = 64;

/// A media format as the catalog numbers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Fixture,
    Tap,
    Tzx,
    Z80,
    Sna,
    Dsk,
    Trd,
    Vhd,
    Szx,
}

impl Format {
    const ALL: [Format; 9] = [
        Self::Fixture,
        Self::Tap,
        Self::Tzx,
        Self::Z80,
        Self::Sna,
        Self::Dsk,
        Self::Trd,
        Self::Vhd,
        Self::Szx,
    ];

    pub fn code(self) -> u16 {
        self as u16
    }

    pub fn from_code(code: u16) -> Option<Self> {
        Self::ALL.get(usize::from(code)).copied()
    }

    /// The name used in SpectrumDeck's authoring files, which is also the usual file extension.
    pub fn name(self) -> &'static str {
        [
            "fixture", "tap", "tzx", "z80", "sna", "dsk", "trd", "vhd", "szx",
        ][self as usize]
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.name().eq_ignore_ascii_case(name))
    }

    /// Formats the core can start from its library today.
    pub fn launchable(self) -> bool {
        matches!(self, Self::Tap | Self::Tzx | Self::Z80 | Self::Sna)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Spectrum48k,
    Spectrum128k,
    Pentagon,
}

impl Model {
    pub fn code(self) -> u16 {
        match self {
            Self::Spectrum48k => 1,
            Self::Spectrum128k => 2,
            Self::Pentagon => 3,
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        [Self::Spectrum48k, Self::Spectrum128k, Self::Pentagon]
            .into_iter()
            .find(|m| m.code() == code)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Spectrum48k => "48k",
            Self::Spectrum128k => "128k",
            Self::Pentagon => "pentagon",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Spectrum48k, Self::Spectrum128k, Self::Pentagon]
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(name))
    }
}

/// Where a release path points, from the platform's asset folder. As the core opens it: a path starting with the
/// shared or the core folder's name is taken from there, and any other from the shared folder.
pub fn in_platform_folder(path: &str) -> String {
    if path.starts_with("common/") || path.starts_with("alfatreze.SpectrumDeck/") {
        path.to_string()
    } else {
        format!("common/{path}")
    }
}

/// One media file of a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub sha256: [u8; 32],
    /// See [`in_platform_folder`].
    pub path: String,
    pub bytes: u32,
    pub format: Format,
    pub model: Model,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    /// Permanent: the core files saved controls under it.
    pub id: [u8; 16],
    pub title: String,
    /// The title as it is ordered; see [`sort_alias`].
    pub sort: String,
    pub details: String,
    pub releases: Vec<Release>,
    pub default_release: u16,
    pub collection_mask: u32,
    /// Position of the cover in `artwork.bin`.
    pub cover: Option<u32>,
    /// Universal control mapping written to `CTL1` (v1.2).
    pub controls: Option<GameControls>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Catalog {
    pub generation: u32,
    /// Written in this order; the device shows them in it.
    pub games: Vec<Game>,
    /// Collection names by bit of [`Game::collection_mask`].
    pub collections: BTreeMap<u8, String>,
}

/// A title as it is ordered and jumped to: accents dropped, lower case. Matches SpectrumDeck for plain and accented
/// Latin text; other scripts keep their letters.
pub fn sort_alias(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for c in title.chars() {
        match c {
            'À'..='Å' | 'à'..='å' | 'Ā'..='ą' => out.push('a'),
            'Ç' | 'ç' | 'Ć'..='č' => out.push('c'),
            'Ď' | 'ď' => out.push('d'),
            'È'..='Ë' | 'è'..='ë' | 'Ē'..='ě' => out.push('e'),
            'Ĝ'..='ģ' => out.push('g'),
            'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ'..='İ' => out.push('i'),
            'Ñ' | 'ñ' | 'Ń'..='ň' => out.push('n'),
            'Ò'..='Ö' | 'ò'..='ö' | 'Ō'..='ő' => out.push('o'),
            'Ŕ'..='ř' => out.push('r'),
            'Ś'..='š' => out.push('s'),
            'Ţ'..='ť' => out.push('t'),
            'Ù'..='Ü' | 'ù'..='ü' | 'Ũ'..='ų' => out.push('u'),
            'Ý' | 'ý' | 'ÿ' | 'Ŷ'..='Ÿ' => out.push('y'),
            'Ź'..='ž' => out.push('z'),
            'ß' => out.push_str("ss"),
            '\u{300}'..='\u{36f}' => {}
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

fn az_bucket(title: &str) -> usize {
    match sort_alias(title).bytes().next() {
        Some(c @ b'a'..=b'z') => usize::from(c - b'a') + 1,
        _ => 0,
    }
}

/// A relative path with no way out of the media folder.
fn safe_path(path: &str, longest: usize) -> Result<()> {
    require(!path.is_empty() && path.len() <= longest, "path too long")?;
    require(!path.contains(['\\', ':']), "unsafe path")?;
    require(
        path.split('/').all(|p| !["", ".", ".."].contains(&p)),
        "unsafe path",
    )?;
    require(!path.chars().any(char::is_control), "unsafe path")
}

fn max_device_path_for(path: &str) -> usize {
    if path.starts_with("common/") || path.starts_with("alfatreze.SpectrumDeck/") {
        MAX_LEGACY_PREFIXED_PATH
    } else {
        MAX_DEVICE_PATH
    }
}

/// Checks a path that Omega is about to write for the device: ASCII/CP437 and short enough for its reader.
pub fn device_path(path: &str) -> Result<()> {
    require(
        path.is_ascii(),
        "path has characters the device cannot read",
    )?;
    safe_path(path, max_device_path_for(path))
}

#[derive(Default)]
struct Strings {
    bytes: Vec<u8>,
    at: HashMap<String, u32>,
}

impl Strings {
    fn intern(&mut self, value: &str) -> Result<u32> {
        require(
            value.len() <= MAX_TEXT && !value.contains('\0'),
            "invalid text",
        )?;
        if let Some(&at) = self.at.get(value) {
            return Ok(at);
        }
        let at = len32(self.bytes.len())?;
        self.at.insert(value.to_string(), at);
        self.bytes.extend_from_slice(value.as_bytes());
        self.bytes.push(0);
        Ok(at)
    }
}

fn len32(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| Error("too large".into()))
}

/// Writes version 1.1 (or 1.2 with `CTL1` when at least one game carries controls metadata).
/// `tiles` is the number of covers in the matching `artwork.bin`, if there is one.
pub fn encode(catalog: &Catalog, tiles: Option<u32>) -> Result<Vec<u8>> {
    encode_with_min_minor(catalog, tiles, false)
}

/// Always writes version 1.2 (`minor = 2`, `flags = FLAG_NAV | FLAG_CTL` with trailing `CTL1` block),
/// even if `CTL1` has `count = 0` entries.
pub fn encode_v12(catalog: &Catalog, tiles: Option<u32>) -> Result<Vec<u8>> {
    encode_with_min_minor(catalog, tiles, true)
}

fn encode_with_min_minor(
    catalog: &Catalog,
    tiles: Option<u32>,
    force_v12: bool,
) -> Result<Vec<u8>> {
    require(catalog.games.len() <= MAX_GAMES, "too many games")?;
    let mut strings = Strings::default();
    let mut games = Vec::new();
    let mut releases = Vec::new();
    let mut ctl_entries: Vec<[u8; CTL_ENTRY_BYTES]> = Vec::new();
    let mut jumps = [NONE; 27];
    let (mut ids, mut hashes) = (HashSet::new(), HashSet::new());
    let mut release_count = 0u32;
    for (index, game) in catalog.games.iter().enumerate() {
        if let Some(ctl) = &game.controls {
            let entry = controls::pack_entry(len32(index)?, ctl).map_err(Error)?;
            ctl_entries.push(entry);
        }
        require(ids.insert(game.id), "duplicate game ID")?;
        require(
            !game.title.is_empty() && game.title.len() <= MAX_TITLE,
            "invalid title",
        )?;
        require(
            !game.releases.is_empty() && game.releases.len() <= usize::from(u16::MAX),
            "a game needs between 1 and 65535 files",
        )?;
        require(
            usize::from(game.default_release) < game.releases.len(),
            "default file out of range",
        )?;
        let bucket = az_bucket(&game.title);
        if jumps[bucket] == NONE {
            jumps[bucket] = len32(index)?;
        }
        let first = release_count;
        for release in &game.releases {
            device_path(&release.path)?;
            require(release.bytes > 0, "empty media file")?;
            require(hashes.insert(release.sha256), "the same file listed twice")?;
            let path = strings.intern(&release.path)?;
            let label = strings.intern(&release.label)?;
            releases.extend_from_slice(&release.sha256);
            put32(&mut releases, path);
            put32(&mut releases, release.bytes);
            put16(&mut releases, release.format.code());
            put16(&mut releases, release.model.code());
            for _ in 0..6 {
                put32(&mut releases, 0);
            }
            put32(&mut releases, label);
            releases.extend_from_slice(&[0; 8]);
            release_count += 1;
        }
        let (art_at, art_len) = match game.cover {
            None => (0, 0),
            Some(tile) => {
                require(tiles.is_some_and(|n| tile < n), "missing cover")?;
                (artwork::tile_offset(tile)?, artwork::TILE_STRIDE as u32)
            }
        };
        let title = strings.intern(&game.title)?;
        let sort = strings.intern(&game.sort)?;
        let details = strings.intern(&game.details)?;
        games.extend_from_slice(&game.id);
        for v in [title, sort, details, first] {
            put32(&mut games, v);
        }
        put16(&mut games, game.releases.len() as u16);
        put16(&mut games, 0);
        put32(&mut games, art_at);
        put32(&mut games, art_len);
        put16(&mut games, game.default_release);
        put16(&mut games, 0);
        put32(&mut games, game.collection_mask);
        put32(&mut games, len32(game.details.len())?);
        games.extend_from_slice(&[0; 8]);
    }
    let mut names = [NONE; 32];
    for (&bit, name) in &catalog.collections {
        require(bit < MAX_COLLECTIONS, "too many collections")?;
        require(
            !name.is_empty() && name.len() <= MAX_COLLECTION_NAME,
            "invalid collection name",
        )?;
        names[usize::from(bit)] = strings.intern(name)?;
    }
    let mut nav = Vec::with_capacity(NAV);
    nav.extend_from_slice(b"NAV1");
    for v in jumps.into_iter().chain(names) {
        put32(&mut nav, v);
    }
    nav.extend_from_slice(&[0; 8]);

    let has_ctl = force_v12 || !ctl_entries.is_empty();
    let minor: u16 = if has_ctl { 2 } else { 1 };
    let flags: u32 = if has_ctl {
        FLAG_NAV | FLAG_CTL
    } else {
        FLAG_NAV
    };

    let release_at = HEADER + games.len();
    let string_at = release_at + releases.len();
    let string_len = strings.bytes.len();
    let mut payload = games;
    payload.extend(releases);
    payload.extend(strings.bytes);
    payload.extend(nav);
    if has_ctl {
        payload.extend_from_slice(CTL_MAGIC);
        put32(&mut payload, len32(ctl_entries.len())?);
        put16(&mut payload, CTL_ENTRY_BYTES as u16);
        put16(&mut payload, CTL_VERSION);
        put32(&mut payload, 0);
        for entry in ctl_entries {
            payload.extend_from_slice(&entry);
        }
    }
    require(HEADER + payload.len() <= MAX_BYTES, "catalog too large")?;

    let mut out = Vec::with_capacity(HEADER + payload.len());
    out.extend_from_slice(MAGIC);
    put16(&mut out, 1);
    put16(&mut out, minor);
    for v in [
        HEADER,
        HEADER + payload.len(),
        catalog.generation as usize,
        catalog.games.len(),
        release_count as usize,
        HEADER,
        release_at,
        string_at,
        string_len,
    ] {
        put32(&mut out, len32(v)?);
    }
    put16(&mut out, GAME as u16);
    put16(&mut out, RELEASE as u16);
    put32(&mut out, crc32fast::hash(&payload));
    put32(&mut out, 0);
    put32(&mut out, flags);
    let header_crc = crc32fast::hash(&out);
    out[56..60].copy_from_slice(&header_crc.to_le_bytes());
    out.extend(payload);
    Ok(out)
}

/// Reads version 1.0, 1.1, or 1.2 (`CTL1`), refusing anything damaged or using unknown features.
pub fn decode(data: &[u8]) -> Result<Catalog> {
    require(
        (HEADER..=MAX_BYTES).contains(&data.len()),
        "invalid catalog length",
    )?;
    require(
        &data[..8] == MAGIC && u16_at(data, 8) == 1,
        "unsupported catalog",
    )?;
    let minor = u16_at(data, 10);
    require(minor <= 2, "unsupported catalog version")?;
    let word = |i: usize| u32_at(data, 12 + 4 * i) as usize;
    let (header_len, total, generation) = (word(0), word(1), u32_at(data, 20));
    let (game_count, release_count) = (word(3), word(4));
    let (game_at, release_at, string_at, string_len) = (word(5), word(6), word(7), word(8));
    let (game_stride, release_stride) =
        (usize::from(u16_at(data, 48)), usize::from(u16_at(data, 50)));
    let (payload_crc, header_crc, flags) = (u32_at(data, 52), u32_at(data, 56), u32_at(data, 60));
    require(
        header_len == HEADER && total == data.len(),
        "invalid header",
    )?;
    let valid_flags = (flags == 0)
        || (minor == 1 && flags == FLAG_NAV)
        || (minor >= 2 && (flags & !(FLAG_NAV | FLAG_CTL)) == 0);
    require(valid_flags, "unknown flags")?;
    let mut header = data[..HEADER].to_vec();
    header[56..60].fill(0);
    require(
        crc32fast::hash(&header) == header_crc && crc32fast::hash(&data[HEADER..]) == payload_crc,
        "catalog checksum mismatch",
    )?;
    require(
        game_count <= MAX_GAMES && release_count <= MAX_GAMES * 16,
        "too many records",
    )?;
    require(
        game_stride == GAME && release_stride == RELEASE,
        "unknown record size",
    )?;
    let nav_len = if (flags & FLAG_NAV) != 0 { NAV } else { 0 };
    let ctl_at = (string_at as u64)
        .checked_add(string_len as u64)
        .and_then(|v| v.checked_add(nav_len as u64))
        .ok_or_else(|| Error("invalid or overlapping sections".into()))?;
    // u64 so that large counts cannot wrap on a 32-bit build.
    let wide = |v: usize| v as u64;
    let base_ok = game_at == HEADER
        && wide(release_at) == wide(game_at) + wide(game_count) * wide(GAME)
        && wide(string_at) == wide(release_at) + wide(release_count) * wide(RELEASE);
    require(base_ok, "invalid or overlapping sections")?;
    if (flags & FLAG_CTL) != 0 {
        require(
            wide(total) >= ctl_at + CTL_HEADER_BYTES as u64,
            "truncated CTL1 header",
        )?;
    } else {
        require(wide(total) == ctl_at, "invalid or overlapping sections")?;
    }
    let table = &data[string_at..string_at + string_len];
    let string = |at: u32| -> Result<String> {
        let at = at as usize;
        require(at < table.len(), "string out of range")?;
        require(at == 0 || table[at - 1] == 0, "not the start of a string")?;
        let window = &table[at..table.len().min(at + MAX_TEXT + 1)];
        let end = window
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| Error("unterminated string".into()))?;
        String::from_utf8(window[..end].to_vec()).map_err(|_| Error("text is not UTF-8".into()))
    };

    let mut releases = Vec::with_capacity(release_count);
    let mut hashes = HashSet::new();
    for i in 0..release_count {
        let r = &data[release_at + i * RELEASE..release_at + (i + 1) * RELEASE];
        require(
            r[44..68].iter().all(|&b| b == 0) && r[72..80].iter().all(|&b| b == 0),
            "unsupported file features",
        )?;
        let mut sha256 = [0; 32];
        sha256.copy_from_slice(&r[..32]);
        require(hashes.insert(sha256), "the same file listed twice")?;
        let bytes = u32_at(r, 36);
        let (Some(format), Some(model)) = (
            Format::from_code(u16_at(r, 40)),
            Model::from_code(u16_at(r, 42)),
        ) else {
            return Err(Error("unknown format or model".into()));
        };
        require(bytes > 0, "empty media file")?;
        let path = string(u32_at(r, 32))?;
        safe_path(&path, MAX_PATH)?;
        releases.push(Release {
            sha256,
            path,
            bytes,
            format,
            model,
            label: string(u32_at(r, 68))?,
        });
    }

    let mut games = Vec::with_capacity(game_count);
    let mut ids = HashSet::new();
    let mut next = 0usize;
    let mut rest = releases.into_iter();
    for i in 0..game_count {
        let g = &data[game_at + i * GAME..game_at + (i + 1) * GAME];
        let mut id = [0; 16];
        id.copy_from_slice(&g[..16]);
        require(ids.insert(id), "duplicate game ID")?;
        let first = u32_at(g, 28) as usize;
        let count = usize::from(u16_at(g, 32));
        let default_release = u16_at(g, 44);
        require(
            u16_at(g, 34) == 0 && u16_at(g, 46) == 0 && g[56..64].iter().all(|&b| b == 0),
            "unsupported game features",
        )?;
        require(
            first == next
                && count > 0
                && first + count <= release_count
                && usize::from(default_release) < count,
            "invalid file ownership",
        )?;
        next += count;
        let title = string(u32_at(g, 16))?;
        require(
            !title.is_empty() && title.len() <= MAX_TITLE,
            "invalid title",
        )?;
        let details = string(u32_at(g, 24))?;
        require(
            details.len() == u32_at(g, 52) as usize,
            "detail length mismatch",
        )?;
        let cover = artwork::tile_at(u32_at(g, 36), u32_at(g, 40))?;
        games.push(Game {
            id,
            title,
            sort: string(u32_at(g, 20))?,
            details,
            releases: rest.by_ref().take(count).collect(),
            default_release,
            collection_mask: u32_at(g, 48),
            cover,
            controls: None,
        });
    }
    require(next == release_count, "files that belong to no game")?;

    let mut collections = BTreeMap::new();
    if nav_len > 0 {
        let nav = &data[string_at + string_len..];
        require(
            &nav[..4] == b"NAV1" && nav[240..248].iter().all(|&b| b == 0),
            "invalid navigation block",
        )?;
        for i in 0..27 {
            let jump = u32_at(nav, 4 + 4 * i);
            require(
                jump == NONE || (jump as usize) < game_count,
                "jump out of range",
            )?;
        }
        for bit in 0..MAX_COLLECTIONS {
            let at = u32_at(nav, 112 + 4 * usize::from(bit));
            if at != NONE {
                collections.insert(bit, string(at)?);
            }
        }
    }
    if (flags & FLAG_CTL) != 0 {
        let ctl_off = ctl_at as usize;
        let hdr = &data[ctl_off..ctl_off + CTL_HEADER_BYTES];
        let ctl_count = u32_at(hdr, 4) as usize;
        let ctl_stride = usize::from(u16_at(hdr, 8));
        let ctl_ver = u16_at(hdr, 10);
        let ctl_res = u32_at(hdr, 12);
        require(
            &hdr[..4] == CTL_MAGIC
                && ctl_ver == CTL_VERSION
                && ctl_res == 0
                && ctl_stride >= CTL_ENTRY_BYTES
                && ctl_count <= game_count,
            "invalid CTL1 header",
        )?;
        let expected_end = (ctl_off as u64)
            .checked_add(CTL_HEADER_BYTES as u64)
            .and_then(|v| v.checked_add((ctl_count as u64).checked_mul(ctl_stride as u64)?))
            .ok_or_else(|| Error("CTL1 length mismatch".into()))?;
        require(expected_end == total as u64, "CTL1 length mismatch")?;
        let mut prev_idx: Option<u32> = None;
        for ci in 0..ctl_count {
            let eoff = ctl_off + CTL_HEADER_BYTES + ci * ctl_stride;
            let (game_idx, ctl) =
                controls::unpack_entry(&data[eoff..eoff + CTL_ENTRY_BYTES], game_count)
                    .map_err(Error)?;
            if let Some(prev) = prev_idx {
                require(game_idx > prev, "CTL1 entries not strictly sorted")?;
            }
            prev_idx = Some(game_idx);
            games[game_idx as usize].controls = Some(ctl);
        }
    }
    Ok(Catalog {
        generation,
        games,
        collections,
    })
}

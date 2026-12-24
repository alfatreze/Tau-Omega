//! SpectrumDeck's library behind Omega's contract for plugin libraries (D-039): the only door the app has into this
//! crate.

use std::collections::BTreeMap;

use tau_engine::{
    backend::{
        CardFiles, CardIndex, CardMedia, ConvertedFile, Cover, Covered, LibraryBackend, Merge,
        Picture, SendGame,
    },
    variants::CardEntry,
};

use crate::{
    MAX_BYTES, Result,
    artwork::{self, Artwork, FIRST_COLOUR, TILE_PALETTE, Tile},
    catalog::{self, Catalog, Model},
    controls, convert, cover, curated, ids, publish, screen,
};

const INDEX: &str = "index.bin";
const ARTWORK: &str = "artwork.bin";

/// The library SpectrumDeck's core reads.
pub struct SpectrumLibrary;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex32(sha: &str) -> Option<[u8; 32]> {
    if sha.len() != 64 || !sha.is_ascii() {
        return None;
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&sha[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// The catalog and covers together, or `None` for a card without a library.
fn parse(files: &CardFiles) -> Result<Option<(Catalog, Option<Artwork>)>> {
    let Some(index) = files.get(INDEX) else {
        return Ok(None);
    };
    let library = catalog::decode(index)?;
    let covers = files.get(ARTWORK).map(|b| artwork::decode(b)).transpose()?;
    let count = covers.as_ref().map_or(0, |a| a.tiles.len());
    if library
        .games
        .iter()
        .any(|g| g.cover.is_some_and(|t| t as usize >= count))
    {
        return Err(crate::Error("covers are missing".into()));
    }
    Ok(Some((library, covers)))
}

/// A tile in plain pixels. Colours below the tile's own come from the library's shared ones.
fn shown(tile: &Tile, shared: &[u8]) -> Option<Picture> {
    let first = usize::from(FIRST_COLOUR);
    let mut rgb = Vec::with_capacity(tile.pixels.len() * 3);
    for &pixel in &tile.pixels {
        let index = usize::from(pixel);
        let colour = if index >= first {
            tile.palette
                .get((index - first) * 3..(index - first) * 3 + 3)?
        } else {
            shared.get(index * 3..index * 3 + 3).unwrap_or(&[0, 0, 0])
        };
        rgb.extend_from_slice(colour);
    }
    Some(Picture {
        width: tile.width.into(),
        height: tile.height.into(),
        rgb,
    })
}

/// A tile as the opaque bytes the app carries: width, height, its colours, its pixels.
fn pack(tile: &Tile) -> Cover {
    let mut out = Vec::with_capacity(4 + tile.palette.len() + tile.pixels.len());
    out.extend_from_slice(&tile.width.to_le_bytes());
    out.extend_from_slice(&tile.height.to_le_bytes());
    out.extend_from_slice(&tile.palette);
    out.extend_from_slice(&tile.pixels);
    Cover(out)
}

fn unpack(cover: &Cover) -> Option<Tile> {
    let size = cover.0.get(..4)?;
    let palette = cover.0.get(4..4 + TILE_PALETTE)?;
    let tile = Tile {
        width: u16::from_le_bytes([size[0], size[1]]),
        height: u16::from_le_bytes([size[2], size[3]]),
        palette: palette.to_vec(),
        pixels: cover.0[4 + TILE_PALETTE..].to_vec(),
    };
    (tile.pixels.len() == usize::from(tile.width) * usize::from(tile.height)).then_some(tile)
}

fn incoming(game: &SendGame) -> Result<publish::Incoming> {
    let id = ids::parse_id(&game.game_id)
        .ok_or_else(|| crate::Error(format!("invalid game ID: {}", game.game_id)))?;
    let sha256 = hex32(&game.sha256)
        .ok_or_else(|| crate::Error(format!("invalid sha256 for {}", game.game_id)))?;
    let controls = game
        .controls_json
        .as_deref()
        .map(controls::parse_json)
        .transpose()
        .map_err(crate::Error)?;
    Ok(publish::Incoming {
        id,
        title: game.title.clone(),
        details: game.details.clone(),
        model: Model::from_name(&game.model).unwrap_or(Model::Spectrum48k),
        sha256,
        bytes: game.bytes,
        extension: game.extension.clone(),
        label: game.label.clone(),
        launchable: game.launchable,
        is_default: game.is_default,
        part_order: game.part_order,
        cover: game.cover.as_ref().and_then(unpack),
        replace_cover: game.replace_cover,
        replace_controls: game.replace_controls,
        controls,
    })
}

fn merged(old: &CardFiles, games: &[SendGame], media_dir: &str) -> Result<Merge> {
    let old_was_pre_v12 = old
        .get(INDEX)
        .is_some_and(|b| b.len() >= 12 && u16::from_le_bytes([b[10], b[11]]) < 2);
    let old = parse(old)?;
    let games: Vec<_> = games.iter().map(incoming).collect::<Result<Vec<_>>>()?;
    let merged = publish::merge(old.clone(), &games)?;
    let index_changes = match &old {
        Some((catalog, _)) => {
            *catalog != merged.catalog || (old_was_pre_v12 && !merged.catalog.games.is_empty())
        }
        None => !merged.catalog.games.is_empty(),
    };
    let art_changes = merged.artwork.is_some()
        && old.as_ref().and_then(|(_, a)| a.as_ref()) != merged.artwork.as_ref();
    let tiles = merged.artwork.as_ref().map(|a| a.tiles.len() as u32);
    let mut files = Vec::new();
    // Covers before the index that points at them: until the index lands, the old one still reads.
    if let Some(art) = merged.artwork.as_ref().filter(|_| art_changes) {
        files.push((ARTWORK.to_string(), artwork::encode(art)?));
    }
    if index_changes {
        files.push((
            INDEX.to_string(),
            catalog::encode_v12(&merged.catalog, tiles)?,
        ));
    }
    // The media folder is the shared one inside the platform's folder, which a card's own paths may name.
    let platform = media_dir.rsplit_once('/').map_or("", |(dir, _)| dir);
    let media = merged
        .media
        .iter()
        .map(|m| CardMedia {
            sha256: hex(&m.sha256),
            rel_path: format!("{platform}/{}", catalog::in_platform_folder(&m.path)),
            bytes: u64::from(m.bytes),
            title: m.title.clone(),
            copy_only: m.copy_only,
        })
        .collect();
    let mut notes = Vec::new();
    if merged.covers_dropped > 0 {
        notes.push(format!(
            "The artwork file is full: {} covers are left out.",
            merged.covers_dropped
        ));
    }
    Ok(Merge {
        files,
        media,
        added: merged.added,
        updated: merged.updated,
        covers_added: merged.covers_added,
        controls_count: merged.controls_count,
        controls_replaced: merged.controls_replaced,
        notes,
    })
}

impl LibraryBackend for SpectrumLibrary {
    fn new_game_id(&self, sha256: &str) -> String {
        ids::format_id(&ids::game_id(sha256))
    }

    fn new_game_id_for_title(&self, base_title: &str, sha256: &str) -> String {
        if base_title.trim().is_empty() {
            self.new_game_id(sha256)
        } else {
            ids::format_id(&ids::game_id_for_title(base_title))
        }
    }

    fn default_details(&self, title: &str) -> Option<String> {
        curated::lookup(title).map(|c| c.details.to_string())
    }

    fn library_files(&self) -> &'static [&'static str] {
        &[ARTWORK, INDEX]
    }

    fn index_file(&self) -> &'static str {
        INDEX
    }

    fn max_library_bytes(&self) -> u64 {
        MAX_BYTES as u64
    }

    fn read_index(&self, index: &[u8]) -> std::result::Result<CardIndex, String> {
        let library = catalog::decode(index).map_err(|e| e.to_string())?;
        let mut files = BTreeMap::new();
        let mut controls_map = BTreeMap::new();
        for game in &library.games {
            let gid = ids::format_id(&game.id);
            if let Some(ctl) = &game.controls {
                controls_map.insert(gid.clone(), ctl.to_canonical_json()?);
            }
            for (at, release) in game.releases.iter().enumerate() {
                files.insert(
                    hex(&release.sha256),
                    CardEntry {
                        game_id: gid.clone(),
                        title: game.title.clone(),
                        model: release.model.name().to_string(),
                        is_default: at == usize::from(game.default_release),
                        details: game.details.clone(),
                        card_rel_path: catalog::in_platform_folder(&release.path),
                        format: release.format.name().to_string(),
                        label: release.label.clone(),
                        bytes: u64::from(release.bytes),
                    },
                );
            }
        }
        Ok(CardIndex {
            games: library.games.len() as u32,
            files,
            controls: controls_map,
        })
    }

    fn read_library(&self, files: &CardFiles) -> std::result::Result<Covered, String> {
        let mut covered = Covered::default();
        if let Some((library, _)) = parse(files).map_err(|e| e.to_string())? {
            for game in library.games.iter().filter(|g| g.cover.is_some()) {
                covered.game_ids.insert(ids::format_id(&game.id));
                covered
                    .files
                    .extend(game.releases.iter().map(|r| hex(&r.sha256)));
            }
        }
        Ok(covered)
    }

    fn merge(
        &self,
        old: &CardFiles,
        games: &[SendGame],
        media_dir: &str,
    ) -> std::result::Result<Merge, String> {
        merged(old, games, media_dir).map_err(|e| e.to_string())
    }

    fn card_covers(&self, files: &CardFiles) -> BTreeMap<String, Picture> {
        let Some(library) = files.get(INDEX).and_then(|b| catalog::decode(b).ok()) else {
            return BTreeMap::new();
        };
        let Some(art) = files.get(ARTWORK).and_then(|b| artwork::decode(b).ok()) else {
            return BTreeMap::new();
        };
        library
            .games
            .iter()
            .filter_map(|game| {
                let tile = art.tiles.get(game.cover? as usize)?;
                Some((ids::format_id(&game.id), shown(tile, &art.palette)?))
            })
            .collect()
    }

    fn cover(&self, picture: &Picture) -> Option<Cover> {
        cover::tile_from_rgb(picture.width, picture.height, &picture.rgb)
            .ok()
            .map(|tile| pack(&tile))
    }

    fn show_cover(&self, cover: &Cover) -> Option<Picture> {
        shown(&unpack(cover)?, &[])
    }

    fn picture_sidecars(&self) -> &'static [&'static str] {
        &["scr"]
    }

    fn picture_in(&self, bytes: &[u8], extension: &str) -> Option<Picture> {
        let rgb = screen::render(&screen::find(bytes, extension)?)?;
        Some(Picture {
            width: screen::WIDTH as u32,
            height: screen::HEIGHT as u32,
            rgb,
        })
    }

    fn max_input_bytes(&self) -> u64 {
        convert::MAX_INPUT as u64
    }

    fn convert(
        &self,
        converter: &str,
        input: &[u8],
    ) -> Option<std::result::Result<Option<ConvertedFile>, String>> {
        let converter = convert::converter(converter)?;
        Some(match converter.convert(input) {
            Ok(made) => Ok(made.map(|made| ConvertedFile {
                bytes: made.bytes,
                extension: made.extension.into(),
                fidelity: made.fidelity.name().into(),
            })),
            Err(e) => Err(e.to_string()),
        })
    }

    fn validate_controls(&self, json: &str) -> std::result::Result<String, String> {
        controls::parse_json(json)?.to_canonical_json()
    }

    fn known_controls(&self, title: &str) -> Option<String> {
        curated::lookup(title)?.controls.to_canonical_json().ok()
    }
}

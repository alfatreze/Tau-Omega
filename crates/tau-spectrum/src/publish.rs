//! Works out what a card's library becomes when the user's games are sent to it. What the card already has stays:
//! its games, their files and paths, titles, collections and cover slots. Pure; nothing is written here.

use std::collections::{BTreeMap, BTreeSet};

use tau_engine::variants::{group_key, parse_part_marker};

use crate::{
    MAX_BYTES, Result,
    artwork::{Artwork, BASE_PALETTE, TILE_STRIDE, Tile},
    catalog::{Catalog, Format, Game, Model, Release, device_path, sort_alias},
    controls::GameControls,
    curated, require,
};

/// The interface colours at the start of the base palette, as SpectrumDeck's own tools write them.
const UI_COLOURS: [[u8; 3]; 12] = [
    [0x10, 0x10, 0x10],
    [0xF5, 0xF3, 0xE8],
    [0xB7, 0xB7, 0xAA],
    [0xFF, 0x51, 0x4B],
    [0xEF, 0xD3, 0x47],
    [0x57, 0xB8, 0x79],
    [0x48, 0xBB, 0xCE],
    [0x5D, 0x8F, 0xDB],
    [0x1C, 0x1C, 0x1E],
    [0x3A, 0x3A, 0x3C],
    [0xD2, 0xCE, 0xC2],
    [0x5C, 0x5C, 0x56],
];

fn new_artwork() -> Artwork {
    let mut palette = vec![0; BASE_PALETTE];
    for (slot, colour) in palette.chunks_mut(3).zip(UI_COLOURS) {
        slot.copy_from_slice(&colour);
    }
    Artwork {
        palette,
        tiles: Vec::new(),
    }
}

/// One game to send, with the file chosen for it.
#[derive(Debug, Clone)]
pub struct Incoming {
    pub id: [u8; 16],
    pub title: String,
    pub details: String,
    pub model: Model,
    pub sha256: [u8; 32],
    pub bytes: u32,
    /// Lower-case file extension.
    pub extension: String,
    pub label: String,
    /// The core can start it from its library. Others are only copied.
    pub launchable: bool,
    /// Whether this release should become `default_release` for the game.
    pub is_default: bool,
    /// 1-based multi-part sequence order (`Side 1` -> `Some(1)`), if any.
    pub part_order: Option<u32>,
    pub cover: Option<Tile>,
    pub replace_cover: bool,
    pub controls: Option<GameControls>,
    /// Without `controls`, the built-in ones for this title take the place of the card's.
    pub replace_controls: bool,
}

/// A file the card must hold afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    pub sha256: [u8; 32],
    /// Relative to the media folder.
    pub path: String,
    pub bytes: u32,
    pub title: String,
    pub copy_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub catalog: Catalog,
    /// `None` when the library has no covers.
    pub artwork: Option<Artwork>,
    pub media: Vec<Media>,
    pub added: u32,
    pub updated: u32,
    pub covers_added: u32,
    /// Covers left out because the artwork file is full.
    pub covers_dropped: u32,
    /// Total games carrying `CTL1` control mappings in `catalog`.
    pub controls_count: u32,
    /// Games whose controls were changed to the built-in ones.
    pub controls_replaced: u32,
}

/// A file name the Pocket's browser and the core can both show: plain ASCII, no path characters.
pub fn media_path(title: &str, sha256: &[u8; 32], extension: &str) -> String {
    let mut name: String = sort_free(title)
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_ascii() && !c.is_ascii_control() => c,
            _ => '_',
        })
        .collect();
    name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    name.truncate(80);
    let name = name.trim_matches([' ', '.']);
    let name = if name.is_empty() { "Game" } else { name };
    let short: String = sha256[..4].iter().map(|b| format!("{b:02x}")).collect();
    format!("Games/{name} [{short}].{extension}")
}

/// Accented letters become their plain form, keeping case.
fn sort_free(title: &str) -> String {
    title
        .chars()
        .flat_map(|c| {
            if c.is_ascii() {
                return vec![c];
            }
            let plain = sort_alias(&c.to_string());
            if c.is_uppercase() {
                plain.chars().map(|p| p.to_ascii_uppercase()).collect()
            } else {
                plain.chars().collect()
            }
        })
        .collect()
}

fn clipped(text: &str, bytes: usize) -> String {
    let mut end = text.len().min(bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].replace('\0', " ").trim().to_string()
}

fn fallback_details(model: Model, extension: &str, label: &str) -> String {
    let ext = extension.trim().to_ascii_uppercase();
    let kind = match extension.to_ascii_lowercase().as_str() {
        "tzx" | "tap" => "tape release",
        "z80" | "sna" => "snapshot",
        _ => "release",
    };
    let model_name = match model {
        Model::Spectrum48k => "48K",
        Model::Spectrum128k => "128K",
        Model::Pentagon => "Pentagon",
    };
    let note = label.trim();
    let base = format!("ZX Spectrum {model_name} {kind} ({ext}).");
    if note.is_empty()
        || note.eq_ignore_ascii_case(&ext)
        || note.starts_with("Side ")
        || note.starts_with("Tape ")
        || note.starts_with("Part ")
        || note.starts_with("Disk ")
    {
        base
    } else {
        clipped(&format!("{note}. {base}"), 4096)
    }
}

/// Merges `incoming` into the card's library, or into an empty one.
pub fn merge(card: Option<(Catalog, Option<Artwork>)>, incoming: &[Incoming]) -> Result<Merged> {
    let (mut catalog, mut artwork) = card.unwrap_or_default();
    require(
        catalog.games.iter().all(|g| {
            g.cover.is_none_or(|t| {
                artwork
                    .as_ref()
                    .is_some_and(|a| (t as usize) < a.tiles.len())
            })
        }),
        "the card's library points at covers it does not have",
    )?;
    let before = catalog.clone();
    let mut media: BTreeMap<[u8; 32], Media> = BTreeMap::new();
    let (mut added, mut covers_added, mut covers_dropped) = (0, 0, 0);
    let mut controls_replaced = 0;
    let mut touched = BTreeSet::new();
    let mut part_orders: BTreeMap<[u8; 32], u32> = BTreeMap::new();
    for item in incoming {
        let title = clipped(&item.title, 255);
        require(
            !title.is_empty() && item.bytes > 0,
            "a game without a title or a file",
        )?;
        if let Some(order) = item.part_order {
            part_orders.insert(item.sha256, order);
        }
        // A file the card already lists stays where it is, under the game the card files it under: saved controls
        // belong to that game — except when consolidating a split multi-side/tape release into its base game.
        let owner = catalog
            .games
            .iter()
            .position(|g| g.releases.iter().any(|r| r.sha256 == item.sha256));
        let path = match owner {
            Some(g) => catalog.games[g]
                .releases
                .iter()
                .find(|r| r.sha256 == item.sha256)
                .map(|r| r.path.clone())
                .unwrap_or_default(),
            None => media_path(&title, &item.sha256, &item.extension),
        };
        media.insert(
            item.sha256,
            Media {
                sha256: item.sha256,
                path: path.clone(),
                bytes: item.bytes,
                title: title.clone(),
                copy_only: !item.launchable,
            },
        );
        if !item.launchable {
            continue;
        }
        let Some(format) = Format::from_name(&item.extension).filter(|f| f.launchable()) else {
            return Err(crate::Error(format!(
                "{title}: the core cannot start this kind of file"
            )));
        };
        device_path(&path).or_else(|e| if owner.is_some() { Ok(()) } else { Err(e) })?;
        let target_by_id = catalog.games.iter().position(|g| g.id == item.id);
        let at = match (owner, target_by_id) {
            (Some(old_idx), Some(target_idx))
                if old_idx != target_idx
                    && item.part_order.is_some()
                    && parse_part_marker(&catalog.games[old_idx].title)
                        .is_some_and(|p| group_key(&p.base_title) == group_key(&title)) =>
            {
                // Consolidate split release (e.g. Side 2) into the canonical multi-part game.
                let rel_idx = catalog.games[old_idx]
                    .releases
                    .iter()
                    .position(|r| r.sha256 == item.sha256)
                    .expect("owner must contain item sha256");
                let mut moved = catalog.games[old_idx].releases.remove(rel_idx);
                let next_label = clipped(&item.label, 255);
                if !next_label.is_empty() {
                    moved.label = next_label;
                }
                let inherited_cover = catalog.games[old_idx].cover;
                let inherited_mask = catalog.games[old_idx].collection_mask;
                let inherited_details = catalog.games[old_idx].details.clone();
                let inherited_controls = catalog.games[old_idx].controls.clone();
                let target = &mut catalog.games[target_idx];
                if !target.releases.iter().any(|r| r.sha256 == moved.sha256) {
                    target.releases.push(moved);
                }
                if target.cover.is_none() {
                    target.cover = inherited_cover;
                }
                if target.collection_mask == 0 {
                    target.collection_mask = inherited_mask;
                }
                if target.details.is_empty() && !inherited_details.is_empty() {
                    target.details = inherited_details;
                }
                if target.controls.is_none() {
                    target.controls = inherited_controls;
                }
                target_idx
            }
            (Some(old_idx), _) => old_idx,
            (None, Some(target_idx)) => target_idx,
            (None, None) => {
                added += 1;
                catalog.games.push(Game {
                    id: item.id,
                    sort: sort_alias(&title),
                    title: title.clone(),
                    details: clipped(&item.details, 4096),
                    releases: Vec::new(),
                    default_release: 0,
                    collection_mask: 0,
                    cover: None,
                    controls: item
                        .controls
                        .as_ref()
                        .map(|c| c.canonicalize().map_err(crate::Error))
                        .transpose()?,
                });
                catalog.games.len() - 1
            }
        };
        let game = &mut catalog.games[at];
        if item.part_order.is_some()
            && parse_part_marker(&game.title)
                .is_some_and(|p| group_key(&p.base_title) == group_key(&title))
        {
            game.title = title.clone();
            game.sort = sort_alias(&title);
        }
        let release = match game.releases.iter().position(|r| r.sha256 == item.sha256) {
            Some(i) => {
                let next_label = clipped(&item.label, 255);
                if item.part_order.is_some() && !next_label.is_empty() {
                    game.releases[i].label = next_label;
                }
                i
            }
            None => {
                require(
                    game.releases.len() < usize::from(u16::MAX),
                    "too many files for one game",
                )?;
                game.releases.push(Release {
                    sha256: item.sha256,
                    path,
                    bytes: item.bytes,
                    format,
                    model: item.model,
                    label: clipped(&item.label, 255),
                });
                game.releases.len() - 1
            }
        };
        if item.is_default {
            game.default_release = release as u16;
        }
        let curated_hit = curated::lookup(&game.title);
        if game.details.is_empty() {
            let incoming_details = clipped(&item.details, 4096);
            game.details = if !incoming_details.is_empty() {
                incoming_details
            } else if let Some(entry) = &curated_hit {
                clipped(entry.details, 4096)
            } else {
                fallback_details(item.model, &item.extension, &item.label)
            };
        }
        if let Some(tile) = &item.cover {
            match game.cover {
                None => {
                    let art = artwork.get_or_insert_with(new_artwork);
                    if (art.tiles.len() + 1) * TILE_STRIDE + 1024 > MAX_BYTES {
                        covers_dropped += 1;
                    } else {
                        game.cover = Some(art.tiles.len() as u32);
                        art.tiles.push(tile.clone());
                        covers_added += 1;
                    }
                }
                Some(slot) if item.replace_cover => {
                    let art = artwork.get_or_insert_with(new_artwork);
                    if let Some(existing) = art.tiles.get_mut(slot as usize)
                        && existing != tile
                    {
                        *existing = tile.clone();
                        covers_added += 1;
                    }
                }
                Some(_) => {}
            }
        }
        if let Some(ctl) = &item.controls {
            let canonical = ctl.canonicalize().map_err(crate::Error)?;
            if game.controls.as_ref() != Some(&canonical) {
                game.controls = Some(canonical);
            }
        } else if (game.controls.is_none() || item.replace_controls)
            && let Some(entry) = curated_hit
        {
            let known = Some(entry.controls.canonicalize().map_err(crate::Error)?);
            if game.controls.is_some() && game.controls != known {
                controls_replaced += 1;
            }
            game.controls = known;
        }
        touched.insert(game.id);
    }
    catalog.games.retain(|g| !g.releases.is_empty());
    for game in &mut catalog.games {
        // Order contiguous releases of multi-part sets strictly ascending (Side 1 / Part 1 at index 0).
        let has_part = game
            .releases
            .iter()
            .any(|r| part_orders.contains_key(&r.sha256));
        if has_part && game.releases.len() > 1 {
            let default_sha = game
                .releases
                .get(usize::from(game.default_release))
                .map(|r| r.sha256);
            let mut indexed: Vec<(usize, Release)> = game.releases.drain(..).enumerate().collect();
            indexed.sort_by_key(|(idx, r)| {
                (
                    part_orders.get(&r.sha256).copied().unwrap_or(u32::MAX),
                    *idx,
                )
            });
            game.releases = indexed.into_iter().map(|(_, r)| r).collect();
            game.default_release = default_sha
                .and_then(|sha| game.releases.iter().position(|r| r.sha256 == sha))
                .unwrap_or(0) as u16;
        }
        if game.controls.is_none()
            && let Some(entry) = curated::lookup(&game.title)
        {
            game.controls = Some(entry.controls.canonicalize().map_err(crate::Error)?);
        }
    }
    let updated = catalog
        .games
        .iter()
        .filter(|g| touched.contains(&g.id))
        .filter(|g| before.games.iter().any(|old| old.id == g.id && old != *g))
        .count() as u32;
    catalog
        .games
        .sort_by(|a, b| (&a.sort, a.id).cmp(&(&b.sort, b.id)));
    let mut old_games = before.games.clone();
    old_games.sort_by(|a, b| (&a.sort, a.id).cmp(&(&b.sort, b.id)));
    if catalog.games != old_games || catalog.collections != before.collections {
        catalog.generation = before.generation.saturating_add(1);
    } else {
        // Nothing to say: leave the card's own order.
        catalog = before;
    }
    let controls_count = catalog
        .games
        .iter()
        .filter(|g| g.controls.is_some())
        .count() as u32;
    Ok(Merged {
        catalog,
        artwork,
        media: media.into_values().collect(),
        added,
        updated,
        covers_added,
        covers_dropped,
        controls_count,
        controls_replaced,
    })
}

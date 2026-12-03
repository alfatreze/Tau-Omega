//! Works out what a card's library becomes when the user's games are sent to it. What the card already has stays:
//! its games, their files and paths, titles, collections and cover slots. Pure; nothing is written here.

use std::collections::BTreeMap;

use crate::{
    MAX_BYTES, Result,
    artwork::{Artwork, BASE_PALETTE, TILE_STRIDE, Tile},
    catalog::{Catalog, Format, Game, Model, Release, device_path, sort_alias},
    require,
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
    pub cover: Option<Tile>,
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
    let mut touched = std::collections::BTreeSet::new();
    for item in incoming {
        let title = clipped(&item.title, 255);
        require(
            !title.is_empty() && item.bytes > 0,
            "a game without a title or a file",
        )?;
        // A file the card already lists stays where it is, under the game the card files it under: saved controls
        // belong to that game.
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
        let at = owner.or_else(|| catalog.games.iter().position(|g| g.id == item.id));
        let at = match at {
            Some(at) => at,
            None => {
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
                });
                catalog.games.len() - 1
            }
        };
        let game = &mut catalog.games[at];
        let release = match game.releases.iter().position(|r| r.sha256 == item.sha256) {
            Some(i) => i,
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
        game.default_release = release as u16;
        if game.details.is_empty() {
            game.details = clipped(&item.details, 4096);
        }
        if game.cover.is_none()
            && let Some(tile) = &item.cover
        {
            let art = artwork.get_or_insert_with(new_artwork);
            if (art.tiles.len() + 1) * TILE_STRIDE + 1024 > MAX_BYTES {
                covers_dropped += 1;
            } else {
                game.cover = Some(art.tiles.len() as u32);
                art.tiles.push(tile.clone());
                covers_added += 1;
            }
        }
        touched.insert(game.id);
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
    Ok(Merged {
        catalog,
        artwork,
        media: media.into_values().collect(),
        added,
        updated,
        covers_added,
        covers_dropped,
    })
}

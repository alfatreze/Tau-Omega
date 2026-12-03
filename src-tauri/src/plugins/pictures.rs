//! Cover pictures for Spectrum games: the card's own, else the user's choice or a box picture from Omega's artwork
//! sources, else the loading screen found inside the game's files. Files are only read.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use base64::Engine as _;
use tau_engine::variants::{self, GameCover, GameView, PluginLibrary};
use tau_host::HostStore;
use tau_spectrum::{
    artwork::{Artwork, FIRST_COLOUR, Tile},
    catalog, ids, screen,
};

use super::{IDENTIFY_LIMIT, conversions, failed, library_of, publish::Covers};
use crate::TauError;

/// Covers asked for in one go.
const AT_ONCE: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum From {
    Art,
    Screen,
}

/// What a game's cover can be looked for by.
pub(super) struct Wanted {
    title: String,
    /// `(source, path, format)` of each file that is there, the one to be sent first.
    files: Vec<(String, String, String)>,
}

impl Wanted {
    pub(super) fn of(game: &GameView) -> Self {
        Self {
            title: game.title.clone(),
            files: game
                .releases
                .iter()
                .filter(|r| r.present)
                .map(|r| {
                    (
                        r.release.source_id.clone(),
                        r.release.rel_path.clone(),
                        r.release.format.clone(),
                    )
                })
                .collect(),
        }
    }

    /// The names artwork sources may know the game by: its file's, then its title.
    fn names(&self) -> [Option<String>; 2] {
        let file = self
            .files
            .first()
            .map(|(_, rel, _)| rel.rsplit('/').next().unwrap_or(rel).to_string());
        let titled = self
            .files
            .first()
            .map(|(_, _, format)| format!("{}.{format}", self.title.replace(['/', '\\'], " ")));
        [file, titled]
    }

    fn loading_screen(&self, sources: &BTreeMap<String, String>) -> Option<Tile> {
        self.files.iter().find_map(|(source, rel, format)| {
            let path = PathBuf::from(sources.get(source)?).join(rel);
            let read = |path: &Path| {
                fs::symlink_metadata(path)
                    .is_ok_and(|m| m.is_file() && m.len() <= IDENTIFY_LIMIT)
                    .then(|| fs::read(path).ok())
                    .flatten()
            };
            // A bare screen kept beside the game is taken before the one inside it.
            read(&path.with_extension("scr"))
                .or_else(|| read(&screen_beside(&path, &self.title)?))
                .and_then(|bytes| screen::tile(&bytes, "scr"))
                .or_else(|| screen::tile(&read(&path)?, format))
        })
    }
}

/// A name without what is in brackets, spaces or punctuation: `ManicMiner(Bug-Byte)` and `Manic Miner` agree.
fn loose(name: &str) -> String {
    let mut depth = 0usize;
    name.chars()
        .filter(|c| match c {
            '(' | '[' => {
                depth += 1;
                false
            }
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0 && c.is_alphanumeric(),
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// A bare screen in the game's folder that is named after the game, if not quite after its file.
fn screen_beside(file: &Path, title: &str) -> Option<PathBuf> {
    let wanted = loose(title);
    if wanted.is_empty() {
        return None;
    }
    let mut found: Vec<PathBuf> = fs::read_dir(file.parent()?)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("scr"))
                && path
                    .file_stem()
                    .is_some_and(|s| loose(&s.to_string_lossy()) == wanted)
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// A cover for each game, in order.
pub(super) fn find(
    games: &[Wanted],
    art: &Covers,
    sources: &BTreeMap<String, String>,
) -> Vec<Option<(Tile, From)>> {
    let mut out: Vec<Option<(Tile, From)>> = games.iter().map(|_| None).collect();
    for pass in 0..2 {
        let asked: Vec<(usize, String)> = games
            .iter()
            .enumerate()
            .filter(|(i, _)| out[*i].is_none())
            .filter_map(|(i, g)| {
                let names = g.names();
                let name = names[pass].clone()?;
                (pass == 0 || names[0] != names[1]).then_some((i, name))
            })
            .collect();
        if asked.is_empty() {
            continue;
        }
        let names: Vec<String> = asked.iter().map(|(_, n)| n.clone()).collect();
        let found = art(&names);
        for (i, name) in asked {
            out[i] = found.get(&name).map(|t| (t.clone(), From::Art));
        }
    }
    for (game, slot) in games.iter().zip(&mut out) {
        if slot.is_none() {
            *slot = game.loading_screen(sources).map(|t| (t, From::Screen));
        }
    }
    out
}

/// A tile as a PNG data address. Colours below the tile's own come from the library's shared ones.
fn picture(tile: &Tile, shared: &[u8]) -> Option<String> {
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
    let png = tau_core::image::rgb8_to_png(tile.width, tile.height, &rgb).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

/// The covers the card's library holds, by game ID.
fn on_card(card_core: &Path) -> BTreeMap<String, String> {
    let read = |name: &str| fs::read(card_core.join(name)).ok();
    let Some(library) = read("index.bin").and_then(|b| catalog::decode(&b).ok()) else {
        return BTreeMap::new();
    };
    let Some(art): Option<Artwork> =
        read("artwork.bin").and_then(|b| tau_spectrum::artwork::decode(&b).ok())
    else {
        return BTreeMap::new();
    };
    library
        .games
        .iter()
        .filter_map(|game| {
            let tile = art.tiles.get(game.cover? as usize)?;
            Some((ids::format_id(&game.id), picture(tile, &art.palette)?))
        })
        .collect()
}

pub(super) fn for_screen(
    store: &HostStore,
    plugin_id: &str,
    card: Option<&str>,
    game_ids: &[String],
    art: &Covers,
    converted: &Path,
) -> Result<Vec<GameCover>, TauError> {
    let manifest = library_of(plugin_id)?;
    let shown = card
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(|c| on_card(&Path::new(c).join(&manifest.core_dir)))
        .unwrap_or_default();
    let library: PluginLibrary = store.plugin_library_load(plugin_id).map_err(failed)?;
    let mut items = store
        .vault_list_items(Some(&manifest.platform), None)
        .map_err(failed)?;
    items.extend(conversions::present(&library, converted));
    let games = variants::view(&library, &items, &manifest.formats, &BTreeMap::new());
    let mut sources: BTreeMap<String, String> = store
        .library_source_list()
        .map_err(failed)?
        .into_iter()
        .map(|s| (s.id, s.location))
        .collect();
    sources.insert(
        conversions::SOURCE.into(),
        converted.to_string_lossy().into_owned(),
    );
    let mut out = Vec::new();
    let mut missing = Vec::new();
    for id in game_ids.iter().take(AT_ONCE) {
        if let Some(data_url) = shown.get(id) {
            out.push(GameCover {
                game_id: id.clone(),
                data_url: data_url.clone(),
                source: "card".into(),
            });
        } else if let Some(game) = games.iter().find(|g| &g.game_id == id) {
            missing.push((id, Wanted::of(game)));
        }
    }
    let (ids, wanted): (Vec<_>, Vec<_>) = missing.into_iter().unzip();
    for (id, found) in ids.into_iter().zip(find(&wanted, art, &sources)) {
        let Some((tile, from)) = found else { continue };
        let Some(data_url) = picture(&tile, &[]) else {
            continue;
        };
        out.push(GameCover {
            game_id: id.clone(),
            data_url,
            source: if from == From::Art { "art" } else { "screen" }.into(),
        });
    }
    Ok(out)
}

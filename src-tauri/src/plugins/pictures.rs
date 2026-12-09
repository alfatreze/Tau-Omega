//! Cover pictures for a plugin's games: the card's own, else the user's choice or a box picture from Omega's artwork
//! sources, else a picture the backend finds in or beside the game's files. Files are only read.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use base64::Engine as _;
use tau_engine::{
    backend::{Cover, LibraryBackend, Picture},
    variants::{self, GameCover, GameView, PluginLibrary},
};
use tau_host::HostStore;

use super::{IDENTIFY_LIMIT, Plugin, card_files, conversions, failed, publish::Covers};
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
    pub(super) fn names(&self) -> [Option<String>; 2] {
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

    /// A picture from the game itself: a sidecar kept beside a file is taken before what is inside it.
    fn own_picture(
        &self,
        backend: &dyn LibraryBackend,
        sources: &BTreeMap<String, String>,
    ) -> Option<Cover> {
        self.files.iter().find_map(|(source, rel, format)| {
            let path = PathBuf::from(sources.get(source)?).join(rel);
            let read = |path: &Path| {
                fs::symlink_metadata(path)
                    .is_ok_and(|m| m.is_file() && m.len() <= IDENTIFY_LIMIT)
                    .then(|| fs::read(path).ok())
                    .flatten()
            };
            let beside = backend.picture_sidecars().iter().find_map(|extension| {
                let bytes = read(&path.with_extension(extension))
                    .or_else(|| read(&sidecar_beside(&path, &self.title, extension)?))?;
                backend.picture_in(&bytes, extension)
            });
            beside
                .or_else(|| backend.picture_in(&read(&path)?, format))
                .and_then(|picture| backend.cover(&picture))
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

/// A sidecar in the game's folder that is named after the game, if not quite after its file.
fn sidecar_beside(file: &Path, title: &str, extension: &str) -> Option<PathBuf> {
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
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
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
    backend: &dyn LibraryBackend,
    art: &Covers,
    sources: &BTreeMap<String, String>,
) -> Vec<Option<(Cover, From)>> {
    let mut out: Vec<Option<(Cover, From)>> = games.iter().map(|_| None).collect();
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
            out[i] = found
                .get(&name)
                .and_then(|picture| backend.cover(picture))
                .map(|cover| (cover, From::Art));
        }
    }
    for (game, slot) in games.iter().zip(&mut out) {
        if slot.is_none() {
            *slot = game
                .own_picture(backend, sources)
                .map(|cover| (cover, From::Screen));
        }
    }
    out
}

/// A picture as a PNG data address.
pub(super) fn data_url(picture: &Picture) -> Option<String> {
    let width = u16::try_from(picture.width).ok()?;
    let height = u16::try_from(picture.height).ok()?;
    let png = tau_core::image::rgb8_to_png(width, height, &picture.rgb).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

#[cfg(test)]
pub(super) fn for_screen(
    store: &HostStore,
    plugin: &Plugin,
    card: Option<&str>,
    game_ids: &[String],
    art: &Covers,
    converted: &Path,
) -> Result<Vec<GameCover>, TauError> {
    for_screen_with_overrides(store, plugin, card, game_ids, art, converted, &|_| false)
}

pub(super) fn for_screen_with_overrides(
    store: &HostStore,
    plugin: &Plugin,
    card: Option<&str>,
    game_ids: &[String],
    art: &Covers,
    converted: &Path,
    has_override: &dyn Fn(&str) -> bool,
) -> Result<Vec<GameCover>, TauError> {
    let manifest = &plugin.library;
    // The covers the card's library holds, by game ID.
    let shown: BTreeMap<String, String> = card
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(|c| plugin.backend.card_covers(&card_files(plugin, c)))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, picture)| Some((id, data_url(&picture)?)))
        .collect();
    let library: PluginLibrary = store.plugin_library_load(&plugin.id).map_err(failed)?;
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
        let game_opt = games.iter().find(|g| &g.game_id == id);
        let override_active = game_opt.is_some_and(|game| {
            Wanted::of(game)
                .names()
                .into_iter()
                .flatten()
                .any(|name| has_override(&name))
        });
        if !override_active && let Some(data_url) = shown.get(id) {
            out.push(GameCover {
                game_id: id.clone(),
                data_url: data_url.clone(),
                source: "card".into(),
            });
        } else if let Some(game) = game_opt {
            missing.push((id, Wanted::of(game)));
        }
    }
    let (ids, wanted): (Vec<_>, Vec<_>) = missing.into_iter().unzip();
    for (id, found) in ids
        .into_iter()
        .zip(find(&wanted, plugin.backend, art, &sources))
    {
        let Some((cover, from)) = found else {
            if let Some(data_url) = shown.get(id) {
                out.push(GameCover {
                    game_id: id.clone(),
                    data_url: data_url.clone(),
                    source: "card".into(),
                });
            }
            continue;
        };
        let Some(data_url) = plugin
            .backend
            .show_cover(&cover)
            .as_ref()
            .and_then(data_url)
        else {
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

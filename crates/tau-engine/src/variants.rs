//! A plugin's library of games and the files behind each (D-036, D-038): which game a newly seen file belongs to, and
//! which file of a game is sent to a card. Nothing here knows a format or a core; the plugin supplies both.

use std::collections::{BTreeMap, BTreeSet};

use crate::library_source::VaultItemRecord;
use crate::plugin::FormatManifest;

/// A game the plugin keeps. Its id is permanent.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PluginGame {
    pub game_id: String,
    pub title: String,
    /// Files with this key join this game.
    pub group_key: String,
    pub details: String,
    pub model: String,
    /// The user's own choice of file; empty means Omega picks.
    pub preferred_sha256: Option<String>,
}

/// One file of a game.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PluginRelease {
    pub sha256: String,
    pub game_id: String,
    pub source_id: String,
    pub rel_path: String,
    pub format: String,
    pub label: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes: u64,
}

/// A file Omega made from another one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PluginConversion {
    pub output_sha256: String,
    pub input_sha256: String,
    pub converter_id: String,
    pub fidelity: String,
    pub created_at_unix: i64,
}

/// What a card's library already says about a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardEntry {
    pub game_id: String,
    pub title: String,
    pub model: String,
    /// The card's library starts this file for its game.
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginLibrary {
    pub games: Vec<PluginGame>,
    pub releases: Vec<PluginRelease>,
    pub conversions: Vec<PluginConversion>,
}

/// What a scan of the library sources adds or moves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryChanges {
    pub new_games: Vec<PluginGame>,
    /// New files, and known files now found somewhere else.
    pub releases: Vec<PluginRelease>,
    /// Files of this kind that have not been identified yet, so cannot be listed.
    pub unidentified: u32,
}

/// The title and the bracketed notes of a file name: `Manic Miner (1983)(Bug-Byte)[a]` gives `Manic Miner` and
/// `1983`, `Bug-Byte`, `a`.
pub fn split_title(file_stem: &str) -> (String, Vec<String>) {
    let mut title = String::new();
    let mut tags = Vec::new();
    let mut tag = String::new();
    let mut depth = 0u32;
    for c in file_stem.chars() {
        match c {
            '(' | '[' => {
                if depth == 0 {
                    tag.clear();
                }
                depth += 1;
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 && !tag.trim().is_empty() {
                    tags.push(tag.trim().to_string());
                }
            }
            _ if depth > 0 => tag.push(c),
            '_' => title.push(' '),
            c => title.push(c),
        }
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        (file_stem.trim().to_string(), tags)
    } else {
        (title, tags)
    }
}

/// What an online provider knows about one file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GameFacts {
    pub title: String,
    pub year: Option<u16>,
    pub publisher: Option<String>,
    pub genre: Option<String>,
    pub model: Option<String>,
}

/// A game's name must fit the card's index.
const TITLE_BYTES: usize = 255;

fn tidy(text: &str) -> String {
    let mut out = String::new();
    for c in text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
    {
        if out.len() + c.len_utf8() > TITLE_BYTES {
            break;
        }
        if !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// Shows games under what a provider found for any of their files, by file hash. This changes the picture only; the
/// stored library keeps its own names, so turning the provider off brings them back. Returns the games touched.
pub fn apply_facts(
    library: &mut PluginLibrary,
    facts: &BTreeMap<String, GameFacts>,
) -> BTreeSet<String> {
    let mut found: BTreeMap<&str, &GameFacts> = BTreeMap::new();
    for release in &library.releases {
        if let Some(f) = facts.get(&release.sha256) {
            found.entry(&release.game_id).or_insert(f);
        }
    }
    let mut touched = BTreeSet::new();
    for game in &mut library.games {
        let Some(f) = found.get(game.game_id.as_str()) else {
            continue;
        };
        let title = tidy(&f.title);
        if !title.is_empty() {
            game.title = title;
        }
        let details: Vec<String> = f
            .year
            .map(|y| y.to_string())
            .into_iter()
            .chain(
                [&f.publisher, &f.genre]
                    .into_iter()
                    .flatten()
                    .map(|t| tidy(t)),
            )
            .filter(|t| !t.is_empty())
            .collect();
        if !details.is_empty() {
            game.details = details.join(", ");
        }
        if let Some(model) = &f.model {
            game.model.clone_from(model);
        }
        touched.insert(game.game_id.clone());
    }
    touched
}

/// Titles that differ only in case, spacing or punctuation are the same game.
pub fn group_key(title: &str) -> String {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn model_of(tags: &[String]) -> &'static str {
    let says = |word: &str| {
        tags.iter().any(|t| {
            t.split(['/', '-', ' ', ','])
                .any(|p| p.eq_ignore_ascii_case(word))
        })
    };
    if says("pentagon") {
        "pentagon"
    } else if says("128k") || says("128") {
        "128k"
    } else {
        "48k"
    }
}

fn file_name(rel_path: &str) -> &str {
    rel_path.rsplit('/').next().unwrap_or(rel_path)
}

fn split_name(rel_path: &str) -> (&str, String) {
    match file_name(rel_path).rsplit_once('.') {
        Some((stem, ext)) => (stem, ext.to_ascii_lowercase()),
        None => (file_name(rel_path), String::new()),
    }
}

/// The position of a format in the plugin's list, which is ordered best first.
pub fn format_rank(formats: &[FormatManifest], format: &str) -> usize {
    formats
        .iter()
        .position(|f| f.extension.eq_ignore_ascii_case(format))
        .unwrap_or(formats.len())
}

/// Sorts the library sources' files into games. A file already filed keeps its game for good. A new one takes the id
/// the card gives it, else joins the game with the same title, else starts a game with `derive_id` of its hash.
pub fn file_items(
    library: &PluginLibrary,
    items: &[VaultItemRecord],
    formats: &[FormatManifest],
    card: &BTreeMap<String, CardEntry>,
    derive_id: impl Fn(&str) -> String,
) -> LibraryChanges {
    let known: BTreeMap<&str, &PluginRelease> = library
        .releases
        .iter()
        .map(|r| (r.sha256.as_str(), r))
        .collect();
    let mut changes = LibraryChanges::default();
    let mut wanted: Vec<(usize, String, &VaultItemRecord, String)> = Vec::new();
    for item in items {
        let (_, ext) = split_name(&item.rel_path);
        let rank = format_rank(formats, &ext);
        if rank == formats.len() {
            continue;
        }
        match item.raw_sha256.as_deref() {
            Some(sha) => wanted.push((rank, sha.to_ascii_lowercase(), item, ext)),
            None => changes.unidentified += 1,
        }
    }
    // Best format first, so it names the game and its id; then by place, so the result does not depend on scan order.
    wanted.sort_by(|a, b| {
        (a.0, &a.2.rel_path, &a.2.source_id).cmp(&(b.0, &b.2.rel_path, &b.2.source_id))
    });

    let present: BTreeSet<(&str, &str, &str)> = wanted
        .iter()
        .map(|(_, sha, item, _)| {
            (
                sha.as_str(),
                item.source_id.as_str(),
                item.rel_path.as_str(),
            )
        })
        .collect();
    let mut seen = BTreeSet::new();
    let mut fresh = Vec::new();
    for (_, sha, item, ext) in &wanted {
        if seen.contains(sha.as_str()) {
            continue;
        }
        match known.get(sha.as_str()) {
            Some(release) => {
                let there = (
                    sha.as_str(),
                    release.source_id.as_str(),
                    release.rel_path.as_str(),
                );
                if !present.contains(&there) {
                    changes.releases.push(PluginRelease {
                        source_id: item.source_id.clone(),
                        rel_path: item.rel_path.clone(),
                        ..(*release).clone()
                    });
                }
            }
            None => fresh.push((sha, *item, ext)),
        }
        seen.insert(sha.as_str());
    }

    let mut by_key: BTreeMap<String, String> = library
        .games
        .iter()
        .map(|g| (g.group_key.clone(), g.game_id.clone()))
        .collect();
    let mut ids: BTreeSet<String> = library.games.iter().map(|g| g.game_id.clone()).collect();
    // Files the card already knows go first, so their games are there for the others to join.
    fresh.sort_by_key(|(sha, _, _)| !card.contains_key(sha.as_str()));
    for (sha, item, ext) in fresh {
        let (stem, _) = split_name(&item.rel_path);
        let (title, tags) = split_title(stem);
        let key = group_key(&title);
        let on_card = card.get(sha.as_str());
        let game_id = match on_card {
            Some(entry) => entry.game_id.clone(),
            None => by_key.get(&key).cloned().unwrap_or_else(|| derive_id(sha)),
        };
        if ids.insert(game_id.clone()) {
            changes.new_games.push(PluginGame {
                game_id: game_id.clone(),
                title: on_card.map_or(title, |e| e.title.clone()),
                group_key: key.clone(),
                details: String::new(),
                model: on_card.map_or_else(|| model_of(&tags).to_string(), |e| e.model.clone()),
                preferred_sha256: None,
            });
        }
        by_key.entry(key).or_insert_with(|| game_id.clone());
        changes.releases.push(PluginRelease {
            sha256: sha.clone(),
            game_id,
            source_id: item.source_id.clone(),
            rel_path: item.rel_path.clone(),
            format: ext.clone(),
            label: if tags.is_empty() {
                ext.to_ascii_uppercase()
            } else {
                tags.join(", ")
            },
            bytes: item.bytes,
        });
    }
    changes
}

impl PluginLibrary {
    /// The library with `changes` in it, as the host stores it.
    pub fn apply(&mut self, changes: &LibraryChanges) {
        self.games.extend(changes.new_games.iter().cloned());
        for release in &changes.releases {
            match self
                .releases
                .iter_mut()
                .find(|r| r.sha256 == release.sha256)
            {
                Some(old) => *old = release.clone(),
                None => self.releases.push(release.clone()),
            }
        }
    }
}

/// One file as the preferred-file rule sees it.
#[derive(Debug, Clone, Copy)]
pub struct ReleaseFacts<'a> {
    pub sha256: &'a str,
    pub rel_path: &'a str,
    pub launchable: bool,
    /// Position of its format in the plugin's list.
    pub rank: usize,
    /// When Omega made it from another file.
    pub converted_at: Option<i64>,
    /// The file is still in a library source.
    pub present: bool,
    /// The card already starts this file for its game.
    pub card_default: bool,
}

/// The file of a game to send: the user's choice; else, among the files the core can start (if there are any), the
/// newest conversion, else the file the card already starts, else the best original. Files that have gone missing are
/// only picked when nothing else is left.
pub fn preferred<'a>(releases: &[ReleaseFacts<'a>], chosen: Option<&str>) -> Option<&'a str> {
    if let Some(r) = releases
        .iter()
        .find(|r| chosen.is_some_and(|c| c == r.sha256))
    {
        return Some(r.sha256);
    }
    releases
        .iter()
        .min_by_key(|r| {
            (
                !r.present,
                !r.launchable,
                r.converted_at.is_none(),
                std::cmp::Reverse(r.converted_at),
                !r.card_default,
                r.rank,
                r.rel_path,
                r.sha256,
            )
        })
        .map(|r| r.sha256)
}

/// One file as the library screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ReleaseView {
    pub release: PluginRelease,
    pub launchable: bool,
    pub present: bool,
    pub on_card: bool,
    pub preferred: bool,
    /// The hash of the file Omega made this one from.
    pub converted_from: Option<String>,
    /// A conversion that may not behave like its original.
    pub untested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct GameView {
    pub game_id: String,
    pub title: String,
    pub model: String,
    /// Year, publisher and kind, when known.
    pub details: String,
    /// Best first, the preferred file leading.
    pub releases: Vec<ReleaseView>,
    pub on_card: bool,
    /// The user picked the file to send.
    pub chosen: bool,
}

/// What was found of the plugin's library on the open card.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "state", rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum CardLibrary {
    #[default]
    NoCard,
    /// The card has no library yet.
    Empty,
    /// Omega cannot read what is there, and will not write over it unasked.
    Unreadable { problem: String },
    Present {
        games: u32,
        files: u32,
        /// Games on the card that the user's sources do not hold.
        only_on_card: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct LibraryView {
    /// By title.
    pub games: Vec<GameView>,
    pub unidentified: u32,
    pub card: CardLibrary,
    /// Files that could not be converted, and why.
    pub conversion_problems: Vec<String>,
}

/// The screen's picture of a library, after `changes` from [`file_items`] have been applied to it.
pub fn view(
    library: &PluginLibrary,
    items: &[VaultItemRecord],
    formats: &[FormatManifest],
    card: &BTreeMap<String, CardEntry>,
) -> Vec<GameView> {
    let present: BTreeSet<String> = items
        .iter()
        .filter_map(|i| i.raw_sha256.as_deref().map(str::to_ascii_lowercase))
        .collect();
    let made: BTreeMap<&str, &PluginConversion> = library
        .conversions
        .iter()
        .map(|c| (c.output_sha256.as_str(), c))
        .collect();
    let mut files: BTreeMap<&str, Vec<&PluginRelease>> = BTreeMap::new();
    for release in &library.releases {
        files.entry(&release.game_id).or_default().push(release);
    }
    let mut games: Vec<GameView> = library
        .games
        .iter()
        .filter_map(|game| {
            let mine = files.get(game.game_id.as_str())?;
            let facts: Vec<ReleaseFacts<'_>> = mine
                .iter()
                .map(|r| {
                    let rank = format_rank(formats, &r.format);
                    ReleaseFacts {
                        sha256: &r.sha256,
                        rel_path: &r.rel_path,
                        launchable: formats.get(rank).is_some_and(|f| f.launchable),
                        rank,
                        converted_at: made.get(r.sha256.as_str()).map(|c| c.created_at_unix),
                        present: present.contains(&r.sha256),
                        card_default: card.get(&r.sha256).is_some_and(|e| e.is_default),
                    }
                })
                .collect();
            let first = preferred(&facts, game.preferred_sha256.as_deref());
            let mut releases: Vec<(usize, ReleaseView)> = mine
                .iter()
                .zip(&facts)
                .map(|(r, f)| {
                    (
                        f.rank,
                        ReleaseView {
                            release: (*r).clone(),
                            launchable: f.launchable,
                            present: f.present,
                            on_card: card.contains_key(&r.sha256),
                            preferred: first == Some(f.sha256),
                            converted_from: made.get(f.sha256).map(|c| c.input_sha256.clone()),
                            untested: made.get(f.sha256).is_some_and(|c| c.fidelity != "lossless"),
                        },
                    )
                })
                .collect();
            releases.sort_by(|a, b| {
                (!a.1.preferred, a.0, &a.1.release.rel_path).cmp(&(
                    !b.1.preferred,
                    b.0,
                    &b.1.release.rel_path,
                ))
            });
            let releases: Vec<ReleaseView> = releases.into_iter().map(|(_, r)| r).collect();
            Some(GameView {
                game_id: game.game_id.clone(),
                title: game.title.clone(),
                model: game.model.clone(),
                details: game.details.clone(),
                on_card: releases.iter().any(|r| r.on_card),
                releases,
                chosen: game
                    .preferred_sha256
                    .as_deref()
                    .is_some_and(|c| mine.iter().any(|r| r.sha256 == c)),
            })
        })
        .collect();
    games.sort_by(|a, b| {
        (a.title.to_lowercase(), &a.game_id).cmp(&(b.title.to_lowercase(), &b.game_id))
    });
    games
}

/// Which conversions the user wants.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ConversionSettings {
    /// Convert new files as they are found.
    pub auto: bool,
    /// Converters switched on or off; the others keep their default.
    pub converters: BTreeMap<String, bool>,
}

impl Default for ConversionSettings {
    fn default() -> Self {
        Self {
            auto: true,
            converters: BTreeMap::new(),
        }
    }
}

impl ConversionSettings {
    pub fn wants(&self, converter: &crate::plugin::ConverterManifest) -> bool {
        self.converters
            .get(&converter.id)
            .copied()
            .unwrap_or(converter.default_on)
    }
}

/// What the user chose for sending a library to a card.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PublishOptions {
    pub conversions: ConversionSettings,
    /// Online providers the user has turned on; their stored findings name the games.
    pub providers: Vec<String>,
    /// Add cover pictures for games the card has none for.
    pub covers: bool,
    /// Put a new library over one Omega cannot read, after backing it up.
    pub replace_unreadable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PublishFile {
    /// Relative to the card.
    pub rel_path: String,
    pub title: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes: u64,
    /// Copied, but the core cannot start it from its library.
    pub copy_only: bool,
}

/// A game's cover picture, for the library screen.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct GameCover {
    pub game_id: String,
    pub data_url: String,
    /// `card`, `art` (a box picture) or `screen` (the game's own loading screen).
    pub source: String,
}

/// One round of asking a provider about files it has not been asked about.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct LookupReport {
    pub asked: u32,
    pub found: u32,
    /// Games still to ask about.
    pub remaining: u32,
    /// Why this round stopped early.
    pub problem: Option<String>,
}

/// What sending would do. Nothing has been written.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PublishPlan {
    /// Send this back to carry the plan out; it changes if anything it was built from changes.
    pub plan_id: String,
    pub games_added: u32,
    pub games_updated: u32,
    pub covers_added: u32,
    pub files: Vec<PublishFile>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes_to_write: u64,
    /// The card's library files will be rewritten.
    pub writes_library: bool,
    /// Why the card's library cannot be read, when it cannot.
    pub unreadable: Option<String>,
    /// Reasons the plan cannot be carried out.
    pub blockers: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PublishReport {
    pub files_copied: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes_written: u64,
    pub backup_dir: Option<String>,
}

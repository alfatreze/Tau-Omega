//! What belongs on a card (D-048), and how that differs from what is there. Only compares and proposes: the changes the
//! user ticks go through the waiting list (`offline_intent`), which reads, backs up and checks as for any other send.

use crate::{
    filetypes,
    layout::{DestRequest, library_dest},
    offline_intent::{IntentOpKind, IntentRequest},
    platforms,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum ProfileEntryKind {
    Collection,
    System,
    Game,
}

/// Which files of a game go to the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum ProfileVersions {
    /// The version the Library shows for the game.
    #[default]
    Best,
    /// The one the "one version per game" filter keeps, which leaves out demos and unfinished games.
    OnePerGame,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ProfileEntry {
    pub kind: ProfileEntryKind,
    /// The collection's id, the system, or the game's key (`system:title`).
    pub key: String,
    pub title: String,
    #[cfg_attr(feature = "serde", serde(default))]
    pub versions: ProfileVersions,
}

/// What a card should hold. The first entries matter most: when a card is full, the last ones are left out first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct CardProfile {
    pub id: String,
    pub name: String,
    #[cfg_attr(feature = "serde", serde(default))]
    pub entries: Vec<ProfileEntry>,
    /// Games that never go to the card, whatever the entries say.
    #[cfg_attr(feature = "serde", serde(default))]
    pub never: Vec<ProfileEntry>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

impl CardProfile {
    /// Without empty and repeated entries.
    pub fn tidy(mut self) -> Self {
        self.name = self.name.trim().to_string();
        for list in [&mut self.entries, &mut self.never] {
            let mut seen = BTreeSet::new();
            list.retain(|e| {
                !e.key.trim().is_empty() && seen.insert(format!("{:?} {}", e.kind, e.key))
            });
        }
        self.never.retain(|e| e.kind == ProfileEntryKind::Game);
        self
    }
}

/// A card that is known, and the profile it has.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ProfileCard {
    pub card_id: String,
    pub label: String,
    pub path: String,
    pub hardware_id: String,
    pub profile_id: Option<String>,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ProfileBook {
    pub profiles: Vec<CardProfile>,
    pub cards: Vec<ProfileCard>,
}

/// A library file the profile asks for, as the interface works it out.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ProfileWant {
    pub title: String,
    pub source_id: String,
    pub rel_path: String,
    /// The entry it comes from, counted from the first.
    pub entry: usize,
}

/// One file to be on the card: its name beside the game's own file, its size and its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedFile {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

/// A game to be on the card. The first file is the game's own, the others are the tracks of its disc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedGame {
    pub title: String,
    pub platform: Option<String>,
    pub source_path: String,
    pub entry: usize,
    /// Empty when the library file cannot be read.
    pub files: Vec<WantedFile>,
}

/// The patched version of a game, made while sending. Only the Send window makes it; it is not to be taken for a file
/// that no longer belongs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchedGame {
    pub title: String,
    pub platform: Option<String>,
    pub file_name: String,
}

/// The cores of a card for one system.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SystemOnCard {
    /// The platform folder, as the card spells it.
    pub folder: String,
    /// The file types its cores list; empty when they do not say.
    pub loads: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum ProfileGroup {
    Add,
    /// Omega sent the file that is on the card, and the library has another one now.
    Newer,
    /// The card has a file there that Omega did not send, or that changed since.
    Changed,
    /// Sent by Omega, not changed since, and not in the profile.
    Leaving,
    NeedsYou,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum ProfileWhy {
    NoSystem,
    NoCore,
    /// Another game of the profile has this name on the card.
    SameName,
    /// The library file is gone or cannot be read.
    Unreadable,
    Patched,
    /// The cores for this system do not list this type of file.
    NotListed,
    /// A file with this name was there already.
    NotOurs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ProfileChange {
    pub group: ProfileGroup,
    pub why: Option<ProfileWhy>,
    pub title: String,
    pub platform_id: Option<String>,
    pub dest_rel_path: Option<String>,
    /// The entry of the profile it comes from.
    pub entry: Option<usize>,
    pub files: usize,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes_to_write: u64,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes_freed: u64,
    /// Ticked at first.
    pub ticked: bool,
    /// What goes on the waiting list when the user agrees. Empty when nothing can be done from here.
    pub requests: Vec<IntentRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ProfileReview {
    pub changes: Vec<ProfileChange>,
    /// Games that are on the card as the library has them.
    pub in_place: usize,
    /// Files in the folders of these systems that Omega did not send, or that changed since: never offered.
    pub left_alone: usize,
    /// `null` when the card cannot be measured.
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub free_bytes: Option<u64>,
}

/// What is known about the card, asked for as it is needed.
pub trait CardView {
    /// Size and SHA-256 of a file on the card.
    fn file(&mut self, rel_path: &str) -> Option<(u64, String)>;
    /// The tracks a disc file on the card names, by their place on the card.
    fn tracks(&mut self, rel_path: &str) -> Vec<String>;
}

pub struct ProfileCompare<'a> {
    pub hardware_id: &'a str,
    /// By canonical platform id.
    pub systems: &'a BTreeMap<String, SystemOnCard>,
    pub wanted: &'a [WantedGame],
    pub patched: &'a [PatchedGame],
    /// What Omega put on this card: place and SHA-256.
    pub sent: &'a BTreeMap<String, String>,
    /// Every file in the folders of these systems, to count the ones that are left alone.
    pub in_folders: &'a [String],
}

/// The folders of a card that hold games; nothing elsewhere is ever offered for removal.
fn holds_games(rel_path: &str) -> bool {
    let top = rel_path
        .split('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    top == "assets" || top == "roms"
}

fn place(
    hardware_id: &str,
    systems: &BTreeMap<String, SystemOnCard>,
    platform: Option<&str>,
    file_name: &str,
) -> Result<(String, bool), ProfileWhy> {
    let platform = platform
        .map(platforms::canonical_id)
        .filter(|p| !p.is_empty() && !["common", "other"].contains(&p.as_str()))
        .ok_or(ProfileWhy::NoSystem)?;
    let on_card = systems.get(&platform).ok_or(ProfileWhy::NoCore)?;
    let dest = library_dest(&DestRequest {
        hardware_id,
        core_platform: Some(&on_card.folder),
        item_platform: Some(&platform),
        file_name,
        folder: None,
    })
    .ok_or(ProfileWhy::NoSystem)?;
    let listed =
        on_card.loads.is_empty() || on_card.loads.contains(&filetypes::extension_of(file_name));
    Ok((dest, listed))
}

fn beside(game: &str, name: &str) -> String {
    game.rsplit_once('/').map_or_else(
        || name.to_string(),
        |(folder, _)| format!("{folder}/{name}"),
    )
}

fn name_in(rel_path: &str) -> String {
    rel_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(rel_path)
        .to_lowercase()
}

/// How the card differs from the profile. `free_bytes` is for the caller to add.
pub fn compare(c: &ProfileCompare<'_>, card: &mut dyn CardView) -> ProfileReview {
    let sent: BTreeMap<String, (&String, &String)> = c
        .sent
        .iter()
        .map(|(rel, sha)| (rel.to_lowercase(), (rel, sha)))
        .collect();
    // The places the profile fills, and with what. A card does not tell capitals apart.
    let mut taken: BTreeMap<String, &str> = BTreeMap::new();
    // Games that belong here but have no place now. Their files on the card are not to be taken for ones that left.
    let mut unplaced: BTreeSet<(Option<String>, String)> = BTreeSet::new();
    let mut changes = Vec::new();
    let (mut in_place, mut left_alone) = (0, 0);

    for game in c.wanted {
        let mut change = ProfileChange {
            group: ProfileGroup::NeedsYou,
            why: None,
            title: game.title.clone(),
            platform_id: game.platform.clone(),
            dest_rel_path: None,
            entry: Some(game.entry),
            files: game.files.len(),
            bytes_to_write: 0,
            bytes_freed: 0,
            ticked: false,
            requests: Vec::new(),
        };
        let name = game
            .source_path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&game.source_path);
        let (dest, listed) = match place(c.hardware_id, c.systems, game.platform.as_deref(), name) {
            Ok(placed) => placed,
            Err(why) => {
                let system = (why == ProfileWhy::NoCore)
                    .then(|| game.platform.as_deref().map(platforms::canonical_id))
                    .flatten();
                unplaced.insert((system.clone(), name.to_lowercase()));
                unplaced.extend(
                    game.files
                        .iter()
                        .map(|f| (system.clone(), name_in(&f.name))),
                );
                change.why = Some(why);
                changes.push(change);
                continue;
            }
        };
        change.dest_rel_path = Some(dest.clone());
        let places: Vec<(String, &WantedFile)> = game
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                (
                    if i == 0 {
                        dest.clone()
                    } else {
                        beside(&dest, &f.name)
                    },
                    f,
                )
            })
            .collect();
        if places.is_empty() {
            // It cannot be read now, but it does belong here.
            taken.entry(dest.to_lowercase()).or_insert("");
            change.why = Some(ProfileWhy::Unreadable);
            changes.push(change);
            continue;
        }
        if places.iter().any(|(at, f)| {
            taken
                .get(&at.to_lowercase())
                .is_some_and(|sha| *sha != f.sha256)
        }) {
            change.why = Some(ProfileWhy::SameName);
            changes.push(change);
            continue;
        }
        if taken.contains_key(&dest.to_lowercase()) {
            continue;
        }
        let (mut missing, mut newer, mut changed, mut not_ours) = (false, false, false, false);
        let mut there_now = None;
        for (i, (at, file)) in places.iter().enumerate() {
            let first = taken.insert(at.to_lowercase(), &file.sha256).is_none();
            if !first {
                continue;
            }
            let now = card.file(at);
            if i == 0 {
                there_now = now.as_ref().map(|(_, sha)| sha.clone());
            }
            match now {
                Some((_, sha)) if sha == file.sha256 => continue,
                Some((bytes, sha)) => {
                    change.bytes_freed += bytes;
                    match sent.get(&at.to_lowercase()) {
                        Some((_, was)) if **was == sha => newer = true,
                        Some(_) => changed = true,
                        None => not_ours = true,
                    }
                }
                None => missing = true,
            }
            change.bytes_to_write += file.bytes;
        }
        change.group = if changed || not_ours {
            ProfileGroup::Changed
        } else if newer {
            ProfileGroup::Newer
        } else if missing {
            ProfileGroup::Add
        } else {
            in_place += 1;
            continue;
        };
        change.why = if !listed {
            Some(ProfileWhy::NotListed)
        } else if not_ours {
            Some(ProfileWhy::NotOurs)
        } else {
            None
        };
        change.ticked = change.group != ProfileGroup::Changed && listed;
        change.requests = vec![IntentRequest {
            op_kind: IntentOpKind::CopyToCard,
            title: game.title.clone(),
            source_path: Some(game.source_path.clone()),
            dest_rel_path: dest,
            patch_spec: None,
            card_sha256: Some(there_now.unwrap_or_default()),
        }];
        changes.push(change);
    }

    for game in c.patched {
        let Ok((dest, _)) = place(
            c.hardware_id,
            c.systems,
            game.platform.as_deref(),
            &game.file_name,
        ) else {
            continue;
        };
        if taken.insert(dest.to_lowercase(), "").is_none() && card.file(&dest).is_none() {
            changes.push(ProfileChange {
                group: ProfileGroup::NeedsYou,
                why: Some(ProfileWhy::Patched),
                title: game.title.clone(),
                platform_id: game.platform.clone(),
                dest_rel_path: Some(dest),
                entry: None,
                files: 1,
                bytes_to_write: 0,
                bytes_freed: 0,
                ticked: false,
                requests: Vec::new(),
            });
        }
    }

    left_alone += c
        .in_folders
        .iter()
        .map(|rel| rel.to_lowercase())
        .filter(|place| !taken.contains_key(place) && !sent.contains_key(place))
        .count();
    // Only what Omega sent, and only as it was sent.
    let mut leaving: BTreeMap<String, (&String, &String)> = sent
        .into_iter()
        .filter(|(place, (rel, _))| {
            let system = rel.split('/').nth(1).map(platforms::canonical_id);
            let name = name_in(rel);
            !taken.contains_key(place)
                && holds_games(rel)
                && !unplaced.contains(&(None, name.clone()))
                && !unplaced.contains(&(system, name))
        })
        .collect();
    let mut sets: Vec<Vec<(&String, &String)>> = Vec::new();
    let discs: Vec<String> = leaving
        .keys()
        .filter(|p| matches!(filetypes::extension_of(p).as_str(), "cue" | "gdi"))
        .cloned()
        .collect();
    for disc in discs {
        let Some(own) = leaving.remove(&disc) else {
            continue;
        };
        let tracks = card.tracks(own.0);
        let mut set = vec![own];
        set.extend(
            tracks
                .iter()
                .filter_map(|t| leaving.remove(&t.to_lowercase())),
        );
        sets.push(set);
    }
    sets.extend(leaving.into_values().map(|file| vec![file]));
    sets.sort();
    for set in sets {
        let there: Vec<(&String, u64, &String, bool)> = set
            .iter()
            .filter_map(|(rel, was)| {
                card.file(rel)
                    .map(|(bytes, sha)| (*rel, bytes, *was, sha == **was))
            })
            .collect();
        if there.iter().any(|(.., same)| !same) {
            left_alone += there.len();
            continue;
        }
        let Some((first, ..)) = there.first() else {
            continue;
        };
        let name = first.rsplit('/').next().unwrap_or(first);
        let title = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        changes.push(ProfileChange {
            group: ProfileGroup::Leaving,
            why: None,
            title: title.to_string(),
            platform_id: first.split('/').nth(1).map(platforms::canonical_id),
            dest_rel_path: Some((*first).clone()),
            entry: None,
            files: there.len(),
            bytes_to_write: 0,
            bytes_freed: there.iter().map(|(_, bytes, ..)| bytes).sum(),
            ticked: false,
            requests: there
                .iter()
                .map(|(rel, _, was, _)| IntentRequest {
                    op_kind: IntentOpKind::RemoveFromCard,
                    title: title.to_string(),
                    source_path: None,
                    dest_rel_path: (*rel).clone(),
                    patch_spec: None,
                    card_sha256: Some((*was).clone()),
                })
                .collect(),
        });
    }

    ProfileReview {
        changes,
        in_place,
        left_alone,
        free_bytes: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Card {
        files: BTreeMap<String, String>,
        tracks: BTreeMap<String, Vec<String>>,
    }

    impl CardView for Card {
        fn file(&mut self, rel: &str) -> Option<(u64, String)> {
            let found = self
                .files
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(rel))?;
            Some((10, found.1.clone()))
        }
        fn tracks(&mut self, rel: &str) -> Vec<String> {
            self.tracks.get(rel).cloned().unwrap_or_default()
        }
    }

    fn game(name: &str, platform: Option<&str>, sha: &str) -> WantedGame {
        WantedGame {
            title: name.into(),
            platform: platform.map(Into::into),
            source_path: format!("/lib/{name}"),
            entry: 0,
            files: vec![WantedFile {
                name: name.into(),
                bytes: 100,
                sha256: sha.into(),
            }],
        }
    }

    fn pairs(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect()
    }

    fn systems() -> BTreeMap<String, SystemOnCard> {
        let of = |folder: &str, loads: &[&str]| SystemOnCard {
            folder: folder.into(),
            loads: loads.iter().map(|s| (*s).to_string()).collect(),
        };
        BTreeMap::from([
            ("gb".into(), of("gb", &["gb"])),
            ("psx".into(), of("PSX", &[])),
        ])
    }

    fn run(
        wanted: &[WantedGame],
        patched: &[PatchedGame],
        sent: &[(&str, &str)],
        card: &mut Card,
    ) -> ProfileReview {
        let c = ProfileCompare {
            hardware_id: "analogue_pocket",
            systems: &systems(),
            wanted,
            patched,
            sent: &pairs(sent),
            in_folders: &card.files.keys().cloned().collect::<Vec<_>>(),
        };
        compare(&c, card)
    }

    fn short(r: &ProfileReview) -> Vec<(&str, ProfileGroup, Option<ProfileWhy>, bool)> {
        r.changes
            .iter()
            .map(|c| (c.title.as_str(), c.group, c.why, c.ticked))
            .collect()
    }

    #[test]
    fn each_game_lands_in_its_group() {
        let mut card = Card {
            files: pairs(&[
                ("Assets/gb/common/same.gb", "1"),
                ("Assets/gb/common/Newer.gb", "old"),
                ("Assets/gb/common/edited.gb", "edited"),
                ("Assets/gb/common/theirs.gb", "x"),
            ]),
            ..Card::default()
        };
        let gb = Some("gb");
        let wanted = [
            game("new.gb", gb, "1"),
            game("same.gb", gb, "1"),
            game("newer.gb", gb, "2"),
            game("edited.gb", gb, "2"),
            game("theirs.gb", gb, "2"),
            game("zipped.zip", gb, "2"),
            game("unfiled.bin", None, "2"),
            game("game.sfc", Some("snes"), "2"),
            WantedGame {
                files: vec![],
                ..game("gone.gb", gb, "")
            },
        ];
        let sent = [
            ("Assets/gb/common/Newer.gb", "old"),
            ("Assets/gb/common/edited.gb", "before"),
        ];
        let r = run(&wanted, &[], &sent, &mut card);
        use ProfileGroup::*;
        assert_eq!(
            short(&r),
            [
                ("new.gb", Add, None, true),
                ("newer.gb", Newer, None, true),
                ("edited.gb", Changed, None, false),
                ("theirs.gb", Changed, Some(ProfileWhy::NotOurs), false),
                ("zipped.zip", Add, Some(ProfileWhy::NotListed), false),
                ("unfiled.bin", NeedsYou, Some(ProfileWhy::NoSystem), false),
                ("game.sfc", NeedsYou, Some(ProfileWhy::NoCore), false),
                ("gone.gb", NeedsYou, Some(ProfileWhy::Unreadable), false),
            ]
        );
        assert_eq!(r.in_place, 1);
        let reviewed = |i: usize| r.changes[i].requests[0].card_sha256.as_deref();
        assert_eq!(
            (reviewed(0), reviewed(1), reviewed(3)),
            (Some(""), Some("old"), Some("x"))
        );
        assert!(
            r.changes
                .iter()
                .filter(|c| c.group == NeedsYou)
                .all(|c| c.requests.is_empty())
        );
    }

    #[test]
    fn only_unchanged_files_omega_sent_are_offered_for_removal() {
        let on_card = [
            ("Assets/gb/common/out.gb", "1"),
            ("Assets/gb/common/edited.gb", "2"),
            ("Assets/gb/common/theirs.gb", "3"),
            ("Saves/gb/common/out.sav", "4"),
            ("Assets/gb/common/gone unreadable.gb", "5"),
        ];
        let mut card = Card {
            files: pairs(&on_card),
            ..Card::default()
        };
        let sent = [
            ("Assets/gb/common/out.gb", "1"),
            ("Assets/gb/common/edited.gb", "1"),
            ("Assets/gb/common/deleted.gb", "1"),
            ("Saves/gb/common/out.sav", "4"),
            ("Assets/gb/common/gone unreadable.gb", "5"),
        ];
        let wanted = [WantedGame {
            files: vec![],
            ..game("gone unreadable.gb", Some("gb"), "")
        }];
        let r = run(&wanted, &[], &sent, &mut card);
        let leaving: Vec<_> = r
            .changes
            .iter()
            .filter(|c| c.group == ProfileGroup::Leaving)
            .collect();
        assert_eq!(leaving.len(), 1);
        assert_eq!(
            (
                leaving[0].title.as_str(),
                leaving[0].ticked,
                leaving[0].bytes_freed
            ),
            ("out", false, 10)
        );
        assert_eq!(
            leaving[0].requests[0].dest_rel_path,
            "Assets/gb/common/out.gb"
        );
        assert_eq!(r.left_alone, 2, "one changed since, one not from Omega");
    }

    #[test]
    fn a_game_without_a_core_is_not_offered_for_removal() {
        let mut card = Card {
            files: pairs(&[("Assets/snes/common/Game.sfc", "1")]),
            ..Card::default()
        };
        let r = run(
            &[game("Game.sfc", Some("snes"), "1")],
            &[],
            &[("Assets/snes/common/Game.sfc", "1")],
            &mut card,
        );
        assert_eq!(
            short(&r),
            [(
                "Game.sfc",
                ProfileGroup::NeedsYou,
                Some(ProfileWhy::NoCore),
                false
            )]
        );
    }

    #[test]
    fn a_disc_comes_and_goes_with_its_tracks() {
        let track = |n: &str, sha: &str| WantedFile {
            name: n.into(),
            bytes: 1000,
            sha256: sha.into(),
        };
        let mut disc = game("Game.cue", Some("psx"), "c");
        disc.files
            .extend([track("Game 1.bin", "t1"), track("Game 2.bin", "t2")]);
        let wanted = [disc];
        let mut card = Card {
            files: pairs(&[
                ("Assets/PSX/common/Game.cue", "c"),
                ("Assets/PSX/common/Game 1.bin", "t1"),
            ]),
            ..Card::default()
        };
        let sent = [
            ("Assets/PSX/common/Game.cue", "c"),
            ("Assets/PSX/common/Game 1.bin", "t1"),
            ("Assets/PSX/common/Game 2.bin", "t2"),
        ];
        let r = run(&wanted, &[], &sent, &mut card);
        assert_eq!(short(&r), [("Game.cue", ProfileGroup::Add, None, true)]);
        assert_eq!((r.changes[0].bytes_to_write, r.changes[0].files), (1000, 3));

        card.files
            .insert("Assets/PSX/common/Game 2.bin".into(), "t2".into());
        assert_eq!(run(&wanted, &[], &sent, &mut card).in_place, 1);
        card.tracks.insert(
            "Assets/PSX/common/Game.cue".into(),
            vec![
                "Assets/PSX/common/Game 1.bin".into(),
                "Assets/PSX/common/Game 2.bin".into(),
            ],
        );
        let r = run(&[], &[], &sent, &mut card);
        assert_eq!(r.changes.len(), 1);
        assert_eq!(
            (
                r.changes[0].files,
                r.changes[0].requests.len(),
                r.changes[0].bytes_freed
            ),
            (3, 3, 30)
        );
        // One track changed: the whole disc stays.
        card.files
            .insert("Assets/PSX/common/Game 2.bin".into(), "other".into());
        let r = run(&[], &[], &sent, &mut card);
        assert_eq!((r.changes.len(), r.left_alone), (0, 3));
    }

    #[test]
    fn one_place_holds_one_game_and_a_patched_one_is_not_leaving() {
        let gb = Some("gb");
        let wanted = [
            game("a.gb", gb, "1"),
            game("A.gb", gb, "2"),
            game("a.gb", gb, "1"),
        ];
        let patched = |name: &str| PatchedGame {
            title: format!("{name} patched"),
            platform: Some("gb".into()),
            file_name: name.into(),
        };
        let mut card = Card {
            files: pairs(&[("Assets/gb/common/there.gb", "p")]),
            ..Card::default()
        };
        let sent = [("Assets/gb/common/there.gb", "p")];
        let r = run(
            &wanted,
            &[patched("there.gb"), patched("not yet.gb")],
            &sent,
            &mut card,
        );
        assert_eq!(
            short(&r),
            [
                ("a.gb", ProfileGroup::Add, None, true),
                (
                    "A.gb",
                    ProfileGroup::NeedsYou,
                    Some(ProfileWhy::SameName),
                    false
                ),
                (
                    "not yet.gb patched",
                    ProfileGroup::NeedsYou,
                    Some(ProfileWhy::Patched),
                    false
                ),
            ]
        );
    }

    #[test]
    fn a_profile_keeps_each_entry_once() {
        let entry = |kind, key: &str| ProfileEntry {
            kind,
            key: key.into(),
            title: key.into(),
            versions: ProfileVersions::Best,
        };
        let p = CardProfile {
            name: "  Trip ".into(),
            entries: vec![
                entry(ProfileEntryKind::System, "gb"),
                entry(ProfileEntryKind::System, "gb"),
                entry(ProfileEntryKind::Collection, "gb"),
                entry(ProfileEntryKind::Game, " "),
            ],
            never: vec![
                entry(ProfileEntryKind::System, "gb"),
                entry(ProfileEntryKind::Game, "gb:x"),
            ],
            ..CardProfile::default()
        }
        .tidy();
        assert_eq!(
            (p.name.as_str(), p.entries.len(), p.never.len()),
            ("Trip", 2, 1)
        );
    }
}

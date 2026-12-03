//! How files become games, and which file of a game is sent.

use std::collections::BTreeMap;

use tau_engine::library_source::VaultItemRecord;
use tau_engine::plugin::FormatManifest;
use tau_engine::variants::{
    CardEntry, PluginLibrary, ReleaseFacts, file_items, preferred, split_title, view,
};

fn formats() -> Vec<FormatManifest> {
    [("tzx", true), ("tap", true), ("z80", true), ("trd", false)]
        .map(|(e, launchable)| FormatManifest {
            extension: e.into(),
            label: e.to_uppercase(),
            launchable,
        })
        .to_vec()
}

fn item(rel: &str, sha: Option<&str>) -> VaultItemRecord {
    VaultItemRecord {
        source_id: "s".into(),
        rel_path: rel.into(),
        platform_id: Some("zxspectrum".into()),
        title: rel.into(),
        canonical_title: None,
        region: None,
        bytes: 10,
        hash_method: None,
        raw_crc32: None,
        raw_sha256: sha.map(Into::into),
        normalized_crc32: None,
        normalized_sha256: None,
        dat_verified: false,
        updated_at_unix: 0,
        internal_id: None,
        internal_title: None,
        parent_rel_path: None,
        mod_label: None,
        is_recognized: true,
        system_file: false,
    }
}

fn derive(sha: &str) -> String {
    format!("derived-{sha}")
}

#[test]
fn titles_lose_their_bracketed_notes() {
    let (title, tags) = split_title("Manic_Miner (1983)(Bug-Byte)[a]");
    assert_eq!(title, "Manic Miner");
    assert_eq!(tags, ["1983", "Bug-Byte", "a"]);
    assert_eq!(split_title("(1983)").0, "(1983)");
}

#[test]
fn files_with_one_title_become_one_game_named_by_the_best_format() {
    let items = [
        item("zx/Manic Miner (128K).z80", Some("b")),
        item("zx/manic miner.tzx", Some("a")),
        item("zx/Jet Pac.tap", Some("c")),
        item("zx/copy/Jet Pac.tap", Some("c")),
        item("zx/Jet Pac.txt", Some("d")),
        item("zx/Atic Atac.tap", None),
    ];
    let changes = file_items(
        &PluginLibrary::default(),
        &items,
        &formats(),
        &BTreeMap::new(),
        derive,
    );
    assert_eq!(changes.unidentified, 1);
    assert_eq!(changes.new_games.len(), 2);
    assert_eq!(changes.releases.len(), 3);
    let miner = &changes.new_games[0];
    assert_eq!(
        (miner.game_id.as_str(), miner.title.as_str()),
        ("derived-a", "manic miner")
    );
    assert!(
        changes
            .releases
            .iter()
            .filter(|r| r.game_id == "derived-a")
            .count()
            == 2
    );
}

#[test]
fn known_files_keep_their_game_and_only_follow_moves() {
    let mut library = PluginLibrary::default();
    let first = [item("zx/Jet Pac.tap", Some("c"))];
    library.apply(&file_items(
        &library,
        &first,
        &formats(),
        &BTreeMap::new(),
        derive,
    ));

    let again = file_items(&library, &first, &formats(), &BTreeMap::new(), derive);
    assert!(again.new_games.is_empty() && again.releases.is_empty());

    let moved = [
        item("zx/old/Renamed.tap", Some("c")),
        item("zx/Jet Pac.tzx", Some("e")),
    ];
    let changes = file_items(&library, &moved, &formats(), &BTreeMap::new(), derive);
    assert!(changes.new_games.is_empty(), "the new tape joins the game");
    assert!(changes.releases.iter().all(|r| r.game_id == "derived-c"));
    library.apply(&changes);
    assert_eq!(library.releases.len(), 2);
    assert_eq!(library.releases[0].rel_path, "zx/old/Renamed.tap");
}

#[test]
fn the_card_decides_the_id_of_a_file_it_already_has() {
    let card = BTreeMap::from([(
        "b".to_string(),
        CardEntry {
            game_id: "from-card".into(),
            title: "Card Title".into(),
            model: "128k".into(),
            is_default: false,
        },
    )]);
    let items = [
        item("zx/Game.tzx", Some("a")),
        item("zx/Game.z80", Some("b")),
    ];
    let changes = file_items(&PluginLibrary::default(), &items, &formats(), &card, derive);
    assert_eq!(changes.new_games.len(), 1);
    assert_eq!(changes.new_games[0].game_id, "from-card");
    assert_eq!(changes.new_games[0].title, "Card Title");
    assert!(changes.releases.iter().all(|r| r.game_id == "from-card"));
}

#[test]
fn preferred_file_follows_choice_then_conversion_then_launchable_rank() {
    let fact = |sha: &'static str, launchable, rank, converted_at, present| ReleaseFacts {
        sha256: sha,
        rel_path: sha,
        launchable,
        rank,
        converted_at,
        present,
        card_default: false,
    };
    let disk = fact("disk", false, 0, None, true);
    let tape = fact("tape", true, 1, None, true);
    let old = fact("old", true, 2, Some(5), true);
    let new = fact("new", true, 2, Some(9), true);
    let gone = fact("gone", true, 0, Some(99), false);
    assert_eq!(preferred(&[disk, tape], None), Some("tape"));
    assert_eq!(preferred(&[disk, tape, old, new, gone], None), Some("new"));
    assert_eq!(preferred(&[disk, tape, new], Some("disk")), Some("disk"));
    assert_eq!(preferred(&[gone, disk], Some("unknown")), Some("disk"));
    assert_eq!(preferred(&[gone], None), Some("gone"));
    assert_eq!(preferred(&[], None), None);
    // A conversion the core cannot start does not displace a file it can.
    let made_disk = fact("made", false, 3, Some(50), true);
    assert_eq!(preferred(&[made_disk, tape], None), Some("tape"));
    assert_eq!(preferred(&[made_disk, disk], None), Some("made"));
    // What the card already starts stays, unless the user picks another file or Omega has made a new one.
    let started = ReleaseFacts {
        card_default: true,
        ..fact("started", true, 3, None, true)
    };
    assert_eq!(preferred(&[tape, started], None), Some("started"));
    assert_eq!(preferred(&[tape, started], Some("tape")), Some("tape"));
    assert_eq!(preferred(&[tape, started, new], None), Some("new"));
}

#[test]
fn the_view_leads_with_the_preferred_file_and_marks_missing_ones() {
    let mut library = PluginLibrary::default();
    let items = [
        item("zx/Zub.tap", Some("z")),
        item("zx/Atom.trd", Some("t")),
        item("zx/Atom.z80", Some("s")),
    ];
    library.apply(&file_items(
        &library,
        &items,
        &formats(),
        &BTreeMap::new(),
        derive,
    ));
    let card = BTreeMap::from([(
        "t".to_string(),
        CardEntry {
            game_id: "derived-s".into(),
            title: "Atom".into(),
            model: "48k".into(),
            is_default: false,
        },
    )]);
    let games = view(&library, &items[1..], &formats(), &card);
    assert_eq!(games[0].title, "Atom");
    assert!(games[0].on_card);
    assert_eq!(games[0].releases[0].release.sha256, "s");
    assert!(games[0].releases[0].preferred && !games[0].releases[1].launchable);
    assert!(!games[1].releases[0].present);
}

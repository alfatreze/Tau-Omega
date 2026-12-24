//! What a card's library becomes when games are sent to it.

use tau_spectrum::{
    artwork,
    catalog::{self, Model},
    cover::tile_from_rgb,
    publish::{Incoming, media_path, merge},
};

fn fixture() -> (catalog::Catalog, artwork::Artwork) {
    let read = |name: &str| {
        std::fs::read(format!(
            "{}/../../testdata/spectrumdeck/library-v1/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    (
        catalog::decode(&read("index.bin")).unwrap(),
        artwork::decode(&read("artwork.bin")).unwrap(),
    )
}

fn incoming(n: u8, title: &str, extension: &str) -> Incoming {
    Incoming {
        id: [n; 16],
        title: title.into(),
        details: String::new(),
        model: Model::Spectrum48k,
        sha256: [n; 32],
        bytes: 100,
        extension: extension.into(),
        label: "Mine".into(),
        launchable: matches!(extension, "tap" | "tzx" | "z80" | "sna"),
        is_default: true,
        part_order: None,
        cover: Some(tile_from_rgb(4, 4, &[n; 48]).unwrap()),
        replace_cover: false,
        replace_controls: false,
        controls: None,
    }
}

fn written(m: &tau_spectrum::publish::Merged) {
    let art = m.artwork.as_ref();
    let bytes = catalog::encode(&m.catalog, art.map(|a| a.tiles.len() as u32)).unwrap();
    assert_eq!(catalog::decode(&bytes).unwrap(), m.catalog);
    if let Some(a) = art {
        assert_eq!(&artwork::decode(&artwork::encode(a).unwrap()).unwrap(), a);
    }
}

#[test]
fn starts_a_library_on_an_empty_card() {
    let m = merge(
        None,
        &[
            incoming(2, "Zub", "tap"),
            incoming(1, "Ábaco: 2?", "z80"),
            incoming(3, "Disk", "trd"),
        ],
    )
    .unwrap();
    assert_eq!(
        (m.added, m.updated, m.covers_added, m.media.len()),
        (2, 0, 2, 3)
    );
    assert_eq!(m.catalog.generation, 1);
    let titles: Vec<&str> = m.catalog.games.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, ["Ábaco: 2?", "Zub"]);
    assert_eq!(
        m.catalog.games[0].releases[0].path,
        "Games/Abaco 2 [01010101].z80"
    );
    assert!(
        m.media
            .iter()
            .any(|f| f.copy_only && f.path.ends_with(".trd"))
    );
    written(&m);
}

#[test]
fn keeps_everything_the_card_had() {
    let (card, art) = fixture();
    let m = merge(
        Some((card.clone(), Some(art.clone()))),
        &[incoming(7, "Aaa New", "tzx")],
    )
    .unwrap();
    assert_eq!((m.added, m.updated), (1, 0));
    assert_eq!(m.catalog.generation, card.generation + 1);
    assert_eq!(m.catalog.collections, card.collections);
    for old in &card.games {
        assert!(m.catalog.games.contains(old), "{} changed", old.title);
    }
    let new_art = m.artwork.as_ref().unwrap();
    assert_eq!(&new_art.tiles[..art.tiles.len()], &art.tiles[..]);
    assert_eq!(new_art.palette, art.palette);
    written(&m);

    // Sending the same thing again changes nothing.
    let again = merge(
        Some((m.catalog.clone(), m.artwork.clone())),
        &[incoming(7, "Aaa New", "tzx")],
    )
    .unwrap();
    assert_eq!((again.added, again.updated, again.covers_added), (0, 0, 0));
    assert_eq!(again.catalog, m.catalog);
    assert_eq!(again.artwork, m.artwork);
}

#[test]
fn another_file_joins_its_game_and_becomes_the_default() {
    let first = merge(None, &[incoming(1, "Jet Pac", "tap")]).unwrap();
    let mut second = incoming(9, "Jet Pac (fixed)", "z80");
    second.id = [1; 16];
    let m = merge(
        Some((first.catalog.clone(), first.artwork.clone())),
        &[second],
    )
    .unwrap();
    assert_eq!((m.added, m.updated, m.covers_added), (0, 1, 0));
    let game = &m.catalog.games[0];
    assert_eq!(
        (
            game.title.as_str(),
            game.releases.len(),
            game.default_release
        ),
        ("Jet Pac", 2, 1)
    );
    written(&m);
}

#[test]
fn a_file_the_card_knows_stays_under_the_cards_game_and_path() {
    let (card, art) = fixture();
    let theirs = card.games[3].clone();
    let mut mine = incoming(1, "Another name", "tap");
    mine.sha256 = theirs.releases[0].sha256;
    // The fixture's files are not real programs, so the card keeps their declared kind.
    let m = merge(Some((card, Some(art))), &[mine]).unwrap();
    assert_eq!(m.added, 0);
    assert_eq!(m.media[0].path, theirs.releases[0].path);
    assert!(
        m.catalog
            .games
            .iter()
            .any(|g| g.id == theirs.id && g.title == theirs.title)
    );
}

#[test]
fn media_names_are_safe() {
    assert_eq!(
        media_path("../..", &[0xab; 32], "tap"),
        "Games/Game [abababab].tap"
    );
    assert!(media_path(&"é".repeat(300), &[0; 32], "tzx").len() <= 227);
}

#[test]
fn replace_cover_updates_existing_tile_when_requested() {
    let first = Incoming {
        cover: Some(tile_from_rgb(4, 4, &[10; 48]).unwrap()),
        ..incoming(1, "Miner", "tap")
    };
    let m1 = merge(None, &[first]).unwrap();
    assert_eq!(m1.covers_added, 1);

    let replacement_tile = tile_from_rgb(4, 4, &[240; 48]).unwrap();
    let keep = Incoming {
        cover: Some(replacement_tile.clone()),
        replace_cover: false,
        replace_controls: false,
        ..incoming(1, "Miner", "tap")
    };
    let m_keep = merge(Some((m1.catalog.clone(), m1.artwork.clone())), &[keep]).unwrap();
    assert_eq!(m_keep.covers_added, 0);
    assert_ne!(m_keep.artwork.as_ref().unwrap().tiles[0], replacement_tile);

    let replace = Incoming {
        cover: Some(replacement_tile.clone()),
        replace_cover: true,
        replace_controls: false,
        ..incoming(1, "Miner", "tap")
    };
    let m_rep = merge(Some((m1.catalog, m1.artwork)), &[replace]).unwrap();
    assert_eq!(m_rep.covers_added, 1);
    assert_eq!(m_rep.artwork.as_ref().unwrap().tiles[0], replacement_tile);
}

#[test]
fn consolidates_split_card_parts_and_populates_curated_details_and_controls() {
    let mut s2 = incoming(2, "Dynamite Dan", "tzx");
    s2.id = [1; 16];
    s2.label = "Side 2 (TZX)".into();
    s2.is_default = false;
    s2.part_order = Some(2);
    s2.cover = None;

    let mut s1 = incoming(1, "Dynamite Dan", "tzx");
    s1.id = [1; 16];
    s1.label = "Side 1 (TZX)".into();
    s1.is_default = true;
    s1.part_order = Some(1);

    // Pre-existing split card (like generation 4 on Pocket) with Side 1 & Side 2 separate.
    let split_card = catalog::Catalog {
        generation: 4,
        games: vec![
            catalog::Game {
                id: [1; 16],
                title: "Dynamite Dan - Side 1".into(),
                sort: "dynamite dan - side 1".into(),
                details: String::new(),
                releases: vec![catalog::Release {
                    sha256: [1; 32],
                    path: "Games/Dynamite Dan - Side 1 [01010101].tzx".into(),
                    bytes: 100,
                    format: catalog::Format::Tzx,
                    model: Model::Spectrum48k,
                    label: "TZX".into(),
                }],
                default_release: 0,
                collection_mask: 0,
                cover: None,
                controls: None,
            },
            catalog::Game {
                id: [2; 16],
                title: "Dynamite Dan - Side 2".into(),
                sort: "dynamite dan - side 2".into(),
                details: String::new(),
                releases: vec![catalog::Release {
                    sha256: [2; 32],
                    path: "Games/Dynamite Dan - Side 2 [02020202].tzx".into(),
                    bytes: 100,
                    format: catalog::Format::Tzx,
                    model: Model::Spectrum48k,
                    label: "TZX".into(),
                }],
                default_release: 0,
                collection_mask: 0,
                cover: None,
                controls: None,
            },
        ],
        collections: Default::default(),
    };

    let m = merge(Some((split_card, None)), &[s2, s1]).unwrap();
    assert_eq!(m.catalog.games.len(), 1);
    let dan = &m.catalog.games[0];
    assert_eq!(dan.id, [1; 16]);
    assert_eq!(dan.title, "Dynamite Dan");
    assert_eq!(dan.releases.len(), 2);
    assert_eq!(dan.default_release, 0);
    assert_eq!(dan.releases[0].label, "Side 1 (TZX)");
    assert_eq!(dan.releases[1].label, "Side 2 (TZX)");
    assert!(dan.details.contains("Mirrorsoft"));
    assert!(dan.controls.is_some());
    written(&m);
}

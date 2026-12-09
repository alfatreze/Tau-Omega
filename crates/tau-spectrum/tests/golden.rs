//! Bytes checked against SpectrumDeck's synthetic library (`testdata/spectrumdeck`).

use std::path::PathBuf;

use serde_json::Value;
use sha2::{Digest, Sha256};
use tau_spectrum::{
    artwork,
    catalog::{self, Catalog, Format, Game, Model, Release, sort_alias},
};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testdata/spectrumdeck/library-v1")
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap()
}

fn uuid_bytes(text: &str) -> [u8; 16] {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
}

/// The catalog as SpectrumDeck's authoring file describes it.
fn authored() -> Catalog {
    let doc: Value = serde_json::from_slice(&read("catalog.json")).unwrap();
    let text = |v: &Value| v.as_str().unwrap().to_string();
    let games = doc["games"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| Game {
            id: uuid_bytes(g["id"].as_str().unwrap()),
            title: text(&g["title"]),
            sort: sort_alias(g["title"].as_str().unwrap()),
            details: text(&g["details"]),
            releases: g["releases"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let media = read(r["path"].as_str().unwrap());
                    Release {
                        sha256: Sha256::digest(&media).into(),
                        path: text(&r["path"]),
                        bytes: media.len() as u32,
                        format: Format::from_name(r["format"].as_str().unwrap()).unwrap(),
                        model: Model::from_name(r["model"].as_str().unwrap()).unwrap(),
                        label: text(&r["label"]),
                    }
                })
                .collect(),
            default_release: g["defaultRelease"].as_u64().unwrap_or(0) as u16,
            collection_mask: g["collectionMask"].as_u64().unwrap_or(0) as u32,
            cover: g["coverTile"].as_u64().map(|v| v as u32),
            controls: None,
        })
        .collect();
    Catalog {
        generation: doc["generation"].as_u64().unwrap() as u32,
        games,
        collections: doc["collections"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(bit, name)| (bit as u8, text(name)))
            .collect(),
    }
}

#[test]
fn writes_the_same_index_as_spectrumdeck() {
    let art = artwork::decode(&read("artwork.bin")).unwrap();
    let got = catalog::encode(&authored(), Some(art.tiles.len() as u32)).unwrap();
    assert!(got == read("index.bin"), "index.bin differs");
}

#[test]
fn reads_the_index_back() {
    assert_eq!(catalog::decode(&read("index.bin")).unwrap(), authored());
}

#[test]
fn rewrites_the_same_artwork() {
    let bytes = read("artwork.bin");
    let art = artwork::decode(&bytes).unwrap();
    assert!(!art.tiles.is_empty());
    assert!(
        artwork::encode(&art).unwrap() == bytes,
        "artwork.bin differs"
    );
}

#[test]
fn refuses_damaged_files() {
    for (name, decode) in [
        (
            "index.bin",
            (|b: &[u8]| catalog::decode(b).is_ok()) as fn(&[u8]) -> bool,
        ),
        ("artwork.bin", |b| artwork::decode(b).is_ok()),
    ] {
        let good = read(name);
        assert!(decode(&good));
        for at in (0..good.len()).step_by(if good.len() > 20_000 { 997 } else { 1 }) {
            let mut bad = good.clone();
            bad[at] ^= 0x40;
            assert!(!decode(&bad), "{name}: change at {at} accepted");
        }
        for cut in [0, 1, 39, 63, good.len() - 1] {
            assert!(!decode(&good[..cut]), "{name}: cut to {cut} accepted");
        }
    }
}

#[test]
fn will_not_write_what_the_device_cannot_read() {
    let base = authored();
    let broken = |change: &dyn Fn(&mut Catalog)| {
        let mut c = base.clone();
        change(&mut c);
        catalog::encode(&c, Some(64)).unwrap_err().0
    };
    broken(&|c| c.games[0].releases[0].path = format!("{}.tap", "a".repeat(224)));
    broken(&|c| c.games[0].releases[0].path = "Games/Café.tap".into());
    broken(&|c| c.games[0].releases[0].path = "../outside.tap".into());
    broken(&|c| c.games[1].id = c.games[0].id);
    broken(&|c| c.games[1].releases[0].sha256 = c.games[0].releases[0].sha256);
    broken(&|c| c.games[0].default_release = 9);
    broken(&|c| c.games[0].releases.clear());
    broken(&|c| c.games[0].cover = Some(64));
    broken(&|c| c.games[0].title.clear());
}

#[test]
fn sort_alias_drops_accents_and_case() {
    assert_eq!(sort_alias("Ábaco ÉLITE ñandú"), "abaco elite nandu");
    assert_eq!(sort_alias("007 Spy"), "007 spy");
}

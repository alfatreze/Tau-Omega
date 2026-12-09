//! Drift checks verifying `tau-spectrum` against SpectrumDeck's published
//! `sd-catalog-contract.v1.json`.

use std::collections::BTreeSet;

use serde_json::Value;
use tau_engine::backend::LibraryBackend;
use tau_spectrum::{
    MAX_BYTES, SpectrumLibrary, artwork,
    catalog::{
        self, Catalog, Format, MAX_COLLECTIONS, MAX_DEVICE_PATH, MAX_LEGACY_PREFIXED_PATH, Model,
        device_path,
    },
    convert::converter,
    ids,
};

fn load_contract() -> Value {
    let raw = include_str!("../../../docs/spectrumdeck/sd-catalog-contract.v1.json");
    serde_json::from_str(raw).expect("valid sd-catalog-contract.v1.json")
}

#[test]
fn contract_core_and_layout_match() {
    let doc = load_contract();
    assert_eq!(doc["contractVersion"].as_str(), Some("1.0.0"));
    assert_eq!(
        doc["core"]["identifier"].as_str(),
        Some("alfatreze.SpectrumDeck")
    );
    assert_eq!(doc["core"]["platform"].as_str(), Some("spectrumdeck"));

    let writable: BTreeSet<&str> = doc["sdLayout"]["writableBySync"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["filename"].as_str().unwrap())
        .collect();
    let library_files: BTreeSet<&str> = SpectrumLibrary.library_files().iter().copied().collect();
    assert_eq!(library_files, writable);
}

#[test]
fn contract_index_and_artwork_containers_match() {
    let doc = load_contract();
    let idx = &doc["containers"]["index"];
    assert_eq!(idx["maxFileBytes"].as_u64(), Some(MAX_BYTES as u64));
    assert_eq!(
        idx["navTrailer"]["collectionNameEntries"].as_u64(),
        Some(u64::from(MAX_COLLECTIONS))
    );

    let encoded_idx = catalog::encode(&Catalog::default(), None).unwrap();
    assert_eq!(&encoded_idx[..8], idx["magic"].as_str().unwrap().as_bytes());
    let header_bytes = idx["headerBytes"].as_u64().unwrap() as usize;
    let nav_bytes = idx["navTrailer"]["bytes"].as_u64().unwrap() as usize;
    assert!(encoded_idx.len() >= header_bytes + nav_bytes);
    let major = u16::from_le_bytes([encoded_idx[8], encoded_idx[9]]);
    let minor = u16::from_le_bytes([encoded_idx[10], encoded_idx[11]]);
    assert_eq!(u64::from(major), idx["major"].as_u64().unwrap());
    assert_eq!(u64::from(minor), idx["recommendedMinor"].as_u64().unwrap());

    let art_spec = &doc["containers"]["artwork"];
    assert_eq!(
        art_spec["maxWidth"].as_u64(),
        Some(u64::from(artwork::WIDTH))
    );
    assert_eq!(
        art_spec["maxHeight"].as_u64(),
        Some(u64::from(artwork::HEIGHT))
    );
    assert_eq!(
        art_spec["globalPaletteBytes"].as_u64(),
        Some(artwork::BASE_PALETTE as u64)
    );
    assert_eq!(
        art_spec["coverPaletteRange"][0].as_u64(),
        Some(u64::from(artwork::FIRST_COLOUR))
    );
    assert_eq!(
        art_spec["variants"]["v1.1"]["perTilePaletteBytes"].as_u64(),
        Some(artwork::TILE_PALETTE as u64)
    );
    assert_eq!(
        art_spec["variants"]["v1.1"]["tileStrideBytes"].as_u64(),
        Some(artwork::TILE_STRIDE as u64)
    );

    let sample_art = artwork::Artwork {
        palette: vec![0; artwork::BASE_PALETTE],
        tiles: vec![],
    };
    let encoded_art = artwork::encode(&sample_art).unwrap();
    assert_eq!(
        &encoded_art[..8],
        art_spec["magic"].as_str().unwrap().as_bytes()
    );
}

#[test]
fn contract_path_bounds_and_forbidden_forms_match() {
    let doc = load_contract();
    let paths = &doc["paths"];
    assert_eq!(
        paths["universalSafeRelPathMaxBytes"].as_u64(),
        Some(MAX_DEVICE_PATH as u64)
    );
    assert_eq!(
        paths["forms"]["assets-root-prefixed"]["maxRelPathBytes"].as_u64(),
        Some(MAX_LEGACY_PREFIXED_PATH as u64)
    );

    // 227-byte common-relative path is accepted; 228-byte is rejected.
    let rel_ok = format!(
        "Games/{}.tap",
        "a".repeat(MAX_DEVICE_PATH - "Games/.tap".len())
    );
    assert_eq!(rel_ok.len(), MAX_DEVICE_PATH);
    assert!(device_path(&rel_ok).is_ok());

    let rel_too_long = format!("{rel_ok}x");
    assert!(device_path(&rel_too_long).is_err());

    // Legacy `common/`-prefixed path is accepted up to 234 bytes and rejected at 235 bytes.
    let legacy_ok = format!(
        "common/Games/{}.tap",
        "b".repeat(MAX_LEGACY_PREFIXED_PATH - "common/Games/.tap".len())
    );
    assert_eq!(legacy_ok.len(), MAX_LEGACY_PREFIXED_PATH);
    assert!(device_path(&legacy_ok).is_ok());

    let legacy_too_long = format!("{legacy_ok}x");
    assert!(device_path(&legacy_too_long).is_err());

    for bad in [
        "/Games/a.tap",
        "Games\\a.tap",
        "Games:a.tap",
        "Games//a.tap",
        "../a.tap",
        "Games/\na.tap",
    ] {
        assert!(device_path(bad).is_err(), "accepted invalid path: {bad}");
    }
}

#[test]
fn contract_formats_models_and_game_id_namespace_match() {
    let doc = load_contract();
    let launchable: BTreeSet<(String, u16)> = doc["formats"]["launchableFromLibrary"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["name"].as_str().unwrap().to_string(),
                f["formatId"].as_u64().unwrap() as u16,
            )
        })
        .collect();

    let all_formats = [
        Format::Fixture,
        Format::Tap,
        Format::Tzx,
        Format::Z80,
        Format::Sna,
        Format::Dsk,
        Format::Trd,
        Format::Vhd,
        Format::Szx,
    ];
    let code_launchable: BTreeSet<(String, u16)> = all_formats
        .into_iter()
        .filter(|f| f.launchable())
        .map(|f| (f.name().to_string(), f.code()))
        .collect();
    assert_eq!(code_launchable, launchable);

    let models = doc["formats"]["models"].as_object().unwrap();
    assert_eq!(
        models["48k"].as_u64(),
        Some(u64::from(Model::Spectrum48k.code()))
    );
    assert_eq!(
        models["128k"].as_u64(),
        Some(u64::from(Model::Spectrum128k.code()))
    );
    assert_eq!(
        models["pentagon"].as_u64(),
        Some(u64::from(Model::Pentagon.code()))
    );

    assert_eq!(
        doc["gameId"]["uuid5Namespace"].as_str(),
        Some(ids::format_id(&ids::NAMESPACE).as_str())
    );
}

fn build_tzx(blocks: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"ZXTape!\x1a\x01\x14".to_vec();
    for (id, body) in blocks {
        out.push(*id);
        out.extend_from_slice(body);
    }
    out
}

fn caveat_block_body(id: u8) -> Vec<u8> {
    match id {
        // Zero-length underflow blocks (`docs/issues/006`)
        0x13 => vec![0],
        0x21 => vec![0],
        0x30 => vec![0],
        0x31 => vec![0, 0],
        0x32 => vec![0, 0],
        0x33 => vec![0],
        0x35 => {
            let mut b = vec![b' '; 16];
            b.extend_from_slice(&0u32.to_le_bytes());
            b
        }
        // Unhandled desync / flow blocks (`docs/issues/006`)
        0x18 => {
            let mut body = vec![0, 0, 0xb8, 0x88, 0, 1];
            body.extend_from_slice(&2u32.to_le_bytes());
            body.extend([10, 10]);
            [(body.len() as u32).to_le_bytes().to_vec(), body].concat()
        }
        0x19 => {
            let mut body = vec![5, 0];
            body.extend_from_slice(&2u32.to_le_bytes());
            body.extend([2, 2]);
            body.extend_from_slice(&3u32.to_le_bytes());
            body.extend([2, 2]);
            for (flags, pulses) in [(0u8, [1000u16, 0]), (1, [50, 60])] {
                body.push(flags);
                for p in pulses {
                    body.extend_from_slice(&p.to_le_bytes());
                }
            }
            for (symbol, times) in [(0u8, 2u16), (1, 1)] {
                body.push(symbol);
                body.extend_from_slice(&times.to_le_bytes());
            }
            for pulses in [[400u16, 400], [800, 800]] {
                body.push(0);
                for p in pulses {
                    body.extend_from_slice(&p.to_le_bytes());
                }
            }
            body.push(0b1010_0000);
            [(body.len() as u32).to_le_bytes().to_vec(), body].concat()
        }
        0x23 => 1i16.to_le_bytes().to_vec(),
        0x26 => 0u16.to_le_bytes().to_vec(),
        0x28 => 0u16.to_le_bytes().to_vec(),
        0x2B => vec![1, 0, 0, 0, 1],
        other => panic!("unexpected TZX caveat block {other:#x}"),
    }
}

#[test]
fn contract_tzx_caveats_are_all_rewritten() {
    let doc = load_contract();
    let tzx_player = &doc["knownMediaCaveats"]["tzxPlayer"];
    let flatten = converter("tzx-flatten").expect("tzx-flatten converter registered");

    let mut ids_to_check = Vec::new();
    for arr_key in ["unhandledDesyncBlockIds", "zeroLengthUnderflowBlockIds"] {
        for hex in tzx_player[arr_key].as_array().unwrap() {
            let s = hex.as_str().unwrap().trim_start_matches("0x");
            ids_to_check.push(u8::from_str_radix(s, 16).unwrap());
        }
    }

    for id in ids_to_check {
        let mut blocks = vec![(0x12u8, vec![100, 0, 2, 0])];
        blocks.push((id, caveat_block_body(id)));
        blocks.push((0x12u8, vec![200, 0, 1, 0]));
        let input = build_tzx(&blocks);
        let converted = flatten
            .convert(&input)
            .unwrap_or_else(|e| panic!("flatten failed on caveat block {id:#04x}: {e}"))
            .unwrap_or_else(|| panic!("caveat block {id:#04x} was left unrewritten"));
        // Re-running flatten on the output must be idempotent (`None` -> clean for SpectrumDeck).
        assert_eq!(
            flatten.convert(&converted.bytes).unwrap(),
            None,
            "rewritten TZX for block {id:#04x} still contains troubling blocks"
        );
    }
}

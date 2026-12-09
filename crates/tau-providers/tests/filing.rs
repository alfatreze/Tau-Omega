//! A real scan of real folders files things as `docs/FILE_TYPES_AND_CAPABILITIES.md` says.

use std::{collections::BTreeMap, fs};

use tau_engine::{
    filetypes::{Choices, Observed},
    library_source::{LibrarySourceConfig, LibrarySourceKind},
    staging::ApprovedTempRoot,
};
use tau_providers::{LocalVaultAdapter, ScanRules};

/// A stored ZIP holding empty files of these names.
fn zip(names: &[&str]) -> Vec<u8> {
    let (mut out, mut table) = (Vec::new(), Vec::new());
    for name in names {
        let offset = out.len() as u32;
        out.extend(b"PK\x03\x04");
        out.extend([0; 26]);
        out[offset as usize + 26..offset as usize + 28]
            .copy_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend(name.as_bytes());
        table.extend(b"PK\x01\x02");
        table.extend([
            20, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]);
        table.extend((name.len() as u16).to_le_bytes());
        table.extend([0; 12]);
        table.extend(offset.to_le_bytes());
        table.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&table);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((names.len() as u16).to_le_bytes());
    out.extend((names.len() as u16).to_le_bytes());
    out.extend((table.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn scan(files: &[&str], rules: &ScanRules) -> BTreeMap<String, Option<String>> {
    let root = ApprovedTempRoot::new_in_system_temp("filing").unwrap();
    for rel in files {
        let path = root.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"not much of a file").unwrap();
    }
    let source = LibrarySourceConfig {
        id: "s".into(),
        kind: LibrarySourceKind::LocalVault,
        name: "v".into(),
        location: root.path().to_string_lossy().into_owned(),
        enabled: true,
        capabilities: serde_json::from_value(serde_json::json!({
            "offline_available": true, "supports_collections": false,
            "supports_saves_sync": false, "requires_auth": false
        }))
        .unwrap(),
    };
    LocalVaultAdapter
        .list_items_with_progress(&source, None, rules, |_| {})
        .unwrap()
        .into_iter()
        .map(|i| (i.rel_path, i.platform_id))
        .collect()
}

#[test]
fn every_type_a_plugin_declares_reaches_it_from_its_folders() {
    for library in tau_modules::plugins().into_iter().filter_map(|p| p.library) {
        let mut folders = library.folder_names.clone();
        folders.push(library.platform.clone());
        let files: Vec<String> = folders
            .iter()
            .flat_map(|folder| {
                library
                    .formats
                    .iter()
                    .map(move |f| format!("{folder}/game.{}", f.extension))
            })
            .collect();
        let found = scan(
            &files.iter().map(String::as_str).collect::<Vec<_>>(),
            &ScanRules::default(),
        );
        for rel in &files {
            assert_eq!(
                found.get(rel),
                Some(&Some(library.platform.clone())),
                "{rel}"
            );
        }
    }
}

#[test]
fn what_cannot_be_told_stays_unknown_and_what_is_no_game_stays_out() {
    let found = scan(
        &[
            "loose/a.zip",
            "loose/a.mgt",
            "loose/a.csw",
            "mame/a.zip",
            "Music/song.mp3",
            "Music/take.wav",
            "notes/read.me.txt",
            "notes/README.md",
            "art/cover.png",
        ],
        &ScanRules::default(),
    );
    let expect: BTreeMap<String, Option<String>> = [
        ("loose/a.zip", None),
        ("loose/a.mgt", None),
        ("loose/a.csw", Some("zxspectrum")),
        ("mame/a.zip", Some("arcade")),
    ]
    .map(|(r, s)| (r.to_string(), s.map(str::to_string)))
    .into();
    assert_eq!(found, expect);
}

#[test]
fn the_users_choices_and_the_cores_seen_are_applied() {
    let mut rules = ScanRules {
        choices: Choices(BTreeMap::from([
            ("loose/".to_string(), "zxspectrum".to_string()),
            ("loose/b.zip".to_string(), "msx".to_string()),
        ])),
        ..ScanRules::default()
    };
    rules.catalog.observe(&Observed {
        system: "gb".into(),
        extensions: vec!["homegrown".into()],
    });
    let found = scan(&["loose/a.zip", "loose/b.zip", "other/c.homegrown"], &rules);
    assert_eq!(found["loose/a.zip"].as_deref(), Some("zxspectrum"));
    assert_eq!(found["loose/b.zip"].as_deref(), Some("msx"));
    assert_eq!(found["other/c.homegrown"].as_deref(), Some("gb"));
}

#[test]
fn a_zip_is_filed_by_what_is_inside_it_and_a_system_folder_still_wins() {
    let root = ApprovedTempRoot::new_in_system_temp("filing-zip").unwrap();
    let put = |rel: &str, names: &[&str]| {
        let path = root.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, zip(names)).unwrap();
    };
    put("loose/nes.zip", &["a.nes", "b.nes", "notes.txt"]);
    put("loose/mixed.zip", &["a.nes", "b.gba"]);
    put("loose/empty.zip", &["notes.txt"]);
    put("mame/pack.zip", &["a.nes"]);
    let source = LibrarySourceConfig {
        id: "s".into(),
        kind: LibrarySourceKind::LocalVault,
        name: "v".into(),
        location: root.path().to_string_lossy().into_owned(),
        enabled: true,
        capabilities: serde_json::from_value(serde_json::json!({
            "offline_available": true, "supports_collections": false,
            "supports_saves_sync": false, "requires_auth": false
        }))
        .unwrap(),
    };
    let found: BTreeMap<_, _> = LocalVaultAdapter
        .list_items_with_progress(&source, None, &ScanRules::default(), |_| {})
        .unwrap()
        .into_iter()
        .map(|i| (i.rel_path, i.platform_id))
        .collect();
    assert_eq!(found["loose/nes.zip"].as_deref(), Some("nes"));
    assert_eq!(found["loose/mixed.zip"], None);
    assert!(!found.contains_key("loose/empty.zip"), "no game inside");
    assert_eq!(found["mame/pack.zip"].as_deref(), Some("arcade"));
}

#[test]
fn a_tape_with_the_wrong_name_is_still_known_by_its_first_bytes() {
    let root = ApprovedTempRoot::new_in_system_temp("filing-tape").unwrap();
    fs::create_dir_all(root.path().join("loose")).unwrap();
    fs::write(
        root.path().join("loose/game.bin"),
        b"ZXTape!\x1a\x01\x14 and so on",
    )
    .unwrap();
    let source = LibrarySourceConfig {
        id: "s".into(),
        kind: LibrarySourceKind::LocalVault,
        name: "v".into(),
        location: root.path().to_string_lossy().into_owned(),
        enabled: true,
        capabilities: serde_json::from_value(serde_json::json!({
            "offline_available": true, "supports_collections": false,
            "supports_saves_sync": false, "requires_auth": false
        }))
        .unwrap(),
    };
    let found = LocalVaultAdapter
        .list_items_with_progress(&source, None, &ScanRules::default(), |_| {})
        .unwrap();
    assert_eq!(found[0].platform_id.as_deref(), Some("zxspectrum"));
}

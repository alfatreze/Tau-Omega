//! A real scan of real folders files things as `docs/FILE_TYPES_AND_CAPABILITIES.md` says.

use std::{collections::BTreeMap, fs};

use tau_engine::{
    filetypes::{Choices, Observed},
    library_source::{LibrarySourceConfig, LibrarySourceKind},
    staging::ApprovedTempRoot,
};
use tau_providers::{LocalVaultAdapter, ScanRules};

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

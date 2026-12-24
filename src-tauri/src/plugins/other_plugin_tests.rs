//! A made-up second plugin library, nothing like SpectrumDeck's: plain text files, other folders, other formats. It
//! goes through scanning, conversion, covers and sending with the same shared code. If this needs a change outside
//! this file, something has been tied to one plugin (D-039).

use std::{collections::BTreeMap, fs};

use tau_engine::{
    backend::{
        CardFiles, CardIndex, CardMedia, ConvertedFile, Cover, Covered, LibraryBackend, Merge,
        Picture, SendGame,
    },
    plugin::{ConverterManifest, FormatManifest, LibraryManifest},
    staging::ApprovedTempRoot,
    variants::{CardEntry, CardLibrary, ConversionSettings, PublishOptions},
};
use tau_host::HostStore;

use super::{Plugin, pictures, publish, refresh};

/// `list.txt` holds a `hash|game|title` line per game; `pics.txt` the games with a cover.
struct Notebook;

fn lines(bytes: &[u8]) -> Result<Vec<[String; 3]>, String> {
    std::str::from_utf8(bytes)
        .map_err(|e| e.to_string())?
        .lines()
        .map(|line| {
            let mut parts = line.splitn(3, '|').map(String::from);
            match (parts.next(), parts.next(), parts.next()) {
                (Some(a), Some(b), Some(c)) => Ok([a, b, c]),
                _ => Err("not a list".to_string()),
            }
        })
        .collect()
}

fn dot(rgb: &[u8]) -> Picture {
    Picture {
        width: 1,
        height: 1,
        rgb: rgb.to_vec(),
    }
}

impl LibraryBackend for Notebook {
    fn new_game_id(&self, sha256: &str) -> String {
        format!("note-{}", &sha256[..8])
    }
    fn library_files(&self) -> &'static [&'static str] {
        &["pics.txt", "list.txt"]
    }
    fn index_file(&self) -> &'static str {
        "list.txt"
    }
    fn max_library_bytes(&self) -> u64 {
        4096
    }
    fn read_index(&self, index: &[u8]) -> Result<CardIndex, String> {
        let files: BTreeMap<String, CardEntry> = lines(index)?
            .into_iter()
            .map(|[sha, game_id, title]| {
                let entry = CardEntry {
                    game_id,
                    title,
                    model: String::new(),
                    is_default: true,
                    ..Default::default()
                };
                (sha, entry)
            })
            .collect();
        Ok(CardIndex {
            games: files.len() as u32,
            files,
            controls: BTreeMap::new(),
        })
    }
    fn read_library(&self, files: &CardFiles) -> Result<Covered, String> {
        if let Some(index) = files.get("list.txt") {
            lines(index)?;
        }
        Ok(Covered {
            game_ids: self.card_covers(files).into_keys().collect(),
            files: Default::default(),
        })
    }
    fn merge(&self, old: &CardFiles, games: &[SendGame], media_dir: &str) -> Result<Merge, String> {
        let text = |name: &str| {
            old.get(name)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default()
        };
        let (mut list, mut pics) = (text("list.txt"), text("pics.txt"));
        let mut out = Merge::default();
        for game in games.iter().filter(|g| g.launchable) {
            out.media.push(CardMedia {
                sha256: game.sha256.clone(),
                rel_path: format!("{media_dir}/{}.{}", game.title, game.extension),
                bytes: game.bytes.into(),
                title: game.title.clone(),
                copy_only: false,
            });
            if !list.contains(&game.sha256) {
                list += &format!("{}|{}|{}\n", game.sha256, game.game_id, game.title);
                out.added += 1;
            }
            if game.cover.is_some() {
                pics += &format!("{}\n", game.game_id);
                out.covers_added += 1;
            }
        }
        for (name, new) in [("pics.txt", pics), ("list.txt", list)] {
            if new != text(name) {
                out.files.push((name.into(), new.into_bytes()));
            }
        }
        Ok(out)
    }
    fn card_covers(&self, files: &CardFiles) -> BTreeMap<String, Picture> {
        files
            .get("pics.txt")
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
            .lines()
            .map(|id| (id.to_string(), dot(&[1, 2, 3])))
            .collect()
    }
    fn cover(&self, picture: &Picture) -> Option<Cover> {
        Some(Cover(picture.rgb.clone()))
    }
    fn show_cover(&self, cover: &Cover) -> Option<Picture> {
        Some(dot(&cover.0))
    }
    fn picture_sidecars(&self) -> &'static [&'static str] {
        &["dot"]
    }
    fn picture_in(&self, bytes: &[u8], extension: &str) -> Option<Picture> {
        (extension == "dot" && bytes.len() == 3).then(|| dot(bytes))
    }
    fn max_input_bytes(&self) -> u64 {
        1024
    }
    fn convert(
        &self,
        converter: &str,
        input: &[u8],
    ) -> Option<Result<Option<ConvertedFile>, String>> {
        (converter == "shout").then(|| {
            Ok(Some(ConvertedFile {
                bytes: input.to_ascii_uppercase(),
                extension: "page".into(),
                fidelity: "lossless".into(),
            }))
        })
    }
}

fn notebook() -> Plugin {
    let format = |extension: &str, launchable| FormatManifest {
        extension: extension.into(),
        label: extension.into(),
        launchable,
    };
    Plugin {
        id: "notebook".into(),
        name: "Notebook".into(),
        backend: &Notebook,
        library: LibraryManifest {
            title: "Notebook".into(),
            folder_names: Vec::new(),
            view: "notebook_games".into(),
            core_folder: "Cores/maker.Notebook".into(),
            needed_files: vec!["pen.bin".into()],
            takes_library_sends: false,
            platform: "notebook".into(),
            core_dir: "Assets/notebook/maker.Notebook".into(),
            media_dir: "Assets/notebook/common".into(),
            formats: vec![format("page", true), format("draft", false)],
            converters: vec![ConverterManifest {
                id: "shout".into(),
                from: "draft".into(),
                to: "page".into(),
                fidelity: "lossless".into(),
                default_on: true,
                summary: "Drafts become pages.".into(),
            }],
            controls_schema: None,
        },
    }
}

#[test]
fn another_plugin_scans_converts_and_sends_with_the_same_code() {
    let root = ApprovedTempRoot::new_in_system_temp("plugin-other").unwrap();
    let vault = root.path().join("vault");
    let card = root.path().join("card");
    let converted = root.path().join("converted");
    fs::create_dir_all(&vault).unwrap();
    fs::create_dir_all(card.join("Cores/maker.Notebook")).unwrap();
    let store = HostStore::open_in_memory().unwrap();
    store
        .library_source_upsert(
            &serde_json::from_value(serde_json::json!({
                "id": "s", "kind": "local_vault", "name": "v", "location": vault.to_string_lossy(),
                "enabled": true, "capabilities": {"offline_available": true, "supports_collections": false,
                    "supports_saves_sync": false, "requires_auth": false}
            }))
            .unwrap(),
        )
        .unwrap();
    for (name, contents) in [("Moon.page", "moon"), ("Sun.draft", "sun")] {
        fs::write(vault.join(name), contents).unwrap();
        store
            .vault_upsert_item(
                &serde_json::from_value(serde_json::json!({
                    "source_id": "s", "rel_path": name, "platform_id": "notebook", "title": name,
                    "canonical_title": null, "region": null, "bytes": contents.len(),
                    "hash_method": null, "raw_crc32": null, "raw_sha256": null,
                    "normalized_crc32": null, "normalized_sha256": null, "dat_verified": false,
                    "updated_at_unix": 0
                }))
                .unwrap(),
            )
            .unwrap();
    }
    fs::write(vault.join("Moon.dot"), [9, 9, 9]).unwrap();
    let plugin = notebook();
    let card_path = card.to_string_lossy().into_owned();
    let options = PublishOptions {
        providers: Vec::new(),
        conversions: ConversionSettings::default(),
        covers: true,
        replace_covers: false,
        replace_controls: false,
        replace_unreadable: false,
    };
    let no_art: Box<publish::Covers> = Box::new(|_: &[String]| Default::default());

    let seen = refresh(
        &store,
        &plugin,
        Some(&card_path),
        &converted,
        &options.conversions,
        &[],
    )
    .unwrap();
    assert_eq!(seen.card, CardLibrary::Empty);
    assert_eq!(seen.games.len(), 2);
    assert!(
        seen.games
            .iter()
            .all(|g| g.releases[0].release.format == "page")
    );
    assert!(seen.games.iter().all(|g| g.game_id.starts_with("note-")));

    let plan = publish::plan(&store, &plugin, &card_path, &options, &no_art, &converted).unwrap();
    assert_eq!(plan.blockers, Vec::<String>::new());
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("no pen.bin for Notebook"))
    );
    assert_eq!((plan.games_added, plan.covers_added), (2, 1));

    let backups = root.path().join("backups");
    let send = |id: &str| {
        publish::execute(
            &store, &plugin, &card_path, &options, &no_art, &converted, id, &backups,
        )
    };
    assert_eq!(send(&plan.plan_id).unwrap().files_copied, 2);
    let at = |rel: &str| card.join(rel);
    assert_eq!(
        fs::read(at("Assets/notebook/common/Moon.page")).unwrap(),
        b"moon"
    );
    assert_eq!(
        fs::read(at("Assets/notebook/common/Sun.page")).unwrap(),
        b"SUN"
    );
    assert!(at("Assets/notebook/maker.Notebook/list.txt").is_file());
    assert_eq!(
        store.activity_list(1, false).unwrap()[0].title,
        "Sent the Notebook library"
    );

    let ids: Vec<String> = seen.games.iter().map(|g| g.game_id.clone()).collect();
    let covers =
        pictures::for_screen(&store, &plugin, Some(&card_path), &ids, &no_art, &converted).unwrap();
    assert_eq!(covers.len(), 1);
    assert_eq!(covers[0].source, "card");

    let again = publish::plan(&store, &plugin, &card_path, &options, &no_art, &converted).unwrap();
    assert!(again.files.is_empty() && !again.writes_library, "{again:?}");
}

/// The shared plugin code names no plugin and no plugin's crate.
#[test]
fn the_shared_code_knows_no_plugin_by_name() {
    for (file, text) in [
        ("mod.rs", include_str!("mod.rs")),
        ("publish.rs", include_str!("publish.rs")),
        ("pull.rs", include_str!("pull.rs")),
        ("pictures.rs", include_str!("pictures.rs")),
        ("conversions.rs", include_str!("conversions.rs")),
        ("lookup.rs", include_str!("lookup.rs")),
    ] {
        let text = text.to_ascii_lowercase();
        for name in ["spectrum", "zx", ".scr", "index.bin"] {
            assert!(!text.contains(name), "{file} mentions {name}");
        }
    }
}

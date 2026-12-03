use super::*;
use crate::plugins::plugin;
use tau_engine::{
    library_source::LibrarySourceConfig, staging::ApprovedTempRoot, variants::ConversionSettings,
};
use tau_spectrum::{artwork, catalog};

struct Rig {
    root: ApprovedTempRoot,
    store: HostStore,
    card: String,
}

impl Rig {
    fn new(name: &str) -> Self {
        let root = ApprovedTempRoot::new_in_system_temp(name).unwrap();
        let store = HostStore::open_in_memory().unwrap();
        let vault = root.path().join("vault");
        fs::create_dir_all(&vault).unwrap();
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v", "location": vault.to_string_lossy(),
            "enabled": true, "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        store.library_source_upsert(&source).unwrap();
        let card = root.path().join("card");
        fs::create_dir_all(card.join(CORE)).unwrap();
        let rig = Self {
            card: card.to_string_lossy().into_owned(),
            root,
            store,
        };
        rig.card_file(
            "Assets/spectrumdeck/alfatreze.SpectrumDeck/controls.sav",
            b"controls",
        );
        rig.card_file(
            "Assets/spectrumdeck/alfatreze.SpectrumDeck/boot.rom",
            b"rom",
        );
        rig
    }

    fn add(&self, name: &str, contents: &[u8]) {
        fs::write(self.root.path().join("vault").join(name), contents).unwrap();
        let item = serde_json::from_value(serde_json::json!({
            "source_id": "s", "rel_path": name, "platform_id": "zxspectrum", "title": name,
            "canonical_title": null, "region": null, "bytes": contents.len(), "hash_method": null,
            "raw_crc32": null, "raw_sha256": null, "normalized_crc32": null,
            "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
        }))
        .unwrap();
        self.store.vault_upsert_item(&item).unwrap();
    }

    fn path(&self, rel: &str) -> PathBuf {
        Path::new(&self.card).join(rel)
    }

    fn card_file(&self, rel: &str, contents: &[u8]) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn lib(&self, name: &str) -> PathBuf {
        self.path(&format!(
            "Assets/spectrumdeck/alfatreze.SpectrumDeck/{name}"
        ))
    }

    fn converted(&self) -> PathBuf {
        self.root.path().join("converted")
    }

    fn plan(&self, replace: bool) -> PublishPlan {
        plan(
            &self.store,
            &spectrum(),
            &self.card,
            &options(replace),
            &covers(),
            &self.converted(),
        )
        .unwrap()
    }

    fn send(&self, replace: bool, id: &str) -> Result<PublishReport, TauError> {
        let backups = self.root.path().join("backups");
        execute(
            &self.store,
            &spectrum(),
            &self.card,
            &options(replace),
            &covers(),
            &self.converted(),
            id,
            &backups,
        )
    }
}

const PLUGIN: &str = "spectrumdeck";
const CORE: &str = "Cores/alfatreze.SpectrumDeck";

fn spectrum() -> Plugin {
    plugin(PLUGIN).unwrap()
}

fn hex32(sha: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(sha.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

fn tile(width: u32, height: u32, rgb: &[u8]) -> Picture {
    Picture {
        width,
        height,
        rgb: rgb.to_vec(),
    }
}

fn options(replace_unreadable: bool) -> PublishOptions {
    PublishOptions {
        providers: Vec::new(),
        conversions: ConversionSettings::default(),
        covers: true,
        replace_unreadable,
    }
}

fn covers() -> Box<Covers> {
    Box::new(|names: &[String]| {
        names
            .iter()
            .filter(|n| n.starts_with("Jet"))
            .map(|n| (n.clone(), tile(2, 2, &[200; 12])))
            .collect()
    })
}

#[test]
fn sends_to_a_new_card_and_leaves_the_rest_alone() {
    let rig = Rig::new("publish-new");
    rig.add("Jet Pac.tap", b"tape");
    rig.add("Elite.trd", b"disk");
    rig.card_file("Assets/spectrumdeck/alfatreze.SpectrumDeck/index.bin", b"");
    let planned = rig.plan(false);
    assert!(planned.blockers.is_empty(), "{:?}", planned.blockers);
    assert_eq!(
        (
            planned.games_added,
            planned.covers_added,
            planned.files.len()
        ),
        (1, 1, 2)
    );
    assert!(
        !rig.path("Assets/spectrumdeck/common").exists(),
        "planning wrote to the card"
    );

    let report = rig.send(false, &planned.plan_id).unwrap();
    assert_eq!(report.files_copied, 2);
    let library = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
    assert_eq!(library.games.len(), 1);
    let media = rig.path(&format!(
        "Assets/spectrumdeck/common/{}",
        library.games[0].releases[0].path
    ));
    assert_eq!(fs::read(media).unwrap(), b"tape");
    assert_eq!(
        artwork::decode(&fs::read(rig.lib("artwork.bin")).unwrap())
            .unwrap()
            .tiles
            .len(),
        1
    );
    assert_eq!(fs::read(rig.lib("controls.sav")).unwrap(), b"controls");
    assert_eq!(fs::read(rig.lib("boot.rom")).unwrap(), b"rom");

    // Nothing left to do.
    let again = rig.plan(false);
    assert_eq!(
        (
            again.games_added,
            again.games_updated,
            again.files.len(),
            again.writes_library
        ),
        (0, 0, 0, false)
    );
    assert_eq!(rig.store.activity_list(10, false).unwrap().len(), 1);
}

#[test]
fn keeps_the_cards_games_and_backs_up_what_it_replaces() {
    let rig = Rig::new("publish-merge");
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../testdata/spectrumdeck/library-v1"
    );
    for name in ["index.bin", "artwork.bin"] {
        fs::copy(format!("{fixtures}/{name}"), rig.lib(name)).unwrap();
    }
    let before = fs::read(rig.lib("index.bin")).unwrap();
    rig.add("Jet Pac.tap", b"tape");
    let planned = rig.plan(false);
    let report = rig.send(false, &planned.plan_id).unwrap();
    let library = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
    assert_eq!(library.games.len(), 21);
    for old in catalog::decode(&before).unwrap().games {
        assert!(library.games.contains(&old));
    }
    assert_eq!(
        fs::read(Path::new(&report.backup_dir.unwrap()).join("index.bin")).unwrap(),
        before
    );
}

/// SpectrumDeck's own tools name files from the platform folder (`common/...`), as the core accepts.
#[test]
fn finds_the_cards_files_where_the_core_looks_and_keeps_what_it_starts() {
    let rig = Rig::new("publish-card-paths");
    let files: [(&str, &[u8]); 2] = [
        ("Jet Pac (a).tap", b"first"),
        ("Jet Pac (b).tap", b"second"),
    ];
    let releases = files.map(|(name, bytes)| {
        rig.add(name, bytes);
        let sha = sha_of(bytes);
        catalog::Release {
            sha256: hex32(&sha).unwrap(),
            path: format!("common/games/{}.tap", &sha[..8]),
            bytes: bytes.len() as u32,
            format: catalog::Format::from_name("tap").unwrap(),
            model: catalog::Model::Spectrum48k,
            label: "TAP".into(),
        }
    });
    for (release, (_, bytes)) in releases.iter().zip(files) {
        rig.card_file(&format!("Assets/spectrumdeck/{}", release.path), bytes);
    }
    let library = catalog::Catalog {
        generation: 1,
        games: vec![catalog::Game {
            id: [7; 16],
            title: "Jet Pac".into(),
            sort: "jet pac".into(),
            details: String::new(),
            releases: releases.to_vec(),
            // Not the file Omega would pick by itself.
            default_release: 1,
            collection_mask: 0,
            cover: None,
        }],
        collections: Default::default(),
    };
    fs::write(
        rig.lib("index.bin"),
        catalog::encode(&library, None).unwrap(),
    )
    .unwrap();
    let planned = rig.plan(false);
    assert_eq!(planned.blockers, Vec::<String>::new());
    assert!(planned.files.is_empty(), "{:?}", planned.files);
    // Sending adds a cover and nothing else.
    rig.send(false, &planned.plan_id).unwrap();
    let sent = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
    assert_eq!(sent.games[0].releases, library.games[0].releases);
    assert_eq!(sent.games[0].default_release, 1);

    // A file the card lists but has lost goes back to the place its library names.
    fs::remove_file(rig.path(&format!("Assets/spectrumdeck/{}", releases[1].path))).unwrap();
    let planned = rig.plan(false);
    assert_eq!(
        planned.files[0].rel_path,
        format!("Assets/spectrumdeck/{}", releases[1].path)
    );
}

#[test]
fn refuses_a_stale_plan_and_an_interrupted_send_leaves_the_old_index() {
    let rig = Rig::new("publish-stale");
    rig.add("Jet Pac.tap", b"tape");
    let first = rig.plan(false);
    rig.send(false, &first.plan_id).unwrap();
    let index = fs::read(rig.lib("index.bin")).unwrap();

    rig.add("Atic Atac.tap", b"other");
    let planned = rig.plan(false);
    rig.add("Zub.tap", b"third");
    assert!(rig.send(false, &planned.plan_id).is_err());
    assert_eq!(fs::read(rig.lib("index.bin")).unwrap(), index);

    // A folder where the artwork should go stops the send before the index.
    let planned = rig.plan(false);
    fs::create_dir_all(rig.path("Assets/spectrumdeck/common/Games")).unwrap();
    let blocked = rig.path(&planned.files[0].rel_path).with_file_name(format!(
        "{}.omega-part",
        Path::new(&planned.files[0].rel_path)
            .file_name()
            .unwrap()
            .to_string_lossy()
    ));
    fs::create_dir_all(&blocked).unwrap();
    assert!(rig.send(false, &planned.plan_id).is_err());
    assert_eq!(fs::read(rig.lib("index.bin")).unwrap(), index);
}

#[test]
fn sends_a_converted_tape_and_keeps_the_original() {
    let rig = Rig::new("publish-converted");
    let mut pzx = b"PZXT\x02\0\0\0\x01\0".to_vec();
    pzx.extend_from_slice(b"PULS\x04\0\0\0\x20\x80\x78\x08");
    rig.add("Jet Pac.pzx", &pzx);
    rig.add("Broken.csw", b"not a recording");
    let planned = rig.plan(false);
    assert!(planned.blockers.is_empty(), "{:?}", planned.blockers);
    assert_eq!(planned.games_added, 1);
    assert!(
        planned
            .files
            .iter()
            .any(|f| f.rel_path.ends_with(".tzx") && !f.copy_only)
    );
    rig.send(false, &planned.plan_id).unwrap();
    let library = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
    let path = &library.games[0].releases[0].path;
    let media = rig.path(&format!("Assets/spectrumdeck/common/{path}"));
    assert!(fs::read(media).unwrap().starts_with(b"ZXTape!"));
    assert_eq!(
        fs::read(rig.root.path().join("vault/Jet Pac.pzx")).unwrap(),
        pzx
    );

    let look = || {
        let settings = ConversionSettings::default();
        refresh(
            &rig.store,
            &spectrum(),
            None,
            &rig.converted(),
            &settings,
            &[],
        )
        .unwrap()
    };
    let view = look();
    assert_eq!(view.conversion_problems.len(), 1);
    let jet = view.games.iter().find(|g| g.title == "Jet Pac").unwrap();
    assert_eq!(jet.releases.len(), 2);
    assert!(jet.releases[0].preferred && jet.releases[0].present && !jet.releases[0].untested);
    let original = jet.releases[0].converted_from.clone().unwrap();

    // Going back to the original is the user's choice and it holds.
    rig.store
        .plugin_set_preferred(PLUGIN, &jet.game_id, Some(&original))
        .unwrap();
    let bad = rig
        .store
        .plugin_set_preferred(PLUGIN, &jet.game_id, Some("nope"));
    assert!(bad.is_err());
    let view = look();
    let jet = view.games.iter().find(|g| g.title == "Jet Pac").unwrap();
    assert!(jet.chosen && jet.releases[0].release.sha256 == original);
}

#[test]
fn will_not_write_over_what_it_does_not_understand() {
    let rig = Rig::new("publish-foreign");
    rig.add("Jet Pac.tap", b"tape");
    rig.card_file(
        "Assets/spectrumdeck/alfatreze.SpectrumDeck/index.bin",
        b"someone else's library",
    );
    let planned = rig.plan(false);
    assert!(planned.unreadable.is_some() && !planned.blockers.is_empty());
    assert!(rig.send(false, &planned.plan_id).is_err());

    let replacing = rig.plan(true);
    assert!(replacing.blockers.is_empty(), "{:?}", replacing.blockers);
    let report = rig.send(true, &replacing.plan_id).unwrap();
    assert_eq!(
        fs::read(Path::new(&report.backup_dir.unwrap()).join("index.bin")).unwrap(),
        b"someone else's library"
    );

    // A different file where a game would go is never replaced.
    let media = replacing.files[0].rel_path.clone();
    rig.card_file(&media, b"not the same");
    assert!(!rig.plan(false).blockers.is_empty());

    fs::remove_dir_all(rig.path(CORE)).unwrap();
    assert!(
        rig.plan(false)
            .blockers
            .iter()
            .any(|b| b.contains("not installed"))
    );
}

#[test]
fn a_screen_file_named_after_the_game_is_its_cover() {
    let rig = Rig::new("publish-screen-beside");
    // A snapshot with nothing drawn, and a screen saved under a longer name.
    let blank = vec![0; 49_179];
    fs::write(rig.root.path().join("vault/Zub Zub.sna"), &blank).unwrap();
    rig.add("Zub Zub.sna", &blank);
    let mut scr = vec![0; 6912];
    scr[..2048].fill(0xff);
    scr[6144..].fill(0x4a);
    fs::write(rig.root.path().join("vault/ZubZub(SomeHouse).scr"), &scr).unwrap();
    let nothing: Box<Covers> = Box::new(|_: &[String]| Default::default());
    let planned = plan(
        &rig.store,
        &spectrum(),
        &rig.card,
        &options(false),
        &nothing,
        &rig.converted(),
    )
    .unwrap();
    assert_eq!(planned.covers_added, 1);
}

#[test]
fn a_game_with_no_box_picture_takes_its_loading_screen() {
    let rig = Rig::new("publish-screen");
    let mut sna = vec![0; 49_179];
    sna[27..27 + 2048].fill(0xff);
    sna[27 + 6144..27 + 6912].fill(0x4a);
    fs::write(rig.root.path().join("vault/Zub.sna"), &sna).unwrap();
    rig.add("Zub.sna", &sna);
    let nothing: Box<Covers> = Box::new(|_: &[String]| Default::default());
    let planned = plan(
        &rig.store,
        &spectrum(),
        &rig.card,
        &options(false),
        &nothing,
        &rig.converted(),
    )
    .unwrap();
    assert_eq!(planned.covers_added, 1);
    assert!(planned.notes.iter().any(|n| n.contains("loading screen")));

    let ids: Vec<String> = rig
        .store
        .plugin_library_load(PLUGIN)
        .unwrap()
        .games
        .iter()
        .map(|g| g.game_id.clone())
        .collect();
    let shown = |card: Option<&str>| {
        pictures::for_screen(
            &rig.store,
            &spectrum(),
            card,
            &ids,
            &nothing,
            &rig.converted(),
        )
        .unwrap()
    };
    let before = shown(Some(&rig.card));
    assert_eq!(before[0].source, "screen");
    assert!(before[0].data_url.starts_with("data:image/png;base64,"));
    rig.send(false, &rig.plan(false).plan_id).unwrap();
    assert_eq!(shown(Some(&rig.card))[0].source, "card");
    assert_eq!(shown(None)[0].source, "screen");
}

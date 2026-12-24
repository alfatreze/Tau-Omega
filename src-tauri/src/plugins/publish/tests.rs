use super::*;
use crate::plugins::plugin;
use tau_engine::{
    library_source::LibrarySourceConfig, staging::ApprovedTempRoot,
    variants::{CardLibrary, ConversionSettings},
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
        let dest = self.root.path().join("vault").join(name);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(dest, contents).unwrap();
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
        replace_covers: false,
        replace_controls: false,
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
            controls: None,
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

#[test]
fn sends_and_preserves_ctl1_controls() {
    let rig = Rig::new("publish-ctl1");
    rig.add("Manic Miner.tap", b"manic-tape");
    let view = refresh(
        &rig.store,
        &spectrum(),
        Some(&rig.card),
        &rig.converted(),
        &ConversionSettings::default(),
        &[],
    )
    .unwrap();
    let gid = &view.games[0].game_id;
    let preset = tau_spectrum::controls::preset_qaop_space();
    let json = preset.to_canonical_json().unwrap();
    rig.store
        .plugin_set_controls(PLUGIN, gid, Some(&json))
        .unwrap();

    let planned = rig.plan(false);
    assert_eq!(planned.controls_count, 1);
    rig.send(false, &planned.plan_id).unwrap();

    let raw_index = fs::read(rig.lib("index.bin")).unwrap();
    assert_eq!(u16::from_le_bytes([raw_index[10], raw_index[11]]), 2);
    let decoded = catalog::decode(&raw_index).unwrap();
    assert_eq!(decoded.games[0].controls.as_ref(), Some(&preset));
    assert_eq!(fs::read(rig.lib("controls.sav")).unwrap(), b"controls");

    // Card-side controls now surface in GameView; clearing Omega's override and adding a non-curated game preserves card CTL1.
    rig.store.plugin_set_controls(PLUGIN, gid, None).unwrap();
    rig.add("Homebrew Test.tap", b"homebrew-tape");
    let refreshed = refresh(
        &rig.store,
        &spectrum(),
        Some(&rig.card),
        &rig.converted(),
        &ConversionSettings::default(),
        &[],
    )
    .unwrap();
    let miner = refreshed.games.iter().find(|g| g.game_id == *gid).unwrap();
    assert!(miner.controls_json.is_none());
    assert_eq!(miner.card_controls_json.as_deref(), Some(json.as_str()));

    let plan2 = rig.plan(false);
    assert_eq!(plan2.controls_count, 1);
    rig.send(false, &plan2.plan_id).unwrap();
    let decoded2 = catalog::decode(&fs::read(rig.lib("index.bin")).unwrap()).unwrap();
    let miner_after = decoded2.games.iter().find(|g| g.title == "Manic Miner").unwrap();
    assert_eq!(miner_after.controls.as_ref(), Some(&preset));
    assert_eq!(fs::read(rig.lib("controls.sav")).unwrap(), b"controls");
}

#[test]
fn built_in_controls_replace_the_cards_only_when_asked_and_never_the_users_own() {
    let rig = Rig::new("publish-known-controls");
    rig.add("Manic Miner.tap", b"manic-tape");
    let view = refresh(&rig.store, &spectrum(), Some(&rig.card), &rig.converted(), &ConversionSettings::default(), &[]).unwrap();
    let gid = &view.games[0].game_id;
    let mine = tau_spectrum::controls::preset_cursor().to_canonical_json().unwrap();
    rig.store.plugin_set_controls(PLUGIN, gid, Some(&mine)).unwrap();
    rig.send(false, &rig.plan(false).plan_id).unwrap();

    let no_covers: Box<Covers> = Box::new(|_: &[String]| Default::default());
    let planned = |replace_controls| {
        let options = PublishOptions { replace_controls, ..options(false) };
        plan(&rig.store, &spectrum(), &rig.card, &options, &no_covers, &rig.converted()).unwrap()
    };
    // Set in Omega: the user's word holds either way.
    assert_eq!(planned(true).controls_replaced, 0);
    rig.store.plugin_set_controls(PLUGIN, gid, None).unwrap();
    // Only on the card now: kept, unless asked.
    let kept = planned(false);
    assert!(!kept.writes_library);
    assert_eq!(kept.controls_replaced, 0);
    let replaced = planned(true);
    assert!(replaced.writes_library);
    assert_eq!((replaced.controls_replaced, replaced.files.len()), (1, 0));

    let known = spectrum().backend.known_controls("Manic Miner").unwrap();
    assert_ne!(known, mine);
    assert!(spectrum().backend.known_controls("Homebrew Test").is_none());
}

#[test]
fn replace_covers_updates_existing_card_artwork_when_enabled() {
    let rig = Rig::new("publish-replace-covers");
    rig.add("Jet Pac.tap", b"jetpac-tape");
    let first = rig.plan(false);
    assert_eq!(first.covers_added, 1);
    rig.send(false, &first.plan_id).unwrap();
    let art_before = artwork::decode(&fs::read(rig.lib("artwork.bin")).unwrap()).unwrap();

    // Updated cover provider supplying a visibly different color.
    let updated_covers: Box<Covers> = Box::new(|names: &[String]| {
        names
            .iter()
            .map(|n| (n.clone(), tile(2, 2, &[40; 12])))
            .collect()
    });
    let opts_keep = PublishOptions {
        replace_covers: false,
        replace_controls: false,
        ..options(false)
    };
    let p_keep = plan(
        &rig.store,
        &spectrum(),
        &rig.card,
        &opts_keep,
        &updated_covers,
        &rig.converted(),
    )
    .unwrap();
    assert_eq!(p_keep.covers_added, 0);

    let opts_replace = PublishOptions {
        replace_covers: true,
        replace_controls: false,
        ..options(false)
    };
    let p_rep = plan(
        &rig.store,
        &spectrum(),
        &rig.card,
        &opts_replace,
        &updated_covers,
        &rig.converted(),
    )
    .unwrap();
    assert_eq!(p_rep.covers_added, 1);
    let backups = rig.root.path().join("backups");
    execute(
        &rig.store,
        &spectrum(),
        &rig.card,
        &opts_replace,
        &updated_covers,
        &rig.converted(),
        &p_rep.plan_id,
        &backups,
    )
    .unwrap();
    let art_after = artwork::decode(&fs::read(rig.lib("artwork.bin")).unwrap()).unwrap();
    assert_ne!(art_before.tiles[0], art_after.tiles[0]);
}

#[test]
fn syncs_v12_ctl1_details_and_groups_multipart_tapes_and_passes_catalog_py() {
    let rig = Rig::new("publish-v12-full");
    rig.card_file("Assets/spectrumdeck/alfatreze.SpectrumDeck/splash.bin", b"splash");
    rig.card_file(
        "Assets/spectrumdeck/alfatreze.SpectrumDeck/tamzen-12-regular.bin",
        b"font12",
    );

    let s1_bytes = b"ZXTape!\x1a\x01\x14\x12\x64\x00\x01\x00side1";
    let s2_bytes = b"ZXTape!\x1a\x01\x14\x12\x64\x00\x01\x00side2";
    let monty_bytes = b"ZXTape!\x1a\x01\x14monty";
    let s1_sha = hex32(&sha_of(s1_bytes)).unwrap();
    let s2_sha = hex32(&sha_of(s2_bytes)).unwrap();
    let monty_sha = hex32(&sha_of(monty_bytes)).unwrap();
    let s1_id = [0x89u8; 16];
    let s2_id = [0x42u8; 16];

    // Seed pre-existing split Dynamite Dan entries + Auf Wiedersehen Monty in a v1.1 index.bin.
    let pre_card = catalog::Catalog {
        generation: 4,
        games: vec![
            catalog::Game {
                id: [0xf2u8; 16],
                title: "Auf Wiedersehen Monty".into(),
                sort: "auf wiedersehen monty".into(),
                details: "Gremlin Graphics (1987). Classic 48K/128K platformer.".into(),
                releases: vec![catalog::Release {
                    sha256: monty_sha,
                    path: "common/games/monty.tzx".into(),
                    bytes: monty_bytes.len() as u32,
                    format: catalog::Format::Tzx,
                    model: catalog::Model::Spectrum128k,
                    label: "Gremlin Graphics (TZX)".into(),
                }],
                default_release: 0,
                collection_mask: 1,
                cover: None,
                controls: None,
            },
            catalog::Game {
                id: s1_id,
                title: "Dynamite Dan - Side 1".into(),
                sort: "dynamite dan - side 1".into(),
                details: String::new(),
                releases: vec![catalog::Release {
                    sha256: s1_sha,
                    path: "Games/Dynamite Dan - Side 1 [89898989].tzx".into(),
                    bytes: s1_bytes.len() as u32,
                    format: catalog::Format::Tzx,
                    model: catalog::Model::Spectrum48k,
                    label: "TZX".into(),
                }],
                default_release: 0,
                collection_mask: 0,
                cover: None,
                controls: None,
            },
            catalog::Game {
                id: s2_id,
                title: "Dynamite Dan - Side 2".into(),
                sort: "dynamite dan - side 2".into(),
                details: String::new(),
                releases: vec![catalog::Release {
                    sha256: s2_sha,
                    path: "Games/Dynamite Dan - Side 2 [42424242].tzx".into(),
                    bytes: s2_bytes.len() as u32,
                    format: catalog::Format::Tzx,
                    model: catalog::Model::Spectrum48k,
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
    fs::write(
        rig.lib("index.bin"),
        catalog::encode(&pre_card, None).unwrap(),
    )
    .unwrap();
    rig.card_file("Assets/spectrumdeck/common/games/monty.tzx", monty_bytes);
    rig.card_file(
        "Assets/spectrumdeck/common/Games/Dynamite Dan - Side 1 [89898989].tzx",
        s1_bytes,
    );
    rig.card_file(
        "Assets/spectrumdeck/common/Games/Dynamite Dan - Side 2 [42424242].tzx",
        s2_bytes,
    );

    rig.add("DynamiteDan/Dynamite Dan - Side 1.tzx", s1_bytes);
    rig.add("DynamiteDan/Dynamite Dan - Side 2.tzx", s2_bytes);
    rig.add("Macadam Bumper (Players).tzx", b"macadam-tzx");
    rig.add("Manic Miner.tzx", b"manic-tzx");
    rig.add("ZAXXON 2.TZX", b"zaxxon-tzx");

    let planned = rig.plan(false);
    assert!(planned.blockers.is_empty(), "{:?}", planned.blockers);
    assert!(planned.controls_count >= 5);
    rig.send(false, &planned.plan_id).unwrap();

    // Protected files remain untouched.
    assert_eq!(fs::read(rig.lib("boot.rom")).unwrap(), b"rom");
    assert_eq!(fs::read(rig.lib("controls.sav")).unwrap(), b"controls");
    assert_eq!(fs::read(rig.lib("splash.bin")).unwrap(), b"splash");
    assert_eq!(fs::read(rig.lib("tamzen-12-regular.bin")).unwrap(), b"font12");

    let idx_bytes = fs::read(rig.lib("index.bin")).unwrap();
    assert_eq!(u16::from_le_bytes([idx_bytes[10], idx_bytes[11]]), 2);
    let decoded = catalog::decode(&idx_bytes).unwrap();
    assert_eq!(decoded.games.len(), 5);
    assert!(decoded.games.iter().all(|g| !g.details.is_empty()));

    let dan = decoded
        .games
        .iter()
        .find(|g| g.title == "Dynamite Dan")
        .expect("Dynamite Dan consolidated");
    assert_eq!(dan.id, s1_id);
    assert_eq!(dan.releases.len(), 2);
    assert_eq!(dan.default_release, 0);
    assert_eq!(dan.releases[0].label, "Side 1 (TZX)");
    assert_eq!(dan.releases[1].label, "Side 2 (TZX)");

    let macadam = decoded
        .games
        .iter()
        .find(|g| g.title == "Macadam Bumper")
        .unwrap();
    assert_eq!(
        macadam.controls.as_ref().unwrap().schemes[0].name,
        "Pinball"
    );

    // Repeat plan is a no-op (idempotent).
    let repeat = rig.plan(false);
    assert!(!repeat.writes_library && repeat.files.is_empty());

    // Cross-verify against SpectrumDeck's tools/catalog.py inspect when present.
    let tool = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../SpectrumDeck/tools/catalog.py"));
    if tool.is_file() {
        let out = std::process::Command::new("python3")
            .arg(tool)
            .arg("inspect")
            .arg(rig.lib("index.bin"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "catalog.py inspect failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["version"], serde_json::json!([1, 2]));
        assert_eq!(json["controls"].as_array().unwrap().len(), 5);
    }
}

#[test]
#[ignore]
fn live_sync_card_from_env() {
    let card = std::env::var("TAU_LIVE_SYNC_CARD").expect("TAU_LIVE_SYNC_CARD required");
    let data = PathBuf::from(
        std::env::var("TAU_LIVE_SYNC_DATA_DIR").expect("TAU_LIVE_SYNC_DATA_DIR required"),
    );
    let store = HostStore::open(&data.join("tau-omega.sqlite")).expect("open sqlite");
    let plugin = spectrum();
    let converted = data.join("conversions").join(&plugin.id);
    let cache = data.join("game-art-cache");
    let overrides = data.join("game-art-overrides");
    let enhance = crate::game_art_cmds::read_enhance_config(&store);
    let platform = plugin.library.platform.clone();
    let covers: Box<Covers> = Box::new(move |names: &[String]| {
        let mut out = BTreeMap::new();
        for batch in names.chunks(48) {
            let found = tau_net::libretro_thumbs::resolve_batch_with_hints_config(
                &cache,
                &overrides,
                &platform,
                batch,
                tau_core::game_art::GameArtKind::Boxart,
                false,
                &Default::default(),
                enhance,
            );
            for result in found {
                let picture = result
                    .data_url
                    .split_once(";base64,")
                    .and_then(|(_, d)| {
                        use base64::Engine;
                        base64::engine::general_purpose::STANDARD.decode(d).ok()
                    })
                    .and_then(|bytes| tau_core::image::decode_picture_rgb(&bytes).ok())
                    .map(|(width, height, rgb)| Picture { width, height, rgb });
                if let Some(p) = picture {
                    out.insert(result.rom_name.clone(), p);
                }
            }
        }
        out
    });
    let opts = PublishOptions {
        providers: Vec::new(),
        conversions: ConversionSettings::default(),
        covers: true,
        replace_covers: false,
        replace_controls: false,
        replace_unreadable: false,
    };
    let planned = plan(&store, &plugin, &card, &opts, &covers, &converted).expect("plan failed");
    println!(
        "PLAN: added={} updated={} covers_added={} controls_count={} writes_library={} files={} blockers={:?} notes={:?}",
        planned.games_added,
        planned.games_updated,
        planned.covers_added,
        planned.controls_count,
        planned.writes_library,
        planned.files.len(),
        planned.blockers,
        planned.notes
    );
    assert!(planned.blockers.is_empty(), "blockers: {:?}", planned.blockers);
    if !planned.files.is_empty() || planned.writes_library {
        let backups = data.join("install-backups").join(&plugin.id);
        let report = execute(
            &store,
            &plugin,
            &card,
            &opts,
            &covers,
            &converted,
            &planned.plan_id,
            &backups,
        )
        .expect("execute failed");
        println!(
            "REPORT: files_copied={} bytes_written={} backup_dir={:?}",
            report.files_copied, report.bytes_written, report.backup_dir
        );
    } else {
        println!("REPORT: nothing to write (already up to date)");
    }
}

#[test]
fn identifies_and_syncs_selected_card_only_games_to_library() {
    let rig = Rig::new("pull-card-only");
    rig.add("Manic Miner.tzx", b"manic-local");

    // Put two card-only games (one multi-side with controls & cover, one single-file) directly on the card.
    let chase_s1 = b"chase-side1-tzx";
    let chase_s2 = b"chase-side2-tzx";
    let monty = b"monty-tzx";
    let chase_s1_sha = hex32(&sha_of(chase_s1)).unwrap();
    let chase_s2_sha = hex32(&sha_of(chase_s2)).unwrap();
    let monty_sha = hex32(&sha_of(monty)).unwrap();

    rig.card_file("Assets/spectrumdeck/common/games/chase-h-q-side1.tzx", chase_s1);
    rig.card_file("Assets/spectrumdeck/common/games/chase-h-q-side2.tzx", chase_s2);
    rig.card_file("Assets/spectrumdeck/common/games/monty.tzx", monty);

    let chase_id = [0xc3u8; 16];
    let monty_id = [0xf2u8; 16];
    let chase_ctl = tau_spectrum::controls::preset_kempston();
    let art = artwork::Artwork {
        palette: vec![0; artwork::BASE_PALETTE],
        tiles: vec![tau_spectrum::cover::tile_from_rgb(4, 4, &[210; 48]).unwrap()],
    };
    let card_cat = catalog::Catalog {
        generation: 2,
        games: vec![
            catalog::Game {
                id: chase_id,
                title: "Chase H.Q.".into(),
                sort: "chase h.q.".into(),
                details: "Ocean Software / Taito (1989). Arcade pursuit racer.".into(),
                releases: vec![
                    catalog::Release {
                        sha256: chase_s1_sha,
                        path: "common/games/chase-h-q-side1.tzx".into(),
                        bytes: chase_s1.len() as u32,
                        format: catalog::Format::Tzx,
                        model: catalog::Model::Spectrum128k,
                        label: "Side 1 (TZX)".into(),
                    },
                    catalog::Release {
                        sha256: chase_s2_sha,
                        path: "common/games/chase-h-q-side2.tzx".into(),
                        bytes: chase_s2.len() as u32,
                        format: catalog::Format::Tzx,
                        model: catalog::Model::Spectrum128k,
                        label: "Side 2 (TZX)".into(),
                    },
                ],
                default_release: 0,
                collection_mask: 0,
                cover: Some(0),
                controls: Some(chase_ctl.clone()),
            },
            catalog::Game {
                id: monty_id,
                title: "Auf Wiedersehen Monty".into(),
                sort: "auf wiedersehen monty".into(),
                details: "Gremlin Graphics (1987). Classic platformer.".into(),
                releases: vec![catalog::Release {
                    sha256: monty_sha,
                    path: "common/games/monty.tzx".into(),
                    bytes: monty.len() as u32,
                    format: catalog::Format::Tzx,
                    model: catalog::Model::Spectrum128k,
                    label: "Gremlin Graphics (TZX)".into(),
                }],
                default_release: 0,
                collection_mask: 0,
                cover: None,
                controls: None,
            },
        ],
        collections: Default::default(),
    };
    fs::write(rig.lib("artwork.bin"), artwork::encode(&art).unwrap()).unwrap();
    fs::write(
        rig.lib("index.bin"),
        catalog::encode_v12(&card_cat, Some(1)).unwrap(),
    )
    .unwrap();

    // Put local vault items inside "ZX Spectrum/" so preferred_platform_subdir matches it.
    let zx_dir = rig.root.path().join("vault/ZX Spectrum");
    fs::create_dir_all(&zx_dir).unwrap();
    rig.add("ZX Spectrum/Manic Miner.tzx", b"manic-local");
    let before_view = refresh(
        &rig.store,
        &spectrum(),
        Some(&rig.card),
        &rig.converted(),
        &ConversionSettings::default(),
        &[],
    )
    .unwrap();
    assert!(matches!(
        before_view.card,
        CardLibrary::Present {
            only_on_card: 2,
            ..
        }
    ));

    let only = super::super::pull::card_only_games(&rig.store, &spectrum(), &rig.card, &rig.converted())
        .unwrap();
    assert_eq!(only.len(), 2);
    let chase_entry = only.iter().find(|g| g.title == "Chase H.Q.").unwrap();
    assert_eq!(chase_entry.releases.len(), 2);
    assert!(chase_entry.has_controls);
    assert!(chase_entry.cover_data_url.as_deref().is_some_and(|u| u.starts_with("data:image/png;base64,")));

    // Sync only Chase H.Q. (leaving Auf Wiedersehen Monty unselected).
    let selected_shas: Vec<String> = chase_entry
        .releases
        .iter()
        .map(|r| r.sha256.clone())
        .collect();
    let planned = super::super::pull::plan(
        &rig.store,
        &spectrum(),
        &rig.card,
        "s",
        &selected_shas,
        &rig.converted(),
    )
    .unwrap();
    assert_eq!(planned.games_count, 1);
    assert_eq!(planned.files_to_copy, 2);
    assert_eq!(planned.dest_folder, "ZX Spectrum");
    assert_eq!(planned.files[0].status, "copy");

    // Stale confirmation must be refused.
    assert!(
        super::super::pull::execute(
            &rig.store,
            &spectrum(),
            &rig.card,
            "s",
            &selected_shas,
            "stale",
            &rig.converted(),
        )
        .is_err()
    );

    let report = super::super::pull::execute(
        &rig.store,
        &spectrum(),
        &rig.card,
        "s",
        &selected_shas,
        &planned.plan_id,
        &rig.converted(),
    )
    .unwrap();
    assert_eq!(
        (report.games_imported, report.files_copied, report.controls_imported),
        (1, 2, 1)
    );
    assert_eq!(
        fs::read(zx_dir.join("chase-h-q-side1.tzx")).unwrap(),
        chase_s1
    );
    assert_eq!(
        fs::read(zx_dir.join("chase-h-q-side2.tzx")).unwrap(),
        chase_s2
    );

    // After sync, only Auf Wiedersehen Monty remains card-only and Chase H.Q. appears in Library with CTL1.
    let after_view = refresh(
        &rig.store,
        &spectrum(),
        Some(&rig.card),
        &rig.converted(),
        &ConversionSettings::default(),
        &[],
    )
    .unwrap();
    assert!(matches!(
        after_view.card,
        CardLibrary::Present {
            only_on_card: 1,
            ..
        }
    ));
    let imported = after_view
        .games
        .iter()
        .find(|g| g.title == "Chase H.Q.")
        .unwrap();
    assert_eq!(imported.game_id, tau_spectrum::ids::format_id(&chase_id));
    assert!(imported.controls_json.is_some());
    assert_eq!(imported.releases.len(), 2);
}

use super::*;
use tau_engine::staging::ApprovedTempRoot;

fn look(store: &HostStore, id: &str, card: Option<&str>) -> Result<LibraryView, TauError> {
    let none = std::env::temp_dir().join("tau-no-conversions");
    refresh(
        store,
        &plugin(id)?,
        card,
        &none,
        &ConversionSettings::default(),
        &[],
    )
}

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../testdata/spectrumdeck/library-v1"
);

fn item(rel: &str, sha: &str) -> VaultItemRecord {
    serde_json::from_value(serde_json::json!({
        "source_id": "s", "rel_path": rel, "platform_id": "zxspectrum", "title": rel,
        "canonical_title": null, "region": null, "bytes": 10, "hash_method": null,
        "raw_crc32": null, "raw_sha256": sha, "normalized_crc32": null,
        "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
    }))
    .unwrap()
}

#[test]
fn identifies_files_a_quick_scan_left_unread() {
    let root = ApprovedTempRoot::new_in_system_temp("plugin-identify").unwrap();
    std::fs::write(root.path().join("Jet Pac.tap"), b"tape").unwrap();
    let store = HostStore::open_in_memory().unwrap();
    store
        .library_source_upsert(
            &serde_json::from_value(serde_json::json!({
                "id": "s", "kind": "local_vault", "name": "v",
                "location": root.path().to_string_lossy(), "enabled": true,
                "capabilities": {"offline_available": true, "supports_collections": false,
                    "supports_saves_sync": false, "requires_auth": false}
            }))
            .unwrap(),
        )
        .unwrap();
    for name in ["Jet Pac.tap", "Gone.tap"] {
        let mut unread = item(name, "");
        unread.raw_sha256 = None;
        store.vault_upsert_item(&unread).unwrap();
    }
    let seen = look(&store, "spectrumdeck", None).unwrap();
    assert_eq!((seen.games.len(), seen.unidentified), (1, 1));
    assert_eq!(seen.games[0].releases[0].release.bytes, 4);
}

#[test]
fn files_the_library_and_reads_the_card_without_touching_it() {
    let root = ApprovedTempRoot::new_in_system_temp("plugin-library").unwrap();
    let core_dir = root
        .path()
        .join("Assets/spectrumdeck/alfatreze.SpectrumDeck");
    std::fs::create_dir_all(&core_dir).unwrap();
    let index = std::fs::read(format!("{FIXTURES}/index.bin")).unwrap();
    std::fs::write(core_dir.join("index.bin"), &index).unwrap();
    let first = tau_spectrum::catalog::decode(&index)
        .unwrap()
        .games
        .remove(0);
    let on_card: String = first.releases[0]
        .sha256
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();

    let store = HostStore::open_in_memory().unwrap();
    store
        .vault_upsert_item(&item("zx/Mine.tap", &on_card))
        .unwrap();
    store
        .vault_upsert_item(&item("zx/Jet Pac.tap", &"1".repeat(64)))
        .unwrap();

    let card = root.path().to_string_lossy().into_owned();
    let seen = look(&store, "spectrumdeck", Some(&card)).unwrap();
    assert_eq!(seen.games.len(), 2);
    let mine = seen.games.iter().find(|g| g.on_card).unwrap();
    assert_eq!(mine.title, first.title);
    assert_eq!(mine.game_id, tau_spectrum::ids::format_id(&first.id));
    assert!(matches!(
        seen.card,
        CardLibrary::Present {
            games: 20,
            files: 21,
            only_on_card: 19
        }
    ));
    assert_eq!(std::fs::read(core_dir.join("index.bin")).unwrap(), index);

    // The same library with the card away keeps every id.
    let again = look(&store, "spectrumdeck", None).unwrap();
    let ids = |v: &LibraryView| {
        v.games
            .iter()
            .map(|g| g.game_id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&again), ids(&seen));
    assert_eq!(again.card, CardLibrary::NoCard);

    std::fs::write(core_dir.join("index.bin"), b"not a library").unwrap();
    let broken = look(&store, "spectrumdeck", Some(&card)).unwrap();
    assert!(matches!(broken.card, CardLibrary::Unreadable { .. }));
    std::fs::remove_file(core_dir.join("index.bin")).unwrap();
    assert_eq!(
        look(&store, "spectrumdeck", Some(&card)).unwrap().card,
        CardLibrary::Empty
    );
    assert!(look(&store, "tau", None).is_err());
}

#[test]
fn asks_a_provider_once_and_shows_its_names_only_while_it_is_on() {
    let root = ApprovedTempRoot::new_in_system_temp("plugin-lookup").unwrap();
    std::fs::write(root.path().join("atic.tap"), b"tape").unwrap();
    let store = HostStore::open_in_memory().unwrap();
    store
        .library_source_upsert(
            &serde_json::from_value(serde_json::json!({
                "id": "s", "kind": "local_vault", "name": "v",
                "location": root.path().to_string_lossy(), "enabled": true,
                "capabilities": {"offline_available": true, "supports_collections": false,
                    "supports_saves_sync": false, "requires_auth": false}
            }))
            .unwrap(),
        )
        .unwrap();
    let mut unread = item("atic.tap", "");
    unread.raw_sha256 = None;
    store.vault_upsert_item(&unread).unwrap();
    look(&store, "spectrumdeck", None).unwrap();
    let ask = |url: &str| {
        assert!(url.starts_with("https://api.zxinfo.dk/v3/filecheck/"));
        assert_eq!(url.rsplit('/').next().unwrap().len(), 128);
        Ok((
            200,
            br#"{"title":"Atic Atac","originalYearOfRelease":1983}"#.to_vec(),
        ))
    };
    let down = |_: &str| Err("offline".to_string());
    type Ask<'a> = &'a dyn Fn(&str) -> Result<(u16, Vec<u8>), String>;
    let round = |ask: Ask| {
        lookup::round(&store, "spectrumdeck", "zxspectrum", "zxinfo", ask).unwrap()
    };
    let failed = round(&down);
    assert_eq!((failed.asked, failed.remaining), (0, 1));
    assert_eq!(failed.problem.as_deref(), Some("offline"));
    let done = round(&ask);
    assert_eq!((done.asked, done.found, done.remaining), (1, 1, 0));
    assert_eq!(round(&ask).asked, 0);
    let none = std::env::temp_dir().join("tau-no-conversions");
    let on = refresh(
        &store,
        &plugin("spectrumdeck").unwrap(),
        None,
        &none,
        &ConversionSettings::default(),
        &["zxinfo".into()],
    )
    .unwrap();
    assert_eq!(
        (on.games[0].title.as_str(), on.games[0].details.as_str()),
        ("Atic Atac", "1983")
    );
    assert_eq!(
        look(&store, "spectrumdeck", None).unwrap().games[0].title,
        "atic"
    );
}

/// The whole way from a folder on disk: the scan files a tape the system table does not know, and the plugin takes it
/// up and converts it.
#[test]
fn a_scanned_tape_recording_reaches_the_library_and_is_converted() {
    let root = ApprovedTempRoot::new_in_system_temp("plugin-scan").unwrap();
    let mut csw = b"Compressed Square Wave\x1a\x01\x01".to_vec();
    csw.extend(44100u16.to_le_bytes());
    csw.extend([1, 0, 0, 0, 0]);
    csw.extend([27; 1000]);
    let vault = root.path().join("vault");
    std::fs::create_dir_all(vault.join("SpectrumDeck")).unwrap();
    std::fs::write(vault.join("SpectrumDeck/Recording.csw"), csw).unwrap();
    let store = HostStore::open_in_memory().unwrap();
    let source: tau_engine::library_source::LibrarySourceConfig =
        serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "v", "location": vault.to_string_lossy(),
            "enabled": true, "capabilities": {"offline_available": true,
                "supports_collections": false, "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
    store.library_source_upsert(&source).unwrap();
    let found = tau_providers::LocalVaultAdapter
        .list_items_with_progress(&source, None, &Default::default(), |_| {})
        .unwrap();
    let records: Vec<VaultItemRecord> = found
        .iter()
        .map(|f| {
            let mut record = item(&f.rel_path, "");
            record.raw_sha256 = None;
            record.platform_id.clone_from(&f.platform_id);
            record
        })
        .collect();
    store.vault_replace_source_items("s", &records).unwrap();
    let converted = root.path().join("converted");
    std::fs::create_dir_all(&converted).unwrap();
    let seen = refresh(
        &store,
        &plugin("spectrumdeck").unwrap(),
        None,
        &converted,
        &ConversionSettings::default(),
        &[],
    )
    .unwrap();
    assert_eq!(seen.games.len(), 1, "{seen:?}");
    assert_eq!(seen.games[0].releases.len(), 2, "{seen:?}");
}

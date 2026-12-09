//! The user's system choices are stored by themselves and a scan's guesses are not kept (D-040).

use tau_engine::{library_source::VaultItemRecord, staging::ApprovedTempRoot};
use tau_host::HostStore;

fn item(rel: &str, system: Option<&str>) -> VaultItemRecord {
    serde_json::from_value(serde_json::json!({
        "source_id": "s", "rel_path": rel, "platform_id": system, "title": rel,
        "canonical_title": null, "region": null, "bytes": 1, "hash_method": null,
        "raw_crc32": null, "raw_sha256": null, "normalized_crc32": null,
        "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
    }))
    .unwrap()
}

fn source() -> tau_engine::library_source::LibrarySourceConfig {
    serde_json::from_value(serde_json::json!({
        "id": "s", "kind": "local_vault", "name": "v", "location": "/nowhere", "enabled": true,
        "capabilities": {"offline_available": true, "supports_collections": false,
            "supports_saves_sync": false, "requires_auth": false}
    }))
    .unwrap()
}

#[test]
fn a_rescan_replaces_old_guesses_and_leaves_choices() {
    let store = HostStore::open_in_memory().unwrap();
    store
        .vault_replace_source_items("s", &[item("loose/a.zip", Some("arcade"))])
        .unwrap();
    store
        .file_system_choice_set("s", "loose/", Some("msx"))
        .unwrap();
    store
        .vault_replace_source_items("s", &[item("loose/a.zip", None)])
        .unwrap();
    let after = store.vault_list_items(None, None).unwrap();
    assert_eq!(
        (after[0].platform_id.as_deref(), after[0].is_recognized),
        (None, false)
    );
    assert_eq!(store.file_system_choices("s").unwrap()["loose/"], "msx");
}

#[test]
fn a_choice_follows_its_file_and_goes_with_its_source() {
    let store = HostStore::open_in_memory().unwrap();
    store.library_source_upsert(&source()).unwrap();
    store
        .vault_replace_source_items("s", &[item("a.bin", Some("msx"))])
        .unwrap();
    store
        .file_system_choice_set("s", "a.bin", Some("msx"))
        .unwrap();
    store
        .vault_move_item("s", "a.bin", "msx/a.bin", Some("msx"), true)
        .unwrap();
    let choices = store.file_system_choices("s").unwrap();
    assert_eq!(choices.keys().collect::<Vec<_>>(), ["msx/a.bin"]);
    store.library_source_delete("s").unwrap();
    assert!(store.file_system_choices("s").unwrap().is_empty());
}

#[test]
fn moves_made_before_choices_were_stored_are_kept_on_upgrade() {
    let dir = ApprovedTempRoot::new_in_system_temp("store-v10").unwrap();
    let db = dir.path().join("host.sqlite");
    {
        let store = HostStore::open(&db).unwrap();
        store.library_source_upsert(&source()).unwrap();
        store
            .vault_replace_source_items(
                "s",
                &[
                    // No rule files a loose tape: someone put it there.
                    item("loose/a.tap", Some("zxspectrum")),
                    item("zx/b.tap", Some("zxspectrum")),
                    // What the old rule guessed for any zip.
                    item("loose/c.zip", Some("arcade")),
                ],
            )
            .unwrap();
    }
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(
            "DELETE FROM schema_migrations WHERE version > 9; DROP TABLE file_system_choices;",
        )
        .unwrap();
    let store = HostStore::open(&db).unwrap();
    let choices = store.file_system_choices("s").unwrap();
    assert_eq!(choices.keys().collect::<Vec<_>>(), ["loose/a.tap"]);
}

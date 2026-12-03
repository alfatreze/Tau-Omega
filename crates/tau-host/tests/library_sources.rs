//! Removing a library folder takes its scanned games with it.

use tau_engine::{
    library_source::{LibrarySourceConfig, VaultItemRecord},
    staging::ApprovedTempRoot,
};
use tau_host::HostStore;

fn source(id: &str) -> LibrarySourceConfig {
    serde_json::from_value(serde_json::json!({
        "id": id, "kind": "local_vault", "name": id, "location": "/roms", "enabled": true,
        "capabilities": {"offline_available": true, "supports_collections": false,
            "supports_saves_sync": false, "requires_auth": false}
    }))
    .unwrap()
}

fn item(source_id: &str, rel_path: &str) -> VaultItemRecord {
    serde_json::from_value(serde_json::json!({
        "source_id": source_id, "rel_path": rel_path, "platform_id": "gb", "title": rel_path,
        "canonical_title": null, "region": null, "bytes": 1, "hash_method": null,
        "raw_crc32": null, "raw_sha256": null, "normalized_crc32": null,
        "normalized_sha256": null, "dat_verified": false, "updated_at_unix": 0
    }))
    .unwrap()
}

fn listed(store: &HostStore) -> Vec<String> {
    let mut out: Vec<String> = store
        .vault_list_items(None, None)
        .unwrap()
        .into_iter()
        .map(|i| format!("{}:{}", i.source_id, i.rel_path))
        .collect();
    out.sort();
    out
}

#[test]
fn removing_a_folder_removes_its_games_and_no_others() {
    let store = HostStore::open_in_memory().unwrap();
    for id in ["old", "kept"] {
        store.library_source_upsert(&source(id)).unwrap();
        store
            .vault_replace_source_items(id, &[item(id, "a.gb")])
            .unwrap();
    }
    store.library_source_delete("old").unwrap();
    assert_eq!(listed(&store), ["kept:a.gb"]);
}

#[test]
fn games_left_by_folders_removed_before_are_cleared_on_upgrade() {
    let dir = ApprovedTempRoot::new_in_system_temp("store-v9").unwrap();
    let db = dir.path().join("host.sqlite");
    {
        let store = HostStore::open(&db).unwrap();
        store.library_source_upsert(&source("kept")).unwrap();
        for id in ["gone", "kept"] {
            store
                .vault_replace_source_items(id, &[item(id, "a.gb")])
                .unwrap();
        }
    }
    // What an older version left: games of a folder that is no longer listed.
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute("DELETE FROM schema_migrations WHERE version > 8", [])
        .unwrap();
    let store = HostStore::open(&db).unwrap();
    assert_eq!(listed(&store), ["kept:a.gb"]);
}

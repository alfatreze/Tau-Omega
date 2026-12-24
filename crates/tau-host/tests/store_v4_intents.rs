//! Integration tests for HostStore v4 migration and offline intent persistence.

use rusqlite::Connection;
use std::path::Path;
use tau_engine::{
    collections::{
        CollectionKind, LibraryCollectionRecord, SmartRule, SmartRuleField, SmartRuleMatch,
        SmartRuleOp,
    },
    library_source::VaultItemRecord,
    offline_intent::{
        IntentOpKind, IntentStatus, OfflineIntentRecord, SyncPatchRecipe, SyncPatchSpec,
        SyncPatchStep,
    },
    patch::HeaderMode,
    staging::ApprovedTempRoot,
    target_pack::{CardBindingRecord, CardLayoutMode},
    trash::TrashQuarantineRecord,
};
use tau_host::HostStore;

fn sample_intent(
    id: &str,
    card_key: &str,
    status: IntentStatus,
    created_at: i64,
) -> OfflineIntentRecord {
    OfflineIntentRecord {
        id: id.to_string(),
        card_key: card_key.to_string(),
        card_label: card_key.rsplit('/').next().unwrap_or(card_key).to_string(),
        target_id: "analogue_pocket".to_string(),
        op_kind: IntentOpKind::CopyToCard,
        title: format!("Title {id}"),
        source_path: Some(format!("/vault/{id}.gba")),
        dest_rel_path: format!("Assets/gba/common/{id}.gba"),
        expected_source_sha256: Some("a".repeat(64)),
        expected_card_sha256: None,
        patch_spec: None,
        status,
        created_at,
        updated_at: created_at,
        card_id: None,
    }
}

#[test]
fn fresh_store_migrates_to_v4_with_offline_intents_table_and_index() {
    let dir = ApprovedTempRoot::new_in_system_temp("store-v4-fresh").unwrap();
    let db_path = dir.resolve_rel(Path::new("fresh_v4.sqlite")).unwrap();

    let store = HostStore::open(&db_path).unwrap();
    assert!(store.list_offline_intents(None, None).unwrap().is_empty());
    drop(store);

    let conn = Connection::open(&db_path).unwrap();
    let max_ver: i64 = conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(max_ver >= 7);

    let has_table: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='offline_intents')",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
        != 0;
    assert!(has_table);

    let has_idx: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='index' AND name='idx_offline_intents_card_status')",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
        != 0;
    assert!(has_idx);
}

#[test]
fn seeded_v3_database_upgrades_to_v4_preserving_existing_data() {
    let dir = ApprovedTempRoot::new_in_system_temp("store-v3-to-v4").unwrap();
    let db_path = dir.resolve_rel(Path::new("legacy_v3.sqlite")).unwrap();

    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at INTEGER NOT NULL
            );
            CREATE TABLE kv_state (
                namespace TEXT NOT NULL,
                key TEXT NOT NULL,
                value_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (namespace, key)
            );
            CREATE TABLE activities (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                title TEXT NOT NULL,
                detail TEXT NOT NULL,
                target_device TEXT,
                card_label TEXT,
                stage TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                completed_at INTEGER,
                error_code INTEGER,
                error_message TEXT,
                evidence_json TEXT NOT NULL
            );
            CREATE TABLE installed_packs (
                pack_id TEXT PRIMARY KEY,
                pack_kind TEXT NOT NULL,
                version TEXT NOT NULL,
                enabled INTEGER NOT NULL,
                manifest_json TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                installed_at INTEGER NOT NULL
            );
            CREATE TABLE card_bindings (
                card_key TEXT PRIMARY KEY,
                card_label TEXT NOT NULL,
                hardware_id TEXT NOT NULL,
                revision_id TEXT,
                stack_id TEXT,
                layout_mode TEXT NOT NULL,
                confirmed_at INTEGER NOT NULL
            );
            CREATE TABLE save_sync_baselines (
                game_key TEXT NOT NULL,
                target_id TEXT NOT NULL,
                card_key TEXT NOT NULL,
                base_sha256 TEXT NOT NULL,
                card_sha256 TEXT NOT NULL,
                vault_sha256 TEXT NOT NULL,
                synced_at INTEGER NOT NULL,
                PRIMARY KEY (game_key, target_id, card_key)
            );
            CREATE TABLE metadata_locks (
                item_key TEXT NOT NULL,
                field_name TEXT NOT NULL,
                provider_id TEXT NOT NULL,
                locked INTEGER NOT NULL,
                value_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (item_key, field_name)
            );
            INSERT INTO schema_migrations (version, applied_at) VALUES (1, 100), (2, 200), (3, 300);
            INSERT INTO installed_packs (pack_id, pack_kind, version, enabled, manifest_json, sha256, installed_at)
                VALUES ('analogue_pocket', 'hardware', '0.9.0', 1, '{}', 'sha', 300);
            INSERT INTO card_bindings (card_key, card_label, hardware_id, revision_id, stack_id, layout_mode, confirmed_at)
                VALUES ('/Volumes/POCKET', 'POCKET', 'analogue_pocket', NULL, NULL, 'keep_existing', 300);
            INSERT INTO kv_state (namespace, key, value_json, updated_at)
                VALUES ('ui', 'theme', '"dark"', 300);
            "#,
        )
        .unwrap();
    }

    let store = HostStore::open(&db_path).unwrap();

    // Existing v3 data survives upgrade intact
    let packs = store.list_installed_packs().unwrap();
    assert_eq!(packs.len(), 1);
    assert_eq!(packs[0].pack_id, "analogue_pocket");
    assert_eq!(
        store.get_card_binding("/Volumes/POCKET").unwrap(),
        Some(CardBindingRecord {
            card_key: "/Volumes/POCKET".into(),
            card_label: "POCKET".into(),
            hardware_id: "analogue_pocket".into(),
            revision_id: None,
            stack_id: None,
            layout_mode: CardLayoutMode::KeepExisting,
            confirmed_at: 300,
        })
    );
    assert_eq!(
        store.kv_get("ui", "theme").unwrap().as_deref(),
        Some("\"dark\"")
    );

    // v4 table is live and writable
    let rec = sample_intent("upg-1", "/Volumes/POCKET", IntentStatus::Queued, 1000);
    store.upsert_offline_intent(&rec).unwrap();
    assert_eq!(store.list_offline_intents(None, None).unwrap(), vec![rec]);
    drop(store);

    let conn = Connection::open(&db_path).unwrap();
    let max_ver: i64 = conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(max_ver >= 7);
}

#[test]
fn offline_intent_crud_filtering_status_and_delete() {
    let store = HostStore::open_in_memory().unwrap();

    let mut i1 = sample_intent("i1", "/Volumes/POCKET", IntentStatus::Queued, 100);
    let mut i2 = sample_intent("i2", "/Volumes/POCKET", IntentStatus::Applied, 200);
    i2.op_kind = IntentOpKind::SyncSave;
    let mut i3 = sample_intent("i3", "/Volumes/DSPICO", IntentStatus::Queued, 300);
    i3.op_kind = IntentOpKind::RemoveFromCard;
    i3.source_path = None;
    i3.expected_source_sha256 = None;
    i3.expected_card_sha256 = Some("b".repeat(64));

    store.upsert_offline_intent(&i1).unwrap();
    store.upsert_offline_intent(&i2).unwrap();
    store.upsert_offline_intent(&i3).unwrap();

    // Upsert updates existing row without duplicating
    i1.title = "Updated Title i1".into();
    i1.dest_rel_path = "Assets/gba/common/updated.gba".into();
    i1.updated_at = 150;
    store.upsert_offline_intent(&i1).unwrap();

    let all = store.list_offline_intents(None, None).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].title, "Updated Title i1");
    assert_eq!(all[0].created_at, 100);

    // Filter by card_key and status
    let pocket_queued = store
        .list_offline_intents(Some("/Volumes/POCKET"), Some(IntentStatus::Queued))
        .unwrap();
    assert_eq!(pocket_queued, vec![i1.clone()]);

    let pocket_all = store
        .list_offline_intents(Some("/Volumes/POCKET"), None)
        .unwrap();
    assert_eq!(pocket_all, vec![i1.clone(), i2.clone()]);

    let all_queued = store
        .list_offline_intents(None, Some(IntentStatus::Queued))
        .unwrap();
    assert_eq!(all_queued, vec![i1, i3]);

    // set_offline_intent_status
    assert!(
        store
            .set_offline_intent_status("i1", IntentStatus::Dismissed)
            .unwrap()
    );
    assert!(
        !store
            .set_offline_intent_status("does-not-exist", IntentStatus::Applied)
            .unwrap()
    );
    let pocket_dismissed = store
        .list_offline_intents(Some("/Volumes/POCKET"), Some(IntentStatus::Dismissed))
        .unwrap();
    assert_eq!(pocket_dismissed.len(), 1);
    assert_eq!(pocket_dismissed[0].id, "i1");

    // delete_offline_intent
    assert!(store.delete_offline_intent("i1").unwrap());
    assert!(!store.delete_offline_intent("i1").unwrap());
    assert_eq!(store.list_offline_intents(None, None).unwrap().len(), 2);
}

#[test]
fn v7_patch_recipes_trash_quarantine_and_collections_persist() {
    let store = HostStore::open_in_memory().unwrap();

    // 1. PatchAndCopyToCard intent round-trip
    let mut pi = sample_intent("patch-1", "/Volumes/POCKET", IntentStatus::Queued, 500);
    pi.op_kind = IntentOpKind::PatchAndCopyToCard;
    pi.patch_spec = Some(SyncPatchSpec {
        steps: vec![SyncPatchStep {
            patch_path: "/patches/mother3_en.bps".into(),
            patch_name: "mother3_en.bps".into(),
            patch_sha256: Some("b".repeat(64)),
            header_mode: HeaderMode::Auto,
        }],
        expected_output_crc32: Some("cafebabe".into()),
        expected_output_sha256: Some("c".repeat(64)),
        expected_output_bytes: Some(33_554_432),
        mod_label: Some("Translation".into()),
        version: Some("v1.3".into()),
        recipe_id: Some("rcp-1".into()),
    });
    store.upsert_offline_intent(&pi).unwrap();
    let fetched = store.list_offline_intents(None, None).unwrap();
    assert_eq!(fetched, vec![pi]);

    // 2. SyncPatchRecipe CRUD + rename propagation
    let recipe = SyncPatchRecipe {
        id: "rcp-1".into(),
        source_id: "local-1".into(),
        base_rel_path: "gba/Mother 3 (Japan).gba".into(),
        platform_id: Some("gba".into()),
        title: "Mother 3 (English)".into(),
        output_filename: "Mother 3 (English).gba".into(),
        steps: vec![SyncPatchStep {
            patch_path: "/patches/mother3_en.bps".into(),
            patch_name: "mother3_en.bps".into(),
            patch_sha256: Some("b".repeat(64)),
            header_mode: HeaderMode::Auto,
        }],
        mod_label: Some("Translation".into()),
        version: Some("v1.3".into()),
        expected_output_crc32: Some("cafebabe".into()),
        expected_output_sha256: Some("c".repeat(64)),
        expected_output_bytes: Some(33_554_432),
        created_at_unix: 100,
        updated_at_unix: 100,
    };
    store.sync_patch_recipe_upsert(&recipe).unwrap();
    store
        .vault_rename_item(
            "local-1",
            "gba/Mother 3 (Japan).gba",
            "gba/Mother 3 (J).gba",
            "Mother 3 (J)",
        )
        .unwrap();
    let renamed_recipes = store
        .sync_patch_recipe_list(Some("local-1"), Some("gba/Mother 3 (J).gba"))
        .unwrap();
    assert_eq!(renamed_recipes.len(), 1);
    assert!(store.sync_patch_recipe_delete("rcp-1").unwrap());

    // 3. Trash Quarantine insert, list, get_full, delete
    let item = VaultItemRecord {
        source_id: "local-1".into(),
        rel_path: "gba/Mother 3 (J).gba".into(),
        platform_id: Some("gba".into()),
        title: "Mother 3 (J)".into(),
        canonical_title: None,
        region: Some("Japan".into()),
        bytes: 1024,
        hash_method: None,
        raw_crc32: None,
        raw_sha256: None,
        normalized_crc32: None,
        normalized_sha256: None,
        dat_verified: false,
        updated_at_unix: 100,
        internal_id: None,
        internal_title: None,
        parent_rel_path: None,
        mod_label: None,
        is_recognized: true,
        system_file: false,
    };
    store.vault_upsert_item(&item).unwrap();
    let trash = TrashQuarantineRecord {
        id: "trash-1".into(),
        source_id: "local-1".into(),
        original_rel_path: item.rel_path.clone(),
        trash_rel_path: ".tau-trash/trash-1/Mother 3 (J).gba".into(),
        platform_id: Some("gba".into()),
        title: item.title.clone(),
        bytes: 1024,
        sha256: Some("a".repeat(64)),
        reason: "User deleted".into(),
        quarantined_at_unix: 200,
    };
    let snap = serde_json::to_string(&item).unwrap();
    store.trash_insert(&trash, &snap, None).unwrap();
    let (_, unlinked) = store
        .vault_delete_item_and_unlink_children("local-1", &item.rel_path)
        .unwrap();
    assert_eq!(unlinked, 0);
    assert_eq!(store.trash_list(Some("local-1")).unwrap(), vec![trash]);
    assert!(store.trash_get_full("trash-1").unwrap().is_some());
    assert!(store.trash_delete("trash-1").unwrap());

    // 4. Collections CRUD + member editing
    let col = LibraryCollectionRecord {
        id: "col-snes-mods".into(),
        name: "SNES Mods".into(),
        description: Some("SNES games with hacks".into()),
        icon: Some("stack".into()),
        kind: CollectionKind::Smart,
        is_builtin: false,
        match_mode: SmartRuleMatch::All,
        rules: vec![SmartRule {
            field: SmartRuleField::Platform,
            op: SmartRuleOp::Equals,
            value: "snes".into(),
        }],
        item_keys: vec!["snes:chrono trigger".into()],
        created_at_unix: 300,
        updated_at_unix: 300,
    };
    store.collection_upsert(&col).unwrap();
    let updated = store
        .collection_set_members(
            "col-snes-mods",
            &["snes:chrono trigger".into(), "snes:earthbound".into()],
        )
        .unwrap()
        .unwrap();
    assert_eq!(updated.item_keys.len(), 2);
    assert!(store.collection_delete("col-snes-mods").unwrap());
}

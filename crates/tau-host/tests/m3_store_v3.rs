use rusqlite::Connection;
use std::path::Path;
use tau_engine::{
    save_sync::SaveSyncBaseline,
    staging::ApprovedTempRoot,
    target_pack::{CardBindingRecord, CardLayoutMode, InstalledPackRecord, PackKind},
};
use tau_host::{HostStore, StoredMetadataLock};

#[test]
fn fresh_store_v3_seeds_pocket_only_and_supports_pack_and_crud_tables() {
    let store = HostStore::open_in_memory().unwrap();

    // Fresh store seeds analogue_pocket enabled and does not auto-enable game_bub or dspico
    let packs = store.list_installed_packs().unwrap();
    assert_eq!(packs.len(), 1);
    assert_eq!(packs[0].pack_id, "analogue_pocket");
    assert_eq!(packs[0].pack_kind, PackKind::Hardware);
    assert!(packs[0].enabled);

    // Upsert & toggle pack enabled round-trip
    store
        .upsert_installed_pack(&InstalledPackRecord {
            pack_id: "dspico".into(),
            pack_kind: PackKind::Hardware,
            version: "0.9.0".into(),
            enabled: false,
            manifest_json: r#"{"id":"dspico"}"#.into(),
            sha256: "abc123".into(),
            installed_at: 1_700_000_000,
        })
        .unwrap();
    assert!(store.set_pack_enabled("dspico", true).unwrap());
    assert!(!store.set_pack_enabled("missing_pack", true).unwrap());
    let updated_packs = store.list_installed_packs().unwrap();
    let dspico = updated_packs
        .iter()
        .find(|p| p.pack_id == "dspico")
        .expect("dspico row");
    assert!(dspico.enabled);

    // card_bindings CRUD
    let binding = CardBindingRecord {
        card_key: "/Volumes/DSPICO".into(),
        card_label: "DSPICO".into(),
        hardware_id: "dspico".into(),
        revision_id: Some("rp2040_std".into()),
        stack_id: Some("pico_loader".into()),
        layout_mode: CardLayoutMode::PreparedBlank,
        confirmed_at: 1_700_000_100,
    };
    store.upsert_card_binding(&binding).unwrap();
    assert_eq!(
        store.get_card_binding("/Volumes/DSPICO").unwrap(),
        Some(binding.clone())
    );
    assert_eq!(store.list_card_bindings().unwrap(), vec![binding]);
    assert!(store.delete_card_binding("/Volumes/DSPICO").unwrap());
    assert!(!store.delete_card_binding("/Volumes/DSPICO").unwrap());
    assert!(store.get_card_binding("/Volumes/DSPICO").unwrap().is_none());

    // save_sync_baselines upsert & lookup keyed by (game_key, target_id, card_key)
    let baseline_a = SaveSyncBaseline {
        game_key: "nds:mario-kart-ds".into(),
        target_id: "dspico".into(),
        card_key: "/Volumes/DSPICO".into(),
        base_sha256: "base1".into(),
        card_sha256: "card1".into(),
        vault_sha256: "vault1".into(),
        synced_at: 1_700_000_200,
    };
    let baseline_b = SaveSyncBaseline {
        game_key: "nds:mario-kart-ds".into(),
        target_id: "analogue_pocket".into(),
        card_key: "/Volumes/POCKET".into(),
        base_sha256: "base2".into(),
        card_sha256: "card2".into(),
        vault_sha256: "vault2".into(),
        synced_at: 1_700_000_250,
    };
    store.upsert_save_sync_baseline(&baseline_a).unwrap();
    store.upsert_save_sync_baseline(&baseline_b).unwrap();
    assert_eq!(
        store
            .get_save_sync_baseline("nds:mario-kart-ds", "dspico", "/Volumes/DSPICO")
            .unwrap(),
        Some(baseline_a)
    );
    assert!(
        store
            .get_save_sync_baseline("nds:mario-kart-ds", "dspico", "/Volumes/OTHER")
            .unwrap()
            .is_none()
    );
    assert_eq!(store.list_save_sync_baselines().unwrap().len(), 2);

    // metadata_locks upsert & per-item_key listing
    let lock1 = StoredMetadataLock {
        item_key: "nds:mkds".into(),
        field_name: "title".into(),
        provider_id: "user".into(),
        locked: true,
        value_json: r#""Mario Kart DS""#.into(),
        updated_at: 1_700_000_300,
    };
    let lock2 = StoredMetadataLock {
        item_key: "gba:golden-sun".into(),
        field_name: "title".into(),
        provider_id: "igdb".into(),
        locked: false,
        value_json: r#""Golden Sun""#.into(),
        updated_at: 1_700_000_301,
    };
    store.upsert_metadata_lock(&lock1).unwrap();
    store.upsert_metadata_lock(&lock2).unwrap();
    assert_eq!(store.list_metadata_locks("nds:mkds").unwrap(), vec![lock1]);
    assert_eq!(
        store.list_metadata_locks("gba:golden-sun").unwrap(),
        vec![lock2]
    );
}

#[test]
fn legacy_v2_upgrade_auto_enables_game_bub_and_tolerates_unknown_activity_device() {
    let dir = ApprovedTempRoot::new_in_system_temp("m3-host-v2-upgrade").unwrap();
    let db_path = dir.resolve_rel(Path::new("legacy_v2.sqlite")).unwrap();

    // Simulate a pre-v3 SQLite database with schema_migrations = 2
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
            INSERT INTO schema_migrations (version, applied_at) VALUES (1, 100), (2, 200);
            INSERT INTO activities (
                id, kind, title, detail, target_device, card_label,
                stage, status, created_at, updated_at, completed_at,
                error_code, error_message, evidence_json
            ) VALUES (
                'act-gb', '"core_install"', 'Installed Lynx core', 'Game Bub',
                '"game_bub"', 'GBUB', '"verified"', '"completed"',
                100, 200, 200, NULL, NULL,
                '{"plan_token":null,"backup_path":null,"journal_path":null,"bytes_written":0,"verified_files":1,"flushed_at_unix":null,"verified_at_unix":200,"ejected_at_unix":null,"host_verified_only":false}'
            ), (
                'act-future-dspico', '"library_sync"', 'DSpico sync', 'Unknown legacy enum tolerance',
                '"dspico"', 'DSPICO', '"verified"', '"completed"',
                101, 201, 201, NULL, NULL,
                '{"plan_token":null,"backup_path":null,"journal_path":null,"bytes_written":0,"verified_files":1,"flushed_at_unix":null,"verified_at_unix":201,"ejected_at_unix":null,"host_verified_only":false}'
            );
            "#,
        )
        .unwrap();
    }

    let store = HostStore::open(&db_path).unwrap();

    // Migration v3 seeds pocket AND auto-enables game_bub when present in legacy activities
    let packs = store.list_installed_packs().unwrap();
    let ids: Vec<(&str, bool)> = packs
        .iter()
        .map(|p| (p.pack_id.as_str(), p.enabled))
        .collect();
    assert!(ids.contains(&("analogue_pocket", true)));
    assert!(ids.contains(&("game_bub", true)));
    assert!(!ids.iter().any(|(id, _)| *id == "dspico"));

    // row_to_activity() tolerates unknown future target_device ("dspico") without failing
    let activities = store.activity_list(10, false).unwrap();
    assert_eq!(activities.len(), 2);
    let future = activities
        .iter()
        .find(|a| a.id == "act-future-dspico")
        .unwrap();
    assert_eq!(future.target_device, None);
}

//! Pure domain tests for `tau_engine::offline_intent`.

use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};
use tau_engine::{
    offline_intent::{
        IntentOpKind, IntentStatus, ObservedCardFile, ObservedHostFile, OfflineIntentRecord,
        ReconcileVerdict, SyncPatchSpec, SyncPatchStep, default_dest_rel_for_target,
        reconcile_offline_intents, sha256_file_if_exists, validate_intent_dest_rel,
    },
    patch::HeaderMode,
    staging::ApprovedTempRoot,
};

fn intent(
    id: &str,
    op_kind: IntentOpKind,
    dest_rel_path: &str,
    source_path: Option<&str>,
    expected_source_sha256: Option<&str>,
    expected_card_sha256: Option<&str>,
) -> OfflineIntentRecord {
    OfflineIntentRecord {
        id: id.to_string(),
        card_key: "/Volumes/POCKET".to_string(),
        card_label: "POCKET".to_string(),
        target_id: "analogue_pocket".to_string(),
        op_kind,
        title: format!("Intent {id}"),
        source_path: source_path.map(str::to_string),
        dest_rel_path: dest_rel_path.to_string(),
        expected_source_sha256: expected_source_sha256.map(str::to_string),
        expected_card_sha256: expected_card_sha256.map(str::to_string),
        patch_spec: None,
        status: IntentStatus::Queued,
        created_at: 1_760_000_000,
        updated_at: 1_760_000_000,
    }
}

#[test]
fn validate_intent_dest_rel_normalizes_and_enforces_fat32_safety() {
    assert_eq!(
        validate_intent_dest_rel("./Assets\\gba\\common\\Game.gba").unwrap(),
        "Assets/gba/common/Game.gba"
    );
    assert_eq!(
        validate_intent_dest_rel("  roms/nds/Mario Kart DS.nds  ").unwrap(),
        "roms/nds/Mario Kart DS.nds"
    );

    let long_seg = "a".repeat(201);
    let long_path = format!("roms/gba/{long_seg}.gba");
    for bad in [
        "",
        "   ",
        "/Assets/gba/game.gba",
        "\\Assets\\gba\\game.gba",
        "../outside.gba",
        "Assets/../outside.gba",
        "Assets/.git/config",
        "Assets//gba/game.gba",
        "Assets/gba/bad<name.gba",
        "Assets/gba/bad>name.gba",
        "Assets/gba/bad:name.gba",
        "Assets/gba/bad\"name.gba",
        "Assets/gba/bad|name.gba",
        "Assets/gba/bad?name.gba",
        "Assets/gba/bad*name.gba",
        "Assets/gba/trailingdot.",
        "Assets/gba /game.gba",
        long_path.as_str(),
    ] {
        assert!(
            validate_intent_dest_rel(bad).is_err(),
            "expected {bad:?} to be rejected"
        );
    }

    let ok_200 = format!("roms/gba/{}", "b".repeat(200));
    assert!(validate_intent_dest_rel(&ok_200).is_ok());
}

#[test]
fn default_dest_rel_for_target_maps_hardware_and_platform() {
    assert_eq!(
        default_dest_rel_for_target("analogue_pocket", Some("gba"), "/vault/gba/Boktai.gba"),
        "Assets/gba/common/Boktai.gba"
    );
    assert_eq!(
        default_dest_rel_for_target("analogue_pocket", None, "Game.gb"),
        "Assets/common/common/Game.gb"
    );
    assert_eq!(
        default_dest_rel_for_target("game_bub", Some("snes"), "C:\\roms\\Chrono.sfc"),
        "roms/snes/Chrono.sfc"
    );
    assert_eq!(
        default_dest_rel_for_target("dspico", Some("nds"), "Mario Kart DS.nds"),
        "roms/nds/Mario Kart DS.nds"
    );
    assert_eq!(
        default_dest_rel_for_target("dspico", Some("common"), "Homebrew.nds"),
        "roms/nds/Homebrew.nds"
    );
    assert_eq!(
        default_dest_rel_for_target("dspico", None, "Homebrew.nds"),
        "roms/nds/Homebrew.nds"
    );
    assert_eq!(
        default_dest_rel_for_target("dspico", Some("gba"), "Metroid.gba"),
        "roms/gba/Metroid.gba"
    );
}

#[test]
fn sha256_file_if_exists_hashes_regular_files_and_handles_missing_or_dirs() {
    let stage = ApprovedTempRoot::new_in_system_temp("offline-intent-sha").unwrap();
    let dir_path = stage.resolve_rel(Path::new("subdir")).unwrap();
    fs::create_dir_all(&dir_path).unwrap();

    let file_path = dir_path.join("rom.gba");
    let payload = b"Analogue Pocket ROM payload";
    fs::write(&file_path, payload).unwrap();

    let (exists, len, sha) = sha256_file_if_exists(&file_path);
    assert!(exists);
    assert_eq!(len, payload.len() as u64);
    assert_eq!(
        sha.as_deref(),
        Some(format!("{:x}", Sha256::digest(payload)).as_str())
    );

    assert_eq!(sha256_file_if_exists(&dir_path), (false, 0, None));
    assert_eq!(
        sha256_file_if_exists(&dir_path.join("missing.gba")),
        (false, 0, None)
    );
}

#[test]
fn reconcile_offline_intents_classifies_all_verdicts_sums_bytes_and_is_deterministic() {
    let mut obs_card = BTreeMap::new();
    let mut obs_host = BTreeMap::new();

    // Host files
    obs_host.insert(
        "/vault/new.gba".to_string(),
        ObservedHostFile {
            path: "/vault/new.gba".into(),
            exists: true,
            bytes: 1024,
            sha256: Some("h_new".into()),
        },
    );
    obs_host.insert(
        "/vault/same.gba".to_string(),
        ObservedHostFile {
            path: "/vault/same.gba".into(),
            exists: true,
            bytes: 512,
            sha256: Some("h_same".into()),
        },
    );
    obs_host.insert(
        "/vault/host_drift.gba".to_string(),
        ObservedHostFile {
            path: "/vault/host_drift.gba".into(),
            exists: true,
            bytes: 2048,
            sha256: Some("h_changed".into()),
        },
    );
    obs_host.insert(
        "/vault/card_drift.gba".to_string(),
        ObservedHostFile {
            path: "/vault/card_drift.gba".into(),
            exists: true,
            bytes: 4096,
            sha256: Some("h_card_drift".into()),
        },
    );
    obs_host.insert(
        "/vault/unexpected.gba".to_string(),
        ObservedHostFile {
            path: "/vault/unexpected.gba".into(),
            exists: true,
            bytes: 768,
            sha256: Some("h_unexpected".into()),
        },
    );
    obs_host.insert(
        "/vault/save_ready.sav".to_string(),
        ObservedHostFile {
            path: "/vault/save_ready.sav".into(),
            exists: true,
            bytes: 32_768,
            sha256: Some("s_ready".into()),
        },
    );
    obs_host.insert(
        "/vault/save_conflict.sav".to_string(),
        ObservedHostFile {
            path: "/vault/save_conflict.sav".into(),
            exists: true,
            bytes: 32_768,
            sha256: Some("s_host_new".into()),
        },
    );

    // Card files
    obs_card.insert(
        "Assets/gba/common/same.gba".to_string(),
        ObservedCardFile {
            rel_path: "Assets/gba/common/same.gba".into(),
            exists: true,
            bytes: 512,
            sha256: Some("h_same".into()),
        },
    );
    obs_card.insert(
        "Assets/gba/common/card_drift.gba".to_string(),
        ObservedCardFile {
            rel_path: "Assets/gba/common/card_drift.gba".into(),
            exists: true,
            bytes: 4096,
            sha256: Some("c_modified".into()),
        },
    );
    obs_card.insert(
        "Assets/gba/common/unexpected.gba".to_string(),
        ObservedCardFile {
            rel_path: "Assets/gba/common/unexpected.gba".into(),
            exists: true,
            bytes: 768,
            sha256: Some("c_unexpected".into()),
        },
    );
    obs_card.insert(
        "Assets/gba/common/rm_ready.gba".to_string(),
        ObservedCardFile {
            rel_path: "Assets/gba/common/rm_ready.gba".into(),
            exists: true,
            bytes: 999,
            sha256: Some("c_rm".into()),
        },
    );
    obs_card.insert(
        "Saves/gba/common/save_ready.sav".to_string(),
        ObservedCardFile {
            rel_path: "Saves/gba/common/save_ready.sav".into(),
            exists: true,
            bytes: 32_768,
            sha256: Some("c_save_old".into()),
        },
    );
    obs_card.insert(
        "Saves/gba/common/save_conflict.sav".to_string(),
        ObservedCardFile {
            rel_path: "Saves/gba/common/save_conflict.sav".into(),
            exists: true,
            bytes: 32_768,
            sha256: Some("c_save_modified".into()),
        },
    );

    let mut dismissed = intent(
        "ignored-dismissed",
        IntentOpKind::CopyToCard,
        "Assets/gba/common/new.gba",
        Some("/vault/new.gba"),
        Some("h_new"),
        None,
    );
    dismissed.status = IntentStatus::Dismissed;

    let mut other_card = intent(
        "ignored-other-card",
        IntentOpKind::CopyToCard,
        "Assets/gba/common/new.gba",
        Some("/vault/new.gba"),
        Some("h_new"),
        None,
    );
    other_card.card_key = "/Volumes/OTHER".into();

    let intents = vec![
        // 1. Copy Ready
        intent(
            "copy-ready",
            IntentOpKind::CopyToCard,
            "Assets/gba/common/new.gba",
            Some("/vault/new.gba"),
            Some("h_new"),
            None,
        ),
        // 2. Remove Ready
        intent(
            "rm-ready",
            IntentOpKind::RemoveFromCard,
            "Assets/gba/common/rm_ready.gba",
            None,
            None,
            Some("c_rm"),
        ),
        // 3. SyncSave Ready (card matches expected_card_sha256)
        intent(
            "save-ready",
            IntentOpKind::SyncSave,
            "Saves/gba/common/save_ready.sav",
            Some("/vault/save_ready.sav"),
            Some("s_ready"),
            Some("c_save_old"),
        ),
        // 4. Copy AlreadySatisfied
        intent(
            "copy-satisfied",
            IntentOpKind::CopyToCard,
            "Assets/gba/common/same.gba",
            Some("/vault/same.gba"),
            Some("h_same"),
            None,
        ),
        // 5. Remove AlreadySatisfied (already absent)
        intent(
            "rm-satisfied",
            IntentOpKind::RemoveFromCard,
            "Assets/gba/common/already_gone.gba",
            None,
            None,
            Some("c_gone"),
        ),
        // 6. Host-side DriftConflict
        intent(
            "host-drift",
            IntentOpKind::CopyToCard,
            "Assets/gba/common/host_drift.gba",
            Some("/vault/host_drift.gba"),
            Some("h_original"),
            None,
        ),
        // 7. Card-side DriftConflict (expected_card_sha256 mismatch)
        intent(
            "card-drift",
            IntentOpKind::CopyToCard,
            "Assets/gba/common/card_drift.gba",
            Some("/vault/card_drift.gba"),
            Some("h_card_drift"),
            Some("c_expected"),
        ),
        // 8. Card-side DriftConflict (unexpected file at dest)
        intent(
            "unexpected-dest",
            IntentOpKind::CopyToCard,
            "Assets/gba/common/unexpected.gba",
            Some("/vault/unexpected.gba"),
            Some("h_unexpected"),
            None,
        ),
        // 9. SyncSave card-side DriftConflict
        intent(
            "save-conflict",
            IntentOpKind::SyncSave,
            "Saves/gba/common/save_conflict.sav",
            Some("/vault/save_conflict.sav"),
            Some("s_host_new"),
            Some("c_save_base"),
        ),
        // 10. BlockedMissingSource
        intent(
            "missing-src",
            IntentOpKind::CopyToCard,
            "Assets/gba/common/missing.gba",
            Some("/vault/missing.gba"),
            Some("h_missing"),
            None,
        ),
        dismissed,
        other_card,
    ];

    let plan1 = reconcile_offline_intents(
        "/Volumes/POCKET",
        "POCKET",
        "analogue_pocket",
        &intents,
        &obs_card,
        &obs_host,
    );
    let plan2 = reconcile_offline_intents(
        "/Volumes/POCKET",
        "POCKET",
        "analogue_pocket",
        &intents,
        &obs_card,
        &obs_host,
    );

    assert_eq!(plan1, plan2);
    assert_eq!(plan1.plan_id, plan2.plan_id);
    assert_eq!(plan1.items.len(), 10);
    assert_eq!(plan1.ready_count, 3);
    assert_eq!(plan1.satisfied_count, 2);
    assert_eq!(plan1.conflict_count, 4);
    assert_eq!(plan1.blocked_count, 1);
    // bytes_to_write sums only positive Ready writes: copy-ready (1024) + save-ready (32768)
    assert_eq!(plan1.bytes_to_write, 1024 + 32_768);
    assert_eq!(plan1.warnings.len(), 2);
    assert!(plan1.warnings[0].contains("4 queued item(s) detected card or host drift"));
    assert!(plan1.warnings[1].contains("1 queued item(s) reference missing host source files"));

    let by_id = |id: &str| plan1.items.iter().find(|it| it.intent.id == id).expect(id);
    assert_eq!(by_id("copy-ready").verdict, ReconcileVerdict::Ready);
    assert_eq!(by_id("rm-ready").verdict, ReconcileVerdict::Ready);
    assert_eq!(by_id("rm-ready").bytes_delta, -999);
    assert_eq!(by_id("save-ready").verdict, ReconcileVerdict::Ready);
    assert_eq!(
        by_id("copy-satisfied").verdict,
        ReconcileVerdict::AlreadySatisfied
    );
    assert_eq!(
        by_id("rm-satisfied").verdict,
        ReconcileVerdict::AlreadySatisfied
    );
    assert_eq!(by_id("host-drift").verdict, ReconcileVerdict::DriftConflict);
    assert_eq!(by_id("card-drift").verdict, ReconcileVerdict::DriftConflict);
    assert_eq!(
        by_id("unexpected-dest").verdict,
        ReconcileVerdict::DriftConflict
    );
    assert_eq!(
        by_id("save-conflict").verdict,
        ReconcileVerdict::DriftConflict
    );
    assert_eq!(
        by_id("missing-src").verdict,
        ReconcileVerdict::BlockedMissingSource
    );
}

#[test]
fn reconcile_patch_and_copy_to_card_verdicts() {
    let mut obs_host = BTreeMap::new();
    obs_host.insert(
        "/vault/snes/CT.sfc".into(),
        ObservedHostFile {
            path: "/vault/snes/CT.sfc".into(),
            exists: true,
            bytes: 4_194_304,
            sha256: Some("base_sha".into()),
        },
    );
    obs_host.insert(
        "/patches/ct_msu1.bps".into(),
        ObservedHostFile {
            path: "/patches/ct_msu1.bps".into(),
            exists: true,
            bytes: 4096,
            sha256: Some("patch_sha".into()),
        },
    );
    obs_host.insert(
        "/patches/ct_changed.ips".into(),
        ObservedHostFile {
            path: "/patches/ct_changed.ips".into(),
            exists: true,
            bytes: 512,
            sha256: Some("patch_sha_v2".into()),
        },
    );

    let mut obs_card = BTreeMap::new();
    obs_card.insert(
        "Assets/snes/common/Chrono Trigger [MSU1].sfc".into(),
        ObservedCardFile {
            rel_path: "Assets/snes/common/Chrono Trigger [MSU1].sfc".into(),
            exists: true,
            bytes: 4_200_000,
            sha256: Some("out_sha".into()),
        },
    );

    let mk_patch_intent =
        |id: &str, dest: &str, base_path: &str, patch_path: &str, exp_patch_sha: &str| {
            let mut rec = intent(
                id,
                IntentOpKind::PatchAndCopyToCard,
                dest,
                Some(base_path),
                Some("base_sha"),
                None,
            );
            rec.patch_spec = Some(SyncPatchSpec {
                steps: vec![SyncPatchStep {
                    patch_path: patch_path.into(),
                    patch_name: patch_path.rsplit('/').next().unwrap().into(),
                    patch_sha256: Some(exp_patch_sha.into()),
                    header_mode: HeaderMode::Auto,
                }],
                expected_output_crc32: Some("deadbeef".into()),
                expected_output_sha256: Some("out_sha".into()),
                expected_output_bytes: Some(4_200_000),
                mod_label: Some("MSU-1".into()),
                version: Some("v1.0".into()),
                recipe_id: None,
            });
            rec
        };

    let intents = vec![
        mk_patch_intent(
            "patch-ready",
            "Assets/snes/common/Chrono Trigger (Patched).sfc",
            "/vault/snes/CT.sfc",
            "/patches/ct_msu1.bps",
            "patch_sha",
        ),
        mk_patch_intent(
            "patch-satisfied",
            "Assets/snes/common/Chrono Trigger [MSU1].sfc",
            "/vault/snes/CT.sfc",
            "/patches/ct_msu1.bps",
            "patch_sha",
        ),
        mk_patch_intent(
            "patch-missing-base",
            "Assets/snes/common/Missing.sfc",
            "/vault/snes/Gone.sfc",
            "/patches/ct_msu1.bps",
            "patch_sha",
        ),
        mk_patch_intent(
            "patch-missing-file",
            "Assets/snes/common/MissingPatch.sfc",
            "/vault/snes/CT.sfc",
            "/patches/gone.bps",
            "patch_sha",
        ),
        mk_patch_intent(
            "patch-drift",
            "Assets/snes/common/Drifted.sfc",
            "/vault/snes/CT.sfc",
            "/patches/ct_changed.ips",
            "patch_sha_v1",
        ),
    ];

    let plan = reconcile_offline_intents(
        "/Volumes/POCKET",
        "POCKET",
        "analogue_pocket",
        &intents,
        &obs_card,
        &obs_host,
    );
    assert_eq!(plan.ready_count, 1);
    assert_eq!(plan.satisfied_count, 1);
    assert_eq!(plan.conflict_count, 1);
    assert_eq!(plan.blocked_count, 2);
    assert_eq!(plan.bytes_to_write, 4_200_000);
    let by_id = |id: &str| plan.items.iter().find(|it| it.intent.id == id).expect(id);
    assert_eq!(by_id("patch-ready").verdict, ReconcileVerdict::Ready);
    assert_eq!(
        by_id("patch-satisfied").verdict,
        ReconcileVerdict::AlreadySatisfied
    );
    assert_eq!(
        by_id("patch-missing-base").verdict,
        ReconcileVerdict::BlockedMissingSource
    );
    assert!(by_id("patch-missing-base").reason.contains("Base ROM"));
    assert_eq!(
        by_id("patch-missing-file").verdict,
        ReconcileVerdict::BlockedMissingSource
    );
    assert!(by_id("patch-missing-file").reason.contains("Patch file"));
    assert_eq!(
        by_id("patch-drift").verdict,
        ReconcileVerdict::DriftConflict
    );
    assert!(by_id("patch-drift").reason.contains("Patch file changed"));
}

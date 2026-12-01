//! Integration tests for safe core save, save-state, and screenshot management
//! (`tau_core::core_media_ops`).

use sha2::{Digest, Sha256};
use std::{fs, path::Path};
use tau_core::{
    ErrorCode,
    core_media_ops::{
        MediaScope, execute_delete_core_media, execute_rename_core_media, export_core_media,
        plan_delete_core_media, plan_rename_core_media,
    },
    staging::ApprovedTempRoot,
};

fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, bytes).expect("write test file");
}

fn core_json(author: &str, shortname: &str, platform: &str) -> Vec<u8> {
    format!(
        r#"{{
  "core": {{
    "magic": "APF_VER_1",
    "metadata": {{
      "platform_ids": ["{platform}"],
      "shortname": "{shortname}",
      "author": "{author}",
      "version": "1.0.0",
      "date_release": "2026-12-01",
      "description": "Test core"
    }},
    "framework": {{
      "target_product": "Analogue Pocket",
      "version_required": "1.1"
    }},
    "cores": [{{ "name": "default", "id": 0, "filename": "bitstream.rbf_r" }}]
  }}
}}"#
    )
    .into_bytes()
}

fn data_json() -> Vec<u8> {
    br#"{
  "data": {
    "magic": "APF_VER_1",
    "data_slots": [
      { "name": "Cartridge", "id": 0, "extensions": ["gba"], "parameters": 1 },
      { "name": "Save RAM", "id": 1, "extensions": ["sav"], "parameters": 257 }
    ]
  }
}"#
    .to_vec()
}

fn make_card(root: &Path) -> std::path::PathBuf {
    let card = root.join("card");
    write_file(
        &card.join("Cores/Spiritualized.GBA/core.json"),
        &core_json("Spiritualized", "GBA", "gba"),
    );
    write_file(
        &card.join("Cores/Spiritualized.GBA/data.json"),
        &data_json(),
    );
    write_file(
        &card.join("Cores/other.GBAlt/core.json"),
        &core_json("other", "GBAlt", "gba"),
    );
    write_file(&card.join("Cores/other.GBAlt/data.json"), &data_json());
    write_file(
        &card.join("Platforms/gba.json"),
        br#"{"platform":{"category":"Handheld","name":"Game Boy Advance","manufacturer":"Nintendo","year":2001}}"#,
    );

    write_file(
        &card.join("Saves/gba/common/Boktai 2 (USA).sav"),
        b"BOKTAI-SAVE-DATA-V1",
    );
    write_file(
        &card.join("Saves/gba/common/Mother 3.sav"),
        b"MOTHER3-SAVE-DATA",
    );
    write_file(
        &card.join("Saves/gba/Spiritualized.GBA/CoreOnly.sav"),
        b"CORE-ONLY-SAVE",
    );
    write_file(
        &card.join("Memories/Save States/Spiritualized.GBA/20260101_120000_USR_00000000_Boktai 2 (USA).sta"),
        b"SAVE-STATE-BYTES",
    );
    write_file(
        &card.join("Memories/Screenshots/20260101_120300.png"),
        b"\x89PNG\r\n\x1a\nFAKE-PNG-SHOT-1",
    );
    write_file(
        &card.join("Memories/Screenshots/20260102_140000.png"),
        b"\x89PNG\r\n\x1a\nFAKE-PNG-SHOT-2",
    );

    // Out-of-scope / protected card files
    write_file(
        &card.join("Assets/gba/common/Boktai 2 (USA).gba"),
        b"ROM-BYTES",
    );
    write_file(&card.join("System/corelist_cache.bin"), b"CACHE-BYTES");
    write_file(
        &card.join("Saves/pocket-sync-save-backup__1.zip"),
        b"PK-BACKUP-ZIP",
    );
    write_file(
        &card.join("Memories/Screenshots/not-a-shot.txt"),
        b"plain text",
    );

    card
}

#[test]
fn export_core_media_copies_byte_exact_deduplicates_and_refuses_in_card_dest() {
    let stage = ApprovedTempRoot::new_in_system_temp("core-media-export").unwrap();
    let card = make_card(stage.path());
    let export_dir = stage.path().join("exports");

    let save_rel = "Saves/gba/common/Boktai 2 (USA).sav".to_string();
    let state_rel =
        "Memories/Save States/Spiritualized.GBA/20260101_120000_USR_00000000_Boktai 2 (USA).sta"
            .to_string();
    let shot_rel = "Memories/Screenshots/20260101_120300.png".to_string();

    // Export saves & save states
    let rep1 = export_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[save_rel.clone(), state_rel.clone()],
        &export_dir,
    )
    .expect("export saves and states");
    assert_eq!(rep1.exported, 2);
    assert_eq!(rep1.dest_paths.len(), 2);
    assert_eq!(
        fs::read(&rep1.dest_paths[0]).unwrap(),
        b"BOKTAI-SAVE-DATA-V1"
    );
    assert_eq!(fs::read(&rep1.dest_paths[1]).unwrap(), b"SAVE-STATE-BYTES");

    // Re-exporting creates " (2)" duplicate suffix without overwriting existing export
    let rep2 = export_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        std::slice::from_ref(&save_rel),
        &export_dir,
    )
    .expect("re-export duplicate");
    assert_eq!(rep2.exported, 1);
    assert_eq!(
        rep2.dest_paths[0].file_name().unwrap().to_string_lossy(),
        "Boktai 2 (USA) (2).sav"
    );
    assert_eq!(
        fs::read(&rep2.dest_paths[0]).unwrap(),
        b"BOKTAI-SAVE-DATA-V1"
    );

    // Export screenshot + duplicate
    let srep1 = export_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        std::slice::from_ref(&shot_rel),
        &export_dir,
    )
    .expect("export screenshot");
    assert_eq!(
        fs::read(&srep1.dest_paths[0]).unwrap(),
        b"\x89PNG\r\n\x1a\nFAKE-PNG-SHOT-1"
    );
    let srep2 = export_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        std::slice::from_ref(&shot_rel),
        &export_dir,
    )
    .expect("re-export duplicate screenshot");
    assert_eq!(
        srep2.dest_paths[0].file_name().unwrap().to_string_lossy(),
        "20260101_120300 (2).png"
    );

    // Destination inside the card must be refused
    let err = export_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[save_rel],
        &card.join("Exports"),
    )
    .expect_err("export inside card must be refused");
    assert_eq!(err.code(), ErrorCode::InstallRefused);

    // Empty selection must fail
    let empty_err = export_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[],
        &export_dir,
    )
    .expect_err("empty selection fails");
    assert_eq!(empty_err.code(), ErrorCode::InvalidPathReference);
}

#[test]
fn delete_core_media_enforces_scope_confirmation_and_verified_backup() {
    let stage = ApprovedTempRoot::new_in_system_temp("core-media-delete").unwrap();
    let card = make_card(stage.path());
    let backup_root = stage.path().join("backups");

    let shared_save = "Saves/gba/common/Mother 3.sav".to_string();
    let core_save = "Saves/gba/Spiritualized.GBA/CoreOnly.sav".to_string();
    let shot_rel = "Memories/Screenshots/20260102_140000.png".to_string();

    // Place a macOS ._ companion beside Mother 3.sav to verify cleanup on delete
    write_file(
        &card.join("Saves/gba/common/._Mother 3.sav"),
        b"APPLE-DOUBLE",
    );

    // Deterministic confirmation + shared_with warning
    let plan1 = plan_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[shared_save.clone(), core_save.clone()],
    )
    .expect("plan delete saves");
    let plan2 = plan_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[shared_save.clone(), core_save.clone()],
    )
    .expect("plan delete saves again");
    assert_eq!(plan1.id, plan2.id);
    assert!(plan1.blocked.is_none());
    assert_eq!(plan1.items.len(), 2);
    assert_eq!(plan1.items[0].shared_with, vec!["other.GBAlt".to_string()]);
    assert!(plan1.items[1].shared_with.is_empty());
    assert!(
        plan1.warnings.iter().any(|w| w.contains("shared folder")),
        "expected shared folder warning, got {:?}",
        plan1.warnings
    );

    // Stale/mismatched confirmation is rejected without touching the card
    let mismatch = execute_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[shared_save.clone(), core_save.clone()],
        "stale-token",
        &backup_root,
    )
    .expect_err("confirmation mismatch");
    assert_eq!(mismatch.code(), ErrorCode::ConfirmationMismatch);
    assert!(card.join(&shared_save).is_file());

    // Backup root inside card is refused without touching the card
    let inside_err = execute_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[shared_save.clone(), core_save.clone()],
        &plan1.id,
        &card.join("Backups"),
    )
    .expect_err("backup inside card must fail");
    assert_eq!(inside_err.code(), ErrorCode::InstallRefused);
    assert!(card.join(&shared_save).is_file());

    // Valid execution backs up with SHA-256 verification and removes from card
    let report = execute_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        &[shared_save.clone(), core_save.clone()],
        &plan1.id,
        &backup_root,
    )
    .expect("execute delete saves");
    assert_eq!(report.removed, 2);
    assert!(!card.join(&shared_save).exists());
    assert!(!card.join(&core_save).exists());
    assert!(!card.join("Saves/gba/common/._Mother 3.sav").exists());
    assert_eq!(
        sha256_bytes(&fs::read(report.backup_dir.join(&shared_save)).unwrap()),
        sha256_bytes(b"MOTHER3-SAVE-DATA")
    );
    assert_eq!(
        sha256_bytes(&fs::read(report.backup_dir.join(&core_save)).unwrap()),
        sha256_bytes(b"CORE-ONLY-SAVE")
    );

    // Screenshot delete
    let splan = plan_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        std::slice::from_ref(&shot_rel),
    )
    .expect("plan delete screenshot");
    let srep = execute_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        std::slice::from_ref(&shot_rel),
        &splan.id,
        &backup_root,
    )
    .expect("execute delete screenshot");
    assert_eq!(srep.removed, 1);
    assert!(!card.join(&shot_rel).exists());
    assert_eq!(
        fs::read(srep.backup_dir.join(&shot_rel)).unwrap(),
        b"\x89PNG\r\n\x1a\nFAKE-PNG-SHOT-2"
    );

    // Scope boundary refusals for MediaScope::Save
    for forbidden in [
        "Assets/gba/common/Boktai 2 (USA).gba",
        "Cores/Spiritualized.GBA/core.json",
        "System/corelist_cache.bin",
        "Saves/pocket-sync-save-backup__1.zip",
        "Memories/Screenshots/20260101_120300.png",
        "../outside.sav",
        "Saves/gba/common/.hidden.sav",
    ] {
        let err = plan_delete_core_media(
            &card,
            "Spiritualized.GBA",
            MediaScope::Save,
            &[forbidden.to_string()],
        )
        .expect_err(&format!("Save scope must refuse {forbidden}"));
        assert_eq!(
            err.code(),
            ErrorCode::InstallRefused,
            "unexpected code for {forbidden}: {err}"
        );
    }

    // Scope boundary refusals for MediaScope::Screenshot
    let txt_err = plan_delete_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        &["Memories/Screenshots/not-a-shot.txt".to_string()],
    )
    .expect_err("Screenshot scope must refuse non-.png");
    assert_eq!(txt_err.code(), ErrorCode::InvalidPathReference);

    for forbidden in [
        "Saves/gba/common/Boktai 2 (USA).sav",
        "Assets/gba/common/Boktai 2 (USA).gba",
        "../20260101_120300.png",
    ] {
        let err = plan_delete_core_media(
            &card,
            "Spiritualized.GBA",
            MediaScope::Screenshot,
            &[forbidden.to_string()],
        )
        .expect_err(&format!("Screenshot scope must refuse {forbidden}"));
        assert_eq!(
            err.code(),
            ErrorCode::InstallRefused,
            "unexpected code for {forbidden}: {err}"
        );
    }
}

#[test]
fn rename_core_media_validates_names_warns_and_backs_up_before_renaming() {
    let stage = ApprovedTempRoot::new_in_system_temp("core-media-rename").unwrap();
    let card = make_card(stage.path());
    let backup_root = stage.path().join("backups");

    // 1. Rename .sav in shared folder (includes filename-matching & shared warnings)
    let old_sav = "Saves/gba/common/Boktai 2 (USA).sav";
    let sav_plan = plan_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        old_sav,
        "Boktai 2 (EU).sav",
    )
    .expect("plan rename save");
    assert_eq!(sav_plan.new_rel_path, "Saves/gba/common/Boktai 2 (EU).sav");
    assert!(
        sav_plan
            .warnings
            .iter()
            .any(|w| w.contains("matches saves to games by filename")),
        "expected save-matching warning: {:?}",
        sav_plan.warnings
    );
    assert!(
        sav_plan
            .warnings
            .iter()
            .any(|w| w.contains("shared platform folder")),
        "expected shared folder warning: {:?}",
        sav_plan.warnings
    );

    let mismatch = execute_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        old_sav,
        "Boktai 2 (EU).sav",
        "wrong-token",
        &backup_root,
    )
    .expect_err("confirmation mismatch");
    assert_eq!(mismatch.code(), ErrorCode::ConfirmationMismatch);

    let sav_rep = execute_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        old_sav,
        "Boktai 2 (EU).sav",
        &sav_plan.id,
        &backup_root,
    )
    .expect("execute rename save");
    assert!(!card.join(old_sav).exists());
    assert_eq!(
        fs::read(card.join(&sav_rep.new_rel_path)).unwrap(),
        b"BOKTAI-SAVE-DATA-V1"
    );
    assert_eq!(
        fs::read(sav_rep.backup_dir.join(old_sav)).unwrap(),
        b"BOKTAI-SAVE-DATA-V1"
    );

    // 2. Rename .sta save state
    let old_sta =
        "Memories/Save States/Spiritualized.GBA/20260101_120000_USR_00000000_Boktai 2 (USA).sta";
    let sta_plan = plan_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        old_sta,
        "20260101_120000_USR_00000000_Boktai 2 (EU).sta",
    )
    .expect("plan rename state");
    let sta_rep = execute_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        old_sta,
        "20260101_120000_USR_00000000_Boktai 2 (EU).sta",
        &sta_plan.id,
        &backup_root,
    )
    .expect("execute rename state");
    assert!(!card.join(old_sta).exists());
    assert_eq!(
        fs::read(card.join(&sta_rep.new_rel_path)).unwrap(),
        b"SAVE-STATE-BYTES"
    );

    // 3. Rename .png screenshot (includes YYYYMMDD_HHMMSS.png sorting warning)
    let old_shot = "Memories/Screenshots/20260101_120300.png";
    let shot_plan = plan_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        old_shot,
        "20260101_120300_boss.png",
    )
    .expect("plan rename screenshot");
    assert!(
        shot_plan
            .warnings
            .iter()
            .any(|w| w.contains("YYYYMMDD_HHMMSS.png")),
        "expected screenshot timestamp sorting warning: {:?}",
        shot_plan.warnings
    );
    let shot_rep = execute_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        old_shot,
        "20260101_120300_boss.png",
        &shot_plan.id,
        &backup_root,
    )
    .expect("execute rename screenshot");
    assert!(!card.join(old_shot).exists());
    assert_eq!(
        fs::read(card.join(&shot_rep.new_rel_path)).unwrap(),
        b"\x89PNG\r\n\x1a\nFAKE-PNG-SHOT-1"
    );
    assert_eq!(
        fs::read(shot_rep.backup_dir.join(old_shot)).unwrap(),
        b"\x89PNG\r\n\x1a\nFAKE-PNG-SHOT-1"
    );

    // 4. Validation rejections on new filename
    let target_sav = "Saves/gba/common/Mother 3.sav";
    for bad_name in [
        "",
        "   ",
        "bad<name.sav",
        "bad>name.sav",
        "bad:name.sav",
        "bad\"name.sav",
        "bad|name.sav",
        "bad?name.sav",
        "bad*name.sav",
        "sub/name.sav",
        "sub\\name.sav",
        ".leadingdot.sav",
        ".",
        "..",
        "trailingdot.sav.",
        "mother 3.sav", // same-name case-insensitive
    ] {
        let err = plan_rename_core_media(
            &card,
            "Spiritualized.GBA",
            MediaScope::Save,
            target_sav,
            bad_name,
        )
        .expect_err(&format!("expected {bad_name:?} to be rejected"));
        assert_eq!(
            err.code(),
            ErrorCode::InvalidPathReference,
            "unexpected code for {bad_name:?}: {err}"
        );
    }

    // Non-.png screenshot rename rejected
    let non_png_err = plan_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Screenshot,
        &shot_rep.new_rel_path,
        "renamed.jpg",
    )
    .expect_err("non-.png screenshot rejected");
    assert_eq!(non_png_err.code(), ErrorCode::InvalidPathReference);

    // Case-insensitive collision in the same folder
    let collision_err = plan_rename_core_media(
        &card,
        "Spiritualized.GBA",
        MediaScope::Save,
        target_sav,
        "boktai 2 (eu).sav",
    )
    .expect_err("case-insensitive collision rejected");
    assert_eq!(collision_err.code(), ErrorCode::InstallRefused);
}

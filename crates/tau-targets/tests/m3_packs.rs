use std::fs;
use tau_core::ErrorCode;
use tau_engine::{
    staging::ApprovedTempRoot,
    target_pack::{
        ProvisionOp, SaveAdapterSpec, SaveLocationMode, SavePaddingMode, StackPackManifest,
        TargetTopology, TargetTransport,
    },
};
use tau_targets::{
    descriptor_driver::{
        execute_prepare_blank_card, inspect_descriptor_card, plan_prepare_blank_card,
    },
    packs::{
        builtin_hardware_packs, builtin_stack_packs, catalog_entries_with_enabled,
        find_hardware_pack, find_stack_pack,
    },
};

#[test]
fn builtin_packs_and_default_catalog_match_d029_contract() {
    let hw_packs = builtin_hardware_packs();
    let stack_packs = builtin_stack_packs();
    assert!(hw_packs.len() >= 3);
    assert!(stack_packs.iter().any(|s| s.id == "pico_loader"));

    let pocket = find_hardware_pack("analogue_pocket").expect("analogue_pocket pack");
    assert!(pocket.default_enabled);
    assert_eq!(pocket.topology, TargetTopology::MultiCoreHost);

    let gamebub = find_hardware_pack("game_bub").expect("game_bub pack");
    assert!(!gamebub.default_enabled);

    let dspico = find_hardware_pack("dspico").expect("dspico pack");
    assert!(!dspico.default_enabled);
    assert_eq!(dspico.topology, TargetTopology::SystemOrCart);
    assert!(dspico.transports.contains(&TargetTransport::SdLibrary));
    assert!(dspico.transports.contains(&TargetTransport::Uf2Bootloader));
    assert_eq!(dspico.firmware.volume_markers, vec!["RPI-RP2".to_string()]);
    assert_eq!(dspico.firmware.filename.as_deref(), Some("DSpico.uf2"));
    assert!(
        dspico
            .boot_shims
            .iter()
            .any(|s| s.dest_rel == "_picoboot.nds")
    );
    assert!(
        dspico
            .boot_shims
            .iter()
            .any(|s| s.dest_rel == "_pico/picoLoader9.bin")
    );
    assert!(
        dspico
            .compatible_stacks
            .contains(&"pico_loader".to_string())
    );

    assert!(find_stack_pack("pico_loader").is_some());
    assert!(find_hardware_pack("nonexistent_hw").is_none());
    assert!(find_stack_pack("nonexistent_stack").is_none());

    let catalog = catalog_entries_with_enabled(|_id, def| def);
    let find_cat = |id: &str| catalog.iter().find(|c| c.id == id).unwrap();
    assert!(find_cat("analogue_pocket").enabled);
    assert!(!find_cat("game_bub").enabled);
    assert!(!find_cat("dspico").enabled);
    assert!(!find_cat("pico_loader").enabled);
}

#[test]
fn blank_card_prep_creates_canonical_dirs_without_clobbering_existing_files() {
    let stage = ApprovedTempRoot::new_in_system_temp("m3-packs-prep").unwrap();
    let card = stage.path().join("blank_dspico");
    fs::create_dir_all(&card).unwrap();
    fs::write(card.join("README.txt"), b"do not overwrite").unwrap();

    let dspico = find_hardware_pack("dspico").unwrap();
    let pico = find_stack_pack("pico_loader").unwrap();

    let plan = plan_prepare_blank_card(&card, &dspico, Some(&pico));
    assert_eq!(plan.hardware_id, "dspico");
    assert_eq!(plan.stack_id.as_deref(), Some("pico_loader"));
    assert!(plan.dirs_to_create.contains(&"_pico".to_string()));
    assert!(plan.dirs_to_create.contains(&"roms/nds".to_string()));
    // Planning is strictly read-only
    assert!(!card.join("_pico").exists());
    assert!(!card.join("roms/nds").exists());

    let created = execute_prepare_blank_card(&card, &dspico, Some(&pico), &stage).unwrap();
    assert!(created.contains(&"_pico".to_string()));
    assert!(created.contains(&"roms/nds".to_string()));
    assert!(card.join("_pico").is_dir());
    assert!(card.join("roms/nds").is_dir());
    assert_eq!(
        fs::read(card.join("README.txt")).unwrap(),
        b"do not overwrite"
    );

    // Re-running prep reports zero remaining directories to create
    let plan_after = plan_prepare_blank_card(&card, &dspico, Some(&pico));
    assert!(plan_after.dirs_to_create.is_empty());
}

#[test]
fn inspect_descriptor_card_counts_roms_saves_loaders_and_ignores_junk() {
    let stage = ApprovedTempRoot::new_in_system_temp("m3-packs-inspect").unwrap();
    let card = stage.path().join("dspico_card");
    fs::create_dir_all(card.join("_pico")).unwrap();
    fs::create_dir_all(card.join("roms/nds/RPG")).unwrap();

    // Present 3 of 5 required loader files, cheat DB, and no optional biosnds7.rom
    fs::write(card.join("_picoboot.nds"), b"boot").unwrap();
    fs::write(card.join("_pico/picoLoader7.bin"), b"arm7").unwrap();
    fs::write(card.join("_pico/picoLoader9.bin"), b"arm9").unwrap();
    fs::write(card.join("_pico/usrcheat.dat"), b"cheats").unwrap();

    // Valid ROMs and saves
    fs::write(card.join("roms/nds/Mario Kart DS.nds"), b"rom1").unwrap();
    fs::write(card.join("roms/nds/Mario Kart DS.sav"), b"sav1").unwrap();
    fs::write(card.join("roms/nds/RPG/Chrono Trigger.nds"), b"rom2").unwrap();

    // Junk files that must be ignored: hidden dot files, AppleDouble ._*, underscore-prefixed
    fs::write(card.join("roms/nds/.DS_Store"), b"junk").unwrap();
    fs::write(card.join("roms/nds/._Mario Kart DS.nds"), b"appledouble").unwrap();
    fs::write(card.join("roms/nds/._Mario Kart DS.sav"), b"appledouble").unwrap();
    fs::write(card.join("roms/nds/_hidden.nds"), b"ignored").unwrap();

    // Symlink that must be ignored
    #[cfg(unix)]
    {
        let external = stage.path().join("outside.nds");
        fs::write(&external, b"outside").unwrap();
        std::os::unix::fs::symlink(&external, card.join("roms/nds/symlinked.nds")).unwrap();
    }

    let dspico = find_hardware_pack("dspico").unwrap();
    let pico = find_stack_pack("pico_loader").unwrap();
    let inspect = inspect_descriptor_card(&card, &dspico, Some("rp2040_std"), Some(&pico));

    assert_eq!(inspect.hardware_id, "dspico");
    assert_eq!(inspect.stack_id.as_deref(), Some("pico_loader"));
    assert_eq!(inspect.rom_count, 2);
    assert_eq!(inspect.save_count, 1);
    assert!(inspect.cheat_db_present);

    let present_loaders: Vec<&str> = inspect
        .loader_files
        .iter()
        .filter(|l| l.present)
        .map(|l| l.rel_path.as_str())
        .collect();
    let missing_loaders: Vec<&str> = inspect
        .loader_files
        .iter()
        .filter(|l| !l.present)
        .map(|l| l.rel_path.as_str())
        .collect();
    assert_eq!(
        present_loaders,
        vec![
            "_picoboot.nds",
            "_pico/picoLoader7.bin",
            "_pico/picoLoader9.bin"
        ]
    );
    assert_eq!(
        missing_loaders,
        vec!["_pico/aplist.bin", "_pico/savelist.bin"]
    );

    assert_eq!(inspect.optional_blobs.len(), 1);
    assert_eq!(inspect.optional_blobs[0].rel_path, "_pico/biosnds7.rom");
    assert!(!inspect.optional_blobs[0].present);
    assert!(!inspect.optional_blobs[0].required);
}

#[test]
fn prepare_blank_card_refuses_nonexistent_card_and_path_traversal() {
    let stage = ApprovedTempRoot::new_in_system_temp("m3-packs-safety").unwrap();
    let dspico = find_hardware_pack("dspico").unwrap();
    let pico = find_stack_pack("pico_loader").unwrap();

    let missing_card = stage.path().join("does_not_exist");
    let err_missing = execute_prepare_blank_card(&missing_card, &dspico, Some(&pico), &stage)
        .expect_err("nonexistent card path must be rejected");
    assert_eq!(err_missing.code, ErrorCode::NotFound);

    let valid_card = stage.path().join("valid_card");
    fs::create_dir_all(&valid_card).unwrap();
    let evil_stack = StackPackManifest {
        schema_version: 1,
        id: "evil_stack".into(),
        name: "Evil Stack".into(),
        upstream_repo: "test/evil".into(),
        summary: String::new(),
        rom_dirs: Vec::new(),
        required_loader_files: Vec::new(),
        save_adapter: SaveAdapterSpec {
            extension: "sav".into(),
            padding: SavePaddingMode::Exact,
            location_mode: SaveLocationMode::Adjacent,
            subdir_or_path: None,
            ini_probe_path: None,
            ini_key: None,
        },
        boxart: None,
        cheat_db_path: None,
        required_blobs: Vec::new(),
        detect_markers: Vec::new(),
        provision_ops: vec![ProvisionOp::Mkdir {
            rel_path: "../escape".into(),
        }],
    };

    let err_traversal = execute_prepare_blank_card(&valid_card, &dspico, Some(&evil_stack), &stage)
        .expect_err("parent traversal path in stack descriptor must be rejected");
    assert_eq!(err_traversal.code, ErrorCode::InvalidPathReference);
    assert!(!stage.path().join("escape").exists());
}

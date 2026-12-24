use std::fs;
use tau_engine::{
    filter_1g1r::{OneG1RPolicy, filter_one_game_one_rom},
    library_source::VaultItemRecord,
    save_sync::{
        SaveFormat, SaveSyncDirection, SaveSyncState, normalize_save_bytes,
        plan_three_way_save_sync,
    },
    staging::ApprovedTempRoot,
    target_pack::{
        DetectionCandidate, DetectionConfidence, FirmwareMethodV2, FirmwareSpec,
        HardwarePackManifest, HardwareRevision, SaveAdapterSpec, SaveLocationMode, SavePaddingMode,
        StackPackManifest, TargetTopology, TargetTransport, auto_bind_candidate,
        rank_card_candidates,
    },
};

fn make_hw(
    id: &str,
    name: &str,
    topology: TargetTopology,
    compatible_stacks: &[&str],
    detect_markers: &[&str],
) -> HardwarePackManifest {
    HardwarePackManifest {
        schema_version: 1,
        id: id.into(),
        name: name.into(),
        short_name: name.into(),
        manufacturer: "Test".into(),
        summary: String::new(),
        topology,
        transports: vec![TargetTransport::SdLibrary],
        platforms: vec!["gb".into(), "gba".into(), "nds".into()],
        revisions: Vec::new(),
        firmware: FirmwareSpec {
            method: FirmwareMethodV2::None,
            volume_markers: Vec::new(),
            filename: None,
            notes: String::new(),
        },
        safety_notices: Vec::new(),
        compatible_stacks: compatible_stacks.iter().map(|s| (*s).to_string()).collect(),
        boot_shims: Vec::new(),
        detect_markers: detect_markers.iter().map(|s| (*s).to_string()).collect(),
        default_enabled: id == "analogue_pocket",
        native_driver: id != "dspico",
    }
}

fn make_pico_stack() -> StackPackManifest {
    StackPackManifest {
        schema_version: 1,
        id: "pico_loader".into(),
        name: "Pico Loader".into(),
        upstream_repo: "LNH-team/pico-loader".into(),
        summary: String::new(),
        rom_dirs: vec!["roms/nds".into()],
        required_loader_files: vec![
            "_picoboot.nds".into(),
            "_pico/picoLoader7.bin".into(),
            "_pico/picoLoader9.bin".into(),
        ],
        save_adapter: SaveAdapterSpec {
            extension: "sav".into(),
            padding: SavePaddingMode::Exact,
            location_mode: SaveLocationMode::Adjacent,
            subdir_or_path: None,
            ini_probe_path: None,
            ini_key: None,
        },
        boxart: None,
        cheat_db_path: Some("_pico/usrcheat.dat".into()),
        required_blobs: Vec::new(),
        detect_markers: vec![
            "_picoboot.nds".into(),
            "_pico/picoLoader7.bin".into(),
            "_pico/picoLoader9.bin".into(),
        ],
        provision_ops: Vec::new(),
    }
}

fn test_packs() -> (Vec<HardwarePackManifest>, Vec<StackPackManifest>) {
    let hw = vec![
        make_hw(
            "analogue_pocket",
            "Analogue Pocket",
            TargetTopology::MultiCoreHost,
            &[],
            &["Cores", "Assets", "Platforms", "System/Pocket"],
        ),
        make_hw(
            "game_bub",
            "Game Bub",
            TargetTopology::MultiCoreHost,
            &[],
            &[
                "cores",
                "system/gba.bios.bin",
                "system/gameboy.bios-dmg.bin",
            ],
        ),
        make_hw(
            "dspico",
            "DSpico",
            TargetTopology::SystemOrCart,
            &["pico_loader"],
            &[
                "_picoboot.nds",
                "_pico/picoLoader7.bin",
                "_pico/picoLoader9.bin",
                "_pico/aplist.bin",
            ],
        ),
    ];
    let stacks = vec![make_pico_stack()];
    (hw, stacks)
}

fn make_vault_item(
    platform_id: &str,
    title: &str,
    rel_path: &str,
    region: Option<&str>,
    dat_verified: bool,
) -> VaultItemRecord {
    VaultItemRecord {
        source_id: "local-test".into(),
        rel_path: rel_path.into(),
        platform_id: Some(platform_id.into()),
        title: title.into(),
        canonical_title: Some(title.into()),
        region: region.map(ToString::to_string),
        bytes: 1_048_576,
        hash_method: None,
        raw_crc32: None,
        raw_sha256: None,
        normalized_crc32: None,
        normalized_sha256: None,
        dat_verified,
        updated_at_unix: 1_700_000_000,
        internal_id: None,
        internal_title: None,
        parent_rel_path: None,
        mod_label: None,
        is_recognized: true,
        system_file: false,
    }
}

#[test]
fn rank_card_candidates_identifies_pocket_gamebub_dspico_and_blank() {
    let stage = ApprovedTempRoot::new_in_system_temp("m3-domain-detect").unwrap();
    let (hw, stacks) = test_packs();

    // 1. Analogue Pocket card: /Cores/<id>/core.json ({"core":{...}}) + /Assets/
    let pocket = stage.path().join("pocket");
    fs::create_dir_all(pocket.join("Cores/Spiritualized.GB")).unwrap();
    fs::create_dir_all(pocket.join("Assets")).unwrap();
    fs::write(
        pocket.join("Cores/Spiritualized.GB/core.json"),
        r#"{"core":{"magic":"APF_VER_1","metadata":{"platform_ids":["gb"]}}}"#,
    )
    .unwrap();
    let pocket_cands = rank_card_candidates(&pocket, &hw, &stacks);
    assert!(!pocket_cands.is_empty());
    assert_eq!(pocket_cands[0].hardware_id, "analogue_pocket");
    assert_eq!(pocket_cands[0].confidence, DetectionConfidence::High);

    // 2a. Game Bub card via /cores/<id>/core.json ({"bitstreams":[...]})
    let gb_cores = stage.path().join("gamebub-cores");
    fs::create_dir_all(gb_cores.join("cores/Retro-Bub.Lynx")).unwrap();
    fs::write(
        gb_cores.join("cores/Retro-Bub.Lynx/core.json"),
        r#"{"bitstreams":[{"target":"gamebub_rev4","filename":"lynx.bin"}]}"#,
    )
    .unwrap();
    let gb_cands = rank_card_candidates(&gb_cores, &hw, &stacks);
    assert!(!gb_cands.is_empty());
    assert_eq!(gb_cands[0].hardware_id, "game_bub");
    assert_eq!(gb_cands[0].confidence, DetectionConfidence::High);

    // 2b. Game Bub card via /system/gba.bios.bin alone
    let gb_bios = stage.path().join("gamebub-bios");
    fs::create_dir_all(gb_bios.join("system")).unwrap();
    fs::write(gb_bios.join("system/gba.bios.bin"), b"GBA_BIOS").unwrap();
    let gb_bios_cands = rank_card_candidates(&gb_bios, &hw, &stacks);
    assert!(!gb_bios_cands.is_empty());
    assert_eq!(gb_bios_cands[0].hardware_id, "game_bub");
    assert_eq!(gb_bios_cands[0].confidence, DetectionConfidence::High);

    // 3. DSpico card with /_picoboot.nds, /_pico/picoLoader9.bin, /_pico/aplist.bin
    let dspico = stage.path().join("dspico");
    fs::create_dir_all(dspico.join("_pico")).unwrap();
    fs::write(dspico.join("_picoboot.nds"), b"PICOBOOT").unwrap();
    fs::write(dspico.join("_pico/picoLoader9.bin"), b"ARM9").unwrap();
    fs::write(dspico.join("_pico/aplist.bin"), b"APLIST").unwrap();
    let ds_cands = rank_card_candidates(&dspico, &hw, &stacks);
    assert!(!ds_cands.is_empty());
    assert_eq!(ds_cands[0].hardware_id, "dspico");
    assert_eq!(ds_cands[0].stack_id.as_deref(), Some("pico_loader"));
    assert_eq!(ds_cands[0].confidence, DetectionConfidence::High);

    // 4. Blank / empty directory returns zero candidates
    let blank = stage.path().join("blank");
    fs::create_dir_all(&blank).unwrap();
    let blank_cands = rank_card_candidates(&blank, &hw, &stacks);
    assert!(blank_cands.is_empty());
}

#[test]
fn save_normalization_roundtrips_and_pads_safely() {
    let mut raw_32k = vec![0xAAu8; 32 * 1024];
    raw_32k[0] = 0x5A;
    raw_32k[12_345] = 0x42;
    raw_32k[32 * 1024 - 1] = 0x17;

    // RawSav <-> Srm preserves exact bytes
    let as_srm = normalize_save_bytes(&raw_32k, SaveFormat::RawSav, SaveFormat::Srm);
    assert_eq!(as_srm, raw_32k);
    let back_from_srm = normalize_save_bytes(&as_srm, SaveFormat::Srm, SaveFormat::RawSav);
    assert_eq!(back_from_srm, raw_32k);

    // RawSav -> M3Fixed512K pads to 524,288 bytes with 0xFF
    let padded_m3 = normalize_save_bytes(&raw_32k, SaveFormat::RawSav, SaveFormat::M3Fixed512K);
    assert_eq!(padded_m3.len(), 512 * 1024);
    assert_eq!(&padded_m3[..32 * 1024], raw_32k.as_slice());
    assert!(padded_m3[32 * 1024..].iter().all(|&b| b == 0xFF));

    // M3Fixed512K -> RawSav trims back to 32 KiB without dropping any payload byte
    let trimmed = normalize_save_bytes(&padded_m3, SaveFormat::M3Fixed512K, SaveFormat::RawSav);
    assert_eq!(trimmed, raw_32k);

    // M3Fixed512K -> Srm also trims back to 32 KiB
    let trimmed_srm = normalize_save_bytes(&padded_m3, SaveFormat::M3Fixed512K, SaveFormat::Srm);
    assert_eq!(trimmed_srm, raw_32k);

    // Payload ending with 0xFF inside a 64 KiB boundary retains 64 KiB without dropping bytes
    let mut raw_64k = vec![0x11u8; 64 * 1024];
    raw_64k[64 * 1024 - 1] = 0xFF;
    let m3_64k = normalize_save_bytes(&raw_64k, SaveFormat::RawSav, SaveFormat::M3Fixed512K);
    assert_eq!(m3_64k.len(), 512 * 1024);
    let trimmed_64k = normalize_save_bytes(&m3_64k, SaveFormat::M3Fixed512K, SaveFormat::RawSav);
    assert_eq!(trimmed_64k, raw_64k);

    // Payload whose last used byte is at offset 510 (within 512-byte EEPROM size)
    let mut eeprom_512 = vec![0xFFu8; 512 * 1024];
    eeprom_512[0] = 0x01;
    eeprom_512[509] = 0x99;
    let trimmed_eeprom =
        normalize_save_bytes(&eeprom_512, SaveFormat::M3Fixed512K, SaveFormat::RawSav);
    assert_eq!(trimmed_eeprom.len(), 512);
    assert_eq!(trimmed_eeprom[509], 0x99);

    // Pure empty 512 KiB save trims cleanly to 8 KiB
    let empty_m3 = vec![0xFFu8; 512 * 1024];
    let trimmed_empty =
        normalize_save_bytes(&empty_m3, SaveFormat::M3Fixed512K, SaveFormat::RawSav);
    assert_eq!(trimmed_empty.len(), 8 * 1024);

    // Same-format normalization is identity
    assert_eq!(
        normalize_save_bytes(&raw_32k, SaveFormat::M3Fixed512K, SaveFormat::M3Fixed512K),
        raw_32k
    );
}

#[test]
fn three_way_save_sync_covers_all_states_and_cross_format_equivalence() {
    let mut save_v1 = vec![0x10u8; 32 * 1024];
    save_v1[100] = 0x7E;
    let mut save_v2 = save_v1.clone();
    save_v2[100] = 0x8F;
    let mut save_v3 = save_v1.clone();
    save_v3[100] = 0x9C;

    let m3_v1 = normalize_save_bytes(&save_v1, SaveFormat::RawSav, SaveFormat::M3Fixed512K);
    let m3_v2 = normalize_save_bytes(&save_v2, SaveFormat::RawSav, SaveFormat::M3Fixed512K);

    // Obtain canonical baseline sha256 by comparing v1 against itself
    let init_plan = plan_three_way_save_sync(
        None,
        Some(&m3_v1),
        Some(&save_v1),
        SaveFormat::M3Fixed512K,
        SaveFormat::Srm,
    );
    assert_eq!(init_plan.state, SaveSyncState::InSync);
    assert_eq!(init_plan.recommended_direction, SaveSyncDirection::Noop);
    assert_eq!(init_plan.card_sha256, init_plan.vault_sha256);
    assert_eq!(init_plan.card_bytes, 512 * 1024);
    assert_eq!(init_plan.vault_bytes, 32 * 1024);
    assert_eq!(init_plan.normalized_bytes, 32 * 1024);
    let base_sha = init_plan.card_sha256.as_deref().unwrap().to_string();

    // Cross-format InSync: M3Fixed512K <-> RawSav <-> Srm
    let raw_vs_m3 = plan_three_way_save_sync(
        Some(&base_sha),
        Some(&save_v1),
        Some(&m3_v1),
        SaveFormat::RawSav,
        SaveFormat::M3Fixed512K,
    );
    assert_eq!(raw_vs_m3.state, SaveSyncState::InSync);
    assert_eq!(raw_vs_m3.recommended_direction, SaveSyncDirection::Noop);

    // CardOnly
    let card_only = plan_three_way_save_sync(
        None,
        Some(&m3_v1),
        None,
        SaveFormat::M3Fixed512K,
        SaveFormat::RawSav,
    );
    assert_eq!(card_only.state, SaveSyncState::CardOnly);
    assert_eq!(
        card_only.recommended_direction,
        SaveSyncDirection::CardToVault
    );

    // VaultOnly
    let vault_only = plan_three_way_save_sync(
        None,
        None,
        Some(&save_v1),
        SaveFormat::RawSav,
        SaveFormat::Srm,
    );
    assert_eq!(vault_only.state, SaveSyncState::VaultOnly);
    assert_eq!(
        vault_only.recommended_direction,
        SaveSyncDirection::VaultToCard
    );

    // CardNewer (card updated to v2 in M3 format, vault still at baseline v1 in Srm format)
    let card_newer = plan_three_way_save_sync(
        Some(&base_sha),
        Some(&m3_v2),
        Some(&save_v1),
        SaveFormat::M3Fixed512K,
        SaveFormat::Srm,
    );
    assert_eq!(card_newer.state, SaveSyncState::CardNewer);
    assert_eq!(
        card_newer.recommended_direction,
        SaveSyncDirection::CardToVault
    );

    // VaultNewer (card still at baseline v1 in M3 format, vault updated to v2 in RawSav format)
    let vault_newer = plan_three_way_save_sync(
        Some(&base_sha),
        Some(&m3_v1),
        Some(&save_v2),
        SaveFormat::M3Fixed512K,
        SaveFormat::RawSav,
    );
    assert_eq!(vault_newer.state, SaveSyncState::VaultNewer);
    assert_eq!(
        vault_newer.recommended_direction,
        SaveSyncDirection::VaultToCard
    );

    // Conflict (both diverged from baseline)
    let conflict = plan_three_way_save_sync(
        Some(&base_sha),
        Some(&m3_v2),
        Some(&save_v3),
        SaveFormat::M3Fixed512K,
        SaveFormat::Srm,
    );
    assert_eq!(conflict.state, SaveSyncState::Conflict);
    assert_eq!(conflict.recommended_direction, SaveSyncDirection::Noop);

    // Conflict when no baseline exists and both sides differ
    let no_base_conflict = plan_three_way_save_sync(
        None,
        Some(&save_v2),
        Some(&save_v3),
        SaveFormat::RawSav,
        SaveFormat::Srm,
    );
    assert_eq!(no_base_conflict.state, SaveSyncState::Conflict);
    assert_eq!(
        no_base_conflict.recommended_direction,
        SaveSyncDirection::Noop
    );
}

#[test]
fn filter_1g1r_enforces_region_priority_revisions_exclusions_and_platforms() {
    let items = vec![
        make_vault_item(
            "nds",
            "Mario Kart DS (Japan)",
            "nds/Mario Kart DS (Japan).nds",
            Some("Japan"),
            false,
        ),
        make_vault_item(
            "nds",
            "Mario Kart DS (Europe) (Rev 2)",
            "nds/Mario Kart DS (Europe) (Rev 2).nds",
            Some("Europe"),
            false,
        ),
        make_vault_item(
            "nds",
            "Mario Kart DS (USA)",
            "nds/Mario Kart DS (USA).nds",
            Some("USA"),
            false,
        ),
        make_vault_item(
            "nds",
            "Mario Kart DS (USA) (Rev 1)",
            "nds/Mario Kart DS (USA) (Rev 1).nds",
            Some("USA"),
            false,
        ),
        make_vault_item(
            "nds",
            "Mario Kart DS (USA) (Demo) (Kiosk)",
            "nds/Mario Kart DS (USA) (Demo) (Kiosk).nds",
            Some("USA"),
            false,
        ),
        make_vault_item(
            "gba",
            "Pokemon Emerald Version (USA, Europe) (v1.0)",
            "gba/Pokemon Emerald (v1.0).gba",
            Some("USA, Europe"),
            false,
        ),
        make_vault_item(
            "gba",
            "Pokemon Emerald Version (USA, Europe) (v1.1)",
            "gba/Pokemon Emerald (v1.1).gba",
            Some("USA, Europe"),
            false,
        ),
        make_vault_item(
            "gba",
            "Pokemon Emerald Version (Beta)",
            "gba/Pokemon Emerald (Beta).gba",
            Some("USA"),
            false,
        ),
        make_vault_item(
            "gba",
            "Secret Proto Game (Proto)",
            "gba/Secret Proto Game (Proto).gba",
            Some("USA"),
            false,
        ),
        make_vault_item(
            "gb",
            "Homebrew Cart (World) (Unl)",
            "gb/Homebrew Cart (World) (Unl).gb",
            Some("World"),
            false,
        ),
        // Same base title on a different platform must stay separate
        make_vault_item(
            "gba",
            "Mario Kart - Super Circuit (USA)",
            "gba/Mario Kart - Super Circuit (USA).gba",
            Some("USA"),
            false,
        ),
    ];

    let policy = OneG1RPolicy::default();
    let res = filter_one_game_one_rom(&items, &policy);
    assert_eq!(res.total_count, 11);
    assert_eq!(res.kept_count, 3);
    assert_eq!(res.excluded_count, 8);

    let kept_titles: Vec<&str> = res.kept_items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(
        kept_titles,
        vec![
            "Mario Kart - Super Circuit (USA)",
            "Mario Kart DS (USA) (Rev 1)",
            "Pokemon Emerald Version (USA, Europe) (v1.1)",
        ]
    );

    // Every disc of a game is needed, so one version is kept of each.
    let disc = |n: u32, region: &str| {
        let name = format!("Final Quest ({region}) (Disc {n})");
        make_vault_item(
            "psx",
            &name,
            &format!("psx/{name}.chd"),
            Some(region),
            false,
        )
    };
    let discs = [
        disc(1, "USA"),
        disc(2, "USA"),
        disc(1, "Japan"),
        disc(2, "Japan"),
    ];
    let kept = filter_one_game_one_rom(&discs, &policy).kept_items;
    assert_eq!(
        kept.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
        ["Final Quest (USA) (Disc 1)", "Final Quest (USA) (Disc 2)"]
    );

    // Custom region priority: Japan > Europe > USA
    let jp_policy = OneG1RPolicy {
        region_priority: vec!["Japan".into(), "Europe".into(), "USA".into()],
        prefer_latest_revision: true,
        exclude_demos: false,
        exclude_betas: false,
        exclude_protos: false,
        exclude_unlicensed: false,
    };
    let jp_res = filter_one_game_one_rom(&items, &jp_policy);
    assert!(
        jp_res
            .kept_items
            .iter()
            .any(|i| i.title == "Mario Kart DS (Japan)")
    );
    assert!(
        jp_res
            .kept_items
            .iter()
            .any(|i| i.title == "Secret Proto Game (Proto)")
    );
    assert!(
        jp_res
            .kept_items
            .iter()
            .any(|i| i.title == "Homebrew Cart (World) (Unl)")
    );
}

#[test]
fn auto_bind_candidate_handles_unambiguous_ambiguous_multi_revision_and_missing_stack() {
    let (hw, _) = test_packs();

    let cand = |hardware_id: &str, stack_id: Option<&str>, confidence| DetectionCandidate {
        hardware_id: hardware_id.into(),
        stack_id: stack_id.map(str::to_string),
        confidence,
        reasons: vec!["marker".into()],
    };

    // Single High candidate auto-binds for Pocket, Game Bub, and DSpico+Pico Loader
    let pocket_cands = [
        cand("analogue_pocket", None, DetectionConfidence::High),
        cand("game_bub", None, DetectionConfidence::Low),
    ];
    let pocket_hit =
        auto_bind_candidate(&pocket_cands, &hw).expect("single high pocket candidate auto-binds");
    assert_eq!(pocket_hit.hardware_id, "analogue_pocket");

    let gb_cands = [cand("game_bub", None, DetectionConfidence::High)];
    let gb_hit =
        auto_bind_candidate(&gb_cands, &hw).expect("single high game_bub candidate auto-binds");
    assert_eq!(gb_hit.hardware_id, "game_bub");

    let ds_cands = [cand(
        "dspico",
        Some("pico_loader"),
        DetectionConfidence::High,
    )];
    let ds_hit =
        auto_bind_candidate(&ds_cands, &hw).expect("single high dspico + pico_loader auto-binds");
    assert_eq!(ds_hit.hardware_id, "dspico");
    assert_eq!(ds_hit.stack_id.as_deref(), Some("pico_loader"));

    // Empty, Low/Medium only, or competing High candidates must return None
    assert!(auto_bind_candidate(&[], &hw).is_none());
    assert!(
        auto_bind_candidate(
            &[
                cand("analogue_pocket", None, DetectionConfidence::Medium),
                cand("game_bub", None, DetectionConfidence::Low),
            ],
            &hw
        )
        .is_none()
    );
    assert!(
        auto_bind_candidate(
            &[
                cand("analogue_pocket", None, DetectionConfidence::High),
                cand("game_bub", None, DetectionConfidence::High),
            ],
            &hw
        )
        .is_none()
    );

    // Compatible stack required when !hw.compatible_stacks.is_empty()
    assert!(
        auto_bind_candidate(&[cand("dspico", None, DetectionConfidence::High)], &hw).is_none(),
        "missing stack_id must prevent auto-bind when compatible_stacks is non-empty"
    );

    // Single revision still auto-binds; >1 revisions requires user disambiguation
    let mut hw_one_rev = hw.clone();
    hw_one_rev[2].revisions = vec![HardwareRevision {
        id: "rp2040_std".into(),
        label: "Standard".into(),
        visual_cue: String::new(),
        incompatible_stacks: Vec::new(),
        firmware_filename_override: None,
    }];
    assert!(
        auto_bind_candidate(
            &[cand(
                "dspico",
                Some("pico_loader"),
                DetectionConfidence::High
            )],
            &hw_one_rev
        )
        .is_some()
    );

    let mut hw_multi_rev = hw_one_rev;
    hw_multi_rev[2].revisions.push(HardwareRevision {
        id: "rp2040_alt".into(),
        label: "Alt".into(),
        visual_cue: String::new(),
        incompatible_stacks: Vec::new(),
        firmware_filename_override: None,
    });
    assert!(
        auto_bind_candidate(
            &[cand(
                "dspico",
                Some("pico_loader"),
                DetectionConfidence::High
            )],
            &hw_multi_rev
        )
        .is_none(),
        "multiple hardware revisions must require wizard confirmation"
    );
}

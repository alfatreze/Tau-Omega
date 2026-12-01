//! Built-in Hardware Packs & Software Stack Packs (`D-029`).
//!
//! Ships **Analogue Pocket** enabled by default (`default_enabled: true`), alongside
//! optional **Game Bub**, **DSpico**, and **Pico Loader** modules that the user can
//! enable, disable, or select per card via the Card Setup Wizard.

use tau_engine::target_pack::{
    BootShimOverride, FirmwareMethodV2, FirmwareSpec, HardwarePackManifest, HardwareRevision,
    PackCatalogEntry, PackKind, ProvisionOp, RequiredUserBlob, SafetyNotice, SafetySeverity,
    SafetyWhen, SaveAdapterSpec, SaveLocationMode, SavePaddingMode, StackPackManifest,
    TargetTopology, TargetTransport, canonical_sha256,
};

pub const PACK_CATALOG_VERSION: &str = "0.9.0";

/// Built-in Hardware Packs shipped with Tau Omega (`analogue_pocket` default-enabled; others opt-in).
pub fn builtin_hardware_packs() -> Vec<HardwarePackManifest> {
    vec![
        HardwarePackManifest {
            schema_version: 1,
            id: "analogue_pocket".into(),
            name: "Analogue Pocket".into(),
            short_name: "Pocket".into(),
            manufacturer: "Analogue".into(),
            summary: "OpenFPGA handheld with microSD core bundles, managed saves, screenshots & Tau Music Library."
                .into(),
            topology: TargetTopology::MultiCoreHost,
            transports: vec![TargetTransport::SdLibrary],
            platforms: vec![
                "gb".into(),
                "gbc".into(),
                "gba".into(),
                "nes".into(),
                "snes".into(),
                "genesis".into(),
                "gg".into(),
                "pce".into(),
                "ngp".into(),
                "lynx".into(),
                "tau".into(),
            ],
            revisions: Vec::new(),
            firmware: FirmwareSpec {
                method: FirmwareMethodV2::SdCardRoot,
                volume_markers: vec!["Cores".into(), "Assets".into()],
                filename: Some("pocket_firmware_*.bin".into()),
                notes: "Copy firmware binary to the microSD root; Pocket updates automatically on next boot."
                    .into(),
            },
            safety_notices: Vec::new(),
            compatible_stacks: Vec::new(),
            boot_shims: Vec::new(),
            detect_markers: vec![
                "Cores".into(),
                "Assets".into(),
                "Platforms".into(),
                "System/Pocket".into(),
            ],
            default_enabled: true,
            native_driver: true,
        },
        HardwarePackManifest {
            schema_version: 1,
            id: "game_bub".into(),
            name: "Game Bub".into(),
            short_name: "Game Bub".into(),
            manufacturer: "Game Bub (Beta)".into(),
            summary: "Open-source FPGA handheld supporting /cores/, /system/ BIOS assets, and RP2350/UF2 firmware drops."
                .into(),
            topology: TargetTopology::MultiCoreHost,
            transports: vec![TargetTransport::SdLibrary, TargetTransport::Uf2Bootloader],
            platforms: vec!["gb".into(), "gbc".into(), "gba".into(), "lynx".into()],
            revisions: Vec::new(),
            firmware: FirmwareSpec {
                method: FirmwareMethodV2::UsbUf2,
                volume_markers: vec!["GAME BUB".into(), "GameBubDock".into()],
                filename: Some("gamebub.uf2".into()),
                notes: "Connect Game Bub in UF2 bootloader mode to update onboard firmware."
                    .into(),
            },
            safety_notices: Vec::new(),
            compatible_stacks: Vec::new(),
            boot_shims: Vec::new(),
            detect_markers: vec![
                "cores".into(),
                "system/gba.bios.bin".into(),
                "system/gameboy.bios-dmg.bin".into(),
            ],
            default_enabled: false,
            native_driver: true,
        },
        HardwarePackManifest {
            schema_version: 1,
            id: "dspico".into(),
            name: "DSpico".into(),
            short_name: "DSpico".into(),
            manufacturer: "LNH Team".into(),
            summary: "Open-source RP2040 Nintendo DS/DSi flashcart pairing USB RPI-RP2 UF2 firmware with FAT32 SD loader stacks."
                .into(),
            topology: TargetTopology::SystemOrCart,
            transports: vec![TargetTransport::SdLibrary, TargetTransport::Uf2Bootloader],
            platforms: vec!["nds".into()],
            revisions: vec![HardwareRevision {
                id: "rp2040_std".into(),
                label: "Standard RP2040 Cart".into(),
                visual_cue: "RP2040 USB-C / BOOTSEL pads".into(),
                incompatible_stacks: Vec::new(),
                firmware_filename_override: Some("DSpico.uf2".into()),
            }],
            firmware: FirmwareSpec {
                method: FirmwareMethodV2::UsbUf2,
                volume_markers: vec!["RPI-RP2".into()],
                filename: Some("DSpico.uf2".into()),
                notes: "Eject microSD (or hold BOOTSEL) and plug USB to mount RPI-RP2, then drop DSpico.uf2."
                    .into(),
            },
            safety_notices: vec![SafetyNotice {
                id: "dspico_uf2_eject".into(),
                severity: SafetySeverity::Info,
                when: SafetyWhen::PreFirmware,
                title: "Eject microSD before UF2 flashing".into(),
                body: "DSpico enters RP2040 RPI-RP2 bootloader mode when booted without a microSD card (or with BOOTSEL held)."
                    .into(),
            }],
            compatible_stacks: vec!["pico_loader".into()],
            boot_shims: vec![
                BootShimOverride {
                    stack_id: "pico_loader".into(),
                    source_rel: "LAUNCHER.nds".into(),
                    dest_rel: "_picoboot.nds".into(),
                    notes: "Pico Launcher must sit at /_picoboot.nds on the microSD root.".into(),
                },
                BootShimOverride {
                    stack_id: "pico_loader".into(),
                    source_rel: "picoLoader9_DSPICO.bin".into(),
                    dest_rel: "_pico/picoLoader9.bin".into(),
                    notes: "DSpico requires the DSPICO-specific ARM9 payload renamed to _pico/picoLoader9.bin."
                        .into(),
                },
            ],
            detect_markers: vec![
                "_picoboot.nds".into(),
                "_pico/picoLoader7.bin".into(),
                "_pico/picoLoader9.bin".into(),
                "_pico/aplist.bin".into(),
            ],
            default_enabled: false,
            native_driver: false,
        },
    ]
}

/// Built-in reusable Software Stack Packs shipped with Tau Omega.
pub fn builtin_stack_packs() -> Vec<StackPackManifest> {
    vec![StackPackManifest {
        schema_version: 1,
        id: "pico_loader".into(),
        name: "Pico Loader".into(),
        upstream_repo: "LNH-team/pico-loader".into(),
        summary:
            "Native DSpico ARM7/ARM9 loader, Pico Launcher menu, AP patch list & cheat DB support."
                .into(),
        rom_dirs: vec!["roms/nds".into(), "games/nds".into(), String::new()],
        required_loader_files: vec![
            "_picoboot.nds".into(),
            "_pico/picoLoader7.bin".into(),
            "_pico/picoLoader9.bin".into(),
            "_pico/aplist.bin".into(),
            "_pico/savelist.bin".into(),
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
        required_blobs: vec![RequiredUserBlob {
            name: "Nintendo DS ARM7 BIOS (optional)".into(),
            dest_path: "_pico/biosnds7.rom".into(),
            sha256: None,
            required: false,
            note:
                "Optional user-supplied ARM7 BIOS dump for DSiWare or encrypted ROM boot support."
                    .into(),
        }],
        detect_markers: vec![
            "_picoboot.nds".into(),
            "_pico/picoLoader7.bin".into(),
            "_pico/picoLoader9.bin".into(),
        ],
        provision_ops: vec![
            ProvisionOp::Mkdir {
                rel_path: "_pico".into(),
            },
            ProvisionOp::Mkdir {
                rel_path: "roms/nds".into(),
            },
            ProvisionOp::CopyRename {
                from_rel: "LAUNCHER.nds".into(),
                to_rel: "_picoboot.nds".into(),
            },
            ProvisionOp::CopyRename {
                from_rel: "picoLoader9_DSPICO.bin".into(),
                to_rel: "_pico/picoLoader9.bin".into(),
            },
        ],
    }]
}

pub fn find_hardware_pack(id: &str) -> Option<HardwarePackManifest> {
    builtin_hardware_packs().into_iter().find(|p| p.id == id)
}

pub fn find_stack_pack(id: &str) -> Option<StackPackManifest> {
    builtin_stack_packs().into_iter().find(|p| p.id == id)
}

pub fn hardware_pack_sha256(hw: &HardwarePackManifest) -> String {
    let serialized = format!(
        "hw:{}:{}:{}:{}",
        hw.schema_version,
        hw.id,
        hw.name,
        hw.compatible_stacks.join(",")
    );
    canonical_sha256(serialized.as_bytes())
}

pub fn stack_pack_sha256(st: &StackPackManifest) -> String {
    let serialized = format!(
        "stack:{}:{}:{}:{}",
        st.schema_version,
        st.id,
        st.upstream_repo,
        st.required_loader_files.join(",")
    );
    canonical_sha256(serialized.as_bytes())
}

/// Converts built-in Hardware + Stack packs into catalog entries merged with enabled flags.
pub fn catalog_entries_with_enabled<F>(mut is_enabled: F) -> Vec<PackCatalogEntry>
where
    F: FnMut(&str, bool) -> bool,
{
    let mut out = Vec::new();
    for hw in builtin_hardware_packs() {
        let enabled = is_enabled(&hw.id, hw.default_enabled);
        let sha256 = hardware_pack_sha256(&hw);
        out.push(PackCatalogEntry {
            id: hw.id,
            kind: PackKind::Hardware,
            version: PACK_CATALOG_VERSION.into(),
            name: hw.name,
            short_name: hw.short_name,
            summary: hw.summary,
            manufacturer_or_repo: hw.manufacturer,
            topology: Some(hw.topology),
            transports: hw.transports,
            compatible_stacks: hw.compatible_stacks,
            revisions: hw.revisions,
            safety_notices: hw.safety_notices,
            builtin: true,
            default_enabled: hw.default_enabled,
            enabled,
            sha256,
        });
    }
    for st in builtin_stack_packs() {
        let enabled = is_enabled(&st.id, false);
        let sha256 = stack_pack_sha256(&st);
        out.push(PackCatalogEntry {
            id: st.id,
            kind: PackKind::Stack,
            version: PACK_CATALOG_VERSION.into(),
            name: st.name.clone(),
            short_name: st.name,
            summary: st.summary,
            manufacturer_or_repo: st.upstream_repo,
            topology: None,
            transports: vec![TargetTransport::SdLibrary],
            compatible_stacks: Vec::new(),
            revisions: Vec::new(),
            safety_notices: Vec::new(),
            builtin: true,
            default_enabled: false,
            enabled,
            sha256,
        });
    }
    out
}

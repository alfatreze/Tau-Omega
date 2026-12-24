//! SpectrumDeck `SDEKIDX1` v1.2 (`CTL1`) binary format, corruption, merge, and Python cross-checks.

use std::{collections::BTreeMap, path::Path, process::Command};

use sha2::{Digest, Sha256};
use tau_spectrum::{
    catalog::{self, Catalog, Format, Game, Model, Release},
    controls::{
        self, BindBehavior, BindKind, ControlBind, GameControls, MacroStep, RadialSlot, SHIFT_CAPS,
        SHIFT_SYM,
    },
    ids,
    publish::{Incoming, merge},
};

fn game(n: u8, title: &str, ctl: Option<GameControls>) -> Game {
    let payload = [n; 16];
    let sha: [u8; 32] = Sha256::digest(payload).into();
    Game {
        id: [n; 16],
        title: title.into(),
        sort: catalog::sort_alias(title),
        details: String::new(),
        releases: vec![Release {
            sha256: sha,
            path: format!("Games/game_{n}.tap"),
            bytes: 16,
            format: Format::Tap,
            model: Model::Spectrum48k,
            label: "TAP".into(),
        }],
        default_release: 0,
        collection_mask: 0,
        cover: None,
        controls: ctl,
    }
}

fn patch_crcs(data: &mut [u8]) {
    let payload_crc = crc32fast::hash(&data[64..]);
    data[52..56].copy_from_slice(&payload_crc.to_le_bytes());
    data[56..60].fill(0);
    let header_crc = crc32fast::hash(&data[..64]);
    data[56..60].copy_from_slice(&header_crc.to_le_bytes());
}

#[test]
fn stays_on_v11_without_controls_and_upgrades_to_v12_with_ctl1() {
    let v11 = Catalog {
        generation: 1,
        games: vec![game(1, "Alpha", None), game(2, "Beta", None)],
        collections: BTreeMap::new(),
    };
    let bytes_v11 = catalog::encode(&v11, None).unwrap();
    assert_eq!(u16::from_le_bytes([bytes_v11[10], bytes_v11[11]]), 1);
    assert_eq!(u32::from_le_bytes(bytes_v11[60..64].try_into().unwrap()), 1);
    assert_eq!(catalog::decode(&bytes_v11).unwrap(), v11);

    let mut custom = controls::preset_qaop_space();
    custom.schemes.push(
        controls::preset_kempston()
            .schemes
            .into_iter()
            .next()
            .unwrap(),
    );
    custom.default_scheme = 1;
    custom.macro_steps = vec![MacroStep {
        code: 15,
        flags: SHIFT_CAPS,
        hold_ms: 120,
        gap_ms: 40,
    }];
    custom.radial = vec![RadialSlot {
        bind: ControlBind {
            kind: BindKind::Zx,
            behavior: BindBehavior::Pulse,
            code: 30,
            flags: SHIFT_SYM,
        },
        label: "Start".into(),
    }];

    let v12 = Catalog {
        generation: 2,
        games: vec![
            game(1, "Alpha", Some(controls::preset_sinclair1())),
            game(2, "Beta", None),
            game(3, "Gamma", Some(custom)),
        ],
        collections: BTreeMap::new(),
    };
    let bytes_v12 = catalog::encode(&v12, None).unwrap();
    assert_eq!(u16::from_le_bytes([bytes_v12[10], bytes_v12[11]]), 2);
    assert_eq!(u32::from_le_bytes(bytes_v12[60..64].try_into().unwrap()), 3);

    // Check CTL1 header fields right before the two 256-byte entries.
    let ctl_off = bytes_v12.len() - 16 - 2 * 256;
    assert_eq!(&bytes_v12[ctl_off..ctl_off + 4], b"CTL1");
    assert_eq!(
        u32::from_le_bytes(bytes_v12[ctl_off + 4..ctl_off + 8].try_into().unwrap()),
        2
    );
    assert_eq!(
        u16::from_le_bytes([bytes_v12[ctl_off + 8], bytes_v12[ctl_off + 9]]),
        256
    );
    assert_eq!(
        u16::from_le_bytes([bytes_v12[ctl_off + 10], bytes_v12[ctl_off + 11]]),
        1
    );
    assert_eq!(
        u32::from_le_bytes(bytes_v12[ctl_off + 12..ctl_off + 16].try_into().unwrap()),
        0
    );
    assert_eq!(catalog::decode(&bytes_v12).unwrap(), v12);
}

#[test]
fn decodes_v12_with_zero_ctl_entries_and_maximal_ctl1_entry() {
    let mut maximal = controls::preset_kempston();
    maximal.schemes.push(
        controls::preset_opqa_m()
            .schemes
            .into_iter()
            .next()
            .unwrap(),
    );
    maximal.default_scheme = 1;
    maximal.layer_binds = [
        ControlBind::zx(15),
        ControlBind::zx(16),
        ControlBind::zx(17),
        ControlBind::zx(30),
    ];
    maximal.macro_steps = vec![
        MacroStep {
            code: 15,
            flags: 0,
            hold_ms: 100,
            gap_ms: 80,
        },
        MacroStep {
            code: 16,
            flags: SHIFT_CAPS,
            hold_ms: 120,
            gap_ms: 40,
        },
        MacroStep {
            code: 20,
            flags: SHIFT_SYM,
            hold_ms: 80,
            gap_ms: 20,
        },
        MacroStep {
            code: 30,
            flags: SHIFT_CAPS | SHIFT_SYM,
            hold_ms: 2550,
            gap_ms: 0,
        },
    ];
    maximal.radial = (0..8)
        .map(|i| RadialSlot {
            bind: ControlBind {
                kind: BindKind::Zx,
                behavior: if i % 2 == 0 {
                    BindBehavior::Hold
                } else {
                    BindBehavior::Pulse
                },
                code: 15 + i as u8,
                flags: (i % 4) as u8,
            },
            label: format!("Slot{i}"),
        })
        .collect();

    let max_cat = Catalog {
        generation: 9,
        games: vec![game(1, "Maximal", Some(maximal.clone()))],
        collections: BTreeMap::new(),
    };
    let max_bytes = catalog::encode(&max_cat, None).unwrap();
    assert_eq!(catalog::decode(&max_bytes).unwrap(), max_cat);

    // Also verify decode() accepts a valid v1.2 container with CTL1 count = 0.
    let v11_cat = Catalog {
        generation: 1,
        games: vec![game(1, "EmptyCtl", None)],
        collections: BTreeMap::new(),
    };
    let mut zero_ctl = catalog::encode(&v11_cat, None).unwrap();
    zero_ctl[10] = 2; // minor = 2
    zero_ctl[60..64].copy_from_slice(&3u32.to_le_bytes()); // FLAG_NAV | FLAG_CTL
    zero_ctl.extend_from_slice(b"CTL1");
    zero_ctl.extend_from_slice(&0u32.to_le_bytes()); // count = 0
    zero_ctl.extend_from_slice(&256u16.to_le_bytes());
    zero_ctl.extend_from_slice(&1u16.to_le_bytes());
    zero_ctl.extend_from_slice(&0u32.to_le_bytes());
    let new_len = (zero_ctl.len() as u32).to_le_bytes();
    zero_ctl[16..20].copy_from_slice(&new_len);
    patch_crcs(&mut zero_ctl);
    let decoded_zero = catalog::decode(&zero_ctl).unwrap();
    assert_eq!(decoded_zero, v11_cat);
}

#[test]
fn rejects_corrupted_ctl1_containers() {
    let base = Catalog {
        generation: 1,
        games: vec![
            game(1, "Alpha", Some(controls::preset_kempston())),
            game(2, "Beta", Some(controls::preset_cursor())),
        ],
        collections: BTreeMap::new(),
    };
    let good = catalog::encode(&base, None).unwrap();
    let ctl_off = good.len() - 16 - 2 * 256;

    let check_bad = |mutate: &dyn Fn(&mut Vec<u8>)| {
        let mut copy = good.clone();
        mutate(&mut copy);
        patch_crcs(&mut copy);
        assert!(catalog::decode(&copy).is_err());
    };

    // FLAG_CTL with minor = 1
    check_bad(&|b| {
        b[10] = 1;
        b[11] = 0;
    });
    // Bad CTL1 magic
    check_bad(&|b| {
        b[ctl_off] = b'X';
    });
    // Wrong CTL1 version (0 instead of 1)
    check_bad(&|b| {
        b[ctl_off + 10] = 0;
    });
    // Nonzero CTL1 reserved32
    check_bad(&|b| {
        b[ctl_off + 12] = 1;
    });
    // Small stride (< 256)
    check_bad(&|b| {
        b[ctl_off + 8] = 200;
        b[ctl_off + 9] = 0;
    });
    // Nonzero entry reserved tail [240..256]
    check_bad(&|b| {
        b[ctl_off + 16 + 245] = 0xff;
    });
    // Duplicate / unsorted game_index
    check_bad(&|b| {
        let entry2 = ctl_off + 16 + 256;
        b[entry2..entry2 + 4].copy_from_slice(&0u32.to_le_bytes());
    });
    // game_index out of range (>= game_count)
    check_bad(&|b| {
        let entry2 = ctl_off + 16 + 256;
        b[entry2..entry2 + 4].copy_from_slice(&2u32.to_le_bytes());
    });
    // Macro step with hold_10ms == 0
    check_bad(&|b| {
        let e1 = ctl_off + 16;
        b[e1 + 7] = 1; // macro_len = 1
        b[e1 + 128] = 15; // key '1'
        b[e1 + 130] = 0; // invalid hold_10ms
    });
    // Trailing extra byte after CTL1
    check_bad(&|b| {
        b.push(0);
        let len = (b.len() as u32).to_le_bytes();
        b[16..20].copy_from_slice(&len);
    });
}

#[test]
fn merge_preserves_updates_and_reindexes_ctl1_on_resort() {
    let old = Catalog {
        generation: 1,
        games: vec![game(2, "Manic Miner", Some(controls::preset_qaop_space()))],
        collections: BTreeMap::new(),
    };
    let incoming_none = Incoming {
        id: [2; 16],
        title: "Manic Miner".into(),
        details: String::new(),
        model: Model::Spectrum48k,
        sha256: old.games[0].releases[0].sha256,
        bytes: 16,
        extension: "tap".into(),
        label: "TAP".into(),
        launchable: true,
        is_default: true,
        part_order: None,
        cover: None,
        replace_cover: false,
        replace_controls: false,
        controls: None,
    };
    let incoming_earlier = Incoming {
        id: [1; 16],
        title: "Atic Atac".into(),
        details: String::new(),
        model: Model::Spectrum48k,
        sha256: [1; 32],
        bytes: 32,
        extension: "tzx".into(),
        label: "TZX".into(),
        launchable: true,
        is_default: true,
        part_order: None,
        cover: None,
        replace_cover: false,
        replace_controls: false,
        controls: Some(controls::preset_kempston()),
    };

    // Merging with controls: None keeps card's Manic Miner controls and sorts Atic Atac before it.
    let m1 = merge(
        Some((old, None)),
        &[incoming_none.clone(), incoming_earlier],
    )
    .unwrap();
    assert_eq!(m1.controls_count, 2);
    assert_eq!(m1.catalog.games[0].title, "Atic Atac");
    assert_eq!(
        m1.catalog.games[0].controls,
        Some(controls::preset_kempston())
    );
    assert_eq!(m1.catalog.games[1].title, "Manic Miner");
    assert_eq!(
        m1.catalog.games[1].controls,
        Some(controls::preset_qaop_space())
    );

    let encoded = catalog::encode(&m1.catalog, None).unwrap();
    let decoded = catalog::decode(&encoded).unwrap();
    assert_eq!(decoded, m1.catalog);

    // Overriding Manic Miner's controls increments `updated` and replaces CTL1 entry.
    let override_miner = Incoming {
        controls: Some(controls::preset_sinclair2()),
        ..incoming_none
    };
    let m2 = merge(Some((decoded, None)), &[override_miner]).unwrap();
    assert_eq!(m2.updated, 1);
    assert_eq!(
        m2.catalog.games[1].controls,
        Some(controls::preset_sinclair2())
    );
}

#[test]
fn cross_checks_v12_with_spectrumdeck_catalog_py() {
    // The SpectrumDeck project, when it sits beside this one's folder.
    let tool = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../SpectrumDeck/tools/catalog.py"
    ));
    if !tool.is_file() {
        return;
    }

    let tmp = tau_engine::staging::ApprovedTempRoot::new_in_system_temp("ctl1-py").unwrap();
    let media_dir = tmp.path().join("media");
    std::fs::create_dir_all(media_dir.join("Games")).unwrap();
    let tap_bytes = b"rust-python-cross-check-media";
    let sha: [u8; 32] = Sha256::digest(tap_bytes).into();
    std::fs::write(media_dir.join("Games/jetpac.tap"), tap_bytes).unwrap();

    let mut ctl = controls::preset_kempston();
    ctl.macro_steps = vec![MacroStep {
        code: 15,
        flags: 0,
        hold_ms: 100,
        gap_ms: 80,
    }];
    ctl.radial = vec![RadialSlot {
        bind: ControlBind::zx(30),
        label: "Enter".into(),
    }];

    let rust_cat = Catalog {
        generation: 5,
        games: vec![Game {
            id: ids::game_id(&sha.iter().map(|b| format!("{b:02x}")).collect::<String>()),
            title: "Jetpac".into(),
            sort: "jetpac".into(),
            details: "1983, Ultimate".into(),
            releases: vec![Release {
                sha256: sha,
                path: "Games/jetpac.tap".into(),
                bytes: tap_bytes.len() as u32,
                format: Format::Tap,
                model: Model::Spectrum48k,
                label: "TAP".into(),
            }],
            default_release: 0,
            collection_mask: 0,
            cover: None,
            controls: Some(ctl.clone()),
        }],
        collections: BTreeMap::new(),
    };
    let rust_bin = catalog::encode(&rust_cat, None).unwrap();
    let rust_bin_path = tmp.path().join("rust_index.bin");
    let py_bin_path = tmp.path().join("py_index.bin");
    std::fs::write(&rust_bin_path, &rust_bin).unwrap();

    let script = format!(
        r#"import importlib.util, json, sys
from pathlib import Path
spec = importlib.util.spec_from_file_location('sd_catalog', {tool_path:?})
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)

rust_bytes = Path({rust_bin_path:?}).read_bytes()
decoded = mod.decode_catalog(rust_bytes)
assert decoded['version'] == [1, 2], decoded['version']
assert len(decoded['controls']) == 1, decoded['controls']
c = decoded['controls'][0]
assert c['gameIndex'] == 0
assert c['defaultScheme'] == 0
assert c['schemes'][0]['name'] == 'Kempston'
assert len(c['macro']) == 1 and c['macro'][0] == {{'code': 15, 'flags': 0, 'holdMs': 100, 'gapMs': 80}}
assert len(c['radial']) == 1 and c['radial'][0]['label'] == 'Enter'

# Compile the exact same authoring JSON through Python compile_catalog(..., minor=2)
ctl_obj = json.loads({ctl_json:?})
manifest = {{
    'schemaVersion': 1,
    'generation': 5,
    'games': [{{
        'id': decoded['games'][0]['id'],
        'title': 'Jetpac',
        'details': '1983, Ultimate',
        'releases': [{{
            'path': 'Games/jetpac.tap',
            'format': 'tap',
            'model': '48k',
            'label': 'TAP',
            'sha256': {sha_hex:?},
        }}],
        'controls': ctl_obj,
    }}],
}}
py_bytes = mod.compile_catalog(manifest, Path({media_dir:?}), minor=2)
Path({py_bin_path:?}).write_bytes(py_bytes)
assert rust_bytes == py_bytes, f'binary mismatch: len rust={{len(rust_bytes)}} py={{len(py_bytes)}}'
"#,
        tool_path = tool.to_string_lossy(),
        rust_bin_path = rust_bin_path.to_string_lossy(),
        ctl_json = ctl.to_canonical_json().unwrap(),
        sha_hex = sha.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        media_dir = media_dir.to_string_lossy(),
        py_bin_path = py_bin_path.to_string_lossy(),
    );

    let output = Command::new("python3")
        .arg("-c")
        .arg(&script)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Python cross-check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let py_bin = std::fs::read(&py_bin_path).unwrap();
    assert_eq!(catalog::decode(&py_bin).unwrap(), rust_cat);

    // Also invoke `python3 tools/catalog.py inspect <rust_index.bin>` CLI directly.
    let inspect = Command::new("python3")
        .arg(tool)
        .arg("inspect")
        .arg(&rust_bin_path)
        .output()
        .unwrap();
    assert!(
        inspect.status.success(),
        "tools/catalog.py inspect failed: {}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let inspect_json: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(inspect_json["version"], serde_json::json!([1, 2]));
    assert_eq!(inspect_json["controls"].as_array().unwrap().len(), 1);
    assert_eq!(
        inspect_json["controls"][0]["schemes"][0]["name"],
        "Kempston"
    );
}

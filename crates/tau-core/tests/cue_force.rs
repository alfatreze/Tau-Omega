//! The owner's test option "write the cue index anyway". It lives in its own test binary because the option is a process-wide
//! switch and the other cue tests must not see it.

use std::{fs, path::Path};
use tau_core::{
    compat::{CardIndexCapability, card_index_capability, set_force_cue_index},
    parse, sync,
};

fn flac(seconds: u64) -> Vec<u8> {
    let rate = 44_100u64;
    let mut info = vec![0u8; 34];
    let packed: u64 = (rate << 44) | (1u64 << 41) | (15u64 << 36) | (rate * seconds);
    info[10..18].copy_from_slice(&packed.to_be_bytes());
    let mut out = b"fLaC".to_vec();
    out.push(0x80);
    out.extend_from_slice(&34u32.to_be_bytes()[1..]);
    out.extend_from_slice(&info);
    out.extend_from_slice(&[0xff, 0xf8, 0, 0]);
    out
}

fn mock_card(root: &Path) {
    let core = root.join("Cores/alfatreze.TAU");
    fs::create_dir_all(&core).unwrap();
    fs::create_dir_all(root.join("Assets/tau/alfatreze.TAU")).unwrap();
    fs::write(
        core.join("core.json"),
        r#"{"core":{"metadata":{"author":"alfatreze","shortname":"TAU","version":"0.7.5","platform_ids":["tau"]}}}"#,
    )
    .unwrap();
    fs::write(
        core.join("data.json"),
        r#"{"data":{"data_slots":[{"id":5,"filename":"tau-library.tdb","parameters":"0x1000000"}]}}"#,
    )
    .unwrap();
    let mut rom = vec![0u8; 64];
    rom.extend_from_slice(b"TAUVER:0.7.5+abc1234");
    rom.resize(rom.len() + 48, 0);
    fs::write(root.join("Assets/tau/alfatreze.TAU/tau.rom"), rom).unwrap();
}

#[test]
fn the_cue_index_is_written_on_a_card_with_an_old_core_when_the_owner_says_so() {
    let root = std::env::temp_dir().join(format!("tau-cue-force-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    mock_card(&root);
    let common = root.join("Assets/tau/common");
    fs::create_dir_all(&common).unwrap();
    let album = root.join("source/Album");
    fs::create_dir_all(&album).unwrap();
    fs::write(album.join("Album.flac"), flac(240)).unwrap();
    fs::write(
        album.join("Album.cue"),
        "FILE \"Album.flac\" WAVE\r\n  TRACK 01 AUDIO\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    INDEX 01 01:00:00\r\n",
    )
    .unwrap();

    set_force_cue_index(true);
    assert!(matches!(
        card_index_capability(&common),
        CardIndexCapability::Forced { .. }
    ));
    let plan = sync::plan(
        &[root.join("source")],
        &common,
        "/Assets/tau/common/",
        sync::PlanOptions::default(),
        &mut None,
    )
    .unwrap();
    let report = sync::execute(&plan, &plan.id, &mut None).unwrap();
    set_force_cue_index(false);

    let ix = parse(fs::read(common.join("tau-library.tdb")).unwrap()).unwrap();
    assert_eq!((ix.format_version, ix.cue_track_count()), (2, 2));
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.message.contains("will show an empty library")),
        "{:?}",
        report.warnings
    );
    let _ = fs::remove_dir_all(root);
}

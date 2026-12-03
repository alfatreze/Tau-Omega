//! The platform registry's ids, extensions and aliases (D-035).
//! A later change to any of these must change this file on purpose.

use tau_engine::platforms;

#[test]
fn platform_ids_and_extensions_are_unchanged() {
    let got: String = platforms::all()
        .iter()
        .map(|p| format!("{} {}\n", p.id, p.extensions.join(",")))
        .collect();
    let want = include_str!("../../../testdata/plugins/platforms.txt").replace("\r\n", "\n");
    assert_eq!(got, want, "current table:\n{got}");
}

#[test]
fn aliases_resolve_to_the_same_ids() {
    for (alias, id) in [
        ("gameboy", "gb"),
        ("GameBoyAdvance", "gba"),
        ("supernintendo", "snes"),
        ("playstation", "psx"),
        ("ps1", "psx"),
        ("atari2600", "2600"),
        ("megadrive", "genesis"),
        ("segacd", "megacd"),
        ("gamegear", "gg"),
        ("tg16", "pce"),
        ("pokemonmini", "poke_mini"),
        ("cpc", "amstrad"),
        ("ws", "wonderswan"),
        ("wsc", "wonderswan"),
        ("zx", "zxspectrum"),
        ("neogeo", "ng"),
        ("mame", "arcade"),
    ] {
        assert_eq!(platforms::find(alias).map(|p| p.id), Some(id), "{alias}");
    }
    // Spellings the interface catalogue used before it followed the registry.
    for (alias, id) in [
        ("vb", "virtualboy"),
        ("a2600", "2600"),
        ("mega_cd", "megacd"),
        ("ps", "psx"),
        ("a7800", "7800"),
    ] {
        assert_eq!(platforms::canonical_id(alias), id, "{alias}");
    }
}

#[test]
fn core_inference_is_unchanged() {
    let infer = |id: &str, name: &str, ext: &[&str]| {
        let ext: Vec<String> = ext.iter().map(|e| e.to_string()).collect();
        platforms::infer_from_core(id, name, &ext).map(|p| p.id)
    };
    assert_eq!(infer("x.Y", "Y", &["md", "bin"]), Some("genesis"));
    assert_eq!(infer("x.Y", "Y", &[".TAP", "tzx"]), None);
    assert_eq!(
        infer("alfatreze.SpectrumDeck", "SpectrumDeck", &[]),
        Some("zxspectrum")
    );
    assert_eq!(infer("x.SegaCD", "Sega CD", &["chd"]), Some("megacd"));
    assert_eq!(infer("x.Y", "Y", &["bin"]), None);
}

#[test]
fn every_alias_points_at_a_platform_and_is_not_one_itself() {
    let mut seen = std::collections::BTreeSet::new();
    for (alias, id) in platforms::ALIASES {
        assert!(
            platforms::all().iter().any(|p| p.id == *id),
            "{alias} -> {id}"
        );
        assert!(
            !platforms::all().iter().any(|p| p.id == *alias),
            "{alias} is also an id"
        );
        assert!(seen.insert(*alias), "{alias} twice");
    }
}

/// The interface reads the aliases from this file. Regenerate with `UPDATE_GENERATED=1 cargo test -p tau-engine`.
#[test]
fn generated_alias_file_is_current() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../ui/src/lib/generated/platformAliases.json"
    );
    let rows: Vec<String> = platforms::ALIASES
        .iter()
        .map(|(alias, id)| format!("  \"{alias}\": \"{id}\""))
        .collect();
    let want = format!("{{\n{}\n}}\n", rows.join(",\n"));
    if std::env::var_os("UPDATE_GENERATED").is_some() {
        std::fs::write(path, &want).unwrap();
    }
    let got = std::fs::read_to_string(path).unwrap_or_default();
    assert_eq!(
        got.replace("\r\n", "\n"),
        want,
        "run UPDATE_GENERATED=1 cargo test -p tau-engine"
    );
}

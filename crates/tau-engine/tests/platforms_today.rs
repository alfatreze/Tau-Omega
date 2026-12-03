//! The platform registry's ids, extensions and aliases (D-035).
//! A later change to any of these must change this file on purpose.

use tau_engine::{
    filetypes::{Catalog, Choices},
    platforms,
};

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

#[test]
fn files_are_filed_by_header_then_folder_then_extension_else_not_at_all() {
    let catalog = Catalog::builtin();
    let d =
        |rel: &str, header: Option<&str>| catalog.resolve(rel, header, &Choices::default()).system;
    assert_eq!(d("x/Tetris.gb", None).as_deref(), Some("gb"));
    assert_eq!(d("x/Zelda.gb", Some("gbc")).as_deref(), Some("gbc"));
    assert_eq!(d("x/game.pce", None).as_deref(), Some("pce"));
    assert_eq!(d("x/game.ngp", None).as_deref(), Some("ngp"));
    assert_eq!(d("x/game.tzx", None).as_deref(), Some("zxspectrum"));
    assert_eq!(d("x/game.tap", None), None);
    assert_eq!(
        d("ZX Spectrum/game.tap", None).as_deref(),
        Some("zxspectrum")
    );
    assert_eq!(d("Sega CD/game.chd", None).as_deref(), Some("megacd"));
    assert_eq!(d("PS1/Disc 1/game.chd", None).as_deref(), Some("psx"));
    assert_eq!(d("x/game.chd", None), None);
    assert_eq!(d("x/game.bin", Some("genesis")).as_deref(), Some("genesis"));
    assert_eq!(d("x/game.bin", None), None);
    assert_eq!(d("snes/pack.zip", None).as_deref(), Some("snes"));
    // A container says nothing by itself; a system folder does (D-040).
    assert_eq!(d("x/pack.zip", None), None);
    assert_eq!(d("mame/pack.zip", None).as_deref(), Some("arcade"));
    assert_eq!(d("docs/README.md", None), None);
    assert_eq!(d("x/Sonic.md", Some("genesis")).as_deref(), Some("genesis"));
    assert_eq!(d("megadrive/Sonic.md", None).as_deref(), Some("genesis"));
    assert_eq!(d("x/what.xyz", None), None);
}

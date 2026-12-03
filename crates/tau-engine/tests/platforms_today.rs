//! Records the platform ids, extensions and aliases as they are before the registry is unified (D-035).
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
    // Spellings the interface catalogue uses that the registry does not know yet.
    for unknown in ["vb", "a2600", "mega_cd", "ps"] {
        assert!(platforms::find(unknown).is_none(), "{unknown}");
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

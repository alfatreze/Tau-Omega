//! SpectrumDeck: a library of Spectrum games, written the way the core reads it (D-038).

use tau_engine::{
    device::DeviceKind,
    plugin::{
        ConverterManifest, ExtensionTier, FormatManifest, LibraryManifest, MatchClause as C,
        MatchRule, PluginManifest, ProviderManifest, ViewManifest, ViewNeed,
    },
};

/// Best first. Only the first four can be started from the core's library today.
const FORMATS: &[(&str, &str, bool)] = &[
    ("tzx", "TZX tape", true),
    ("tap", "TAP tape", true),
    ("z80", "Z80 snapshot", true),
    ("sna", "SNA snapshot", true),
    ("szx", "SZX snapshot", false),
    ("pzx", "PZX tape", false),
    ("csw", "CSW tape recording", false),
    ("wav", "WAV tape recording", false),
    ("rzx", "RZX replay", false),
    ("trd", "TRD disk", false),
    ("scl", "SCL disk", false),
    ("dsk", "DSK disk", false),
    ("mgt", "MGT disk", false),
    ("img", "IMG disk", false),
    ("vhd", "VHD disk", false),
];

pub(crate) fn manifest() -> PluginManifest {
    PluginManifest {
        id: "spectrumdeck".into(),
        name: "SpectrumDeck".into(),
        description: "A library of ZX Spectrum games for the SpectrumDeck core.".into(),
        tier: ExtensionTier::Native,
        matches: vec![MatchRule {
            device: DeviceKind::AnaloguePocket,
            any: vec![
                C::IdPrefix("alfatreze.spectrumdeck".into()),
                C::Platform("spectrumdeck".into()),
            ],
            none: vec![],
        }],
        views: vec![ViewManifest {
            default_tab: true,
            needs: ViewNeed::Nothing,
            ..crate::core_view("spectrum_library", "Games", 10)
        }],
        sections: vec![crate::core_section(
            "spectrum",
            "Spectrum",
            "game-controller",
            20,
            &["spectrum_library"],
        )],
        fallback: false,
        playlist_limits: Vec::new(),
        providers: vec![ProviderManifest {
            id: "zxinfo".into(),
            name: "ZXInfo".into(),
            hosts: vec!["api.zxinfo.dk".into()],
            min_interval_ms: 1000,
            notice: "A fingerprint of each Spectrum file is sent to api.zxinfo.dk to find its title, year and publisher. File names and the files themselves are not sent.".into(),
            attribution: "Game details from ZXInfo (zxinfo.dk), using the ZXDB database (ODbL).".into(),
        }],
        library: Some(LibraryManifest {
            folder_names: vec!["SpectrumDeck".into()],
            title: "Spectrum".into(),
            view: "spectrum_library".into(),
            core_folder: "Cores/alfatreze.SpectrumDeck".into(),
            needed_files: vec!["boot.rom".into()],
            takes_library_sends: true,
            platform: "zxspectrum".into(),
            core_dir: "Assets/spectrumdeck/alfatreze.SpectrumDeck".into(),
            media_dir: "Assets/spectrumdeck/common".into(),
            formats: FORMATS
                .iter()
                .map(|&(extension, label, launchable)| FormatManifest {
                    extension: extension.into(),
                    label: label.into(),
                    launchable,
                })
                .collect(),
            converters: tau_spectrum::convert::CONVERTERS
                .iter()
                .map(|c| ConverterManifest {
                    id: c.id.into(),
                    from: c.from.into(),
                    to: c.to.into(),
                    fidelity: c.fidelity.name().into(),
                    default_on: c.default_on,
                    summary: c.summary.into(),
                })
                .collect(),
            controls_schema: Some("spectrumdeck-ctl1".into()),
        }),
    }
}

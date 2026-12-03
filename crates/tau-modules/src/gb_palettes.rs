//! Game Boy colour palettes, for every core on the Game Boy platform.

use tau_engine::{
    device::DeviceKind,
    plugin::{ExtensionTier, MatchClause as C, MatchRule, PluginManifest, ViewManifest},
};

pub(crate) fn manifest() -> PluginManifest {
    PluginManifest {
        id: "gb-palettes".into(),
        name: "Game Boy palettes".into(),
        description: "Colour palettes for Game Boy cores.".into(),
        tier: ExtensionTier::Native,
        matches: vec![MatchRule {
            device: DeviceKind::AnaloguePocket,
            any: vec![C::ListedPlatform("gb".into())],
            none: vec![],
        }],
        views: vec![ViewManifest {
            on_platform_page: true,
            ..crate::core_view("palettes", "Palettes", 5)
        }],
        sections: vec![crate::core_section(
            "palettes",
            "Palettes",
            "palette",
            20,
            &["palettes"],
        )],
        fallback: false,
        playlist_limits: Vec::new(),
        providers: Vec::new(),
        library: None,
    }
}

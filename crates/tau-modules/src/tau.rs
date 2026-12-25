//! Tau: music library, playlists, meters, equaliser and appearance.

use tau_engine::{
    device::DeviceKind,
    plugin::{ExtensionTier, MatchClause as C, MatchRule, PluginManifest, ViewManifest},
};

pub(crate) fn manifest() -> PluginManifest {
    PluginManifest {
        id: "tau".into(),
        name: "Tau".into(),
        description: "Music library, playlists, meters, equaliser and appearance for Tau cores."
            .into(),
        tier: ExtensionTier::Native,
        matches: vec![MatchRule {
            device: DeviceKind::AnaloguePocket,
            any: vec![
                C::LibraryCapable,
                C::IdWord("tau".into()),
                C::IdWord("alfatreze.tau".into()),
                C::Platform("tau".into()),
            ],
            // Another core by the same author: it shows photos and has no music.
            none: vec![C::IdWord("alfatreze.tau gallery".into())],
        }],
        views: vec![
            ViewManifest {
                default_tab: true,
                ..crate::core_view("music", "Music", 10)
            },
            crate::core_view("favorites", "Favorites", 15),
            crate::core_view("playlists", "Playlists", 20),
            crate::core_view("meters", "Meter Lab", 30),
            crate::core_view("halcyon", "Halcyon EQ", 40),
            crate::core_view("appearance", "Appearance", 50),
        ],
        sections: vec![crate::core_section(
            "music",
            "Music",
            "music-notes",
            10,
            &[
                "music",
                "favorites",
                "playlists",
                "meters",
                "halcyon",
                "appearance",
            ],
        )],
        fallback: false,
        playlist_limits: Vec::new(),
        providers: Vec::new(),
        library: None,
    }
}

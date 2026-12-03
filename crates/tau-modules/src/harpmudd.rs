//! HarpMudd's Mp3Player: music sync and playlist export.

use tau_engine::{
    device::DeviceKind,
    plugin::{ExtensionTier, MatchClause as C, MatchRule, PluginManifest, ViewManifest},
};

pub(crate) fn manifest() -> PluginManifest {
    PluginManifest {
        id: "harpmudd".into(),
        name: "HarpMudd Mp3Player".into(),
        description: "Music sync and playlist export for HarpMudd's Mp3Player.".into(),
        tier: ExtensionTier::Native,
        matches: vec![MatchRule {
            device: DeviceKind::AnaloguePocket,
            any: vec![
                C::IdPrefix("harpmudd.mp3player".into()),
                C::Platform("mp3player".into()),
                C::AuthorWithPlaylist("harpmudd".into()),
            ],
            none: vec![C::LibraryCapable],
        }],
        views: vec![ViewManifest {
            default_tab: true,
            ..crate::core_view("music", "Music", 10)
        }],
        sections: vec![crate::core_section(
            "music",
            "Music",
            "music-notes",
            10,
            &["music"],
        )],
        providers: Vec::new(),
        library: None,
    }
}

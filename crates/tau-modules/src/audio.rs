//! The fallback for any core that plays audio and has no music plugin of its own: plain music sending (D-040).

use tau_engine::{
    device::DeviceKind,
    plugin::{ExtensionTier, MatchClause as C, MatchRule, PluginManifest, ViewManifest},
};

pub(crate) fn manifest() -> PluginManifest {
    PluginManifest {
        id: "audio".into(),
        name: "Other music players".into(),
        description: "Music sending for any core whose files say it plays audio.".into(),
        tier: ExtensionTier::Native,
        matches: vec![MatchRule {
            device: DeviceKind::AnaloguePocket,
            any: vec![C::PlaysAudio],
            none: vec![],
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
        library: None,
        fallback: true,
        playlist_limits: Vec::new(),
        providers: Vec::new(),
    }
}

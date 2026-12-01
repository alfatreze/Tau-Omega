//! First-party native core plugin modules (`D-027`, `D-028`).
//!
//! Each descriptor pairs a Tier-N Rust plugin module with ordered UI tabs surfaced
//! ahead of generic `Files` inside Core Details.

use tau_engine::plugin::{CoreExtensionTabManifest, CoreModuleDescriptor, ExtensionTier};

/// Canonical priority ceiling for core-specific tabs ahead of generic `Files` (100+).
pub const FILES_TAB_PRIORITY: i32 = 100;

/// Returns built-in Tier-N first-party core modules in deterministic display order.
pub fn builtin_modules() -> Vec<CoreModuleDescriptor> {
    vec![
        CoreModuleDescriptor {
            id: "tau.music".into(),
            name: "Music".into(),
            description:
                "Manage albums, tracks, replay gain, and library indexes on compatible cores."
                    .into(),
            tier: ExtensionTier::Native,
            tabs: vec![CoreExtensionTabManifest {
                id: "music".into(),
                label: "Music".into(),
                icon: "music-notes".into(),
                order_before_files: 10,
                requires_music_core: true,
            }],
        },
        CoreModuleDescriptor {
            id: "tau.playlists".into(),
            name: "Playlists".into(),
            description: "Create, reorder, import, and export named playlists per core.".into(),
            tier: ExtensionTier::Native,
            tabs: vec![CoreExtensionTabManifest {
                id: "playlists".into(),
                label: "Playlists".into(),
                icon: "list-bullets".into(),
                order_before_files: 20,
                requires_music_core: true,
            }],
        },
        CoreModuleDescriptor {
            id: "tau.meter-lab".into(),
            name: "Meter Lab".into(),
            description: "Compose, verify, and install custom visualizer meters and presets."
                .into(),
            tier: ExtensionTier::Native,
            tabs: vec![CoreExtensionTabManifest {
                id: "meters".into(),
                label: "Meter Lab".into(),
                icon: "sliders-horizontal".into(),
                order_before_files: 30,
                requires_music_core: true,
            }],
        },
        CoreModuleDescriptor {
            id: "tau.halcyon-eq".into(),
            name: "Halcyon EQ".into(),
            description: "Edit 6-band EQ controls and import AutoEQ / APO parametric profiles."
                .into(),
            tier: ExtensionTier::Native,
            tabs: vec![CoreExtensionTabManifest {
                id: "halcyon".into(),
                label: "Halcyon EQ".into(),
                icon: "sliders-horizontal".into(),
                order_before_files: 40,
                requires_music_core: true,
            }],
        },
        CoreModuleDescriptor {
            id: "tau.appearance".into(),
            name: "Appearance".into(),
            description: "Customize themes and hardware palette presets for compatible cores."
                .into(),
            tier: ExtensionTier::Native,
            tabs: vec![CoreExtensionTabManifest {
                id: "appearance".into(),
                label: "Appearance".into(),
                icon: "palette".into(),
                order_before_files: 50,
                requires_music_core: true,
            }],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_module_tabs_order_ahead_of_files() {
        let mods = builtin_modules();
        assert_eq!(mods.len(), 5);
        let mut last = 0;
        for m in mods {
            assert_eq!(m.tier, ExtensionTier::Native);
            for t in m.tabs {
                assert!(t.order_before_files < FILES_TAB_PRIORITY);
                assert!(t.order_before_files > last);
                last = t.order_before_files;
            }
        }
    }
}

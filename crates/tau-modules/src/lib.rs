//! The compiled-in core plugins (D-033). Each file declares one plugin's manifest; the screens and code behind it live
//! in Omega and are found by the ids used here.

mod gb_palettes;
mod harpmudd;
mod spectrumdeck;
mod tau;

use tau_engine::plugin::{
    MatchSubject, PluginManifest, SectionManifest, SectionPlacement, ViewManifest, ViewNeed,
};

/// Returns every built-in plugin in display order.
pub fn plugins() -> Vec<PluginManifest> {
    vec![
        tau::manifest(),
        harpmudd::manifest(),
        gb_palettes::manifest(),
        spectrumdeck::manifest(),
    ]
}

/// Ids of the plugins that belong to a core, in display order.
pub fn matching(subject: &MatchSubject<'_>) -> Vec<String> {
    plugins()
        .into_iter()
        .filter(|p| p.matches(subject))
        .map(|p| p.id)
        .collect()
}

/// A view that lives on the pages of matching cores.
fn core_view(id: &str, label: &str, order: u32) -> ViewManifest {
    ViewManifest {
        id: id.into(),
        label: label.into(),
        needs: ViewNeed::MatchingCore,
        order,
        default_tab: false,
        on_platform_page: false,
    }
}

/// A section shown on the core page unless the user moves it.
fn core_section(id: &str, label: &str, icon: &str, order: u32, views: &[&str]) -> SectionManifest {
    SectionManifest {
        id: id.into(),
        label: label.into(),
        icon: icon.into(),
        order,
        views: views.iter().map(|v| (*v).to_string()).collect(),
        default_placement: SectionPlacement::CorePage,
        core_page: true,
    }
}

//! The compiled-in core plugins (D-033). Each file declares one plugin's manifest; the screens and code behind it live
//! in Omega and are found by the ids used here.

mod gb_palettes;
mod harpmudd;
mod spectrumdeck;
mod tau;

use tau_engine::{
    backend::LibraryBackend,
    plugin::{
        MatchSubject, PluginManifest, SectionManifest, SectionPlacement, ViewManifest, ViewNeed,
    },
};

/// A plugin as compiled in: what it declares and, when it keeps a library, the code that understands that library.
type Entry = (PluginManifest, Option<&'static dyn LibraryBackend>);

/// The one list a new plugin is added to.
fn registry() -> Vec<Entry> {
    vec![
        (tau::manifest(), None),
        (harpmudd::manifest(), None),
        (gb_palettes::manifest(), None),
        (
            spectrumdeck::manifest(),
            Some(&tau_spectrum::SpectrumLibrary),
        ),
    ]
}

/// Returns every built-in plugin in display order.
pub fn plugins() -> Vec<PluginManifest> {
    registry()
        .into_iter()
        .map(|(manifest, _)| manifest)
        .collect()
}

/// A plugin by id, with the code behind its library.
pub fn plugin(id: &str) -> Option<Entry> {
    registry()
        .into_iter()
        .find(|(manifest, _)| manifest.id == id)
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

#[cfg(test)]
mod registry_tests {
    use super::*;

    #[test]
    fn every_library_has_its_code_and_a_view_to_show_it() {
        for (manifest, backend) in registry() {
            assert_eq!(
                manifest.library.is_some(),
                backend.is_some(),
                "{}",
                manifest.id
            );
            let (Some(library), Some(backend)) = (manifest.library, backend) else {
                continue;
            };
            assert!(
                manifest.views.iter().any(|v| v.id == library.view),
                "{}",
                manifest.id
            );
            assert!(
                backend.library_files().contains(&backend.index_file()),
                "{}",
                manifest.id
            );
            for converter in &library.converters {
                assert!(
                    backend.convert(&converter.id, b"").is_some(),
                    "{}",
                    converter.id
                );
            }
        }
    }
}

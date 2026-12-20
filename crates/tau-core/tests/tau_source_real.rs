//! A real Tau Alpha release zip (read from the sibling repository, read-only) passes the marketplace vetting; skipped when absent.
use std::path::Path;
use tau_core::core_package::{Limits, vet_zip};

#[test]
fn real_tau_alpha_release_zips_pass_the_marketplace_vetting() {
    let dir = Path::new("../../../tau-alpha/release");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut checked = 0;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".zip")
            || !(name.starts_with("alfatreze.TAU_Preview_")
                || name.starts_with("alfatreze.TAU_0.8.")
                || name.starts_with("alfatreze.TAU_Diagnostics_0.8."))
        {
            continue;
        }
        let stem = name.split("_0.").next().unwrap().replace('_', " ");
        vet_zip(&e.path(), &stem, Limits::default())
            .unwrap_or_else(|err| panic!("{name}: {}", err.message));
        // The metadata the marketplace card shows comes from the package itself.
        let vetted = vet_zip(&e.path(), &stem, Limits::default()).unwrap();
        let preview = tau_core::core_preview::preview(&e.path(), &vetted).unwrap();
        let platform = &preview.platforms[0];
        // v0.7.5 renamed the category (Tau Alpha 030): both spellings are right, by release.
        assert!(
            matches!(platform.category.as_str(), "Media Players" | "Media"),
            "{name}: {}",
            platform.category
        );
        assert_eq!(platform.manufacturer, "alfatreze", "{name}");
        assert_eq!(platform.year, 2026, "{name}");
        assert_eq!(preview.firmware_required, "1.1", "{name}");
        // Package inspection / planning must ignore root LICENSE and NOTICE.md (v0.8.0+).
        let manifest = tau_core::package::inspect(&e.path()).unwrap();
        assert!(
            !manifest
                .entries
                .iter()
                .any(|entry| entry.path == "LICENSE" || entry.path == "NOTICE.md"),
            "{name}: root LICENSE/NOTICE.md must not be installed to the card"
        );
        if name.starts_with("alfatreze.TAU_0.8.") {
            assert_eq!(platform.name, "Tau Alpha - Music Player", "{name}");
        }
        checked += 1;
    }
    let compat_path = dir.join("tau-compat.json");
    if compat_path.is_file() {
        let doc = tau_core::compat::parse_compat(&std::fs::read(&compat_path).unwrap()).unwrap();
        assert!(
            tau_core::compat::requirements_unmet(&doc, env!("CARGO_PKG_VERSION")).is_empty(),
            "current Omega must satisfy v0.8.0 tau-compat.json requirements"
        );
    }
    eprintln!("vetted {checked} real Tau zips");
}

//! Comparing the cores installed on a card with the catalog: which have a newer release, which are unknown.
//! Pure logic. Tau's own cores are left to the Tau update path (`release_check`) and reported as [`Status::Excluded`].

use crate::{
    card::Core,
    catalog::Catalog,
    core_version::{Verdict, compare},
};

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Status {
    UpToDate,
    UpdateAvailable,
    /// The card has a newer version than the catalog lists.
    NewerThanCatalog,
    /// Same text expected but the versions cannot be ordered with confidence.
    Unknown,
    NotInCatalog,
    /// The catalog lists a replacement under a new id; the old core stays until the user removes it.
    ReplacedBy(String),
    /// Handled elsewhere (Tau's own cores).
    Excluded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CoreStatus {
    pub id: String,
    pub installed_version: String,
    /// The catalog's newest version (of this core, or of its replacement), empty when not listed.
    pub latest_version: String,
    pub release_date: String,
    pub status: Status,
    /// For a manually added core with a GitHub source: the address of the newest release (opens the manual-add sheet). `None` for catalog cores.
    #[cfg_attr(feature = "serde", serde(default))]
    pub manual_url: Option<String>,
}

/// Tau Alpha's cores use their own release channels: `alfatreze.TAU` alone, or followed by a channel word or a number
/// (`alfatreze.TAU DEV 266`, `alfatreze.TAU_Preview`). Another core of the same family, such as `alfatreze.Tau Gallery`, is an
/// ordinary core with its own repository, releases and pictures. This is the only test for it: do not compare the start of an id.
pub fn is_tau_core(id: &str) -> bool {
    let l = id.to_ascii_lowercase();
    let Some(rest) = l.strip_prefix("alfatreze.tau") else {
        return false;
    };
    if rest.is_empty() {
        return true;
    }
    if !rest.starts_with([' ', '_']) {
        return false;
    }
    let word = rest
        .split([' ', '_'])
        .find(|w| !w.is_empty())
        .unwrap_or_default();
    matches!(
        word,
        "dev" | "preview" | "diagnostic" | "diagnostics" | "experimental"
    ) || word.starts_with(|c: char| c.is_ascii_digit())
}

/// The Tau cores a release supersedes, for manifests that do not say (the v0.6.0 and v0.6.1 manifests carry `replaces: []`, and the changelog
/// only says "remove them"): from v0.6.0 to before v0.7.0 Stable `alfatreze.TAU` replaces the Diagnostics cores and the Preview cores (v0.7.0 ships the Diagnostics core again, optional: no fallback from there); from v0.6.0-preview.2 the
/// Preview core replaces only its own Diagnostics core, never the Stable one. A manifest that lists `replaces` always wins over this.
pub fn builtin_replaces(core_id: &str, version: &str) -> &'static [&'static str] {
    use crate::core_version::{Verdict, compare};
    let at_least = |floor: &str| matches!(compare(floor, version), Verdict::Same | Verdict::Newer);
    // From v0.7.0 the Diagnostics core is an optional second core that ships beside the normal one (Tau Alpha interop 004, F-014), so a
    // normal core no longer supersedes it: manifests of v0.7.0 and later are the only authority (`0.7.0-0` sorts before every 0.7.0 pre-release).
    if compare(version, "0.7.0-0") != Verdict::Newer {
        return &[];
    }
    if core_id.eq_ignore_ascii_case("alfatreze.TAU") && at_least("0.6.0") {
        &[
            "alfatreze.TAU_DIAGNOSTIC",
            "alfatreze.TAU Diagnostics",
            "alfatreze.TAU Preview",
            "alfatreze.TAU Preview Diagnostics",
        ]
    } else if core_id.eq_ignore_ascii_case("alfatreze.TAU Preview") && at_least("0.6.0-preview.2") {
        &["alfatreze.TAU Preview Diagnostics"]
    } else {
        &[]
    }
}

/// The files a Tau core's own build ships in `Assets/<platform>/<core id>/`: the firmware, its cold image, the loading screen and the
/// meter packs (`tau-packs.bin`, data slot 9, core-specific and optional). They belong to the release that was installed: Omega never
/// deletes, replaces or merges them by itself (Tau Alpha's rule for `tau-packs.bin`), and the file tools refuse them.
pub fn is_build_bound_file(core_id: &str, name: &str) -> bool {
    is_tau_core(core_id)
        && [
            "tau.rom",
            "tau-cold.bin",
            "tau-loading.bin",
            "tau-packs.bin",
        ]
        .iter()
        .any(|f| f.eq_ignore_ascii_case(name))
}

pub fn check(installed: &[Core], catalog: &Catalog) -> Vec<CoreStatus> {
    installed
        .iter()
        .map(|core| {
            let mk = |latest: &str, date: &str, status| CoreStatus {
                id: core.id.clone(),
                installed_version: core.version.clone(),
                latest_version: latest.to_string(),
                release_date: date.to_string(),
                status,
                manual_url: None,
            };
            if is_tau_core(&core.id) {
                return mk("", "", Status::Excluded);
            }
            if let Some(c) = catalog.find(&core.id) {
                let status = if c.version.is_empty() {
                    Status::Unknown
                } else {
                    match compare(&core.version, &c.version) {
                        Verdict::Newer => Status::UpdateAvailable,
                        Verdict::Same => Status::UpToDate,
                        Verdict::Older => Status::NewerThanCatalog,
                        Verdict::Unknown => Status::Unknown,
                    }
                };
                return mk(&c.version, &c.release_date, status);
            }
            match catalog
                .cores
                .iter()
                .find(|c| c.replaces.iter().any(|r| r.eq_ignore_ascii_case(&core.id)))
            {
                Some(c) => mk(
                    &c.version,
                    &c.release_date,
                    Status::ReplacedBy(c.id.clone()),
                ),
                None => mk("", "", Status::NotInCatalog),
            }
        })
        .collect()
}

/// A newest release found for a manually added core (the Library does not know it): its version (the release tag), date and the address that opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualRelease {
    pub core_id: String,
    pub version: String,
    pub date: String,
    pub url: String,
}

/// Folds the releases of manually added cores into the catalog verdicts: a core the Library does not list is compared with its repository's newest
/// release (same conservative version rule). A core the Library does list keeps the Library's verdict.
pub fn apply_manual(rows: &mut [CoreStatus], found: &[ManualRelease]) {
    for f in found {
        let Some(row) = rows
            .iter_mut()
            .find(|r| r.id.eq_ignore_ascii_case(&f.core_id) && r.status == Status::NotInCatalog)
        else {
            continue;
        };
        row.status = match compare(&row.installed_version, &f.version) {
            Verdict::Newer => Status::UpdateAvailable,
            Verdict::Same => Status::UpToDate,
            Verdict::Older => Status::NewerThanCatalog,
            Verdict::Unknown => Status::Unknown,
        };
        row.latest_version = f.version.trim_start_matches(['v', 'V']).to_string();
        row.release_date = f.date.clone();
        row.manual_url = Some(f.url.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    fn core(id: &str, version: &str) -> Core {
        Core {
            id: id.to_string(),
            author: id.split('.').next().unwrap_or_default().to_string(),
            shortname: String::new(),
            version: version.to_string(),
            platform: String::new(),
            platforms: Vec::new(),
            media_platform: String::new(),
            library_capable: false,
            audio_formats: Vec::new(),
            playlist: None,
            index_status: crate::card::IndexStatus::NoIndex,
            platform_category: None,
        }
    }

    fn cat() -> Catalog {
        let release = |v: &str, d: &str| {
            format!(
                r#"{{"download_url":"https://github.com/x/y/releases/download/{v}/z.zip","core":{{"metadata":{{"platform_ids":["p"],"version":"{v}","date_release":"{d}"}}}}}}"#
            )
        };
        let entry = |id: &str, owner: &str, releases: &str, updaters: &str| {
            format!(
                r#"{{"id":"{id}","repository":{{"platform":"github","owner":"{owner}","name":"y"}},"releases":[{releases}]{updaters}}}"#
            )
        };
        // `updaters` lives inside the release in v3; build the replacement entry by hand.
        let new_core = r#"{"id":"a.New","repository":{"platform":"github","owner":"a","name":"n"},"releases":[{"download_url":"https://github.com/a/n/releases/download/2.0/z.zip","core":{"metadata":{"platform_ids":["p"],"version":"2.0","date_release":"2026-02-01"}},"updaters":{"previous":[{"shortname":"Old","author":"a"}]}}]}"#;
        let json = format!(
            r#"{{"data":[{new_core},{},{},{}]}}"#,
            entry("b.Same", "b", &release("1.0", "2025-01-01"), ""),
            entry("c.Odd", "c", &release("final", "2025-01-01"), ""),
            entry("d.None", "d", "", "")
        );
        catalog::parse(json.as_bytes(), br#"{"data":[]}"#).unwrap()
    }

    #[test]
    fn verdicts() {
        let installed = [
            core("a.New", "1.5"),
            core("b.same", "1.0"),
            core("b.Same ", "9.9"),
            core("c.Odd", "1.0"),
            core("d.None", "1.0"),
            core("a.Old", "1.0"),
            core("zz.Unknown", "1.0"),
            core("alfatreze.TAU Preview", "0.6.0-preview.1"),
        ];
        let s: Vec<Status> = check(&installed, &cat())
            .into_iter()
            .map(|c| c.status)
            .collect();
        assert_eq!(
            s,
            [
                Status::UpdateAvailable,
                Status::UpToDate,
                Status::NotInCatalog,
                Status::Unknown,
                Status::Unknown,
                Status::ReplacedBy("a.New".into()),
                Status::NotInCatalog,
                Status::Excluded,
            ]
        );
        assert_eq!(
            check(&[core("b.Same", "9.9")], &cat())[0].status,
            Status::NewerThanCatalog
        );
    }

    #[test]
    fn tau_detection() {
        for id in [
            "alfatreze.TAU",
            "alfatreze.TAU Preview",
            "alfatreze.TAU_DEV_105",
            "alfatreze.TAU DEV 111",
            "alfatreze.TAU Preview Diagnostics",
            "alfatreze.TAU_DIAGNOSTIC",
        ] {
            assert!(is_tau_core(id), "{id}");
        }
        for id in [
            "alfatreze.Tau Gallery",
            "alfatreze.Tau Gallery DEV 001",
            "alfatreze.Tauntaun",
            "agg23.NES",
        ] {
            assert!(!is_tau_core(id), "{id}");
        }
    }

    #[test]
    fn a_manually_added_core_is_compared_with_its_repository() {
        let mut rows = check(
            &[
                core("m1.Mine", "1.0.0"),
                core("m2.Same", "2.0"),
                core("m3.Odd", "weird"),
                core("b.Same", "1.0"),
            ],
            &cat(),
        );
        let rel = |id: &str, v: &str| ManualRelease {
            core_id: id.into(),
            version: v.into(),
            date: "2026-10-01".into(),
            url: format!("https://github.com/o/{id}/releases/tag/{v}"),
        };
        apply_manual(
            &mut rows,
            &[
                rel("M1.mine", "v1.1.0"),
                rel("m2.Same", "2.0"),
                rel("m3.Odd", "v3"),
                rel("b.Same", "9.9"),
            ],
        );
        let by = |id: &str| rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(
            (
                by("m1.Mine").status.clone(),
                by("m1.Mine").latest_version.as_str()
            ),
            (Status::UpdateAvailable, "1.1.0")
        );
        assert!(
            by("m1.Mine")
                .manual_url
                .as_deref()
                .unwrap()
                .ends_with("/v1.1.0")
        );
        assert_eq!(by("m2.Same").status, Status::UpToDate);
        assert_eq!(by("m3.Odd").status, Status::Unknown);
        // a core the Library lists keeps the Library's verdict and gets no manual address
        assert!(by("b.Same").manual_url.is_none());
    }
}

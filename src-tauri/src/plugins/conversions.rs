//! Running a plugin's converters (D-036). Outputs go in Omega's own folder and are listed as further files of the same
//! game; the user's files are only read.

use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use tau_engine::{
    backend::ConvertedFile,
    identity,
    library_source::VaultItemRecord,
    variants::{ConversionSettings, PluginConversion, PluginLibrary, PluginRelease},
};
use tau_host::HostStore;

use super::{Plugin, failed};
use crate::TauError;

/// The library source that stands for Omega's own conversions folder.
pub(super) const SOURCE: &str = "omega:conversions";

/// Files already found to need no conversion, so they are read once while Omega runs.
fn unneeded() -> MutexGuard<'static, BTreeSet<(String, String)>> {
    static FOUND: Mutex<BTreeSet<(String, String)>> = Mutex::new(BTreeSet::new());
    FOUND.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file_stem(rel: &str) -> &str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Converts every file that wants it and has not been converted yet. Returns what failed.
pub(super) fn run(
    store: &HostStore,
    plugin: &Plugin,
    library: &mut PluginLibrary,
    items: &[VaultItemRecord],
    converted: &Path,
    settings: &ConversionSettings,
) -> Result<Vec<String>, TauError> {
    let mut problems = Vec::new();
    if !settings.auto {
        return Ok(problems);
    }
    let sources = store.library_source_list().map_err(failed)?;
    let done: BTreeSet<(String, String)> = library
        .conversions
        .iter()
        .map(|c| (c.input_sha256.clone(), c.converter_id.clone()))
        .collect();
    let mut work = Vec::new();
    for release in &library.releases {
        for offered in plugin
            .library
            .converters
            .iter()
            .filter(|c| settings.wants(c))
        {
            let here = items.iter().any(|i| {
                i.source_id == release.source_id
                    && i.rel_path == release.rel_path
                    && i.raw_sha256.as_deref() == Some(release.sha256.as_str())
            });
            if here
                && offered.from == release.format
                && !done.contains(&(release.sha256.clone(), offered.id.clone()))
            {
                work.push((release.clone(), offered.clone()));
            }
        }
    }
    for (input, offered) in work {
        let Some(location) = sources
            .iter()
            .find(|s| s.id == input.source_id)
            .map(|s| &s.location)
        else {
            continue;
        };
        let key = (input.sha256.clone(), offered.id.clone());
        if unneeded().contains(&key) {
            continue;
        }
        let made = (|| -> Result<Option<ConvertedFile>, String> {
            if input.bytes > plugin.backend.max_input_bytes() {
                return Err("file too large to convert".into());
            }
            let bytes =
                fs::read(Path::new(location).join(&input.rel_path)).map_err(|e| e.to_string())?;
            if identity::compute_identity(&bytes, None).raw_sha256 != input.sha256 {
                return Err("the file has changed; scan the folder again".into());
            }
            plugin
                .backend
                .convert(&offered.id, &bytes)
                .unwrap_or_else(|| Err(format!("no converter {}", offered.id)))
        })();
        let output = match made {
            Ok(Some(output)) => output,
            Ok(None) => {
                unneeded().insert(key);
                continue;
            }
            Err(problem) => {
                problems.push(format!("{}: {problem}", input.rel_path));
                continue;
            }
        };
        let sha256 = identity::compute_identity(&output.bytes, None).raw_sha256;
        let rel_path = format!(
            "{}/{}.{}",
            &sha256[..16],
            file_stem(&input.rel_path),
            output.extension
        );
        let path = converted.join(&rel_path);
        fs::create_dir_all(path.parent().unwrap_or(converted))?;
        fs::write(&path, &output.bytes)?;
        let release = PluginRelease {
            sha256: sha256.clone(),
            game_id: input.game_id.clone(),
            source_id: SOURCE.into(),
            rel_path,
            format: output.extension.clone(),
            label: format!("Converted from {}", offered.from.to_ascii_uppercase()),
            bytes: output.bytes.len() as u64,
        };
        let record = PluginConversion {
            output_sha256: sha256.clone(),
            input_sha256: input.sha256.clone(),
            converter_id: offered.id.clone(),
            fidelity: output.fidelity.clone(),
            created_at_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64),
        };
        // The same result may already be one of the user's files, which then stays as it is.
        if library.releases.iter().all(|r| r.sha256 != sha256) {
            store
                .plugin_library_add_conversion(&plugin.id, &release, &record)
                .map_err(failed)?;
            library.releases.push(release);
            library.conversions.push(record);
        }
    }
    Ok(problems)
}

/// Omega's converted files that are still where it put them, in the shape the library view reads.
pub(super) fn present(library: &PluginLibrary, converted: &Path) -> Vec<VaultItemRecord> {
    library
        .releases
        .iter()
        .filter(|r| r.source_id == SOURCE && converted.join(&r.rel_path).is_file())
        .map(|r| VaultItemRecord {
            source_id: r.source_id.clone(),
            rel_path: r.rel_path.clone(),
            platform_id: None,
            title: r.label.clone(),
            canonical_title: None,
            region: None,
            bytes: r.bytes,
            hash_method: None,
            raw_crc32: None,
            raw_sha256: Some(r.sha256.clone()),
            normalized_crc32: None,
            normalized_sha256: None,
            dat_verified: false,
            updated_at_unix: 0,
            internal_id: None,
            internal_title: None,
            parent_rel_path: None,
            mod_label: None,
            is_recognized: true,
            system_file: false,
        })
        .collect()
}

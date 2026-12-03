//! Fetching game databases (D-041) from `libretro-database` on GitHub. Only the list's own name is in a request.

use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{ErrorCode, TauError};
use tau_core::game_art::{self, LIBRETRO_DB_BASE_URL};
use tau_engine::{enricher::DatabaseConsent, gamedb::DbFile};

/// The largest list is about 20 MB.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub fn url(file: &DbFile) -> String {
    format!(
        "{LIBRETRO_DB_BASE_URL}/{}/{}.dat",
        file.set.folder(),
        game_art::percent_encode_segment(file.name)
    )
}

/// Where a list is kept once downloaded.
pub fn cache_path(cache_dir: &Path, file: &DbFile) -> PathBuf {
    cache_dir
        .join("gamedb")
        .join(file.set.folder())
        .join(format!("{}.dat", file.name))
}

fn failed(file: &DbFile, why: impl std::fmt::Display) -> TauError {
    TauError {
        code: ErrorCode::Io,
        message: format!(
            "Could not download {} ({}): {why}",
            file.name,
            file.set.label()
        ),
    }
}

/// Keeps a downloaded list, refusing anything that is not one: an error page must not stand in for a database.
pub fn keep(cache_dir: &Path, file: &DbFile, bytes: &[u8]) -> Result<PathBuf, TauError> {
    if !bytes.starts_with(b"clrmamepro") {
        return Err(failed(file, "the answer is not a game database"));
    }
    let path = cache_path(cache_dir, file);
    let folder = path.parent().ok_or_else(|| failed(file, "no folder"))?;
    fs::create_dir_all(folder).map_err(|e| failed(file, e))?;
    let part = path.with_extension("part");
    fs::File::create(&part)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&part, &path))
        .map_err(|e| failed(file, e))?;
    Ok(path)
}

pub fn download(
    _consent: DatabaseConsent,
    cache_dir: &Path,
    file: &DbFile,
) -> Result<PathBuf, TauError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let bytes = agent
        .get(url(file))
        .header("User-Agent", "tau-omega")
        .call()
        .map_err(|e| failed(file, e))?
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| failed(file, e))?;
    keep(cache_dir, file, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::{gamedb, staging::ApprovedTempRoot};

    #[test]
    fn a_list_is_asked_for_by_name_and_only_a_real_one_is_kept() {
        let file = gamedb::files_for("amstrad").next().unwrap();
        assert!(url(file).ends_with("/metadat/tosec/Amstrad%20-%20CPC.dat"));
        let root = ApprovedTempRoot::new_in_system_temp("gamedb").unwrap();
        assert!(keep(root.path(), file, b"<html>no</html>").is_err());
        assert!(!cache_path(root.path(), file).exists());
        let path = keep(root.path(), file, b"clrmamepro (\n)\n").unwrap();
        assert_eq!(path, cache_path(root.path(), file));
        assert!(path.is_file());
    }
}

//! Putting a file into a library folder without ever replacing another one. A copy is written under a temporary name,
//! read back, and only then given its name.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use tau_engine::{identity::compute_identity, offline_intent::sha256_file_if_exists};

/// Where a file ended up in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub name: String,
    /// False when a file with these contents was there already, so nothing was written.
    pub written: bool,
    pub sha256: String,
    pub bytes: u64,
}

fn digest(path: &Path) -> io::Result<(u64, String)> {
    match sha256_file_if_exists(path) {
        (true, bytes, Some(sha)) => Ok((bytes, sha)),
        _ => Err(io::Error::other(format!(
            "Could not read {}.",
            path.display()
        ))),
    }
}

/// `name (2).ext`, `name (3).ext`, …
pub fn numbered(name: &str, n: u32) -> String {
    if n < 2 {
        return name.to_string();
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{name} ({n})"),
    }
}

/// The name a file with these contents gets in a folder: the first that is free or already holds exactly them.
/// `true` means it is already there.
pub fn name_in(folder: &Path, name: &str, sha256: &str) -> (String, bool) {
    let mut n = 1;
    loop {
        let candidate = numbered(name, n);
        let path = folder.join(&candidate);
        if fs::symlink_metadata(&path).is_err() {
            return (candidate, false);
        }
        if sha256_file_if_exists(&path).2.as_deref() == Some(sha256) {
            return (candidate, true);
        }
        n += 1;
    }
}

/// Gives a finished temporary file its name, failing rather than replacing anything.
fn publish(temp: &Path, dest: &Path) -> io::Result<()> {
    match fs::hard_link(temp, dest) {
        Ok(()) => fs::remove_file(temp),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        // Disks without hard links (FAT, exFAT, some network shares).
        Err(_) if fs::symlink_metadata(dest).is_err() => fs::rename(temp, dest),
        Err(e) => Err(e),
    }
}

/// Writes a copy of `source` beside `dest` under a temporary name and reads it back. The caller gives it its name.
fn staged_beside(source: &Path, dest: &Path, sha256: &str) -> io::Result<PathBuf> {
    let folder = dest.parent().ok_or_else(|| io::Error::other("no folder"))?;
    fs::create_dir_all(folder)?;
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    // Short, so a long file name still fits, and the same every time, so a retry reuses what an interrupted copy left.
    let tag = compute_identity(name.as_bytes(), None).raw_crc32;
    let temp = folder.join(format!(".tau-omega-{tag}.tmp"));
    let written = (|| {
        let mut from = fs::File::open(source)?;
        let mut to = fs::File::create(&temp)?;
        io::copy(&mut from, &mut to)?;
        to.sync_all()?;
        if digest(&temp)?.1 != sha256 {
            return Err(io::Error::other(
                "The copy did not read back as the original.",
            ));
        }
        Ok(())
    })();
    match written {
        Ok(()) => Ok(temp),
        Err(e) => {
            let _ = fs::remove_file(&temp);
            Err(e)
        }
    }
}

/// Puts `source` at exactly `dest`, taking the place of a file already there only once the new one is complete. Until
/// then the old file is untouched, so an interrupted copy never leaves half a file under the real name. The caller
/// has backed up what it replaces. Returns the bytes written.
pub fn copy_over(source: &Path, dest: &Path, sha256: &str) -> io::Result<u64> {
    let temp = staged_beside(source, dest, sha256)?;
    let bytes = fs::metadata(&temp)?.len();
    if let Err(e) = fs::rename(&temp, dest) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    Ok(bytes)
}

/// Whether both paths name one existing file, also when they differ only in capitals on a disk that ignores them.
pub fn same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// Replaces `current` by `source` under the name `dest`, keeping the old file at `archive`. The new file is complete
/// before the old one moves, and the old one is put back if the last step fails. Refuses when `dest` is another file.
pub fn replace_keeping(
    source: &Path,
    current: &Path,
    dest: &Path,
    archive: &Path,
) -> io::Result<()> {
    if fs::symlink_metadata(dest).is_ok() && !same_file(current, dest) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists.", dest.display()),
        ));
    }
    if let Some(folder) = archive.parent() {
        fs::create_dir_all(folder)?;
    }
    let sha256 = digest(source)?.1;
    let temp = staged_beside(source, dest, &sha256)?;
    if let Err(e) = fs::rename(current, archive) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    if let Err(e) = publish(&temp, dest) {
        let _ = fs::remove_file(&temp);
        fs::rename(archive, current)?;
        return Err(e);
    }
    Ok(())
}

/// Copies `source` into `folder` under `name`, or a numbered form of it. The source is only read.
pub fn copy_into(source: &Path, folder: &Path, name: &str) -> io::Result<Placed> {
    let (bytes, sha256) = digest(source)?;
    fs::create_dir_all(folder)?;
    let (name, there) = name_in(folder, name, &sha256);
    if !there {
        let dest = folder.join(&name);
        let temp = staged_beside(source, &dest, &sha256)?;
        if let Err(e) = publish(&temp, &dest) {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
    }
    Ok(Placed {
        name,
        written: !there,
        sha256,
        bytes,
    })
}

/// Moves `source` into `folder`: a rename on the same disk, else a verified copy before the original is removed.
/// When the contents are there already the original is left alone.
pub fn move_into(source: &Path, folder: &Path, name: &str) -> io::Result<Placed> {
    let (bytes, sha256) = digest(source)?;
    fs::create_dir_all(folder)?;
    let (free, there) = name_in(folder, name, &sha256);
    if !there {
        let dest: PathBuf = folder.join(&free);
        if fs::hard_link(source, &dest).is_ok() {
            fs::remove_file(source)?;
            return Ok(Placed {
                name: free,
                written: true,
                sha256,
                bytes,
            });
        }
        let placed = copy_into(source, folder, name)?;
        fs::remove_file(source)?;
        return Ok(placed);
    }
    Ok(Placed {
        name: free,
        written: false,
        sha256,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::staging::ApprovedTempRoot;

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut all: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_name_that_differs_only_in_capitals_never_replaces_the_original() {
        let root = ApprovedTempRoot::new_in_system_temp("transfer").unwrap();
        let (new, folder) = (root.path().join("patched"), root.path().join("gba"));
        put(&new, "patched");
        put(&folder.join("game.gba"), "original");
        copy_into(&new, &folder, "GAME.GBA").unwrap();
        assert_eq!(
            fs::read_to_string(folder.join("game.gba")).unwrap(),
            "original"
        );
        assert_eq!(names(&folder).len(), 2);
    }

    #[test]
    fn a_failed_copy_over_leaves_the_old_file_whole() {
        let root = ApprovedTempRoot::new_in_system_temp("transfer").unwrap();
        let (new, card) = (root.path().join("new"), root.path().join("card"));
        let dest = card.join("Game.gb");
        put(&new, "new contents");
        put(&dest, "old contents");
        assert!(copy_over(&new, &dest, "not its fingerprint").is_err());
        assert_eq!(fs::read_to_string(&dest).unwrap(), "old contents");
        assert_eq!(names(&card), ["Game.gb"], "no temporary file is left");
        let sha = digest(&new).unwrap().1;
        assert_eq!(copy_over(&new, &dest, &sha).unwrap(), 12);
        assert_eq!(fs::read_to_string(&dest).unwrap(), "new contents");
        assert_eq!(names(&card), ["Game.gb"]);
    }

    #[test]
    fn replacing_a_mod_keeps_the_old_one_and_refuses_another_files_name() {
        let root = ApprovedTempRoot::new_in_system_temp("transfer").unwrap();
        let (new, folder) = (root.path().join("v2"), root.path().join("gba"));
        let (old, archive) = (folder.join("Mod.gba"), root.path().join("kept/Mod.gba"));
        put(&new, "v2");
        put(&old, "v1");
        put(&folder.join("Other.gba"), "other");
        let refused = replace_keeping(&new, &old, &folder.join("Other.gba"), &archive);
        assert_eq!(refused.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            fs::read_to_string(&old).unwrap(),
            "v1",
            "nothing moved before the check"
        );
        assert_eq!(names(&folder), ["Mod.gba", "Other.gba"]);

        replace_keeping(&new, &old, &old, &archive).unwrap();
        assert_eq!(fs::read_to_string(&old).unwrap(), "v2");
        assert_eq!(fs::read_to_string(&archive).unwrap(), "v1");
        let renamed = root.path().join("kept/again.gba");
        replace_keeping(&new, &old, &folder.join("Mod v2.gba"), &renamed).unwrap();
        assert_eq!(names(&folder), ["Mod v2.gba", "Other.gba"]);
    }

    #[test]
    fn a_file_is_never_replaced_and_the_same_contents_are_not_written_twice() {
        let root = ApprovedTempRoot::new_in_system_temp("transfer").unwrap();
        let (a, b) = (
            root.path().join("one/Game.gb"),
            root.path().join("two/Game.gb"),
        );
        put(&a, "first");
        put(&b, "second");
        let library = root.path().join("library/gb");
        assert_eq!(copy_into(&a, &library, "Game.gb").unwrap().name, "Game.gb");
        assert_eq!(
            copy_into(&b, &library, "Game.gb").unwrap().name,
            "Game (2).gb"
        );
        assert_eq!(
            fs::read_to_string(library.join("Game.gb")).unwrap(),
            "first"
        );
        let again = copy_into(&b, &library, "Game.gb").unwrap();
        assert!(!again.written && again.name == "Game (2).gb");
        // The file itself, "imported" onto itself.
        assert!(
            !copy_into(&library.join("Game.gb"), &library, "Game.gb")
                .unwrap()
                .written
        );
        assert_eq!(
            fs::read_dir(&library).unwrap().count(),
            2,
            "no temporary files left"
        );
    }

    #[test]
    fn a_move_removes_the_original_only_when_the_library_gained_it() {
        let root = ApprovedTempRoot::new_in_system_temp("transfer-move").unwrap();
        let library = root.path().join("library");
        let (a, b) = (root.path().join("in/a.gb"), root.path().join("in/b.gb"));
        put(&a, "same");
        put(&b, "same");
        assert!(move_into(&a, &library, "a.gb").unwrap().written);
        assert!(!a.exists());
        assert!(!move_into(&b, &library, "a.gb").unwrap().written);
        assert!(b.exists(), "already there: the original stays");
    }
}

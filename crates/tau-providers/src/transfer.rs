//! Putting a file into a library folder without ever replacing another one. A copy is written under a temporary name,
//! read back, and only then given its name.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use tau_engine::offline_intent::sha256_file_if_exists;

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

/// Copies `source` into `folder` under `name`, or a numbered form of it. The source is only read.
pub fn copy_into(source: &Path, folder: &Path, name: &str) -> io::Result<Placed> {
    let (bytes, sha256) = digest(source)?;
    fs::create_dir_all(folder)?;
    let (name, there) = name_in(folder, name, &sha256);
    if !there {
        let temp = folder.join(format!(".{name}.tau-omega-{}.tmp", std::process::id()));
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
            publish(&temp, &folder.join(&name))
        })();
        if let Err(e) = written {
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

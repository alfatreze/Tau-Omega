//! The files that make up one disc: a `.cue` or `.gdi` names its tracks, and without them it is of no use on a card.

use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Component, Path},
};
use tau_engine::{filetypes, intake};

/// A real one is a few kilobytes of text.
const MAX_DISC_FILE: u64 = 64 * 1024;

/// The names a `.cue`, `.gdi` or `.m3u` lists, as written. `None` when it cannot be one.
pub(crate) fn names_in(path: &Path, extension: &str, bytes: u64) -> Option<Vec<String>> {
    if bytes > MAX_DISC_FILE {
        return None;
    }
    let mut text = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX_DISC_FILE).read_to_end(&mut text))
        .ok()?;
    Some(intake::disc_references(
        extension,
        &String::from_utf8_lossy(&text),
    ))
}

/// A cue sheet that names only MP3 or FLAC files is an album, not a disc.
pub(crate) fn is_album<'a>(extension: &str, mut parts: impl Iterator<Item = &'a str>) -> bool {
    extension == "cue" && parts.all(|p| filetypes::is_playable_audio(&filetypes::extension_of(p)))
}

/// One file of a disc, beside the file that names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscPart {
    pub rel_path: String,
    pub bytes: u64,
}

/// The files `rel` (a `.cue` or `.gdi` under `root`) needs that are there. Paths that leave `root` are not followed.
pub fn parts_of(root: &Path, rel: &str) -> Vec<DiscPart> {
    parts_with(root, rel, &mut Folders::new())
}

/// The names in each folder looked at, so one is read once however many tracks and discs it holds.
type Folders = BTreeMap<String, Vec<String>>;

fn parts_with(root: &Path, rel: &str, folders: &mut Folders) -> Vec<DiscPart> {
    let extension = filetypes::extension_of(rel);
    if !matches!(extension.as_str(), "cue" | "gdi") {
        return Vec::new();
    }
    let path = root.join(rel);
    let Some(names) = fs::metadata(&path)
        .ok()
        .and_then(|m| names_in(&path, &extension, m.len()))
    else {
        return Vec::new();
    };
    let folder = rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut out: Vec<DiscPart> = Vec::new();
    for name in names {
        let inside = Path::new(&name)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        if !inside || name.contains(':') {
            continue;
        }
        let name = name.trim_start_matches("./");
        let part = if folder.is_empty() {
            name.to_string()
        } else {
            format!("{folder}/{name}")
        };
        let Some((rel_path, bytes)) = on_disk(root, &part, folders) else {
            continue;
        };
        if rel_path != rel && !out.iter().any(|p| p.rel_path == rel_path) {
            out.push(DiscPart { rel_path, bytes });
        }
    }
    if is_album(&extension, out.iter().map(|p| p.rel_path.as_str())) {
        out.clear();
    }
    out
}

/// The file as the disk spells it: a cue often differs from its tracks in capitals.
fn on_disk(root: &Path, rel: &str, folders: &mut Folders) -> Option<(String, u64)> {
    let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    let names = folders.entry(folder.to_string()).or_insert_with(|| {
        fs::read_dir(root.join(folder))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });
    let lower = name.to_lowercase();
    let found = names
        .iter()
        .find(|n| *n == name)
        .or_else(|| names.iter().find(|n| n.to_lowercase() == lower))?;
    let rel = if folder.is_empty() {
        found.clone()
    } else {
        format!("{folder}/{found}")
    };
    let meta = fs::symlink_metadata(root.join(&rel))
        .ok()
        .filter(|m| m.is_file())?;
    Some((rel, meta.len()))
}

/// Every disc among these files, by the path of the file that names its parts.
pub fn sets<'a>(
    root: &Path,
    rels: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, Vec<DiscPart>> {
    let mut folders = Folders::new();
    rels.map(|rel| (rel.to_string(), parts_with(root, rel, &mut folders)))
        .filter(|(_, parts)| !parts.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::staging::ApprovedTempRoot;

    #[test]
    fn a_disc_is_its_tracks_and_nothing_outside_its_folder() {
        let root = ApprovedTempRoot::new_in_system_temp("discs").unwrap();
        let put = |rel: &str, text: &str| {
            let path = root.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        put(
            "psx/Game.cue",
            "FILE \"GAME (Track 1).bin\" BINARY\nFILE \"Game (Track 2).wav\" WAVE\nFILE \"gone.bin\" BINARY\nFILE \"../secret.bin\" BINARY\n",
        );
        put("psx/Game (Track 1).bin", "12345");
        put("psx/Game (Track 2).wav", "1");
        put("secret.bin", "no");
        put("dc/disc.gdi", "1\n1 0 4 2352 track01.bin 0\n");
        put("dc/track01.bin", "1");
        put(
            "music/Album.cue",
            "FILE \"Album.flac\" WAVE\nFILE \"Two.mp3\" MP3\n",
        );
        put("music/Album.flac", "1");
        put("music/Two.mp3", "1");
        put("Alone.cue", "FILE \"nothing.bin\" BINARY\n");

        let rels = [
            "psx/Game.cue",
            "psx/Game (Track 1).bin",
            "dc/disc.gdi",
            "music/Album.cue",
            "Alone.cue",
        ];
        let sets = sets(root.path(), rels.into_iter());
        assert_eq!(
            sets.keys().collect::<Vec<_>>(),
            ["dc/disc.gdi", "psx/Game.cue"]
        );
        assert_eq!(
            sets["psx/Game.cue"],
            [
                DiscPart {
                    rel_path: "psx/Game (Track 1).bin".into(),
                    bytes: 5
                },
                DiscPart {
                    rel_path: "psx/Game (Track 2).wav".into(),
                    bytes: 1
                }
            ]
        );
    }
}

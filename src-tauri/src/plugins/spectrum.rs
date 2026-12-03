//! SpectrumDeck's side of the plugin library: reading the card's `index.bin`.

use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};

use tau_engine::variants::{CardEntry, CardLibrary};
use tau_spectrum::{MAX_BYTES, catalog, ids};

pub(super) fn derive_id(sha256: &str) -> String {
    ids::format_id(&ids::game_id(sha256))
}

fn unreadable(problem: impl ToString) -> (CardLibrary, BTreeMap<String, CardEntry>) {
    (
        CardLibrary::Unreadable {
            problem: problem.to_string(),
        },
        BTreeMap::new(),
    )
}

pub(super) fn read_card(core_dir: &Path) -> (CardLibrary, BTreeMap<String, CardEntry>) {
    let index = core_dir.join("index.bin");
    match fs::symlink_metadata(&index) {
        Err(e) if e.kind() == ErrorKind::NotFound => return (CardLibrary::Empty, BTreeMap::new()),
        Err(e) => return unreadable(e),
        Ok(m) if !m.is_file() || m.len() > MAX_BYTES as u64 => {
            return unreadable(
                "the library file on the card is not an ordinary file of a sensible size",
            );
        }
        // The core's package ships an empty file in its place until a library is sent.
        Ok(m) if m.len() == 0 => return (CardLibrary::Empty, BTreeMap::new()),
        Ok(_) => {}
    }
    let library = match fs::read(&index) {
        Ok(bytes) => match catalog::decode(&bytes) {
            Ok(library) => library,
            Err(e) => return unreadable(e),
        },
        Err(e) => return unreadable(e),
    };
    let mut files = BTreeMap::new();
    for game in &library.games {
        for (at, release) in game.releases.iter().enumerate() {
            let sha: String = release.sha256.iter().map(|b| format!("{b:02x}")).collect();
            files.insert(
                sha,
                CardEntry {
                    game_id: ids::format_id(&game.id),
                    title: game.title.clone(),
                    model: release.model.name().to_string(),
                    is_default: at == usize::from(game.default_release),
                },
            );
        }
    }
    (
        CardLibrary::Present {
            games: library.games.len() as u32,
            files: files.len() as u32,
            only_on_card: 0,
        },
        files,
    )
}

//! Facts that must be written once (D-040). A second copy is how two parts of the app come to disagree.

use std::{
    fs,
    path::{Path, PathBuf},
};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn the_audio_types_omega_puts_on_a_card_are_listed_once() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for crate_dir in fs::read_dir(root.join("crates")).unwrap().flatten() {
        rust_files(&crate_dir.path().join("src"), &mut files);
    }
    rust_files(&root.join("src-tauri/src"), &mut files);
    assert!(files.len() > 50);
    let copies: Vec<_> = files
        .iter()
        .filter(|path| !path.ends_with("filetypes.rs") && !path.ends_with("tests.rs"))
        .filter(|path| {
            let text = fs::read_to_string(path).unwrap();
            let code: String = text
                .split("#[cfg(test)]")
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            ["\"mp3\"|\"flac\"", "[\"mp3\",\"flac\"]", "\"flac\"|\"mp3\""]
                .iter()
                .any(|copy| code.contains(copy))
        })
        .collect();
    assert!(
        copies.is_empty(),
        "use filetypes::PLAYABLE_AUDIO: {copies:?}"
    );
}

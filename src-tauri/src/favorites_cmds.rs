//! The favorites, playlists and play counts a TAU core keeps on the card: show them, change them, put a copy back.

use super::*;
use tau_core::user_state::{
    card::mine::{self, CoreState, Import, Mine},
    edit::Edit,
};

/// The TAU cores on the card that keep favorites, with the reason when one cannot be opened.
#[tauri::command(async)]
pub fn favorites_cores(card: String) -> Vec<CoreState> {
    mine::cores(Path::new(&card))
}

#[tauri::command(async)]
pub fn favorites_open(card: String, core: String) -> Result<Mine, TauError> {
    mine::open(Path::new(&card), &core)
}

/// One change, made only if the card is still as `seen`. The file is copied to this computer first.
#[tauri::command(async)]
pub fn favorites_change(app: tauri::AppHandle, card: String, core: String, seen: String, edit: Edit) -> Result<Mine, TauError> {
    let _write = begin_card_write(&app, &card)?;
    mine::change(Path::new(&card), &core, &seen, &edit)
}

#[tauri::command(async)]
pub fn favorites_restore(app: tauri::AppHandle, card: String, core: String, copy: String) -> Result<Mine, TauError> {
    let _write = begin_card_write(&app, &card)?;
    mine::restore(Path::new(&card), &core, &copy)
}

/// Which tracks of the library a playlist file names. Reads only.
#[tauri::command(async)]
pub fn favorites_read_m3u(card: String, core: String, path: String) -> Result<Import, TauError> {
    mine::read_m3u(Path::new(&card), &core, Path::new(&path))
}

/// Saves a playlist as a new file; the answer is how many entries have no place in one.
#[tauri::command(async)]
pub fn favorites_write_m3u(card: String, core: String, seen: String, list: usize, path: String) -> Result<usize, TauError> {
    mine::write_m3u(Path::new(&card), &core, &seen, list, Path::new(&path))
}

//! Portable, UI-independent Tau Omega engine.
//!
//! This crate deliberately has no card-writing API in T0/T1. It can inspect a
//! card and build, parse and verify the Tau v1 index from a folder or fixture.

pub mod artwork;
pub mod assets;
pub mod backup;
/// Test-only: a number no two calls in this process ever share, added to the
/// clock when building scratch folder names. The clock alone is not unique enough:
/// parallel tests that asked for the same folder name in the same clock tick shared
/// a directory and failed about 4 percent of full runs (8 of 200).
#[cfg(test)]
pub(crate) fn test_uniq() -> u128 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    u128::from(NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) << 50
}

pub mod breakdown;
pub mod build_series;
pub mod builder;
pub mod builds;
pub mod card_name;
pub mod card_role;
pub mod card_tidy;
pub mod cardlayout;
pub mod carry;
pub mod catalog;
pub mod catalog_release;
pub mod changes;
pub mod compare;
pub mod compat;
pub mod convert;
pub mod core_add;
pub mod core_files;
pub mod core_health;
pub mod core_lint;
pub mod core_pack;
pub mod core_package;
pub mod core_preview;
pub mod core_remove;
pub mod core_screens;
pub mod core_settings;
pub mod core_state;
pub mod core_update;
pub mod core_version;
pub mod corehub;
pub mod cover;
pub mod cue;
pub mod details;
pub mod device;
pub mod diag;
pub mod diagnostics;
pub mod duplicates;
pub mod file_purpose;
pub mod firmware;
pub mod game_art;
pub mod gamebub;
pub mod gamebub_files;
pub mod gamebub_install;
pub mod gb_palettes;
pub mod github_release;
pub mod halcyon;
pub mod icon;
pub mod image;
pub mod install_exec;
pub mod install_plan;
pub mod journal;
pub mod ledger;
pub mod ledger_host;
pub mod lyrics;
pub mod manual_registry;
pub mod manual_source;
pub mod marker;
pub mod menu_symptoms;
pub mod meter_bin;
pub mod meter_install;
pub mod meter_package;
pub mod meter_packs;
pub mod meter_presets;
pub mod meter_settings;
pub mod meters_on_card;
pub mod name_sidecar;
pub mod package;
pub mod persist_layout;
pub mod platforms;
pub mod playlist;
pub mod popularity;
pub mod preset_files;
pub mod preset_install;
pub mod problems;
pub mod refresh;
pub mod release_check;
pub mod remove;
pub mod repo_info;
pub mod results;
pub mod run_notes;
pub mod screenshots;
pub mod seek;
pub mod settings_migrate;
pub mod storage;
pub mod sync;
pub mod system;
pub mod tagedit;
mod tags;
pub mod tau_source;
pub mod taud;
pub mod taxonomy;
pub mod trim;
use tags::{mp3_seconds, read_flac, read_id3v1, read_id3v2};
pub mod tpg;
pub mod update;
pub mod user_state;
pub mod workbench;

use crc32fast::hash as crc32;
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self},
    path::{Path, PathBuf},
};

pub const ROOT_PREFIX: &str = "/Assets/tau/common/";
const MAGIC: u32 = 0x4249_4c54;
const HEADER: usize = 128;
pub const LIB_VERSION_MAX: u16 = 2;
pub const TF_CUE: u8 = 0x01;
pub const TF_CHAP: u8 = 0x02;
const TMRK_MAGIC: u32 = 0x4b52_4d54;
const SECTIONS: [&str; 8] = [
    "artists",
    "albums",
    "tracks",
    "strings",
    "album_by_title",
    "track_by_title",
    "letters",
    "playlists",
];
/// The Pocket index's hard capacity limit (see the index format).
pub const MAX_TRACKS: usize = 16_384;
/// The Pocket index's hard capacity limit (see the index format).
pub const MAX_ALBUMS: usize = 2_048;
/// The Pocket index's hard capacity limit (see the index format).
pub const MAX_ARTISTS: usize = 1_024;
/// The Pocket index's hard chapter limit (see the index format, spec section 17).
pub const MAX_CHAPTERS: usize = 16_384;
const MAX_PLAYLISTS: usize = 64;
const MAX_FILE: usize = 4 << 20;
const MAX_STRINGS: usize = 3 << 20;
const MAX_PATH: usize = 200;

mod error;
pub use error::*;
mod card;
pub use card::*;
mod scan;
pub use scan::*;
mod build;
pub use build::*;
mod index_read;
pub use index_read::*;

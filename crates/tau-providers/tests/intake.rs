//! Looking through a mixed folder and planning an import (D-042).

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use tau_engine::{
    intake::{Decision, Destination, Found, Group, Handling, Why},
    staging::ApprovedTempRoot,
};
use tau_providers::intake::{self, IntakeRules, Owned};

fn rules() -> IntakeRules {
    IntakeRules {
        catalog: tau_modules::catalog(),
        answers: BTreeMap::new(),
    }
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn look(chosen: &[PathBuf], owned: &[Owned]) -> Vec<Found> {
    intake::scan(&rules(), chosen, owned, &|| true, &mut |_, _| {}).unwrap()
}

fn by<'a>(found: &'a [Found], end: &str) -> &'a Found {
    found
        .iter()
        .find(|f| f.path.ends_with(end))
        .unwrap_or_else(|| panic!("{end} not seen"))
}

fn mixed(root: &Path) -> PathBuf {
    let inbox = root.join("inbox");
    put(&inbox, "Mario.gb", "mario");
    put(&inbox, "Mario.sav", "save");
    put(&inbox, "copy of mario.gb", "mario");
    put(&inbox, "Owned.gba", "owned");
    put(&inbox, "dumps/unknown.bin", "unknown");
    put(&inbox, "bios/gba_bios.bin", "bios");
    put(&inbox, "disc/Game.cue", "FILE \"Game.bin\" BINARY\n");
    put(&inbox, "disc/Game.bin", "track");
    put(&inbox, "work/report.docx", "report");
    put(&inbox, "work/Tool.app/Contents/Info.plist", "x");
    put(&inbox, ".hidden/secret.gb", "x");
    inbox
}

#[test]
fn every_file_seen_lands_in_one_group_with_a_reason() {
    let root = ApprovedTempRoot::new_in_system_temp("intake").unwrap();
    let inbox = mixed(root.path());
    put(root.path(), "library/gba/Owned.gba", "owned");
    let owned = [Owned {
        path: root.path().join("library/gba/Owned.gba"),
        bytes: 5,
        sha256: None,
        label: "My games: gba/Owned.gba".into(),
    }];
    let found = look(&[inbox], &owned);
    assert_eq!(
        found.len(),
        10,
        "hidden files are not counted; a program is one entry"
    );
    let at = |end: &str| (by(&found, end).group, by(&found, end).why);
    assert_eq!(at("/Mario.gb"), (Group::Likely, Why::Ending));
    assert_eq!(at("copy of mario.gb"), (Group::AlreadyHave, Why::Duplicate));
    assert_eq!(at("Owned.gba"), (Group::AlreadyHave, Why::Duplicate));
    assert_eq!(at("unknown.bin"), (Group::NeedsYou, Why::NoSystem));
    assert_eq!(at("gba_bios.bin"), (Group::SystemFile, Why::SystemFile));
    assert_eq!(at("Game.cue"), (Group::Disc, Why::DiscSet));
    assert_eq!(at("Game.bin"), (Group::Disc, Why::DiscSet));
    assert_eq!(by(&found, "Game.bin").with, Some(by(&found, "Game.cue").id));
    assert_eq!(at("Mario.sav"), (Group::Other, Why::Companion));
    assert_eq!(
        by(&found, "Mario.sav").with,
        Some(by(&found, "/Mario.gb").id)
    );
    assert_eq!(at("report.docx"), (Group::Other, Why::Unused));
    assert_eq!(at("Tool.app"), (Group::Other, Why::Unused));
}

#[test]
fn a_cue_sheet_of_music_is_not_a_disc() {
    let root = ApprovedTempRoot::new_in_system_temp("intake-music-cue").unwrap();
    let inbox = root.path().join("inbox");
    put(&inbox, "album/Album.cue", "FILE \"Album.flac\" WAVE\n");
    put(&inbox, "album/Album.flac", "audio");
    put(&inbox, "disc/Game.cue", "FILE \"Game.bin\" BINARY\n");
    put(&inbox, "disc/Game.bin", "track");
    let found = look(&[inbox], &[]);
    assert_ne!(by(&found, "Album.cue").group, Group::Disc);
    assert_ne!(by(&found, "Album.flac").group, Group::Disc);
    assert_eq!(by(&found, "Game.cue").group, Group::Disc);
    assert_eq!(by(&found, "Game.bin").group, Group::Disc);
}

#[test]
fn a_plan_uses_the_librarys_folders_and_never_takes_a_name_twice() {
    let root = ApprovedTempRoot::new_in_system_temp("intake-plan").unwrap();
    let inbox = mixed(root.path());
    put(&inbox, "other/Mario.gb", "a different mario");
    let library = root.path().join("library");
    put(&library, "GB/Mario.gb", "the library's own mario");
    let found = look(std::slice::from_ref(&inbox), &[]);
    let take = |end: &str, system: Option<&str>| Decision {
        id: by(&found, end).id,
        handling: Handling::Copy,
        system: system.map(str::to_string),
    };
    let destination = Destination::Library("l".into());
    let decisions = [
        take("inbox/Mario.gb", None),
        take("other/Mario.gb", None),
        take("unknown.bin", None),
        take("Game.cue", Some("psx")),
        take("gba_bios.bin", None),
    ];
    let plan = intake::plan(&rules(), &found, &decisions, Some((&destination, &library))).unwrap();
    let to: Vec<&str> = plan.steps.iter().map(|s| s.to.as_str()).collect();
    assert_eq!(
        to,
        [
            "GB/Mario (2).gb",
            "GB/Mario (2).sav",
            "bios/gba_bios.bin",
            "GB/Mario (3).gb"
        ]
    );
    let refused: Vec<&str> = plan.refused.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(refused.len(), 3, "{refused:?}");
    assert!(plan.kept_out.is_empty());
    let again = intake::plan(&rules(), &found, &decisions, Some((&destination, &library))).unwrap();
    assert_eq!(plan.token, again.token);
    put(&library, "GB/Mario (2).gb", "arrived meanwhile");
    let moved = intake::plan(&rules(), &found, &decisions, Some((&destination, &library))).unwrap();
    assert_ne!(plan.token, moved.token);
}

#[test]
fn linking_keeps_out_what_was_not_taken_and_remembers_what_the_folder_would_not_say() {
    let root = ApprovedTempRoot::new_in_system_temp("intake-link").unwrap();
    let inbox = mixed(root.path());
    let library = root.path().join("library");
    let found = look(std::slice::from_ref(&inbox), &[]);
    let decision = |end: &str, handling, system: Option<&str>| Decision {
        id: by(&found, end).id,
        handling,
        system: system.map(str::to_string),
    };
    let destination = Destination::NewFolder(library.to_string_lossy().into_owned());
    let plan = intake::plan(
        &rules(),
        &found,
        &[
            decision("inbox/Mario.gb", Handling::Move, None),
            decision("unknown.bin", Handling::Link, Some("genesis")),
            decision("Game.cue", Handling::Link, Some("psx")),
        ],
        Some((&destination, &library)),
    )
    .unwrap();
    assert!(plan.refused.is_empty(), "{:?}", plan.refused);
    let linked: Vec<(&str, bool)> = plan
        .steps
        .iter()
        .filter(|s| s.handling == Handling::Link)
        .map(|s| (s.to.as_str(), s.remember))
        .collect();
    assert_eq!(
        linked,
        [
            ("disc/Game.bin", true),
            ("disc/Game.cue", true),
            ("dumps/unknown.bin", true)
        ]
    );
    let out: Vec<&str> = plan.kept_out.iter().map(|k| k.rel_path.as_str()).collect();
    // The moved game's original and the other games not taken; never documents, which a scan leaves out anyway.
    assert_eq!(
        out,
        [
            "Mario.gb",
            "Owned.gba",
            "bios/gba_bios.bin",
            "copy of mario.gb"
        ]
    );
}

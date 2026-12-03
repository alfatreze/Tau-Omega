use std::collections::BTreeSet;

use serde_json::Value;
use tau_engine::{
    device::DeviceKind,
    plugin::{LoadedCore, MatchSubject},
};

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// The same cases the interface matcher is tested against (`ui/scripts/plugin-match-test.cjs`).
#[test]
fn matching_agrees_with_the_shared_cases() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../testdata/plugins/match-cases.json")).unwrap();
    for c in &cases {
        let is_core = c["kind"] == "core";
        let listed: Vec<&str> = if is_core {
            vec![text(c, "platform")]
        } else {
            c["platforms"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap())
                .collect()
        };
        let subject = MatchSubject {
            device: DeviceKind::AnaloguePocket,
            core_id: text(c, "id"),
            listed_platforms: &listed,
            core: is_core.then(|| LoadedCore {
                platform: text(c, "platform"),
                media_platform: text(c, "media_platform"),
                author: text(c, "author"),
                library_capable: c["library_capable"].as_bool().unwrap(),
                has_playlist: c["playlist"].as_bool().unwrap(),
                plays_audio: c["audio"].as_bool().unwrap_or(false),
            }),
        };
        let got: BTreeSet<String> = tau_modules::matching(&subject).into_iter().collect();
        let want: BTreeSet<String> = c["expect"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_string())
            .collect();
        assert_eq!(got, want, "{c}");
        let elsewhere = MatchSubject {
            device: DeviceKind::GameBub,
            ..subject
        };
        assert!(tau_modules::matching(&elsewhere).is_empty(), "{c}");
    }
}

#[test]
fn manifests_are_consistent() {
    let mut ids = BTreeSet::new();
    for p in tau_modules::plugins() {
        assert!(ids.insert(p.id.clone()), "plugin id {} twice", p.id);
        let views: BTreeSet<&str> = p.views.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(views.len(), p.views.len(), "{}: view id twice", p.id);
        let mut placed = BTreeSet::new();
        for s in &p.sections {
            for v in &s.views {
                assert!(views.contains(v.as_str()), "{}: unknown view {v}", p.id);
                assert!(
                    placed.insert(v.as_str()),
                    "{}: view {v} in two sections",
                    p.id
                );
            }
        }
        assert_eq!(placed, views, "{}: every view belongs to a section", p.id);
        assert!(
            p.views.iter().all(|v| v.order < 100),
            "{}: before Files",
            p.id
        );
    }
}

/// The interface reads the manifests from this file. Regenerate with `UPDATE_GENERATED=1 cargo test -p tau-modules`.
#[test]
fn generated_interface_file_is_current() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../ui/src/lib/generated/corePlugins.json"
    );
    let want = serde_json::to_string_pretty(&tau_modules::plugins()).unwrap() + "\n";
    if std::env::var_os("UPDATE_GENERATED").is_some() {
        std::fs::write(path, &want).unwrap();
    }
    let got = std::fs::read_to_string(path).unwrap_or_default();
    assert_eq!(
        got.replace("\r\n", "\n"),
        want,
        "run UPDATE_GENERATED=1 cargo test -p tau-modules"
    );
}

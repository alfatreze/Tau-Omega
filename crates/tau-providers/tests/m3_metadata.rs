use tau_providers::{
    builtin_providers,
    metadata::{MetadataCandidate, MetadataLockRecord, merge_metadata_waterfall},
};

#[test]
fn metadata_waterfall_respects_provider_priority_fallback_and_locks() {
    let priority = ["local-vault", "libretro", "igdb", "screenscraper"];
    let candidates = vec![
        MetadataCandidate {
            provider_id: "screenscraper".into(),
            field_name: "title".into(),
            value_json: r#""ScreenScraper Title""#.into(),
        },
        MetadataCandidate {
            provider_id: "igdb".into(),
            field_name: "title".into(),
            value_json: r#""IGDB Title""#.into(),
        },
        MetadataCandidate {
            provider_id: "libretro".into(),
            field_name: "title".into(),
            value_json: r#""Libretro Title""#.into(),
        },
        MetadataCandidate {
            provider_id: "screenscraper".into(),
            field_name: "summary".into(),
            value_json: r#""Fallback summary from ScreenScraper""#.into(),
        },
        MetadataCandidate {
            provider_id: "local-vault".into(),
            field_name: "genre".into(),
            value_json: r#""RPG""#.into(),
        },
        MetadataCandidate {
            provider_id: "igdb".into(),
            field_name: "genre".into(),
            value_json: r#""Action RPG""#.into(),
        },
    ];

    let locks = vec![
        MetadataLockRecord {
            item_key: "gba:golden-sun".into(),
            field_name: "genre".into(),
            provider_id: "user".into(),
            locked: true,
            value_json: r#""Turn-Based RPG""#.into(),
        },
        MetadataLockRecord {
            item_key: "gba:golden-sun".into(),
            field_name: "title".into(),
            provider_id: "user".into(),
            locked: false,
            value_json: r#""Unlocked Override Should Be Ignored""#.into(),
        },
    ];

    let resolved = merge_metadata_waterfall(&priority, &candidates, &locks);
    let by_field = |name: &str| resolved.iter().find(|f| f.field_name == name).unwrap();

    // Locked field strictly preserved even though highest-priority local-vault offered "RPG"
    let genre = by_field("genre");
    assert!(genre.locked);
    assert_eq!(genre.provider_id, "user");
    assert_eq!(genre.value_json, r#""Turn-Based RPG""#);

    // Unlocked lock record ignored; highest-priority candidate (libretro > igdb > screenscraper) wins
    let title = by_field("title");
    assert!(!title.locked);
    assert_eq!(title.provider_id, "libretro");
    assert_eq!(title.value_json, r#""Libretro Title""#);

    // Missing from higher-priority providers falls back to screenscraper
    let summary = by_field("summary");
    assert!(!summary.locked);
    assert_eq!(summary.provider_id, "screenscraper");
    assert_eq!(
        summary.value_json,
        r#""Fallback summary from ScreenScraper""#
    );
}

#[test]
fn builtin_providers_lists_all_expected_v3_adapters() {
    let providers = builtin_providers();
    let ids: Vec<&str> = providers.iter().map(|p| p.id.as_str()).collect();
    for expected in [
        "local-vault",
        "libretro",
        "homebrew-hub",
        "romm",
        "hasheous",
        "igdb",
        "screenscraper",
        "steamgriddb",
    ] {
        assert!(
            ids.contains(&expected),
            "missing builtin provider '{expected}' in {ids:?}"
        );
    }
}

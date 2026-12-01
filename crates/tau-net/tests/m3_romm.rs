use serde_json::json;
use tau_net::romm::{encode_basic_auth, normalize_romm_base_url, parse_romm_roms_payload};

#[test]
fn normalize_romm_base_url_accepts_http_https_and_rejects_invalid_inputs() {
    assert_eq!(
        normalize_romm_base_url("http://romm.local:8080/").unwrap(),
        "http://romm.local:8080"
    );
    assert_eq!(
        normalize_romm_base_url("  https://romm.example.com/sub///  ").unwrap(),
        "https://romm.example.com/sub"
    );

    assert!(normalize_romm_base_url("").is_err());
    assert!(normalize_romm_base_url("   ").is_err());
    assert!(normalize_romm_base_url("ftp://romm.local").is_err());
    assert!(normalize_romm_base_url("romm.local:8080").is_err());
    assert!(normalize_romm_base_url("http://").is_err());
    assert!(normalize_romm_base_url("http://romm.local/my roms").is_err());
}

#[test]
fn encode_basic_auth_matches_rfc7617_base64() {
    // Classic RFC 7617 test vector
    assert_eq!(
        encode_basic_auth("Aladdin", "open sesame"),
        "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
    );
    assert_eq!(encode_basic_auth("a", "b"), "Basic YTpi");
    assert_eq!(encode_basic_auth("ab", "c"), "Basic YWI6Yw==");
}

#[test]
fn parse_romm_roms_payload_handles_array_items_object_platforms_and_errors() {
    let entries = json!([
        {
            "name": "Mario Kart DS (USA)",
            "platform_slug": "nds",
            "fs_name": "Mario Kart DS (USA).nds",
            "fs_size_bytes": 33554432u64,
            "regions": ["USA"],
            "crc_hash": "DEADBEEF",
            "sha256_hash": "AABBCCDD"
        },
        {
            "name": "Golden Sun (USA, Europe)",
            "platform": { "slug": "gba", "name": "Game Boy Advance" },
            "fs_name": "Golden Sun (USA, Europe).gba",
            "file_size_bytes": 8388608u64,
            "regions": ["USA, Europe"]
        },
        {
            "name": "Chrono Trigger (USA)",
            "platform_slug": "snes",
            "fs_name": "Chrono Trigger (USA).sfc",
            "fs_size_bytes": 4194304u64
        },
        {
            "name": "Sonic the Hedgehog (USA, Europe)",
            "platform_slug": "md",
            "fs_name": "Sonic.md",
            "fs_size_bytes": 524288u64
        }
    ]);

    let parsed_array = parse_romm_roms_payload(&entries, "romm-1", 1_700_000_000).unwrap();
    assert_eq!(parsed_array.len(), 4);
    assert_eq!(parsed_array[0].source_id, "romm-1");
    assert_eq!(parsed_array[0].platform_id.as_deref(), Some("nds"));
    assert_eq!(parsed_array[0].region.as_deref(), Some("USA"));
    assert_eq!(parsed_array[0].raw_crc32.as_deref(), Some("deadbeef"));
    assert_eq!(parsed_array[0].raw_sha256.as_deref(), Some("aabbccdd"));
    assert_eq!(parsed_array[0].bytes, 33_554_432);
    assert_eq!(parsed_array[1].platform_id.as_deref(), Some("gba"));
    assert_eq!(parsed_array[2].platform_id.as_deref(), Some("snes"));
    assert_eq!(parsed_array[3].platform_id.as_deref(), Some("genesis"));

    let wrapped = json!({ "items": entries, "total": 4 });
    let parsed_wrapped = parse_romm_roms_payload(&wrapped, "romm-1", 1_700_000_000).unwrap();
    assert_eq!(parsed_wrapped, parsed_array);

    // Malformed payloads must fail cleanly
    assert!(parse_romm_roms_payload(&json!({ "not_items": [] }), "romm-1", 0).is_err());
    assert!(parse_romm_roms_payload(&json!("unexpected string"), "romm-1", 0).is_err());
}

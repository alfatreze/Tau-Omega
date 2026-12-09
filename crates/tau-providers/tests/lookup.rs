//! Provider requests and answers, without a network.

use tau_providers::lookup::{parse, request};

#[test]
fn asks_zxinfo_by_sha512_only() {
    let sha = "AB".repeat(64);
    assert_eq!(
        request("zxinfo", &sha),
        Some(format!(
            "https://api.zxinfo.dk/v3/filecheck/{}",
            "ab".repeat(64)
        ))
    );
    assert_eq!(request("zxinfo", "../../games"), None);
    assert_eq!(request("zxinfo", &"zz".repeat(64)), None);
    assert_eq!(request("other", &sha), None);
}

#[test]
fn reads_what_the_server_source_sends() {
    let body = br#"{"entry_id":"0000001","title":" Atic Atac ","originalYearOfRelease":1983,
        "machineType":"ZX-Spectrum 48K","genre":"Arcade Game: Maze",
        "publishers":[{"name":"Ultimate"},{"name":null}],"file":[]}"#;
    let facts = parse("zxinfo", 200, body).unwrap().unwrap();
    assert_eq!(facts.title, "Atic Atac");
    assert_eq!(facts.year, Some(1983));
    assert_eq!(facts.publisher.as_deref(), Some("Ultimate"));
    assert_eq!(facts.model.as_deref(), Some("48k"));
    let facts = parse(
        "zxinfo",
        200,
        br#"{"title":"X","machineType":"ZX-Spectrum 48K/128K","originalYearOfRelease":null}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!((facts.year, facts.model), (None, None));
    assert_eq!(parse("zxinfo", 404, b"").unwrap(), None);
    for (status, body) in [(500, &b""[..]), (429, b""), (200, b"<html>"), (200, b"{}")] {
        assert!(parse("zxinfo", status, body).is_err());
    }
}

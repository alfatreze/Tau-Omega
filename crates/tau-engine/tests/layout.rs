use serde_json::Value;
use tau_engine::layout::{DestRequest, library_dest};

/// The same cases the interface's copy of the rule is tested against (`ui/scripts/card-dest-test.cjs`).
#[test]
fn destinations_agree_with_the_shared_cases() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../testdata/plugins/destination-cases.json"
    ))
    .unwrap();
    for c in &cases {
        let text = |k: &str| c[k].as_str();
        let got = library_dest(&DestRequest {
            hardware_id: text("hardware").unwrap(),
            core_platform: text("core_platform"),
            item_platform: text("item_platform"),
            file_name: text("file").unwrap(),
            folder: text("folder"),
        });
        assert_eq!(got.as_deref(), text("expect"), "{c}");
    }
}

use crate::spcore::sp_report::{generate, GateResult};

#[test]
fn matches_python_golden() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sp_report_fixture.md"
    ))
    .unwrap();
    let expected = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sp_report_expected.txt"
    ))
    .unwrap();
    let results = [
        GateResult {
            cmd: "cargo test".into(),
            rc: 0,
            timeout: false,
        },
        GateResult {
            cmd: "npm test".into(),
            rc: 124,
            timeout: true,
        },
    ];
    let stat = vec!["a | 2 +-".to_string(), "1 file changed".to_string()];
    assert_eq!(generate(&text, "fx-1", &stat, &results, 3, None), expected);
}

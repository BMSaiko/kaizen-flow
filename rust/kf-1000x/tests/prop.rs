use kf_1000x::run;
use std::fs;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn setup(test_body: &str, registry: serde_json::Value) -> (tempfile::TempDir, String, String) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("props.rs"), test_body).unwrap();
    let reg = dir.path().join("registry.json");
    fs::write(&reg, registry.to_string()).unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let reg = reg.to_str().unwrap().to_string();
    (dir, root, reg)
}

#[test]
fn registered_property_test_is_found() {
    let (_d, root, reg) = setup(
        "proptest! { #[test] fn state_is_monotonic(x in 0..1) {} }",
        serde_json::json!([{"bug": "context-state", "file": "props.rs", "test": "state_is_monotonic"}]),
    );
    let (out, _, rc) = run(&args(&["prop", "check", "--registry", &reg, "--root", &root]));
    assert_eq!(rc, 0);
    assert!(out.contains("1 covered"));
}

#[test]
fn missing_test_fails() {
    let (_d, root, reg) = setup(
        "fn other() {}",
        serde_json::json!([{"bug": "context-state", "file": "props.rs", "test": "state_is_monotonic"}]),
    );
    let (out, _, rc) = run(&args(&["prop", "check", "--registry", &reg, "--root", &root]));
    assert_eq!(rc, 1);
    assert!(out.contains("context-state"));
}

#[test]
fn plain_test_without_proptest_does_not_count() {
    let (_d, root, reg) = setup(
        "#[test] fn state_is_monotonic() {}",
        serde_json::json!([{"bug": "context-state", "file": "props.rs", "test": "state_is_monotonic"}]),
    );
    let (_, _, rc) = run(&args(&["prop", "check", "--registry", &reg, "--root", &root]));
    assert_eq!(rc, 1);
}

#[test]
fn missing_registry_fails() {
    let (_, err, rc) = run(&args(&["prop", "check", "--registry", "/nonexistent/r.json", "--root", "."]));
    assert_eq!(rc, 1);
    assert!(!err.is_empty());
}

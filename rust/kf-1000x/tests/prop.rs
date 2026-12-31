#![cfg(test)]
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
    let (out, _, rc) = run(&args(&[
        "prop",
        "check",
        "--registry",
        &reg,
        "--root",
        &root,
    ]));
    assert_eq!(rc, 0);
    assert!(out.contains("1 covered"));
    assert!(out.starts_with("1 covered, 0 missing"));
}

#[test]
fn missing_test_fails() {
    let (_d, root, reg) = setup(
        "fn other() {}",
        serde_json::json!([{"bug": "context-state", "file": "props.rs", "test": "state_is_monotonic"}]),
    );
    let (out, _, rc) = run(&args(&[
        "prop",
        "check",
        "--registry",
        &reg,
        "--root",
        &root,
    ]));
    assert_eq!(rc, 1);
    assert!(out.contains("context-state"));
    assert!(out.contains("0 covered, 1 missing"));
}

#[test]
fn plain_test_without_proptest_does_not_count() {
    let (_d, root, reg) = setup(
        "#[test] fn state_is_monotonic() {}",
        serde_json::json!([{"bug": "context-state", "file": "props.rs", "test": "state_is_monotonic"}]),
    );
    let (_, _, rc) = run(&args(&[
        "prop",
        "check",
        "--registry",
        &reg,
        "--root",
        &root,
    ]));
    assert_eq!(rc, 1);
}

#[test]
fn missing_registry_fails() {
    let (_, err, rc) = run(&args(&[
        "prop",
        "check",
        "--registry",
        "/nonexistent/r.json",
        "--root",
        ".",
    ]));
    assert_eq!(rc, 1);
    assert!(!err.is_empty());
}

fn guard_repo(subject: &str, files: &[(&str, &str)]) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap().to_string();
    let git = |a: &[&str]| {
        let s = std::process::Command::new("git")
            .args(a)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            s.status.success(),
            "{a:?}: {}",
            String::from_utf8_lossy(&s.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "t@t"]);
    git(&["config", "user.name", "t"]);
    fs::write(dir.path().join("base.txt"), "x").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "chore: base"]);
    for (name, body) in files {
        fs::write(dir.path().join(name), body).unwrap();
    }
    git(&["add", "."]);
    git(&["commit", "-qm", subject]);
    (dir, root)
}

#[test]
fn guard_fails_when_fix_has_no_property_test() {
    let (_d, root) = guard_repo("fix: handle limit", &[("lib.rs", "fn a() {}")]);
    let (out, _, rc) = run(&args(&["prop", "guard", "--root", &root, "--rev", "HEAD"]));
    assert_eq!(rc, 1);
    assert!(out.contains("no property test"));
}

#[test]
fn guard_passes_when_fix_touches_property_test() {
    let (_d, root) = guard_repo(
        "fix: handle limit",
        &[
            ("lib.rs", "fn a() {}"),
            ("props.rs", "proptest! { #[test] fn p(x in 0..1) {} }"),
        ],
    );
    let (_, _, rc) = run(&args(&["prop", "guard", "--root", &root, "--rev", "HEAD"]));
    assert_eq!(rc, 0);
}

#[test]
fn guard_ignores_non_fix_commits() {
    let (_d, root) = guard_repo("feat: add thing", &[("lib.rs", "fn a() {}")]);
    let (out, _, rc) = run(&args(&["prop", "guard", "--root", &root, "--rev", "HEAD"]));
    assert_eq!(rc, 0);
    assert!(out.contains("not a fix"));
}

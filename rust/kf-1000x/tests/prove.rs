use kf_1000x::prove::{Verdict, classify, parse_kani};
use kf_1000x::run;
use std::fs;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn kani_output_is_parsed() {
    assert_eq!(parse_kani("VERIFICATION:- SUCCESSFUL"), Some(true));
    assert_eq!(parse_kani("VERIFICATION:- FAILED"), Some(false));
    assert_eq!(parse_kani("timeout"), None);
}

#[test]
fn verdicts_follow_evidence() {
    assert_eq!(classify(true, Some(true)), Verdict::Proven);
    assert_eq!(classify(true, Some(false)), Verdict::Refuted);
    assert_eq!(classify(true, None), Verdict::PropertyTested);
    assert_eq!(classify(false, None), Verdict::Unproven);
}

#[test]
fn inventory_lists_each_invariant() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("props.rs"),
        "proptest! { fn a(x in 0..1) {} }",
    )
    .unwrap();
    let reg = dir.path().join("inv.json");
    fs::write(
        &reg,
        serde_json::json!([
            {"name": "one", "package": "p", "proptest_file": "props.rs", "proptest": "a"},
            {"name": "two", "package": "p"}
        ])
        .to_string(),
    )
    .unwrap();
    let root = dir.path().to_str().unwrap();
    let (out, _, rc) = run(&args(&[
        "prove",
        "check",
        "--registry",
        reg.to_str().unwrap(),
        "--root",
        root,
    ]));
    assert_eq!(rc, 0);
    assert!(out.contains("one: property-tested"));
    assert!(out.contains("two: unproven"));
    assert!(out.contains("0 proven, 0 refuted, 1 property-tested, 1 unproven"));
}

#[test]
fn refuted_kani_fails_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("fakecargo");
    fs::write(&fake, "#!/bin/sh\necho 'VERIFICATION:- FAILED'\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let reg = dir.path().join("inv.json");
    fs::write(
        &reg,
        serde_json::json!([{"name": "x", "package": "p", "kani": "h"}]).to_string(),
    )
    .unwrap();
    let (out, _, rc) = run(&args(&[
        "prove",
        "check",
        "--registry",
        reg.to_str().unwrap(),
        "--root",
        dir.path().to_str().unwrap(),
        "--run-kani",
        "--cargo",
        fake.to_str().unwrap(),
    ]));
    assert_eq!(rc, 1);
    assert!(out.contains("x: refuted"));
}

#[test]
fn missing_registry_is_usage_error() {
    let (_, _, rc) = run(&args(&["prove", "check"]));
    assert_eq!(rc, 2);
}

#[test]
fn inconclusive_kani_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("fakecargo");
    fs::write(&fake, "#!/bin/sh\necho timeout\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let reg = dir.path().join("inv.json");
    fs::write(
        &reg,
        serde_json::json!([{"name": "x", "package": "p", "kani": "h"}]).to_string(),
    )
    .unwrap();
    let (out, _, rc) = run(&args(&[
        "prove",
        "check",
        "--registry",
        reg.to_str().unwrap(),
        "--root",
        dir.path().to_str().unwrap(),
        "--run-kani",
        "--cargo",
        fake.to_str().unwrap(),
    ]));
    assert_eq!(rc, 0);
    assert!(out.contains("x: unproven (kani inconclusive)"));
}

use kf_1000x::run;
use std::fs;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn state_dir_flag_selects_directory_and_text_output() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().to_str().unwrap();
    let (_, _, rc) = run(&args(&["step", "prune", "--state-dir", state]));
    assert_eq!(rc, 0);
    assert!(
        fs::read_dir(dir.path()).unwrap().next().is_some(),
        "state dir must be used"
    );
    let (out, _, rc) = run(&args(&["status", "--state-dir", state]));
    assert_eq!(rc, 0);
    assert_eq!(out, "mode=prune iterations=1\n");
    let (out, _, rc) = run(&args(&["status", "--json", "--state-dir", state]));
    assert_eq!(rc, 0);
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["mode"], "prune");
    assert_eq!(value["iterations"], 1);
}

#[test]
fn status_without_state_reports_idle() {
    let dir = tempfile::tempdir().unwrap();
    let (out, _, rc) = run(&args(&[
        "status",
        "--json",
        "--state-dir",
        dir.path().to_str().unwrap(),
    ]));
    assert_eq!(rc, 0);
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["mode"], "idle");
    assert_eq!(value["iterations"], 0);
}

#[test]
fn step_persists_state_across_calls() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().to_str().unwrap();
    let (_, _, rc) = run(&args(&["step", "prune", "--state-dir", state]));
    assert_eq!(rc, 0);
    let (out, _, rc) = run(&args(&["status", "--json", "--state-dir", state]));
    assert_eq!(rc, 0);
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["mode"], "prune");
    assert_eq!(value["iterations"], 1);
}

#[test]
fn unknown_mode_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let (_, err, rc) = run(&args(&[
        "step",
        "bogus",
        "--state-dir",
        dir.path().to_str().unwrap(),
    ]));
    assert_eq!(rc, 2);
    assert!(err.contains("bogus"));
}

#[test]
fn unknown_command_prints_usage() {
    let (_, err, rc) = run(&args(&["nope"]));
    assert_eq!(rc, 2);
    assert!(err.contains("usage"));
}

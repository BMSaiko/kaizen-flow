use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn kf(dir: &Path, args: &[&str]) -> (i32, String) {
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap());
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .env("PATH", path)
        .env("HOME", dir)
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("KF_SP_ROOT", dir.join("sps"))
        .current_dir(dir)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

#[test]
fn ship_stops_before_merging_when_the_watch_fails() {
    let dir = tempfile::tempdir().unwrap();
    let gh = dir.path().join("gh");
    let closed = r#"{"state":"CLOSED","mergeable":"MERGEABLE","headRefName":"agent/x","statusCheckRollup":[{"name":"t","status":"COMPLETED","conclusion":"FAILURE"}]}"#;
    fs::write(
        &gh,
        format!("#!/bin/sh\necho \"$@\" >> \"$HOME/gh.log\"\ncat <<'JSON'\n{closed}\nJSON\n"),
    )
    .unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let (rc, out) = kf(dir.path(), &["ship", "7"]);
    assert_ne!(rc, 0, "{out}");
    let log = fs::read_to_string(dir.path().join("gh.log")).unwrap_or_default();
    assert!(!log.contains("pr merge"), "{log}");
}

#[test]
fn ship_without_a_pr_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    let (rc, out) = kf(dir.path(), &["ship"]);
    assert_eq!(rc, 2, "{out}");
    assert!(out.contains("usage: kf ship"), "{out}");
}

#[test]
fn create_sps_opens_one_story_per_new_bottleneck() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("logs/p");
    fs::create_dir_all(&logs).unwrap();
    let call = r#"{"type":"assistant","timestamp":"2026-12-01T10:00:00Z","message":{"content":[{"type":"tool_use","id":"a","name":"Bash","input":{"command":"sleep 30"}}]}}"#;
    fs::write(logs.join("s.jsonl"), format!("{call}\n")).unwrap();
    let logs = dir.path().join("logs");
    let sps = dir.path().join("sps");
    fs::create_dir_all(sps.join("kaizen-flow/TODO")).unwrap();
    let args = [
        "bottlenecks",
        "--dir",
        logs.to_str().unwrap(),
        "--sps",
        sps.to_str().unwrap(),
        "--threshold",
        "1",
        "--date",
        "2026-12-28",
        "--create-sps",
    ];
    let (rc, out) = kf(dir.path(), &args);
    assert_eq!(rc, 0, "{out}");
    let made = fs::read_dir(sps.join("kaizen-flow/TODO")).map(|d| d.count());
    assert_eq!(made.ok(), Some(1), "{out}");
    let (_, again) = kf(dir.path(), &args);
    let made = fs::read_dir(sps.join("kaizen-flow/TODO")).unwrap().count();
    assert_eq!(made, 1, "{again}");
}

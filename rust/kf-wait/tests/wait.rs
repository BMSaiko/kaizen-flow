use kf_wait::{
    classify_checks, pending_checks, poll, run, Outcome, State, RC_FAILED, RC_MET, RC_TIMEOUT,
    RC_USAGE,
};
use std::time::Duration;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn file_already_there_is_met() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ready");
    std::fs::write(&path, "x").unwrap();
    let (out, _, rc) = run(&args(&["file", path.to_str().unwrap(), "--timeout", "1"]));
    assert_eq!(rc, RC_MET);
    assert!(out.contains("met"));
}

#[test]
fn file_appearing_later_is_met() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("late");
    let writer = path.clone();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        std::fs::write(writer, "x").unwrap();
    });
    let (_, _, rc) = run(&args(&[
        "file",
        path.to_str().unwrap(),
        "--timeout",
        "5",
        "--interval",
        "0.05",
    ]));
    handle.join().unwrap();
    assert_eq!(rc, RC_MET);
}

#[test]
fn missing_file_times_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("never");
    let (out, err, rc) = run(&args(&[
        "file",
        path.to_str().unwrap(),
        "--timeout",
        "0.2",
        "--interval",
        "0.05",
    ]));
    assert_eq!(rc, RC_TIMEOUT);
    assert!(out.is_empty());
    assert!(err.contains("timed out"));
}

#[test]
fn gone_waits_for_removal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lock");
    std::fs::write(&path, "x").unwrap();
    let remover = path.clone();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        std::fs::remove_file(remover).unwrap();
    });
    let (_, _, rc) = run(&args(&[
        "gone",
        path.to_str().unwrap(),
        "--timeout",
        "5",
        "--interval",
        "0.05",
    ]));
    handle.join().unwrap();
    assert_eq!(rc, RC_MET);
}

#[test]
fn pid_of_exited_process_is_met() {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id().to_string();
    child.wait().unwrap();
    let (_, _, rc) = run(&args(&[
        "pid",
        &pid,
        "--timeout",
        "2",
        "--interval",
        "0.05",
    ]));
    assert_eq!(rc, RC_MET);
}

#[test]
fn pid_of_running_process_times_out() {
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let pid = child.id().to_string();
    let (_, _, rc) = run(&args(&[
        "pid",
        &pid,
        "--timeout",
        "0.2",
        "--interval",
        "0.05",
    ]));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(rc, RC_TIMEOUT);
}

#[test]
fn cmd_success_is_met_and_failure_times_out() {
    let (_, _, ok) = run(&args(&["cmd", "--timeout", "1", "--", "true"]));
    assert_eq!(ok, RC_MET);
    let (_, _, bad) = run(&args(&[
        "cmd",
        "--timeout",
        "0.2",
        "--interval",
        "0.05",
        "--",
        "false",
    ]));
    assert_eq!(bad, RC_TIMEOUT);
}

#[test]
fn usage_errors_return_two() {
    for case in [
        vec![],
        vec!["bogus", "x"],
        vec!["file"],
        vec!["pid", "abc"],
        vec!["cmd"],
        vec!["file", "x", "--timeout", "-3"],
        vec!["file", "x", "--timeout"],
    ] {
        let (_, err, rc) = run(&args(&case));
        assert_eq!(rc, RC_USAGE, "{case:?}");
        assert!(err.contains("usage:"), "{case:?}");
    }
}

#[test]
fn poll_reports_failed_immediately() {
    let out = poll(Duration::from_secs(5), Duration::from_millis(10), || {
        State::Failed
    });
    assert_eq!(out, Outcome::Failed);
    assert_eq!(out.rc(), RC_FAILED);
}

#[test]
fn poll_zero_timeout_checks_once() {
    let mut calls = 0;
    let out = poll(Duration::ZERO, Duration::from_millis(10), || {
        calls += 1;
        State::Pending
    });
    assert_eq!(out, Outcome::Timeout);
    assert_eq!(calls, 1);
}

#[test]
fn checks_classification() {
    assert_eq!(
        classify_checks(r#"[{"bucket":"pass"},{"bucket":"skipping"}]"#),
        State::Met
    );
    assert_eq!(
        classify_checks(r#"[{"bucket":"pass"},{"bucket":"pending"}]"#),
        State::Pending
    );
    assert_eq!(
        classify_checks(r#"[{"bucket":"pending"},{"bucket":"fail"}]"#),
        State::Failed
    );
    assert_eq!(classify_checks(r#"[{"bucket":"cancel"}]"#), State::Failed);
    assert_eq!(classify_checks("[]"), State::Pending);
    assert_eq!(classify_checks("not json"), State::Pending);
    assert_eq!(classify_checks(r#"[{"state":"X"}]"#), State::Pending);
}

#[test]
fn pending_checks_counts_only_unfinished() {
    assert_eq!(
        pending_checks(
            r#"[{"bucket":"pass"},{"bucket":"pending"},{"bucket":"pending"},{"bucket":"fail"}]"#
        ),
        2
    );
    assert_eq!(pending_checks("[]"), 0);
    assert_eq!(pending_checks("not json"), 0);
}

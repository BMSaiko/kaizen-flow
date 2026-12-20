use kf_inflight::run_in;

fn args(s: &str) -> Vec<String> {
    vec![s.to_string()]
}

const EVENT: &str =
    r#"{"session_id":"s1","tool_use_id":"t1","tool_input":{"command":"cargo test --workspace"}}"#;

#[test]
fn dead_owner_is_reported_once_and_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let (_, _, rc) = run_in(dir.path(), &args("record"), EVENT, 4242, |_| false);
    assert_eq!(rc, 0);
    let (out, _, rc) = run_in(dir.path(), &args("report"), "", 1, |_| false);
    assert_eq!(rc, 0);
    assert!(out.contains("interrompido: cargo test --workspace"));
    assert!(out.contains("s1"));
    let (out, _, _) = run_in(dir.path(), &args("report"), "", 1, |_| false);
    assert!(out.is_empty());
}

#[test]
fn live_owner_is_not_reported() {
    let dir = tempfile::tempdir().unwrap();
    run_in(dir.path(), &args("record"), EVENT, 4242, |_| true);
    let (out, _, _) = run_in(dir.path(), &args("report"), "", 1, |pid| pid == 4242);
    assert!(out.is_empty());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn clear_removes_finished_command() {
    let dir = tempfile::tempdir().unwrap();
    run_in(dir.path(), &args("record"), EVENT, 4242, |_| false);
    run_in(dir.path(), &args("clear"), EVENT, 4242, |_| false);
    let (out, _, _) = run_in(dir.path(), &args("report"), "", 1, |_| false);
    assert!(out.is_empty());
}

#[test]
fn bad_input_and_usage() {
    let dir = tempfile::tempdir().unwrap();
    let (_, err, rc) = run_in(dir.path(), &args("record"), "not json", 1, |_| false);
    assert_eq!(rc, 1);
    assert!(err.contains("invalid event"));
    let (_, _, rc) = run_in(dir.path(), &args("bogus"), "", 1, |_| false);
    assert_eq!(rc, 2);
}

#[test]
fn event_without_command_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let ev = r#"{"session_id":"s1","tool_use_id":"t1","tool_input":{"file_path":"x"}}"#;
    let (_, _, rc) = run_in(dir.path(), &args("record"), ev, 1, |_| false);
    assert_eq!(rc, 0);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn climb_skips_shell_wrappers() {
    let lookup = |pid: u32| match pid {
        10 => Some(("sh".to_string(), 20)),
        20 => Some(("bash".to_string(), 30)),
        30 => Some(("claude".to_string(), 1)),
        _ => None,
    };
    assert_eq!(kf_inflight::climb(10, lookup), 30);
    assert_eq!(kf_inflight::climb(30, lookup), 30);
}

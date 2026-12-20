use kf_bottlenecks::{analyze_dir, render_text, run};
use std::fs;

const FIXTURE: &str = concat!(
    r#"{"type":"cost-state","sessionId":"s1","totalAPIDuration":60000,"totalToolDuration":30000,"totalDuration":120000}"#,
    "\n",
    r#"{"type":"assistant","timestamp":"2026-12-15T10:00:00.000Z","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"sleep 30 && gh pr checks 1"}}]}}"#,
    "\n",
    r#"{"type":"assistant","timestamp":"2026-12-15T10:00:01.000Z","message":{"content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"cargo test"}}]}}"#,
    "\n",
    r#"{"type":"user","timestamp":"2026-12-15T10:00:02.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"kf push-guard: blocked cd && git commit"}]}}"#,
    "\n",
    r#"{"type":"user","timestamp":"2026-12-15T10:00:03.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"No such tool available: bash."}]}}"#,
    "\n",
    r#"{"type":"attachment","attachment":{"type":"hook_success","command":"kf push-guard","durationMs":50}}"#,
    "\n",
    r#"{"type":"attachment","attachment":{"type":"hook_success","command":"kf push-guard","durationMs":70}}"#,
    "\n",
);

fn setup() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    fs::create_dir_all(&proj).unwrap();
    fs::write(proj.join("s1.jsonl"), FIXTURE).unwrap();
    fs::write(
        proj.join("old.jsonl"),
        FIXTURE.replace("2026-12-15", "2026-11-01"),
    )
    .unwrap();
    dir
}

#[test]
fn aggregates_time_and_errors() {
    let dir = setup();
    let r = analyze_dir(dir.path(), None);
    assert_eq!(r.sessions, 2);
    assert_eq!(r.model_ms, 120000);
    assert_eq!(r.tool_ms, 60000);
    assert_eq!(r.tool_calls["Bash"], 4);
    assert_eq!(r.polls, 2);
    assert_eq!(r.errors["push-guard"], 2);
    assert_eq!(r.errors["tool-missing"], 2);
    assert_eq!(r.hooks["kf push-guard"], (4, 240));
}

#[test]
fn since_filters_old_sessions() {
    let dir = setup();
    let r = analyze_dir(dir.path(), Some("2026-12-01"));
    assert_eq!(r.sessions, 1);
    assert_eq!(r.errors["push-guard"], 1);
}

#[test]
fn renders_text_and_json() {
    let dir = setup();
    let r = analyze_dir(dir.path(), None);
    let t = render_text(&r);
    assert!(t.contains("push-guard"));
    let args: Vec<String> = ["--dir", dir.path().to_str().unwrap(), "--json"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (out, _, rc) = run(&args);
    assert_eq!(rc, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["sessions"], 2);
}

#[test]
fn pattern_keys_and_allowlist() {
    use kf_bottlenecks::{allow_rule, allowlist, pattern_key, safe_pattern};
    assert_eq!(pattern_key("cd /x && git status -sb"), "git status");
    assert_eq!(pattern_key("git -C /x log"), "git -C");
    assert_eq!(pattern_key("cargo test --workspace"), "cargo test");
    assert_eq!(pattern_key("ls -la"), "ls");
    assert_eq!(pattern_key("rm -rf /tmp/x; echo hi"), "rm");
    assert!(safe_pattern("cargo test"));
    assert!(safe_pattern("rg"));
    assert!(safe_pattern("fd"));
    assert!(!safe_pattern("find"));
    assert!(!safe_pattern("rm"));
    assert!(!safe_pattern("curl"));
    assert_eq!(allow_rule("git status"), "Bash(git status:*)");
    let mut r = kf_bottlenecks::Report::default();
    r.approval_patterns.insert("git status".into(), 8);
    r.approval_patterns.insert("rm".into(), 2);
    let (rules, covered, total) = allowlist(&r);
    assert_eq!(rules, vec!["Bash(git status:*)".to_string()]);
    assert_eq!((covered, total), (8, 10));
}

#[test]
fn approval_errors_are_tied_to_commands() {
    let dir = tempfile::tempdir().unwrap();
    let body = concat!(
        r#"{"type":"assistant","timestamp":"2026-12-15T10:00:00.000Z","message":{"content":[{"type":"tool_use","id":"a1","name":"Bash","input":{"command":"cd /w && git status && ls"}}]}}"#,
        "\n",
        r#"{"type":"user","timestamp":"2026-12-15T10:00:01.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"a1","is_error":true,"content":"This command requires approval"}]}}"#,
        "\n",
    );
    fs::write(dir.path().join("a.jsonl"), body).unwrap();
    let r = analyze_dir(dir.path(), None);
    assert_eq!(r.approval_patterns["git status"], 1);
    let (out, _, rc) = run(&[
        "--dir".into(),
        dir.path().display().to_string(),
        "--allowlist".into(),
    ]);
    assert_eq!(rc, 0);
    assert!(out.contains("Bash(git status:*)"));
}

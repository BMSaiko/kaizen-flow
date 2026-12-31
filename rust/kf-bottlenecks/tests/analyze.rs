#![cfg(test)]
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

fn sp_tree(open_slug: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for state in ["TODO", "Doing", "Done"] {
        fs::create_dir_all(dir.path().join("kaizen-flow").join(state)).unwrap();
    }
    if let Some(slug) = open_slug {
        fs::write(
            dir.path()
                .join("kaizen-flow")
                .join("TODO")
                .join(format!("{slug}.md")),
            "---\nstatus: TODO\n---\n",
        )
        .unwrap();
    }
    fs::write(
        dir.path()
            .join("kaizen-flow")
            .join("Done")
            .join("gargalo-tool-missing-2026-11-01.md"),
        "---\nstatus: Done\n---\n",
    )
    .unwrap();
    dir
}

fn candidate_args(logs: &std::path::Path, sps: &std::path::Path, threshold: &str) -> Vec<String> {
    [
        "--dir",
        logs.to_str().unwrap(),
        "--candidates",
        "--threshold",
        threshold,
        "--sps",
        sps.to_str().unwrap(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

#[test]
fn candidates_flag_new_bottlenecks_above_threshold() {
    let logs = setup();
    let sps = sp_tree(None);
    let (out, _, rc) = run(&candidate_args(logs.path(), sps.path(), "2"));
    assert_eq!(rc, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let list = v["candidates"].as_array().unwrap();
    let keys: Vec<&str> = list.iter().map(|c| c["cause"].as_str().unwrap()).collect();
    assert!(keys.contains(&"push-guard"));
    assert!(keys.contains(&"tool-missing"));
    assert!(list.iter().all(|c| c["existing"].is_null()));
    assert!(list
        .iter()
        .all(|c| c["slug"].as_str().unwrap().starts_with("gargalo-")));
}

#[test]
fn candidates_skip_causes_with_an_open_sp_and_ignore_done() {
    let logs = setup();
    let sps = sp_tree(Some("kaizen-flow-gargalo-push-guard-2026-12-14"));
    let (out, _, rc) = run(&candidate_args(logs.path(), sps.path(), "2"));
    assert_eq!(rc, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let list = v["candidates"].as_array().unwrap();
    let pg = list.iter().find(|c| c["cause"] == "push-guard").unwrap();
    assert_eq!(pg["existing"], "kaizen-flow-gargalo-push-guard-2026-12-14");
    let tm = list.iter().find(|c| c["cause"] == "tool-missing").unwrap();
    assert!(tm["existing"].is_null());
}

#[test]
fn candidates_respect_the_threshold() {
    let logs = setup();
    let sps = sp_tree(None);
    let (out, _, rc) = run(&candidate_args(logs.path(), sps.path(), "100"));
    assert_eq!(rc, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(v["candidates"].as_array().unwrap().is_empty());
}

#[test]
fn measures_gate_time_and_repeats() {
    let dir = setup();
    let r = analyze_dir(dir.path(), None);
    let g = r.gates.get("cargo test").unwrap();
    assert_eq!(g.runs, 2);
    assert_eq!(g.ms, 4000);
    assert!(render_text(&r).contains("gates by time"));
}

#[test]
fn counts_repeated_gate_commands_in_one_session() {
    let dir = tempfile::tempdir().unwrap();
    let t = |id: &str, ts: &str| {
        format!(
            r#"{{"type":"assistant","timestamp":"{ts}","message":{{"content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"cargo test -p x"}}}}]}}}}"#
        )
    };
    let u = |id: &str, ts: &str| {
        format!(
            r#"{{"type":"user","timestamp":"{ts}","message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}","content":"ok"}}]}}}}"#
        )
    };
    let text = [
        t("a", "2026-12-15T10:00:00.000Z"),
        u("a", "2026-12-15T10:01:00.000Z"),
        t("b", "2026-12-15T10:02:00.000Z"),
        u("b", "2026-12-15T10:03:30.000Z"),
    ]
    .join("\n");
    fs::write(dir.path().join("s.jsonl"), text).unwrap();
    let r = analyze_dir(dir.path(), None);
    let g = r.gates.get("cargo test").unwrap();
    assert_eq!((g.runs, g.ms, g.repeats), (2, 150000, 1));
}

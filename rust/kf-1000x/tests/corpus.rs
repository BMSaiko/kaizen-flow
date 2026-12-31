#![cfg(test)]
use kf_1000x::run;
use std::fs;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn write_spec(dir: &std::path::Path, script: &str) -> String {
    let path = dir.join("spec.json");
    let spec = serde_json::json!([{"name": "echo", "args": ["-c", script]}]);
    fs::write(&path, spec.to_string()).unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn record_then_diff_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path(), "echo hello; exit 3");
    let base = dir.path().join("base.json");
    let base = base.to_str().unwrap();
    let (_, err, rc) = run(&args(&[
        "corpus", "record", "--bin", "sh", "--spec", &spec, "--out", base,
    ]));
    assert_eq!(rc, 0, "{err}");
    let (out, _, rc) = run(&args(&[
        "corpus",
        "diff",
        "--bin",
        "sh",
        "--spec",
        &spec,
        "--baseline",
        base,
    ]));
    assert_eq!(rc, 0);
    assert!(out.contains("0 differences"));
}

#[test]
fn changed_output_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path(), "echo hello");
    let base = dir.path().join("base.json");
    let base = base.to_str().unwrap();
    run(&args(&[
        "corpus", "record", "--bin", "sh", "--spec", &spec, "--out", base,
    ]));
    let changed = write_spec(dir.path(), "echo goodbye");
    let (out, _, rc) = run(&args(&[
        "corpus",
        "diff",
        "--bin",
        "sh",
        "--spec",
        &changed,
        "--baseline",
        base,
    ]));
    assert_eq!(rc, 1);
    assert!(out.contains("echo"));
    assert!(out.contains("stdout"));
}

#[test]
fn changed_exit_code_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path(), "exit 0");
    let base = dir.path().join("base.json");
    let base = base.to_str().unwrap();
    run(&args(&[
        "corpus", "record", "--bin", "sh", "--spec", &spec, "--out", base,
    ]));
    let changed = write_spec(dir.path(), "exit 4");
    let (out, _, rc) = run(&args(&[
        "corpus",
        "diff",
        "--bin",
        "sh",
        "--spec",
        &changed,
        "--baseline",
        base,
    ]));
    assert_eq!(rc, 1);
    assert!(out.contains("rc"));
}

#[test]
fn signal_killed_case_records_rc_minus_one() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path(), "kill -9 $$");
    let base = dir.path().join("base.json");
    let (_, err, rc) = run(&args(&[
        "corpus",
        "record",
        "--bin",
        "sh",
        "--spec",
        &spec,
        "--out",
        base.to_str().unwrap(),
    ]));
    assert_eq!(rc, 0, "{err}");
    let text = fs::read_to_string(&base).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value[0]["rc"], serde_json::json!(-1));
}

#[test]
fn timestamps_are_normalized() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_spec(dir.path(), "echo at 2026-01-01T10:00:00");
    let base = dir.path().join("base.json");
    let base = base.to_str().unwrap();
    run(&args(&[
        "corpus", "record", "--bin", "sh", "--spec", &first, "--out", base,
    ]));
    let second = write_spec(dir.path(), "echo at 2027-05-05T23:59:59");
    let (_, _, rc) = run(&args(&[
        "corpus",
        "diff",
        "--bin",
        "sh",
        "--spec",
        &second,
        "--baseline",
        base,
    ]));
    assert_eq!(rc, 0);
}

#[test]
fn missing_spec_fails() {
    let (_, err, rc) = run(&args(&[
        "corpus",
        "record",
        "--bin",
        "sh",
        "--spec",
        "/nonexistent/x.json",
        "--out",
        "/tmp/claude-1000/s/none.json",
    ]));
    assert_eq!(rc, 1);
    assert!(!err.is_empty());
}

#[test]
fn help_flags_print_usage_without_writing_the_baseline() {
    for flag in ["--help", "-h"] {
        let out = std::env::temp_dir().join(format!(
            "kf-corpus-help-{}-{}.json",
            std::process::id(),
            flag.trim_start_matches('-')
        ));
        let _ = std::fs::remove_file(&out);
        let args: Vec<String> = ["record", flag, "--out", out.to_str().unwrap()]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (stdout, _, rc) = kf_1000x::corpus::run(&args);
        assert_eq!(rc, 0);
        assert!(stdout.starts_with("usage: kf 1000x corpus"), "{stdout}");
        assert!(!out.exists(), "{flag} wrote the baseline");
    }
}

#[test]
fn version_bump_does_not_change_the_recorded_output() {
    let old = kf_1000x::corpus::normalize("{\"version\": \"0.4.0\"}\n");
    let new = kf_1000x::corpus::normalize("{\"version\": \"0.5.0\"}\n");
    assert_eq!(old, new);
    assert_eq!(old, "{\"version\": \"<version>\"}\n");
}

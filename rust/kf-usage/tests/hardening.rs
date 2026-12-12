use kf_usage::pricing::Pricing;
use kf_usage::sources::{num, read_claude, read_codex};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn jl(path: &Path, rows: &[Value]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    fs::write(path, text).unwrap();
}

fn claude_row(ts: &str, mid: &str, model: &str) -> Value {
    json!({
        "type": "assistant",
        "timestamp": ts,
        "requestId": format!("r{mid}"),
        "message": {
            "id": mid,
            "model": model,
            "usage": {
                "input_tokens": 1000,
                "output_tokens": 500,
                "cache_read_input_tokens": 2000,
                "cache_creation_input_tokens": 400
            }
        }
    })
}

fn codex_session(path: &Path, model: &str, usages: &[(Value, Value)]) {
    let mut rows = vec![
        json!({"timestamp": "2026-10-20T10:00:00Z", "type": "session_meta", "payload": {"id": "abcdef0123456789"}}),
        json!({"timestamp": "2026-10-20T10:00:01Z", "type": "turn_context", "payload": {"model": model}}),
    ];
    for (n, (last, total)) in usages.iter().enumerate() {
        rows.push(json!({
            "timestamp": format!("2026-10-20T10:0{}:00Z", n + 2),
            "type": "event_msg",
            "payload": {"type": "token_count", "info": {"last_token_usage": last, "total_token_usage": total}}
        }));
    }
    jl(path, &rows);
}

#[test]
fn claude_unrecognised_usage_warns() {
    let dir = tempfile::tempdir().unwrap();
    let bad = json!({"type": "assistant", "timestamp": "2026-10-20T10:00:00Z", "message": {"id": "x", "model": "m", "tokens": 5}});
    jl(
        &dir.path().join("p").join("s.jsonl"),
        &[
            claude_row("2026-10-20T10:00:00Z", "a", "claude-sonnet-5-5"),
            bad,
        ],
    );
    let result = read_claude(dir.path());
    assert_eq!(result.records.len(), 1);
    assert_eq!(result.unknown, 1);
}

#[test]
fn codex_unrecognised_info_warns_but_null_info_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![
        json!({"timestamp": "2026-10-20T10:00:01Z", "type": "event_msg", "payload": {"type": "token_count", "info": {"usage": {"input": 1}}}}),
        json!({"timestamp": "2026-10-20T10:00:02Z", "type": "event_msg", "payload": {"type": "token_count", "info": null}}),
    ];
    jl(&dir.path().join("2026").join("r.jsonl"), &rows);
    let result = read_codex(dir.path());
    assert!(result.records.is_empty());
    assert_eq!(result.unknown, 1);
}

#[test]
fn known_formats_stay_silent() {
    let dir = tempfile::tempdir().unwrap();
    jl(
        &dir.path().join("p").join("s.jsonl"),
        &[claude_row("2026-10-20T10:00:00Z", "a", "claude-sonnet-5-5")],
    );
    let result = read_claude(dir.path());
    assert_eq!(result.unknown, 0);
}

#[test]
fn synthetic_model_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    jl(
        &dir.path().join("p").join("s.jsonl"),
        &[
            claude_row("2026-10-20T10:00:00Z", "m1", "<synthetic>"),
            claude_row("2026-10-20T10:01:00Z", "m2", "claude-sonnet-5-5"),
        ],
    );
    let recs = read_claude(dir.path()).records;
    let models: Vec<&str> = recs.iter().map(|r| r.model.as_str()).collect();
    assert_eq!(models, vec!["claude-sonnet-5-5"]);
}

#[test]
fn num_coercion() {
    let cases = vec![
        (json!(5), 5),
        (json!(5.9), 5),
        (json!("7"), 0),
        (json!(-3), 0),
        (Value::Null, 0),
        (json!(true), 0),
        (json!([1]), 0),
    ];
    for (v, expected) in cases {
        assert_eq!(num(Some(&v)), expected, "input {v}");
    }
    assert_eq!(num(None), 0);
}

fn run_cli(args: &[&str]) -> (String, String, i32) {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    kf_usage::run(&owned)
}

#[test]
fn bad_since_days_week_exit_with_message() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = dir.path().display().to_string();
    let cases: Vec<(Vec<String>, &str)> = vec![
        (
            vec!["usage".into(), "--since".into(), "foo".into()],
            "invalid --since",
        ),
        (
            vec!["usage".into(), "--days".into(), "0".into()],
            "--days must",
        ),
        (
            vec!["usage".into(), "--days".into(), "-2".into()],
            "--days must",
        ),
        (
            vec![
                "report".into(),
                "--week".into(),
                "2026-W99".into(),
                "--print".into(),
            ],
            "invalid --week",
        ),
        (
            vec![
                "report".into(),
                "--week".into(),
                "x".into(),
                "--print".into(),
            ],
            "invalid --week",
        ),
    ];
    for (mut args, expected) in cases {
        args.extend(["--repo".to_string(), tmp.clone()]);
        args.extend(["--claude-root".to_string(), tmp.clone()]);
        args.extend(["--codex-root".to_string(), tmp.clone()]);
        let (_out, err, rc) = run_cli(&args.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        assert_eq!(rc, 2, "args {args:?}");
        assert!(err.starts_with(expected), "args {args:?} err {err:?}");
    }
}

#[test]
fn prices_without_out_or_malformed() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("p.json");
    for body in [
        r#"{"models": {"m": {"in": 1}}}"#,
        r#"{"models": []}"#,
        "[]",
        "not json",
        r#"{"models": {"m": {"in": "1", "out": 2}}}"#,
    ] {
        fs::write(&f, body).unwrap();
        assert!(Pricing::load(Some(&f)).is_err(), "body {body}");
    }
    assert!(Pricing::load(Some(&dir.path().join("missing.json"))).is_err());
}

#[test]
fn claude_rows_without_ids_are_not_collapsed() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = Vec::new();
    for n in 0..3 {
        let mut r = claude_row(&format!("2026-10-20T10:0{n}:00Z"), "x", "claude-sonnet-5-5");
        r["message"].as_object_mut().unwrap().remove("id");
        r.as_object_mut().unwrap().remove("requestId");
        rows.push(r);
    }
    jl(&dir.path().join("proj").join("s1.jsonl"), &rows);
    assert_eq!(read_claude(dir.path()).records.len(), 3);
}

#[test]
fn bad_token_values_and_unreadable_lines() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = claude_row("2026-10-20T10:00:00Z", "a", "claude-sonnet-5-5");
    let usage = r["message"]["usage"].as_object_mut().unwrap();
    usage.insert("input_tokens".into(), json!("9"));
    usage.insert("output_tokens".into(), json!(-4));
    usage.insert("cache_read_input_tokens".into(), Value::Null);
    let p = dir.path().join("proj").join("s1.jsonl");
    jl(&p, &[r]);
    use std::io::Write;
    fs::OpenOptions::new()
        .append(true)
        .open(&p)
        .unwrap()
        .write_all(b"\xff\xfe not json\n[1,2]\n\"str\"\n")
        .unwrap();
    fs::create_dir(dir.path().join("proj").join("dir.jsonl")).unwrap();
    let recs = read_claude(dir.path()).records;
    assert_eq!(recs.len(), 1);
    assert_eq!(
        (recs[0].input, recs[0].output, recs[0].cache_read),
        (0, 0, 0)
    );
}

#[test]
fn codex_bad_values() {
    let dir = tempfile::tempdir().unwrap();
    codex_session(
        &dir.path().join("a").join("rollout-x.jsonl"),
        "gpt-x",
        &[(
            json!({"input_tokens": "5", "output_tokens": -1, "cached_input_tokens": 99}),
            json!({"t": 1}),
        )],
    );
    let recs = read_codex(dir.path()).records;
    assert_eq!(recs.len(), 1);
    assert_eq!(
        (recs[0].input, recs[0].output, recs[0].cache_read),
        (0, 0, 99)
    );
}

#[test]
fn non_string_timestamp_and_model() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = claude_row("2026-10-20T10:00:00Z", "a", "claude-sonnet-5-5");
    r["message"]["model"] = json!(7);
    let mut bad = claude_row("2026-10-20T10:00:00Z", "b", "claude-sonnet-5-5");
    bad["timestamp"] = json!(12345);
    jl(&dir.path().join("proj").join("s1.jsonl"), &[r, bad]);
    let recs = read_claude(dir.path()).records;
    let models: Vec<&str> = recs.iter().map(|x| x.model.as_str()).collect();
    assert_eq!(models, vec!["?"]);
}

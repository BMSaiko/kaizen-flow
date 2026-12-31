#![cfg(test)]
use kf_usage::pricing::{ModelPrice, Pricing};
use kf_usage::sources::read_claude;
use std::fs;
use std::path::Path;

fn jl(path: &Path, rows: &[serde_json::Value]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
    fs::write(path, text).unwrap();
}

fn claude_row(
    ts: &str,
    mid: &str,
    model: &str,
    i: i64,
    o: i64,
    cr: i64,
    cw: i64,
) -> serde_json::Value {
    serde_json::json!({
        "type": "assistant",
        "timestamp": ts,
        "requestId": format!("r{mid}"),
        "message": {
            "id": mid,
            "model": model,
            "usage": {
                "input_tokens": i,
                "output_tokens": o,
                "cache_read_input_tokens": cr,
                "cache_creation_input_tokens": cw
            }
        }
    })
}

fn price(input: f64, output: f64, cache_read: Option<f64>, cache_write: Option<f64>) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read,
        cache_write,
    }
}

#[test]
fn cost_per_million() {
    let p = Pricing::from_models(vec![("m".to_string(), price(2.0, 10.0, Some(0.1), None))]);
    let cost = p
        .cost(1_000_000, 1_000_000, 1_000_000, 1_000_000, "m")
        .unwrap();
    assert!((cost - (2.0 + 10.0 + 0.1 + 2.5)).abs() < 1e-9);
}

#[test]
fn longest_prefix_wins() {
    let p = Pricing::from_models(vec![
        ("gpt".to_string(), price(1.0, 1.0, None, None)),
        ("gpt-mini".to_string(), price(0.1, 0.1, None, None)),
    ]);
    assert!((p.lookup("gpt-mini-2026-01-01").unwrap().input - 0.1).abs() < 1e-9);
}

#[test]
fn unknown_model_is_none_not_error() {
    let p = Pricing::from_models(vec![]);
    assert!(p.cost(0, 0, 0, 0, "mystery").is_none());
}

#[test]
fn bundled_file_loads() {
    let p = Pricing::load(None).unwrap();
    assert!(p.lookup("claude-sonnet-5-5-20261001").is_some());
}

#[test]
fn load_custom_file() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("p.json");
    fs::write(&f, r#"{"models": {"gpt-x": {"in": 1.0, "out": 2.0}}}"#).unwrap();
    let p = Pricing::load(Some(&f)).unwrap();
    assert!((p.lookup("gpt-x").unwrap().output - 2.0).abs() < 1e-9);
}

#[test]
fn claude_dedupes_by_message() {
    let dir = tempfile::tempdir().unwrap();
    let row = claude_row(
        "2026-10-20T10:00:00Z",
        "m1",
        "claude-sonnet-5-5",
        1000,
        500,
        2000,
        400,
    );
    let other = claude_row(
        "2026-10-20T10:01:00Z",
        "m2",
        "claude-sonnet-5-5",
        1000,
        500,
        2000,
        400,
    );
    let user = serde_json::json!({"type": "user", "message": {"content": "hi"}});
    jl(
        &dir.path().join("proj").join("11112222-aaaa.jsonl"),
        &[row.clone(), row, other, user],
    );
    let recs = read_claude(dir.path()).records;
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[0].session, "11112222");
    assert_eq!(
        (
            recs[0].input,
            recs[0].output,
            recs[0].cache_read,
            recs[0].cache_write
        ),
        (1000, 500, 2000, 400)
    );
}

#[test]
fn empty_or_missing_root() {
    let dir = tempfile::tempdir().unwrap();
    assert!(read_claude(&dir.path().join("none")).records.is_empty());
}

fn fixture(dir: &Path) {
    jl(
        &dir.join("c").join("proj").join("aaaa1111.jsonl"),
        &[claude_row(
            "2026-10-20T10:00:00Z",
            "m1",
            "claude-sonnet-5-5",
            1_000_000,
            0,
            0,
            0,
        )],
    );
    jl(
        &dir.join("c").join("proj").join("bbbb2222.jsonl"),
        &[claude_row(
            "2026-10-20T11:00:00Z",
            "m2",
            "gpt-unpriced",
            0,
            10,
            0,
            0,
        )],
    );
}

fn argv(dir: &Path) -> Vec<String> {
    vec![
        "--repo".into(),
        dir.display().to_string(),
        "--claude-root".into(),
        dir.join("c").display().to_string(),
    ]
}

#[test]
fn usage_totals_and_unpriced_warning() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let mut args = vec!["usage".to_string()];
    args.extend(argv(dir.path()));
    let (out, _err, rc) = kf_usage::run(&args);
    assert_eq!(rc, 0);
    assert!(out.contains("2026-10-20"));
    assert!(out.contains("claude-sonnet-5-5"));
    assert!(out.contains("| gpt-unpriced | 1 | 10 | 0 | n/a |"));
    assert!(out.contains("Warning: no price for gpt-unpriced"));
    assert!(out.contains("| claude-sonnet-5-5 | 1 | 0 | 0 | 2.00 |"));
}

#[test]
fn config_prices_price_unknown_models() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    fs::write(
        dir.path().join("p.json"),
        r#"{"models": {"gpt-unpriced": {"in": 10.0, "out": 20.0}, "claude-sonnet": {"in": 2.0, "out": 10.0}}}"#,
    )
    .unwrap();
    fs::write(
        dir.path().join("kaizen.config.json"),
        r#"{"prices": "p.json"}"#,
    )
    .unwrap();
    let mut args = vec!["usage".to_string()];
    args.extend(argv(dir.path()));
    let (out, _, rc) = kf_usage::run(&args);
    assert_eq!(rc, 0);
    assert!(out.contains("| gpt-unpriced | 1 | 10 | 0 | 0.00 |"));
    assert!(!out.contains("Warning"));
}

#[test]
fn report_writes_week_file_metrics_only() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let mut args = vec!["report".to_string()];
    args.extend(argv(dir.path()));
    args.extend(["--week".to_string(), "2026-W43".to_string()]);
    let (out, _, rc) = kf_usage::run(&args);
    assert_eq!(rc, 0);
    let path = dir.path().join("reports").join("usage").join("2026-W43.md");
    assert_eq!(out.trim(), path.display().to_string());
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("week: 2026-W43"));
    assert!(text.contains("2026-10-20"));
}

#[test]
fn report_empty_week() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let mut args = vec!["report".to_string()];
    args.extend(argv(dir.path()));
    args.extend([
        "--week".to_string(),
        "2026-W01".to_string(),
        "--print".to_string(),
    ]);
    let (out, _, rc) = kf_usage::run(&args);
    assert_eq!(rc, 0);
    assert!(out.contains("No usage this week."));
}

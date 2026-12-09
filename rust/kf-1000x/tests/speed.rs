use kf_1000x::run;
use kf_1000x::speed::{Change, classify, parse_hyperfine};
use std::fs;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn write_samples(dir: &std::path::Path, file: &str, items: &[(&str, f64)]) -> String {
    let value: Vec<_> = items
        .iter()
        .map(|(n, m)| serde_json::json!({"name": n, "median_ms": m, "min_ms": m}))
        .collect();
    let path = dir.join(file);
    fs::write(&path, serde_json::to_string(&value).unwrap()).unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn hyperfine_json_is_parsed_to_milliseconds() {
    let s = parse_hyperfine("x", r#"{"results":[{"median":0.0045,"min":0.0024}]}"#).unwrap();
    assert!((s.median_ms - 4.5).abs() < 1e-9);
    assert!((s.min_ms - 2.4).abs() < 1e-9);
    let v2 = parse_hyperfine(
        "x",
        r#"{"results":[{"summary":{"time_wall_clock":{"median":0.001,"min":0.0005}}}]}"#,
    )
    .unwrap();
    assert!((v2.median_ms - 1.0).abs() < 1e-9);
    assert!(parse_hyperfine("x", r#"{"results":[]}"#).is_err());
}

#[test]
fn classify_uses_tolerance_both_ways() {
    assert_eq!(classify(10.0, 11.0, 20.0), Change::Same);
    assert!(matches!(classify(10.0, 13.0, 20.0), Change::Regression(_)));
    assert!(matches!(classify(10.0, 5.0, 20.0), Change::Gain(_)));
}

#[test]
fn compare_flags_regression_gain_and_bottleneck() {
    let d = tempfile::tempdir().unwrap();
    let base = write_samples(d.path(), "b.json", &[("fast", 4.0), ("slow", 100.0)]);
    let cur = write_samples(d.path(), "c.json", &[("fast", 2.0), ("slow", 150.0)]);
    let (out, _, rc) = run(&args(&[
        "speed",
        "compare",
        "--baseline",
        &base,
        "--current",
        &cur,
    ]));
    assert_eq!(rc, 1);
    assert!(out.contains("fast: gain x2.00"));
    assert!(out.contains("slow: regression x1.50"));
    assert!(out.contains("bottleneck: slow"));
}

#[test]
fn compare_passes_when_only_gains() {
    let d = tempfile::tempdir().unwrap();
    let base = write_samples(d.path(), "b.json", &[("a", 10.0)]);
    let cur = write_samples(d.path(), "c.json", &[("a", 1.0)]);
    let (_, _, rc) = run(&args(&[
        "speed",
        "compare",
        "--baseline",
        &base,
        "--current",
        &cur,
    ]));
    assert_eq!(rc, 0);
}

#[test]
fn record_measures_with_hyperfine_and_compare_roundtrips() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("base.json");
    let out = out.to_str().unwrap();
    let (text, err, rc) = run(&args(&[
        "speed",
        "record",
        "--runs",
        "10",
        "--out",
        out,
        "--cmd",
        "true=true",
    ]));
    assert_eq!(rc, 0, "{err}");
    assert!(text.contains("true: median"));
    let (_, _, rc) = run(&args(&[
        "speed",
        "compare",
        "--baseline",
        out,
        "--current",
        out,
    ]));
    assert_eq!(rc, 0);
}

#[test]
fn usage_errors() {
    assert_eq!(run(&args(&["speed"])).2, 2);
    assert_eq!(run(&args(&["speed", "record", "--out", "x"])).2, 2);
    assert_eq!(run(&args(&["speed", "compare"])).2, 2);
}

#[test]
fn record_refuses_a_command_that_exits_nonzero() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("base.json");
    let out = out.to_str().unwrap();
    let (text, err, rc) = run(&args(&[
        "speed",
        "record",
        "--runs",
        "5",
        "--out",
        out,
        "--cmd",
        "bad=false",
    ]));
    assert_eq!(rc, 1, "{text}{err}");
    assert!(err.contains("bad"), "{err}");
    assert!(!std::path::Path::new(out).exists());
}

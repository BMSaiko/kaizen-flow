#![cfg(test)]
mod common;

use common::{args, write_script};
use kf_1000x::run;
use kf_1000x::speed::{
    check_record_cwd, classify, find_vault_root, is_vault_root, parse_hyperfine, Change,
};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const FAKE_HYPERFINE: &str = r#"#!/bin/sh
while [ $# -gt 0 ]; do
  if [ "$1" = "--export-json" ]; then
    printf '%s' '{"results":[{"summary":{"time_wall_clock":{"median":0.004,"min":0.002}}}]}' > "$2"
  fi
  shift
done
"#;

fn fake_hyperfine(dir: &std::path::Path, name: &str) -> String {
    write_script(dir, name, FAKE_HYPERFINE)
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

fn cwd_lock() -> &'static Mutex<()> {
    static M: OnceLock<Mutex<()>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(()))
}

fn lock_cwd() -> std::sync::MutexGuard<'static, ()> {
    cwd_lock().lock().unwrap_or_else(|p| p.into_inner())
}

fn make_vault(dir: &Path) -> std::path::PathBuf {
    let vault = dir.join("vault");
    fs::create_dir_all(vault.join(".claude")).unwrap();
    fs::write(vault.join("AGENTS.md"), "# vault\n").unwrap();
    vault
}

fn enter_vault(dir: &Path) -> std::path::PathBuf {
    let vault = make_vault(dir);
    std::env::set_current_dir(&vault).unwrap();
    vault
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
fn classify_boundaries_at_the_tolerance_edge() {
    assert_eq!(classify(0.0, 5.0, 20.0), Change::Same);
    assert_eq!(classify(5.0, 0.0, 20.0), Change::Same);
    assert_eq!(classify(10.0, 12.0, 20.0), Change::Same);
    assert_eq!(classify(12.0, 10.0, 20.0), Change::Same);
    assert!(matches!(classify(10.0, 15.0, 20.0), Change::Regression(_)));
    assert!(matches!(classify(15.0, 10.0, 20.0), Change::Gain(_)));
}

#[test]
fn is_vault_root_requires_both_agents_and_claude() {
    let d = tempfile::tempdir().unwrap();
    let only_agents = d.path().join("only-agents");
    fs::create_dir(&only_agents).unwrap();
    fs::write(only_agents.join("AGENTS.md"), "# x\n").unwrap();
    let only_claude = d.path().join("only-claude");
    fs::create_dir_all(only_claude.join(".claude")).unwrap();
    assert!(!is_vault_root(&only_agents));
    assert!(!is_vault_root(&only_claude));
}

#[test]
fn check_record_cwd_with_empty_kf_root_falls_back_to_the_walk() {
    let d = tempfile::tempdir().unwrap();
    let vault = make_vault(d.path());
    assert_eq!(
        check_record_cwd(&vault, Some(Path::new(""))).unwrap(),
        vault
    );
}

#[test]
fn record_uses_kf_root_and_refuses_a_mismatched_cwd() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    let vault_a = make_vault(d.path());
    let vault_b = d.path().join("vault-b");
    fs::create_dir_all(vault_b.join(".claude")).unwrap();
    fs::write(vault_b.join("AGENTS.md"), "# b\n").unwrap();
    std::env::set_current_dir(&vault_b).unwrap();
    std::env::set_var("KF_ROOT", vault_a.to_str().unwrap());
    let fake = fake_hyperfine(d.path(), "fakehyperfinekfroot");
    let out = d.path().join("base.json");
    let (_, err, rc) = run(&args(&[
        "speed",
        "record",
        "--out",
        out.to_str().unwrap(),
        "--hyperfine",
        &fake,
        "--cmd",
        "a=true",
    ]));
    std::env::remove_var("KF_ROOT");
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains("vault root"), "{err}");
    assert!(!out.exists());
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
fn compare_warns_when_measured_with_a_single_run() {
    let d = tempfile::tempdir().unwrap();
    let base = write_samples(d.path(), "b.json", &[("a", 10.0)]);
    let cur = d.path().join("c.json");
    fs::write(
        &cur,
        serde_json::to_string(&serde_json::json!([
            {"name": "a", "median_ms": 8.0, "min_ms": 7.0, "runs": 1}
        ]))
        .unwrap(),
    )
    .unwrap();
    let (out, _, rc) = run(&args(&[
        "speed",
        "compare",
        "--baseline",
        &base,
        "--current",
        cur.to_str().unwrap(),
    ]));
    assert_eq!(rc, 0);
    assert!(out.contains("warning: a: measured with 1 run"), "{out}");
    assert!(out.contains("(minimum 5 samples)"), "{out}");
}

#[test]
fn compare_is_silent_with_enough_runs() {
    let d = tempfile::tempdir().unwrap();
    let base = write_samples(d.path(), "b.json", &[("a", 10.0)]);
    let cur = d.path().join("c.json");
    fs::write(
        &cur,
        serde_json::to_string(&serde_json::json!([
            {"name": "a", "median_ms": 8.0, "min_ms": 7.0, "runs": 100}
        ]))
        .unwrap(),
    )
    .unwrap();
    let (out, _, rc) = run(&args(&[
        "speed",
        "compare",
        "--baseline",
        &base,
        "--current",
        cur.to_str().unwrap(),
    ]));
    assert_eq!(rc, 0);
    assert!(!out.contains("warning"), "{out}");
}

#[test]
fn record_stores_the_run_count() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    enter_vault(d.path());
    let fake = fake_hyperfine(d.path(), "fakehyperfineruns");
    let out = d.path().join("base.json");
    let out = out.to_str().unwrap();
    let (_, err, rc) = run(&args(&[
        "speed",
        "record",
        "--runs",
        "3",
        "--out",
        out,
        "--hyperfine",
        &fake,
        "--cmd",
        "a=true",
    ]));
    assert_eq!(rc, 0, "{err}");
    let samples: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(out).unwrap()).unwrap();
    assert_eq!(samples[0]["runs"], 3);
}

#[test]
fn record_measures_with_hyperfine_and_compare_roundtrips() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    enter_vault(d.path());
    let fake = fake_hyperfine(d.path(), "fakehyperfine");
    let out = d.path().join("base.json");
    let out = out.to_str().unwrap();
    let (text, err, rc) = run(&args(&[
        "speed",
        "record",
        "--runs",
        "10",
        "--out",
        out,
        "--hyperfine",
        &fake,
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
    let (_, err, rc) = run(&args(&["speed"]));
    assert_eq!(rc, 2);
    assert!(err.contains("--hyperfine"), "{err}");
    assert!(err.contains("--tolerance"), "{err}");
    assert_eq!(run(&args(&["speed", "record", "--out", "x"])).2, 2);
    assert_eq!(run(&args(&["speed", "compare"])).2, 2);
}

#[test]
fn record_refuses_a_command_that_exits_nonzero() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    enter_vault(d.path());
    let fake = write_script(
        d.path(),
        "fakehyperfinefail",
        "#!/bin/sh\necho 'boom' >&2\nexit 3\n",
    );
    let out = d.path().join("base.json");
    let out = out.to_str().unwrap();
    let (text, err, rc) = run(&args(&[
        "speed",
        "record",
        "--runs",
        "5",
        "--out",
        out,
        "--hyperfine",
        &fake,
        "--cmd",
        "bad=false",
    ]));
    assert_eq!(rc, 1, "{text}{err}");
    assert!(err.contains("bad"), "{err}");
    assert!(err.contains("boom"), "{err}");
    assert!(!std::path::Path::new(out).exists());
}

#[test]
fn record_measures_through_the_hyperfine_seam() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    enter_vault(d.path());
    let fake = fake_hyperfine(d.path(), "fakehyperfineseam");
    let out = d.path().join("base.json");
    let out = out.to_str().unwrap();
    let (text, err, rc) = run(&args(&[
        "speed",
        "record",
        "--runs",
        "3",
        "--out",
        out,
        "--hyperfine",
        &fake,
        "--cmd",
        "one=true",
        "--cmd",
        "two=true",
    ]));
    assert_eq!(rc, 0, "{err}");
    assert!(text.contains("one: median 4.00 ms, min 2.00 ms"), "{text}");
    assert!(text.contains("two: median 4.00 ms, min 2.00 ms"), "{text}");
    let samples: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(out).unwrap()).unwrap();
    assert_eq!(samples.len(), 2);
    assert_eq!(samples[0]["name"], "one");
    assert_eq!(samples[0]["median_ms"], 4.0);
    assert_eq!(samples[0]["min_ms"], 2.0);
    assert_eq!(samples[1]["name"], "two");
}

#[test]
fn record_fails_when_the_hyperfine_binary_is_missing() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    enter_vault(d.path());
    let out = d.path().join("base.json");
    let out = out.to_str().unwrap();
    let (_, err, rc) = run(&args(&[
        "speed",
        "record",
        "--out",
        out,
        "--hyperfine",
        d.path().join("no-such-binary").to_str().unwrap(),
        "--cmd",
        "a=true",
    ]));
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains("a:"), "{err}");
    assert!(!std::path::Path::new(out).exists());
}

#[test]
fn record_refuses_a_subdirectory_and_says_where_the_baseline_is_valid() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    let vault = make_vault(d.path());
    let sub = vault.join("notes");
    fs::create_dir(&sub).unwrap();
    std::env::set_current_dir(&sub).unwrap();
    let fake = fake_hyperfine(d.path(), "fakehyperfinecwd");
    let out = d.path().join("base.json");
    let (_, err, rc) = run(&args(&[
        "speed",
        "record",
        "--out",
        out.to_str().unwrap(),
        "--hyperfine",
        &fake,
        "--cmd",
        "a=true",
    ]));
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains("vault root"), "{err}");
    assert!(err.contains(vault.to_str().unwrap()), "{err}");
    assert!(!out.exists());
}

#[test]
fn record_refuses_outside_any_vault() {
    let _g = lock_cwd();
    let d = tempfile::tempdir().unwrap();
    let bare = d.path().join("bare");
    fs::create_dir(&bare).unwrap();
    std::env::set_current_dir(&bare).unwrap();
    let fake = fake_hyperfine(d.path(), "fakehyperfinecwd2");
    let out = d.path().join("base.json");
    let (_, err, rc) = run(&args(&[
        "speed",
        "record",
        "--out",
        out.to_str().unwrap(),
        "--hyperfine",
        &fake,
        "--cmd",
        "a=true",
    ]));
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains("vault root"), "{err}");
}

#[test]
fn check_record_cwd_accepts_root_rejects_subdir_and_honours_kf_root() {
    let d = tempfile::tempdir().unwrap();
    let vault = make_vault(d.path());
    let sub = vault.join("deep").join("deeper");
    fs::create_dir_all(&sub).unwrap();

    assert_eq!(check_record_cwd(&vault, None).unwrap(), vault);
    assert_eq!(find_vault_root(&sub).unwrap(), vault);

    let err = check_record_cwd(&sub, None).unwrap_err();
    assert!(err.contains("vault root"), "{err}");
    assert!(err.contains(vault.to_str().unwrap()), "{err}");

    let err = check_record_cwd(&sub, Some(&vault)).unwrap_err();
    assert!(err.contains(vault.to_str().unwrap()), "{err}");

    let other = d.path().join("other-vault");
    fs::create_dir_all(other.join(".claude")).unwrap();
    fs::write(other.join("AGENTS.md"), "# other\n").unwrap();
    assert_eq!(check_record_cwd(&other, Some(&other)).unwrap(), other);
    assert!(check_record_cwd(&vault, Some(&other)).is_err());

    let bare = d.path().join("bare-cwd");
    fs::create_dir(&bare).unwrap();
    if find_vault_root(&bare).is_none() {
        let err = check_record_cwd(&bare, None).unwrap_err();
        assert!(err.contains("no AGENTS.md"), "{err}");
    }
}

#[test]
fn check_record_cwd_canonicalises_symlinks_and_relative_kf_root() {
    let d = tempfile::tempdir().unwrap();
    let vault = make_vault(d.path());
    let link = d.path().join("vault-link");
    std::os::unix::fs::symlink(&vault, &link).unwrap();

    assert_eq!(check_record_cwd(&link, Some(&link)).unwrap(), link);
    assert_eq!(check_record_cwd(&vault, Some(&link)).unwrap(), link);
    assert_eq!(check_record_cwd(&link, Some(&vault)).unwrap(), vault);

    let _guard = lock_cwd();
    let saved = std::env::current_dir().unwrap();
    std::env::set_current_dir(&vault).unwrap();
    assert!(check_record_cwd(&std::env::current_dir().unwrap(), Some(Path::new("."))).is_ok());
    std::env::set_current_dir(&saved).unwrap();
}

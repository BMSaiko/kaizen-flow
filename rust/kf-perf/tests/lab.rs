use kf_perf::stats::{self, Sample, Verdict};
use std::path::Path;

fn sample(median: f64, iqr: f64) -> Sample {
    Sample {
        name: "c".to_string(),
        usage: "c".to_string(),
        rc: 0,
        median_ms: median,
        p25_ms: median,
        p95_ms: median,
        iqr_ms: iqr,
        runs: 10,
    }
}

fn run(args: &[&str]) -> (String, String, i32) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    kf_perf::run(&args, Path::new("."))
}

#[test]
fn percentiles_interpolate_between_samples() {
    let s = stats::summarize("c", "c", 0, &[0.004, 0.001, 0.003, 0.002]);
    assert!((s.median_ms - 2.5).abs() < 1e-9);
    assert!((s.p25_ms - 1.75).abs() < 1e-9);
    assert!((s.p95_ms - 3.85).abs() < 1e-9);
}

#[test]
fn gain_must_exceed_noise_to_count() {
    let base = sample(100.0, 1.0);
    assert_eq!(stats::verdict(&base, &sample(70.0, 1.0)), Verdict::Faster);
    assert_eq!(stats::verdict(&base, &sample(70.0, 15.0)), Verdict::Same);
    assert_eq!(stats::verdict(&base, &sample(85.0, 1.0)), Verdict::Same);
}

#[test]
fn small_or_noisy_slowdowns_do_not_flag_a_regression() {
    assert_eq!(
        stats::verdict(&sample(4.0, 0.1), &sample(5.5, 0.1)),
        Verdict::Same
    );
    assert_eq!(
        stats::verdict(&sample(100.0, 20.0), &sample(135.0, 20.0)),
        Verdict::Same
    );
    assert_eq!(
        stats::verdict(&sample(100.0, 2.0), &sample(130.0, 2.0)),
        Verdict::Slower
    );
}

#[test]
fn usage_counts_only_kf_in_command_position() {
    let found = kf_perf::usage::commands_in(
        "cd x && kf sp-list --json | head; /home/u/.cargo/bin/kf guard\necho kf health; rg kf src",
    );
    assert_eq!(found, ["sp-list", "guard"]);
    assert_eq!(
        kf_perf::usage::commands_in("kf sb-worktree needs x.md"),
        ["sb-worktree", "sb-worktree needs"]
    );
}

#[test]
fn compare_exits_one_only_on_regression() {
    let dir = kf_test::scratch("kf-perf-compare");
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, host: &str, median: f64| {
        let path = dir.join(name);
        kf_perf::scan::Report {
            commit: String::new(),
            host: host.to_string(),
            cpus: 8,
            load_start: 0.0,
            load_end: 0.0,
            warmup: 3,
            sp: String::new(),
            cases: vec![sample(median, 1.0)],
        }
        .write(&path)
        .unwrap();
        path.to_string_lossy().into_owned()
    };
    let base = write("base.json", "a", 100.0);
    assert_eq!(run(&["compare", &base, &write("ok.json", "a", 101.0)]).2, 0);
    assert_eq!(
        run(&["compare", &base, &write("slow.json", "a", 200.0)]).2,
        1
    );
    assert_eq!(
        run(&["compare", &base, &write("other.json", "b", 100.0)]).2,
        2
    );
}

#[test]
fn unknown_action_and_flag_are_usage_errors() {
    assert_eq!(run(&["nope"]).2, 2);
    assert_eq!(run(&["scan", "--nope"]).2, 2);
}

#[test]
fn reads_both_hyperfine_export_formats() {
    let v1 = serde_json::json!({"results": [{"times": [0.5, 0.25]}]});
    let v2 = serde_json::json!({"results": [{"measurements": [
        {"time_wall_clock": {"value": 0.5, "unit": "second"}},
        {"time_wall_clock": {"value": 0.25, "unit": "second"}}
    ]}]});
    assert_eq!(kf_perf::scan::wall_clock_seconds(&v1), [0.5, 0.25]);
    assert_eq!(kf_perf::scan::wall_clock_seconds(&v2), [0.5, 0.25]);
}

#[test]
fn service_unit_carries_the_vault_and_the_tool_path() {
    let text = kf_perf::schedule::service(&kf_perf::schedule::Unit {
        bin: Path::new("/b/kf"),
        repo: Path::new("/r"),
        vault: Path::new("/v"),
        tools: Path::new("/t"),
    });
    assert!(text.contains("WorkingDirectory=/v\n"));
    assert!(text.contains("PATH=/t:/usr/local/bin:/usr/bin"));
    assert!(text.contains("perf guard --repo \"/r\" --vault \"/v\""));
}

#[test]
fn missing_tool_is_reported() {
    let empty = std::ffi::OsStr::new("/nonexistent");
    assert!(kf_perf::schedule::tool_dir("hyperfine", empty).is_err());
}

#[test]
fn scan_reports_every_failing_case_and_keeps_the_report() {
    let dir = kf_test::scratch("kf-perf-failures");
    std::fs::create_dir_all(&dir).unwrap();
    let cases = dir.join("cases.json");
    std::fs::write(
        &cases,
        r#"[{"name": "first", "args": [], "cwd": ".", "usage": "x", "rc": 7},
            {"name": "second", "args": [], "cwd": ".", "usage": "x", "rc": 7}]"#,
    )
    .unwrap();
    let out = dir.join("scan.json");
    let _ = std::fs::remove_file(&out);
    let (_, err, rc) = run(&[
        "scan",
        "--cases",
        cases.to_str().unwrap(),
        "--bin",
        "git",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(rc, 2);
    assert!(err.contains("first:") && err.contains("second:"), "{err}");
    assert!(out.exists());
}

#[test]
fn a_case_accepts_only_its_declared_exit_codes() {
    let case: kf_perf::cases::Case = serde_json::from_str(
        r#"{"name": "c", "args": [], "cwd": ".", "usage": "c", "rc": 1, "other_rc": 0}"#,
    )
    .unwrap();
    assert!(case.accepts(1) && case.accepts(0) && !case.accepts(2));
}

#[test]
fn shipped_sp_provas_case_accepts_an_sp_with_missing_proofs() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../perf/cases.json");
    let cases = kf_perf::cases::load(&path, &["sp-provas".to_string()]).unwrap();
    assert!(cases[0].accepts(0));
    assert!(cases[0].accepts(1));
    assert!(!cases[0].accepts(2));
}

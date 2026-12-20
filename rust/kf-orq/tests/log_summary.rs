use kf_orq::log_summary::{run, summarize};

fn big_log(total: usize) -> String {
    (0..total)
        .map(|i| format!("build\tstep\t2026-01-01T00:00:00Z line {i}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn large_log_without_markers_keeps_only_the_tail() {
    let out = summarize(&big_log(5000), 40);
    assert_eq!(out.lines().count(), 40);
    assert!(out.contains("line 4999"));
    assert!(!out.contains("line 100\n"));
}

#[test]
fn errors_are_preferred_over_the_tail() {
    let mut log = big_log(3000);
    log.push_str("\nbuild\tstep\t2026-01-01T00:00:00Z error[E0432]: unresolved import\n");
    log.push_str(&big_log(500));
    let out = summarize(&log, 40);
    assert!(out.contains("error[E0432]"));
    assert!(out.lines().count() <= 40);
}

#[test]
fn result_never_exceeds_the_requested_lines() {
    let log = (0..300)
        .map(|i| format!("FAILED test_{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(summarize(&log, 7).lines().count() <= 7);
}

#[test]
fn run_reads_a_file_and_honours_lines() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("ci.log");
    std::fs::write(&p, big_log(2000)).unwrap();
    let args = vec![
        "--file".to_string(),
        p.to_string_lossy().into_owned(),
        "--lines".to_string(),
        "10".to_string(),
    ];
    let (out, err, rc) = run(&args, d.path());
    assert_eq!(rc, 0, "{err}");
    assert_eq!(out.trim_end().lines().count(), 10);
}

#[test]
fn run_defaults_to_the_configured_window_and_rejects_bad_args() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("ci.log");
    std::fs::write(&p, big_log(2000)).unwrap();
    let args = vec!["--file".to_string(), p.to_string_lossy().into_owned()];
    let (out, _, rc) = run(&args, d.path());
    assert_eq!(rc, 0);
    assert_eq!(out.trim_end().lines().count(), 40);
    let (_, _, rc) = run(&["--lines".to_string(), "x".to_string()], d.path());
    assert_eq!(rc, 2);
    let (_, _, rc) = run(&["--nope".to_string()], d.path());
    assert_eq!(rc, 2);
}

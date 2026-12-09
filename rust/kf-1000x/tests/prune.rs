use kf_1000x::run;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn gate(steps: &[&str], before: &str, after: &str) -> (String, i32) {
    let mut a = vec![
        "prune",
        "gate",
        "--before-lines",
        before,
        "--after-lines",
        after,
    ];
    for s in steps {
        a.push("--step");
        a.push(s);
    }
    let (out, _, rc) = run(&args(&a));
    (out, rc)
}

#[test]
fn cut_with_all_steps_green_is_approved_with_percent() {
    let (out, rc) = gate(
        &["coverage=true", "mutants=true", "corpus=true"],
        "1000",
        "400",
    );
    assert_eq!(rc, 0);
    assert!(out.contains("60.0% removed"));
}

#[test]
fn cut_that_breaks_behavior_is_refused() {
    let (out, rc) = gate(
        &["coverage=true", "mutants=true", "corpus=false"],
        "1000",
        "400",
    );
    assert_eq!(rc, 1);
    assert!(out.contains("refused: failed corpus"));
    assert!(!out.contains("approved"));
}

#[test]
fn any_failed_step_refuses_and_names_all_failures() {
    let (out, rc) = gate(
        &["coverage=false", "mutants=false", "corpus=true"],
        "10",
        "5",
    );
    assert_eq!(rc, 1);
    assert!(out.contains("failed coverage, mutants"));
}

#[test]
fn growth_counts_as_zero_removed() {
    let (out, rc) = gate(&["corpus=true"], "100", "150");
    assert_eq!(rc, 0);
    assert!(out.contains("0.0% removed"));
}

#[test]
fn missing_steps_or_lines_is_usage_error() {
    assert_eq!(
        run(&args(&[
            "prune",
            "gate",
            "--before-lines",
            "1",
            "--after-lines",
            "1"
        ]))
        .2,
        2
    );
    assert_eq!(run(&args(&["prune", "gate", "--step", "a=true"])).2, 2);
    assert_eq!(
        run(&args(&[
            "prune",
            "gate",
            "--step",
            "bad",
            "--before-lines",
            "1",
            "--after-lines",
            "1"
        ]))
        .2,
        2
    );
}

#[test]
fn plan_lists_the_three_standard_steps() {
    let (out, _, rc) = run(&args(&[
        "prune",
        "plan",
        "--crate",
        "kf-core",
        "--bin",
        "kf",
        "--spec",
        "s.json",
        "--baseline",
        "b.json",
    ]));
    assert_eq!(rc, 0);
    assert!(
        out.contains("coverage=cargo llvm-cov -p kf-core --no-fail-fast -- --skip engine_latency")
    );
    assert!(out.contains("mutants=cargo mutants -p kf-core"));
    assert!(out.contains("corpus=kf 1000x corpus diff --bin kf --spec s.json --baseline b.json"));
}

#![cfg(test)]
use kf_orq::ci_watch::*;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::Duration;

#[derive(Default)]
struct Fake {
    views: VecDeque<Value>,
    history: Value,
    log: String,
    calls: Vec<String>,
}

impl Gh for Fake {
    fn view(&mut self, _pr: &str) -> Result<Value, String> {
        if self.views.len() > 1 {
            Ok(self.views.pop_front().unwrap())
        } else {
            Ok(self.views.front().cloned().unwrap())
        }
    }
    fn history(&mut self) -> Result<Value, String> {
        Ok(self.history.clone())
    }
    fn cancel(&mut self, run: &str) -> Result<(), String> {
        self.calls.push(format!("cancel {run}"));
        Ok(())
    }
    fn rerun(&mut self, run: &str, failed_only: bool) -> Result<(), String> {
        self.calls.push(format!("rerun {run} {failed_only}"));
        Ok(())
    }
    fn log_failed(&mut self, _run: &str) -> Result<String, String> {
        Ok(self.log.clone())
    }
    fn worktrees(&mut self) -> Result<String, String> {
        self.calls.push("worktrees".into());
        Ok("/repo main".into())
    }
    fn merge(&mut self, pr: &str) -> Result<(), String> {
        self.calls.push(format!("merge {pr}"));
        Ok(())
    }
}

fn check(name: &str, status: &str, conclusion: &str, run: &str, started: &str) -> Value {
    json!({
        "name": name,
        "workflowName": "ci",
        "status": status,
        "conclusion": conclusion,
        "startedAt": started,
        "detailsUrl": format!("https://github.com/o/r/actions/runs/{run}/job/1")
    })
}

fn view(checks: Vec<Value>) -> Value {
    json!({"state": "OPEN", "mergeable": "MERGEABLE", "statusCheckRollup": checks})
}

fn opts(merge: bool, flakes: &[&str]) -> Options {
    Options {
        max_iter: 6,
        interval: Duration::from_secs(10),
        max_seconds: 100_000,
        threshold_secs: 900,
        once: false,
        merge,
        flakes: flakes.iter().map(|s| s.to_string()).collect(),
    }
}

fn drive(gh: &mut Fake, o: &Options, start: i64) -> (i32, Vec<String>) {
    let mut lines = Vec::new();
    let mut clock = start;
    let rc = {
        let mut sleep = |_d: Duration| {};
        let mut now = || {
            clock += 60;
            clock
        };
        let mut out = |l: String| lines.push(l);
        let mut env = Env {
            sleep: &mut sleep,
            now: &mut now,
            out: &mut out,
        };
        watch("7", gh, o, &mut env)
    };
    (rc, lines)
}

const T0: &str = "2026-12-13T10:00:00Z";

#[test]
fn green_without_merge_flag_does_not_merge() {
    let mut gh = Fake::default();
    gh.views
        .push_back(view(vec![check("a", "COMPLETED", "SUCCESS", "1", T0)]));
    let (rc, lines) = drive(&mut gh, &opts(false, &[]), parse_epoch(T0).unwrap());
    assert_eq!(rc, 0);
    assert!(lines[0].contains("\"state\":\"ready\""));
    assert!(gh.calls.is_empty());
}

#[test]
fn green_with_merge_lists_worktrees_then_squash_merges() {
    let mut gh = Fake::default();
    gh.views
        .push_back(view(vec![check("a", "COMPLETED", "SUCCESS", "1", T0)]));
    let (rc, lines) = drive(&mut gh, &opts(true, &[]), parse_epoch(T0).unwrap());
    assert_eq!(rc, 0);
    assert_eq!(gh.calls, vec!["worktrees", "merge 7"]);
    assert!(lines.last().unwrap().contains("squash-merge"));
}

#[test]
fn stuck_job_is_cancelled_and_rerun_once_then_infra_stuck() {
    let mut gh = Fake {
        history: json!([
            {"workflowName": "ci", "startedAt": "2026-12-12T10:00:00Z", "updatedAt": "2026-12-12T10:10:00Z"}
        ]),
        ..Default::default()
    };
    gh.views
        .push_back(view(vec![check("mac", "IN_PROGRESS", "", "9", T0)]));
    let late = parse_epoch(T0).unwrap() + 3 * 3600;
    let (rc, lines) = drive(&mut gh, &opts(false, &[]), late);
    assert_eq!(rc, 7);
    assert_eq!(gh.calls, vec!["cancel 9", "rerun 9 false"]);
    assert!(lines.iter().any(|l| l.contains("cancel-rerun")));
    assert!(lines.last().unwrap().contains("infra-stuck"));
}

#[test]
fn job_within_median_plus_threshold_is_left_alone() {
    let mut gh = Fake::default();
    gh.views.push_back(view(vec![check(
        "mac",
        "IN_PROGRESS",
        "",
        "9",
        "2026-12-13T10:00:00Z",
    )]));
    gh.views.push_back(view(vec![check(
        "mac",
        "COMPLETED",
        "SUCCESS",
        "9",
        "2026-12-13T10:00:00Z",
    )]));
    let (rc, _) = drive(&mut gh, &opts(false, &[]), parse_epoch(T0).unwrap());
    assert_eq!(rc, 0);
    assert!(gh.calls.is_empty());
}

#[test]
fn known_flake_is_retried_then_goes_green() {
    let mut gh = Fake {
        log: "fatal: Unable to create index.lock\nexit code 128".into(),
        ..Default::default()
    };
    gh.views
        .push_back(view(vec![check("win", "COMPLETED", "FAILURE", "5", T0)]));
    gh.views.push_back(view(vec![check(
        "win",
        "IN_PROGRESS",
        "",
        "5",
        "2026-12-13T10:05:00Z",
    )]));
    gh.views
        .push_back(view(vec![check("win", "COMPLETED", "SUCCESS", "5", T0)]));
    let (rc, lines) = drive(
        &mut gh,
        &opts(false, &["index.lock"]),
        parse_epoch(T0).unwrap(),
    );
    assert_eq!(rc, 0);
    assert_eq!(gh.calls, vec!["rerun 5 true"]);
    assert!(lines.iter().any(|l| l.contains("rerun-flake")));
}

#[test]
fn real_failure_reports_job_and_log_without_merge() {
    let mut gh = Fake {
        log: "assertion failed: left == right\nline2".into(),
        ..Default::default()
    };
    gh.views.push_back(view(vec![
        check("unit", "COMPLETED", "FAILURE", "3", T0),
        check("lint", "COMPLETED", "SUCCESS", "4", T0),
    ]));
    let (rc, lines) = drive(
        &mut gh,
        &opts(true, &["index.lock"]),
        parse_epoch(T0).unwrap(),
    );
    assert_eq!(rc, 5);
    let last: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["state"], "failed");
    assert_eq!(last["failing_job"], "unit");
    assert!(last["log"].as_str().unwrap().contains("assertion failed"));
    assert!(gh.calls.is_empty());
}

#[test]
fn flake_retries_are_bounded() {
    let mut gh = Fake {
        log: "index.lock".into(),
        ..Default::default()
    };
    gh.views
        .push_back(view(vec![check("win", "COMPLETED", "FAILURE", "5", T0)]));
    let (rc, _) = drive(
        &mut gh,
        &opts(false, &["index.lock"]),
        parse_epoch(T0).unwrap(),
    );
    assert_eq!(rc, 5);
    assert_eq!(gh.calls, vec!["rerun 5 true", "rerun 5 true"]);
}

#[test]
fn helpers_parse_epoch_median_flakes_and_run_id() {
    assert_eq!(parse_epoch("1970-01-02T00:00:00Z"), Some(86400));
    assert_eq!(parse_epoch("nope"), None);
    assert_eq!(median(&mut [5, 1, 3]), Some(3));
    assert_eq!(median(&mut [1, 3]), Some(2));
    assert_eq!(median(&mut []), None);
    let open = "[[";
    assert_eq!(
        parse_flakes(
            &[
                open,
                "flake]]\npattern = \"index.lock\"\n# x\npattern = \"\"\n"
            ]
            .concat()
        ),
        vec!["index.lock".to_string()]
    );
    assert_eq!(
        run_id("https://github.com/o/r/actions/runs/123/job/4"),
        Some("123".into())
    );
    assert_eq!(tail_lines("a\n\nb\nc\n", 2), "b\nc");
}

#[test]
fn lock_refuses_a_live_process_and_releases_on_drop() {
    let dir = kf_test::scratch(&format!("kf-ci-watch-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let live = std::process::Command::new("sleep")
        .arg("5")
        .spawn()
        .unwrap();
    std::fs::write(dir.join("kf-ci-watch-99.lock"), live.id().to_string()).unwrap();
    let mut live = live;
    assert!(Lock::acquire(&dir, "99").is_err());
    live.kill().unwrap();
    live.wait().unwrap();
    {
        let _l = Lock::acquire(&dir, "99").unwrap();
        assert!(dir.join("kf-ci-watch-99.lock").exists());
    }
    assert!(!dir.join("kf-ci-watch-99.lock").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn failure_without_log_waits_then_reports_when_log_appears() {
    struct Late {
        inner: Fake,
        reads: u32,
    }
    impl Gh for Late {
        fn view(&mut self, pr: &str) -> Result<Value, String> {
            self.inner.view(pr)
        }
        fn history(&mut self) -> Result<Value, String> {
            self.inner.history()
        }
        fn cancel(&mut self, run: &str) -> Result<(), String> {
            self.inner.cancel(run)
        }
        fn rerun(&mut self, run: &str, failed_only: bool) -> Result<(), String> {
            self.inner.rerun(run, failed_only)
        }
        fn log_failed(&mut self, _run: &str) -> Result<String, String> {
            self.reads += 1;
            if self.reads < 3 {
                Err("run still in progress".into())
            } else {
                Ok("assertion failed: late".into())
            }
        }
        fn worktrees(&mut self) -> Result<String, String> {
            self.inner.worktrees()
        }
        fn merge(&mut self, pr: &str) -> Result<(), String> {
            self.inner.merge(pr)
        }
    }
    let mut gh = Late {
        inner: Fake::default(),
        reads: 0,
    };
    gh.inner
        .views
        .push_back(view(vec![check("unit", "COMPLETED", "FAILURE", "3", T0)]));
    let mut lines = Vec::new();
    let mut clock = parse_epoch(T0).unwrap();
    let o = opts(false, &[]);
    let rc = {
        let mut sleep = |_d: Duration| {};
        let mut now = || {
            clock += 60;
            clock
        };
        let mut out = |l: String| lines.push(l);
        let mut env = Env {
            sleep: &mut sleep,
            now: &mut now,
            out: &mut out,
        };
        watch("7", &mut gh, &o, &mut env)
    };
    assert_eq!(rc, 5);
    assert!(lines[0].contains("awaiting-log"));
    let last: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["state"], "failed");
    assert!(last["log"].as_str().unwrap().contains("late"));
}

#[test]
fn failure_with_permanently_empty_log_gives_up_waiting_and_fails() {
    let mut gh = Fake::default();
    gh.views
        .push_back(view(vec![check("unit", "COMPLETED", "FAILURE", "3", T0)]));
    let (rc, lines) = drive(&mut gh, &opts(false, &[]), parse_epoch(T0).unwrap());
    assert_eq!(rc, 5);
    let last: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["state"], "failed");
}

#[test]
fn job_without_history_is_cancelled_after_threshold_without_progress() {
    let mut gh = Fake::default();
    gh.views
        .push_back(view(vec![check("mac", "IN_PROGRESS", "", "9", T0)]));
    let late = parse_epoch(T0).unwrap() + 20 * 60;
    let (rc, lines) = drive(&mut gh, &opts(false, &[]), late);
    assert_eq!(rc, 7);
    assert_eq!(gh.calls, vec!["cancel 9", "rerun 9 false"]);
    let first: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(first["action"], "cancel-rerun");
    assert!(first["reason"]
        .as_str()
        .unwrap()
        .contains("no progress for 2"));
}

#[test]
fn job_without_history_under_threshold_is_left_alone() {
    let mut gh = Fake::default();
    gh.views
        .push_back(view(vec![check("mac", "IN_PROGRESS", "", "9", T0)]));
    gh.views
        .push_back(view(vec![check("mac", "COMPLETED", "SUCCESS", "9", T0)]));
    let late = parse_epoch(T0).unwrap() + 5 * 60;
    let (rc, _) = drive(&mut gh, &opts(false, &[]), late);
    assert_eq!(rc, 0);
    assert!(gh.calls.is_empty());
}

#[test]
fn failure_events_carry_class_and_short_evidence() {
    let mut gh = Fake::default();
    let mut log = String::from("unit\trun tests\t2026-12-17T07:00:00.1Z Compiling\n");
    for i in 0..5000 {
        log.push_str(&format!(
            "unit\trun tests\t2026-12-17T07:00:01Z noise {i}\n"
        ));
    }
    log.push_str("unit\trun tests\t2026-12-17T07:00:02Z thread 'x' panicked at src/a.rs:1\n");
    gh.log = log;
    gh.views
        .push_back(view(vec![check("unit", "COMPLETED", "FAILURE", "3", T0)]));
    let (rc, lines) = drive(
        &mut gh,
        &opts(false, &["index.lock"]),
        parse_epoch(T0).unwrap(),
    );
    assert_eq!(rc, 5);
    let last: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["class"], "REAL");
    assert_eq!(last["reason"], "real-failure");
    let evidence = last["evidence"].as_str().unwrap();
    assert!(evidence.lines().count() <= 10);
    assert!(evidence.contains("step: run tests"));
    assert!(evidence.contains("panicked"));
    assert!(!evidence.contains("noise"));
}

#[test]
fn known_flake_is_classified_flaky_with_evidence() {
    let mut gh = Fake {
        log: "win\tcheckout\t2026-12-17T07:00:00Z fatal: Unable to create index.lock\n".into(),
        ..Default::default()
    };
    gh.views
        .push_back(view(vec![check("win", "COMPLETED", "FAILURE", "5", T0)]));
    let (_, lines) = drive(
        &mut gh,
        &opts(false, &["index.lock"]),
        parse_epoch(T0).unwrap(),
    );
    let first: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(first["class"], "FLAKY");
    assert!(first["evidence"].as_str().unwrap().contains("index.lock"));
    let last: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["reason"], "flake-retries-exhausted");
}

#[test]
fn iteration_cap_stops_with_reason_and_nonzero_rc() {
    let mut gh = Fake {
        log: "index.lock".into(),
        ..Default::default()
    };
    gh.views
        .push_back(view(vec![check("win", "COMPLETED", "FAILURE", "5", T0)]));
    let mut o = opts(false, &["index.lock"]);
    o.max_iter = 1;
    let (rc, lines) = drive(&mut gh, &o, parse_epoch(T0).unwrap());
    assert_eq!(rc, 9);
    assert_eq!(gh.calls, vec!["rerun 5 true"]);
    let last: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["state"], "stopped");
    assert_eq!(last["reason"], "max-iterations");
}

#[test]
fn summarize_failure_falls_back_to_the_last_lines() {
    let log = (0..30)
        .map(|i| format!("l{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let s = summarize_failure(&log);
    assert_eq!(s.lines().count(), 10);
    assert!(s.ends_with("l29"));
}

#[test]
fn usage_documents_max_iter_classes_and_reasons() {
    let (_, err, rc) = run(&["--bogus".to_string()]);
    assert_eq!(rc, 2);
    for needle in [
        "--max-iter",
        "REAL",
        "FLAKY",
        "max-iterations",
        "real-failure",
    ] {
        assert!(err.contains(needle), "{needle}");
    }
}

#[test]
fn empty_check_list_is_pending_until_checks_register() {
    let mut gh = Fake::default();
    gh.views.push_back(view(vec![]));
    gh.views
        .push_back(view(vec![check("a", "IN_PROGRESS", "", "1", T0)]));
    gh.views
        .push_back(view(vec![check("a", "COMPLETED", "SUCCESS", "1", T0)]));
    let (rc, lines) = drive(&mut gh, &opts(true, &[]), parse_epoch(T0).unwrap());
    assert_eq!(rc, 0);
    assert!(
        lines[0].contains("\"action\":\"awaiting-checks\""),
        "{lines:?}"
    );
    assert_eq!(gh.views.len(), 1);
    assert_eq!(gh.calls, vec!["worktrees", "merge 7"]);
}

#[test]
fn repo_without_checks_is_ready_after_the_grace_period() {
    let mut gh = Fake::default();
    gh.views.push_back(view(vec![]));
    let (rc, lines) = drive(&mut gh, &opts(false, &[]), parse_epoch(T0).unwrap());
    assert_eq!(rc, 0);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("awaiting-checks"));
    assert!(lines[1].contains("\"state\":\"ready\""));
}

#[test]
fn ci_watch_reads_head_run_before_judging_old_checks() {
    let mut gh = Fake::default();
    for (oid, conclusion) in [("old", "FAILURE"), ("new", "SUCCESS")] {
        let mut v = view(vec![check("a", "COMPLETED", conclusion, "1", T0)]);
        v["headRefOid"] = json!(oid);
        v["branchHead"] = json!("new");
        gh.views.push_back(v);
    }
    gh.log = "error: old run".into();
    let (rc, lines) = drive(&mut gh, &opts(false, &[]), parse_epoch(T0).unwrap());
    assert_eq!(rc, 0, "{lines:?}");
    assert!(lines[0].contains("awaiting-head"), "{lines:?}");
    assert!(lines[1].contains("\"state\":\"ready\""), "{lines:?}");
}

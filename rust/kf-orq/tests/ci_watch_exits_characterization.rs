#![cfg(test)]
use kf_orq::ci_watch::*;
use serde_json::{json, Value};
use std::time::Duration;

struct Fake {
    view: Result<Value, String>,
    merge: Result<(), String>,
    rerun: Result<(), String>,
    history: Value,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            view: Ok(view("OPEN", "MERGEABLE", vec![])),
            merge: Ok(()),
            rerun: Ok(()),
            history: json!([]),
        }
    }
}

impl Gh for Fake {
    fn view(&mut self, _pr: &str) -> Result<Value, String> {
        self.view.clone()
    }
    fn history(&mut self) -> Result<Value, String> {
        Ok(self.history.clone())
    }
    fn cancel(&mut self, _run: &str) -> Result<(), String> {
        Ok(())
    }
    fn rerun(&mut self, _run: &str, _failed_only: bool) -> Result<(), String> {
        self.rerun.clone()
    }
    fn log_failed(&mut self, _run: &str) -> Result<String, String> {
        Ok("boom".into())
    }
    fn worktrees(&mut self) -> Result<String, String> {
        Err("none".into())
    }
    fn merge(&mut self, _pr: &str) -> Result<(), String> {
        self.merge.clone()
    }
}

fn view(state: &str, mergeable: &str, checks: Vec<Value>) -> Value {
    json!({"state": state, "mergeable": mergeable, "statusCheckRollup": checks})
}

fn check(status: &str, conclusion: &str) -> Value {
    json!({
        "name": "unit",
        "workflowName": "ci",
        "status": status,
        "conclusion": conclusion,
        "startedAt": T0,
        "detailsUrl": "https://github.com/o/r/actions/runs/9/job/1"
    })
}

const T0: &str = "2026-12-13T10:00:00Z";

fn drive(
    mut gh: Fake,
    merge: bool,
    once: bool,
    max_seconds: i64,
    max_iter: u32,
) -> (i32, Vec<String>) {
    let o = Options {
        max_iter,
        interval: Duration::from_secs(10),
        max_seconds,
        threshold_secs: 900,
        once,
        merge,
        flakes: Vec::new(),
    };
    let mut lines = Vec::new();
    let mut clock = parse_epoch(T0).unwrap() + 3 * 3600;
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
    (rc, lines)
}

fn assert_end(result: (i32, Vec<String>), rc: i32, needle: &str) {
    assert_eq!(result.0, rc, "{:?}", result.1);
    assert!(result.1.last().unwrap().contains(needle), "{:?}", result.1);
}

#[test]
fn terminal_states_keep_their_exit_codes() {
    let with = |v: Value| Fake {
        view: Ok(v),
        ..Default::default()
    };
    let gh = Fake {
        view: Err("offline".into()),
        ..Default::default()
    };
    assert_end(drive(gh, false, false, 100_000, 6), 4, "gave up: offline");
    let merged = with(view("MERGED", "UNKNOWN", vec![]));
    assert_end(drive(merged, false, false, 100_000, 6), 0, "\"merged\"");
    let closed = with(view("CLOSED", "UNKNOWN", vec![]));
    assert_end(drive(closed, false, false, 100_000, 6), 2, "\"closed\"");
    let conflict = with(view("OPEN", "CONFLICTING", vec![]));
    assert_end(drive(conflict, false, false, 100_000, 6), 6, "\"conflict\"");
}

#[test]
fn merge_failure_and_waiting_states_keep_their_events() {
    let green = view("OPEN", "MERGEABLE", vec![check("COMPLETED", "SUCCESS")]);
    let gh = Fake {
        view: Ok(green),
        merge: Err("denied".into()),
        ..Default::default()
    };
    assert_end(drive(gh, true, false, 100_000, 6), 5, "merge-failed");
    let running = view("OPEN", "MERGEABLE", vec![check("IN_PROGRESS", "")]);
    let gh = Fake {
        view: Ok(running.clone()),
        ..Default::default()
    };
    assert_end(drive(gh, false, true, 100_000, 6), 0, "\"pending\"");
    let gh = Fake {
        view: Ok(running),
        ..Default::default()
    };
    assert_end(drive(gh, false, false, 1, 6), 3, "\"timeout\"");
    let mut review = view("OPEN", "MERGEABLE", vec![check("COMPLETED", "SUCCESS")]);
    review["reviewDecision"] = json!("REVIEW_REQUIRED");
    let gh = Fake {
        view: Ok(review),
        ..Default::default()
    };
    assert_end(drive(gh, false, true, 100_000, 6), 0, "awaiting-review");
}

#[test]
fn stuck_rerun_failure_and_iteration_cap_stop_the_watch() {
    let history = json!([{"workflowName": "ci", "startedAt": "2026-12-12T10:00:00Z", "updatedAt": "2026-12-12T10:10:00Z"}]);
    let running = view("OPEN", "MERGEABLE", vec![check("IN_PROGRESS", "")]);
    let gh = Fake {
        view: Ok(running.clone()),
        rerun: Err("forbidden".into()),
        history: history.clone(),
        ..Default::default()
    };
    assert_end(drive(gh, false, false, 100_000, 6), 4, "forbidden");
    let gh = Fake {
        view: Ok(running),
        history,
        ..Default::default()
    };
    assert_end(drive(gh, false, false, 100_000, 0), 9, "max-iterations");
}

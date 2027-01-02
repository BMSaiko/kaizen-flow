#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn write_sp(root: &Path, folder: &str, slug: &str, extra: &str) {
    let dir = root.join("proj").join(folder);
    fs::create_dir_all(&dir).unwrap();
    let text = format!(
        "---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n{extra}---\n# {slug}\n"
    );
    fs::write(dir.join(format!("{slug}.md")), text).unwrap();
}

fn close(root: &Path, slug: &str) {
    let from = root.join("proj/TODO").join(format!("{slug}.md"));
    let dir = root.join("proj/Done");
    fs::create_dir_all(&dir).unwrap();
    let text = fs::read_to_string(&from)
        .unwrap()
        .replace("status: TODO", "status: Done");
    fs::remove_file(&from).unwrap();
    fs::write(dir.join(format!("{slug}.md")), text).unwrap();
}

struct Env {
    root: tempfile::TempDir,
    state: tempfile::TempDir,
    loops: tempfile::TempDir,
    central: tempfile::TempDir,
    reports: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let e = Env {
            root: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            loops: tempfile::tempdir().unwrap(),
            central: tempfile::tempdir().unwrap(),
            reports: tempfile::tempdir().unwrap(),
        };
        write_sp(e.central.path(), "TODO", "a", "");
        write_sp(e.central.path(), "TODO", "b", "depends_on: [a]\n");
        write_sp(e.central.path(), "TODO", "c", "");
        e
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_as(args, "session-a")
    }

    fn run_as(&self, args: &[&str], session: &str) -> Output {
        let o = self.run_raw(args, session);
        if args.first() == Some(&"start") && o.status.code() == Some(0) {
            let id = args
                .iter()
                .position(|a| *a == "--id")
                .map(|i| args[i + 1])
                .unwrap_or("default");
            let key = if id == "default" {
                "sp-loop".to_string()
            } else {
                format!("sp-loop-{id}")
            };
            let set = Command::new(env!("CARGO_BIN_EXE_kf"))
                .env(
                    "KF_ERRLOG",
                    concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
                )
                .env("CLAUDE_CODE_SESSION_ID", session)
                .env_remove("CLAUDE_PID")
                .env("SB_LOOPS_DIR", self.loops.path())
                .args(["loop-state", "set", &key, "--fim", "8h"])
                .output()
                .unwrap();
            assert_eq!(set.status.code(), Some(0));
        }
        o
    }

    fn run_raw(&self, args: &[&str], session: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kf"))
            .env(
                "KF_ERRLOG",
                concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
            )
            .env("CLAUDE_CODE_SESSION_ID", session)
            .env_remove("CLAUDE_PID")
            .env("KF_ROOT", self.root.path())
            .env_remove("KF_WT_REDIRECT")
            .env_remove("KF_BIN")
            .env_remove("KF_PI_TICK_CMD")
            .env_remove("HERDR_PANE_ID")
            .env("SB_LOOPS_DIR", self.loops.path())
            .env("KF_SP_ROOT", self.central.path())
            .arg("sp-loop")
            .args(args)
            .arg("--root")
            .arg(self.root.path())
            .arg("--state-dir")
            .arg(self.state.path())
            .arg("--report-dir")
            .arg(self.reports.path())
            .output()
            .unwrap()
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn rc(o: &Output) -> i32 {
    o.status.code().unwrap()
}

#[test]
fn loop_ends_only_when_every_selected_sp_is_done() {
    let e = Env::new();
    let s = e.run(&["start", "--sps", "a,b,c"]);
    assert_eq!(rc(&s), 0, "{}", err(&s));
    assert!(out(&s).contains("RUN "));
    assert!(e.loops.path().join("sp-loop.json").exists());

    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 2);
    assert!(err(&c).contains("next SP is"));
    assert!(err(&c).contains("cabal"));

    close(e.central.path(), "a");
    close(e.central.path(), "c");
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 2);
    assert!(err(&c).contains("next SP is b"));
    assert_eq!(out(&e.run(&["next"])).trim(), "RUN b");

    close(e.central.path(), "b");
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    assert!(err(&c).contains("done"), "{}", err(&c));
    let report = e.reports.path().join("default.md");
    assert!(report.exists(), "final report missing");
    let text = fs::read_to_string(&report).unwrap();
    assert!(
        text.contains('a') && text.contains('b') && text.contains('c'),
        "{text}"
    );
    assert!(!e.state.path().join("sp-loop.default.json").exists());
    let n = e.run(&["next"]);
    assert_eq!(rc(&n), 1);
    assert!(err(&n).contains("closed"), "{}", err(&n));
}

#[test]
fn closed_loop_reports_the_report_path_and_finish_prints_summary() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--sps", "a"])), 0);
    close(e.central.path(), "a");
    let f = e.run(&["finish"]);
    assert_eq!(rc(&f), 0, "{}", err(&f));
    let text = format!("{}{}", out(&f), err(&f));
    assert!(text.contains("a"), "{text}");
    assert!(text.contains("done"), "{text}");
    let st = e.run(&["status"]);
    assert_eq!(rc(&st), 1);
    assert!(err(&st).contains("closed"), "{}", err(&st));
    assert!(err(&st).contains("default.md"), "{}", err(&st));
}

#[test]
fn finish_records_blocked_entries_with_reason_and_attempts() {
    let e = Env::new();
    assert_eq!(
        rc(&e.run(&["start", "--sps", "a,b", "--max-attempts", "1"])),
        0
    );
    let f = e.run(&["fail", "a", "--reason", "gate red"]);
    assert_eq!(rc(&f), 0);
    close(e.central.path(), "b");
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    let text = fs::read_to_string(e.reports.path().join("default.md")).unwrap();
    assert!(text.contains("gate red"), "{text}");
    assert!(text.contains("a"), "{text}");
    assert!(text.to_lowercase().contains("blocked"), "{text}");
}

#[test]
fn report_write_failure_keeps_state_and_retry_closes() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--sps", "a"])), 0);
    close(e.central.path(), "a");
    fs::create_dir(e.reports.path().join("default.md")).unwrap();
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 1, "{}", err(&c));
    assert!(e.state.path().join("sp-loop.default.json").exists());
    fs::remove_dir(e.reports.path().join("default.md")).unwrap();
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    assert!(e.reports.path().join("default.md").is_file());
    assert!(!e.state.path().join("sp-loop.default.json").exists());
}

#[test]
fn explicit_finish_is_idempotent_and_unlisted() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--sps", "a"])), 0);
    close(e.central.path(), "a");
    let f = e.run(&["finish"]);
    assert_eq!(rc(&f), 0, "{}", err(&f));
    assert!(e.reports.path().join("default.md").is_file());
    assert!(!e.state.path().join("sp-loop.default.json").exists());
    let again = e.run(&["finish"]);
    assert_eq!(rc(&again), 0, "{}", err(&again));
    let list = out(&e.run(&["list"]));
    assert!(!list.contains("default"), "{list}");
    let st = e.run(&["status"]);
    assert_eq!(rc(&st), 1);
    assert!(err(&st).contains("closed"), "{}", err(&st));
}

#[test]
fn failing_sp_blocks_then_loop_is_stuck_with_nonzero_rc() {
    let e = Env::new();
    assert_eq!(
        rc(&e.run(&["start", "--sps", "a,b", "--max-attempts", "2"])),
        0
    );
    let f = e.run(&["fail", "a", "--reason", "gate red"]);
    assert_eq!(rc(&f), 0);
    let f = e.run(&["fail", "a", "--reason", "gate red again"]);
    assert_eq!(rc(&f), 3);
    assert!(out(&f).contains("STUCK"));
    assert!(out(&f).contains("a: blocked (gate red again)"));
    assert_eq!(rc(&e.run(&["check"])), 0);
    let st = e.run(&["status"]);
    assert!(out(&st).contains("stuck"));
    assert!(out(&st).contains("0/2 done"));

    let r = e.run(&["unblock", "a"]);
    assert_eq!(rc(&r), 0);
    assert!(out(&r).contains("RUN a"));
}

#[test]
fn start_rejects_bad_selections_and_second_running_loop() {
    let e = Env::new();
    for args in [
        vec!["start", "--sps", "zz"],
        vec!["start", "--sps", "a,a"],
        vec!["start", "--sps", "b"],
        vec!["start", "--count", "9"],
        vec!["start", "--count", "0"],
        vec!["start"],
        vec!["start", "--sps", "a", "--count", "1"],
        vec!["start", "--sps", "a", "--max-attempts", "0"],
    ] {
        let o = e.run(&args);
        assert_eq!(rc(&o), 1, "{args:?} {}", err(&o));
    }
    assert!(!e.state.path().join("sp-loop.json").exists());
    assert_eq!(rc(&e.run(&["start", "--count", "2"])), 0);
    let again = e.run(&["start", "--sps", "c"]);
    assert_eq!(rc(&again), 1);
    assert!(err(&again).contains("already running"));
}

#[test]
fn stop_resume_and_add() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--sps", "a"])), 0);
    assert_eq!(rc(&e.run(&["stop"])), 0);
    assert_eq!(rc(&e.run(&["check"])), 0);
    assert_eq!(rc(&e.run(&["next"])), 1);
    let r = e.run(&["resume"]);
    assert_eq!(rc(&r), 0);
    assert!(out(&r).contains("RUN a"));
    let a = e.run(&["add", "c"]);
    assert_eq!(rc(&a), 0, "{}", err(&a));
    assert!(out(&e.run(&["status"])).contains("0/2 done"));
    assert_eq!(rc(&e.run(&["add", "c"])), 1);
}

#[test]
fn check_without_state_is_silent_and_allows_stop() {
    let e = Env::new();
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 0);
    assert!(err(&c).is_empty());
}

#[test]
fn start_without_loop_state_keeps_check_silent() {
    let e = Env::new();
    assert_eq!(rc(&e.run_raw(&["start", "--sps", "a"], "session-a")), 0);
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 0);
    assert!(err(&c).is_empty(), "{}", err(&c));
    assert!(out(&c).is_empty());
}

#[test]
fn program_selection_runs_children_before_mother() {
    let e = Env::new();
    write_sp(e.central.path(), "TODO", "m", "kind: program\n");
    write_sp(e.central.path(), "TODO", "k1", "parent: m\n");
    let s = e.run(&["start", "--program", "m"]);
    assert_eq!(rc(&s), 0, "{}", err(&s));
    assert!(out(&s).contains("RUN k1"));
    close(e.central.path(), "k1");
    assert_eq!(out(&e.run(&["next"])).trim(), "RUN m");
}

#[test]
fn program_runs_end_to_end_in_listed_order_and_closes_the_mother() {
    let e = Env::new();
    let list = "kind: program\nchildren:\n  - slug: k2\n  - slug: k1\n  - slug: ghost\n";
    write_sp(e.central.path(), "TODO", "m", list);
    write_sp(e.central.path(), "TODO", "k1", "parent: m\n");
    write_sp(e.central.path(), "TODO", "k2", "parent: m\n");
    let s = e.run(&["start", "--program", "m"]);
    assert_eq!(rc(&s), 0, "{}", err(&s));
    assert!(err(&s).contains("m lists child ghost"), "{}", err(&s));
    for slug in ["k2", "k1"] {
        let c = e.run(&["check"]);
        assert_eq!(rc(&c), 2);
        assert!(
            err(&c).contains(&format!("next SP is {slug}. Run the michi")),
            "{}",
            err(&c)
        );
        close(e.central.path(), slug);
    }
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 2);
    assert!(err(&c).contains("kf sp-move m done"), "{}", err(&c));
    close(e.central.path(), "m");
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    assert!(e.reports.path().join("default.md").exists());
}

fn ask_block(e: &Env, session: &str) -> String {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("SB_LOOPS_DIR", e.loops.path())
        .arg("ask-loop-block")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let payload = format!("{{\"session_id\":\"{session}\"}}");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).to_string()
}

#[test]
fn handoff_to_new_session_keeps_state_and_reclaims_the_guard() {
    let e = Env::new();
    assert_eq!(rc(&e.run_as(&["start", "--sps", "a,b,c"], "session-a")), 0);
    assert!(ask_block(&e, "session-a").contains("deny"));
    assert!(!ask_block(&e, "session-b").contains("deny"));

    close(e.central.path(), "a");
    let r = e.run_as(&["resume"], "session-b");
    assert_eq!(rc(&r), 0, "{}", err(&r));
    assert!(!out(&r).contains("RUN a"));
    assert!(ask_block(&e, "session-b").contains("deny"));

    let st = out(&e.run_as(&["status"], "session-b"));
    assert!(st.contains("a"), "{st}");
    assert_eq!(rc(&e.run_as(&["check"], "session-b")), 2);
}

#[test]
fn ownerless_guard_does_not_silently_block_check() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a"])),
        0
    );
    fs::write(
        e.loops.path().join("sp-loop-x.json"),
        format!("{{\"skill\":\"sp-loop-x\",\"fim\":{}}}", now() + 3600),
    )
    .unwrap();
    let c = with_id(&e, "x", "session-b", &["check"]);
    assert_eq!(rc(&c), 2, "{}", err(&c));
    assert!(err(&c).contains("next SP is a"));
    let guard = fs::read_to_string(e.loops.path().join("sp-loop-x.json")).unwrap();
    assert!(guard.contains("session-b"), "{guard}");
    let a = with_id(&e, "x", "session-a", &["check"]);
    assert_eq!(rc(&a), 0, "{}", err(&a));
    assert!(!err(&a).contains("next SP is"));
}

#[test]
fn stop_in_foreign_session_is_silent_while_owner_is_kept() {
    let e = Env::new();
    assert_eq!(rc(&e.run_as(&["start", "--sps", "a,c"], "session-a")), 0);
    let c = e.run_as(&["check"], "session-b");
    assert_eq!(rc(&c), 0, "{}", err(&c));
    assert!(!err(&c).contains("next SP is"));
    assert_eq!(rc(&e.run_as(&["check"], "session-a")), 2);
}

#[test]
fn stop_in_old_session_after_handoff_does_not_end_the_loop() {
    let e = Env::new();
    assert_eq!(rc(&e.run_as(&["start", "--sps", "a,c"], "session-a")), 0);
    assert_eq!(rc(&e.run_as(&["resume"], "session-b")), 0);
    let c = e.run_as(&["check"], "session-b");
    assert_eq!(rc(&c), 2, "{}", err(&c));
    assert!(e.state.path().read_dir().unwrap().next().is_some());
}

fn with_id(e: &Env, id: &str, session: &str, args: &[&str]) -> Output {
    let mut full: Vec<&str> = args.to_vec();
    full.push("--id");
    full.push(id);
    e.run_as(&full, session)
}

fn copy_state(e: &Env, from: &str, to: &str) {
    let text = fs::read_to_string(e.state.path().join(format!("sp-loop.{from}.json"))).unwrap();
    fs::write(e.state.path().join(format!("sp-loop.{to}.json")), text).unwrap();
}

#[test]
fn two_ids_keep_separate_state_owners_and_listing() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a"])),
        0
    );
    let y = with_id(&e, "y", "session-b", &["start", "--sps", "c"]);
    assert_eq!(rc(&y), 0, "{}", err(&y));
    assert!(out(&y).contains("RUN c"));
    assert!(e.state.path().join("sp-loop.x.json").exists());
    assert!(e.state.path().join("sp-loop.y.json").exists());
    assert!(e.loops.path().join("sp-loop-x.json").exists());
    assert!(e.loops.path().join("sp-loop-y.json").exists());
    assert_eq!(
        out(&with_id(&e, "x", "session-a", &["next"])).trim(),
        "RUN a"
    );
    assert_eq!(
        out(&with_id(&e, "y", "session-b", &["next"])).trim(),
        "RUN c"
    );
    let list = out(&e.run(&["list"]));
    assert!(
        list.contains("x  running  0/1  owner=session-a  running=a"),
        "{list}"
    );
    assert!(
        list.contains("y  running  0/1  owner=session-b  running=c"),
        "{list}"
    );
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "b"])),
        1
    );
    let dup = with_id(&e, "z", "session-a", &["start", "--sps", "a"]);
    assert_eq!(rc(&dup), 1);
    assert!(err(&dup).contains("already in another running loop"));
    let bad = with_id(&e, "Bad_Id", "session-a", &["start", "--sps", "b"]);
    assert_eq!(rc(&bad), 1);
    assert!(err(&bad).contains("invalid --id"));
}

#[test]
fn count_selection_skips_sps_owned_by_other_loops() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a"])),
        0
    );
    let y = with_id(&e, "y", "session-b", &["start", "--count", "1"]);
    assert_eq!(rc(&y), 0, "{}", err(&y));
    assert!(out(&y).contains("RUN c"), "{}", out(&y));
}

#[test]
fn claimed_sp_is_busy_for_the_other_loop_until_released() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a"])),
        0
    );
    copy_state(&e, "x", "y");
    let busy = with_id(&e, "y", "session-b", &["resume"]);
    assert_eq!(rc(&busy), 4, "{}", out(&busy));
    assert!(out(&busy).contains("BUSY claimed by other loops: a"));
    let c = with_id(&e, "y", "session-b", &["check"]);
    assert_eq!(rc(&c), 0);
    assert!(err(&c).contains("waiting"));

    let f = with_id(
        &e,
        "x",
        "session-a",
        &["fail", "a", "--block", "--reason", "red"],
    );
    assert_eq!(rc(&f), 3, "{}", out(&f));
    let ok = with_id(&e, "y", "session-b", &["next"]);
    assert_eq!(out(&ok).trim(), "RUN a");
}

#[test]
fn stop_and_done_release_claims() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a,c"])),
        0
    );
    copy_state(&e, "x", "y");
    assert_eq!(rc(&with_id(&e, "y", "session-b", &["resume"])), 0);
    assert_eq!(
        out(&with_id(&e, "y", "session-b", &["next"])).trim(),
        "RUN c"
    );
    assert_eq!(rc(&with_id(&e, "x", "session-a", &["stop"])), 0);
    assert_eq!(
        out(&with_id(&e, "y", "session-b", &["next"])).trim(),
        "RUN a"
    );
    close(e.central.path(), "a");
    assert_eq!(
        out(&with_id(&e, "y", "session-b", &["next"])).trim(),
        "RUN c"
    );
    let claims = fs::read_dir(e.loops.path().join("locks"))
        .map(|d| d.flatten().count())
        .unwrap_or(0);
    assert_eq!(claims, 1);
}

#[test]
fn stop_after_all_done_settles_to_complete() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a,c"])),
        0
    );
    assert_eq!(
        out(&with_id(&e, "x", "session-a", &["next"])).trim(),
        "RUN a"
    );
    close(e.central.path(), "a");
    assert_eq!(
        out(&with_id(&e, "x", "session-a", &["next"])).trim(),
        "RUN c"
    );
    close(e.central.path(), "c");
    let s = with_id(&e, "x", "session-a", &["stop"]);
    assert_eq!(rc(&s), 0);
    assert_eq!(out(&s).trim(), "sp-loop complete");
}

#[test]
fn stop_with_pending_sps_still_stops() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a,c"])),
        0
    );
    close(e.central.path(), "a");
    let s = with_id(&e, "x", "session-a", &["stop"]);
    assert_eq!(rc(&s), 0);
    assert_eq!(out(&s).trim(), "sp-loop stopped");
}

#[test]
fn claim_expires_when_the_owner_guard_expires() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a"])),
        0
    );
    copy_state(&e, "x", "y");
    assert_eq!(rc(&with_id(&e, "y", "session-b", &["resume"])), 4);
    let guard = e.loops.path().join("sp-loop-x.json");
    let text = fs::read_to_string(&guard).unwrap();
    let expired = text
        .split("\"fim\":")
        .enumerate()
        .map(|(i, part)| {
            if i == 0 {
                part.to_string()
            } else {
                let rest = part.trim_start_matches(|c: char| c.is_ascii_digit());
                format!("\"fim\":1{rest}")
            }
        })
        .collect::<String>();
    fs::write(&guard, expired).unwrap();
    assert_eq!(
        out(&with_id(&e, "y", "session-b", &["next"])).trim(),
        "RUN a"
    );
}

#[test]
fn legacy_state_file_migrates_to_default_id() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--sps", "a,c"])), 0);
    assert!(e.state.path().join("sp-loop.default.json").exists());
    fs::rename(
        e.state.path().join("sp-loop.default.json"),
        e.state.path().join("sp-loop.json"),
    )
    .unwrap();
    let st = e.run(&["status"]);
    assert_eq!(rc(&st), 0, "{}", err(&st));
    assert!(out(&st).contains("0/2 done"));
    assert!(!e.state.path().join("sp-loop.json").exists());
    assert!(e.state.path().join("sp-loop.default.json").exists());
    assert!(out(&e.run(&["list"])).contains("default  running"));
}

#[test]
fn check_without_id_handles_only_the_loop_of_the_session() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a"])),
        0
    );
    assert_eq!(
        rc(&with_id(&e, "y", "session-b", &["start", "--sps", "c"])),
        0
    );
    let a = e.run_as(&["check"], "session-a");
    assert_eq!(rc(&a), 2, "{}", err(&a));
    assert!(err(&a).contains("sp-loop x active"));
    assert!(err(&a).contains("next SP is a"));
    let b = e.run_as(&["check"], "session-b");
    assert_eq!(rc(&b), 2);
    assert!(err(&b).contains("sp-loop y active"));
    let c = e.run_as(&["check"], "session-c");
    assert_eq!(rc(&c), 0);
}

#[test]
fn handoff_marker_and_resume_are_per_id() {
    let e = Env::new();
    assert_eq!(
        rc(&with_id(&e, "x", "session-a", &["start", "--sps", "a"])),
        0
    );
    assert_eq!(
        rc(&with_id(&e, "y", "session-b", &["start", "--sps", "c"])),
        0
    );
    fs::write(
        e.loops.path().join("sp-loop-x.handoff"),
        format!("{{\"ts\":{},\"file\":\"/h/a.md\"}}", now()),
    )
    .unwrap();
    let a = with_id(&e, "x", "session-a", &["check"]);
    assert_eq!(rc(&a), 0);
    assert!(err(&a).contains("handoff pending"));
    let b = with_id(&e, "y", "session-b", &["check"]);
    assert_eq!(rc(&b), 2);
    assert_eq!(rc(&with_id(&e, "x", "session-c", &["resume"])), 0);
    assert!(!e.loops.path().join("sp-loop-x.handoff").exists());
    let list = out(&e.run(&["list"]));
    assert!(list.contains("x  running"));
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn tick_arm_prints_the_rearm_command_per_harness() {
    let e = Env::new();
    for id in ["x", "y"] {
        assert_eq!(rc(&e.run(&["start", "--count", "1", "--id", id])), 0);
    }
    let c = e.run(&["tick-arm", "--harness", "claude", "--id", "x"]);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    let text = out(&c);
    assert!(text.contains("delay=60"));
    assert!(text.contains("prompt=/sp-loop --tick --id x"));
    assert!(text.contains("ScheduleWakeup"));

    let bare = e.run(&["tick-arm", "--harness", "pi", "--id", "x", "--delay", "90"]);
    assert_eq!(rc(&bare), 0);
    assert!(out(&bare).contains("delay=90"));
    assert!(out(&bare).contains("action=none"));

    let o = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("KF_PI_TICK_CMD", "herdr pane run '{prompt}'")
        .env_remove("HERDR_PANE_ID")
        .env("CLAUDE_CODE_SESSION_ID", "session-a")
        .env_remove("CLAUDE_PID")
        .env("SB_LOOPS_DIR", e.loops.path())
        .env("KF_SP_ROOT", e.central.path())
        .arg("sp-loop")
        .args(["tick-arm", "--harness", "pi", "--id", "y", "--dry-run"])
        .arg("--root")
        .arg(e.root.path())
        .arg("--state-dir")
        .arg(e.state.path())
        .output()
        .unwrap();
    assert_eq!(rc(&o), 0, "{}", err(&o));
    assert!(out(&o).contains("action=sh -c 'sleep 60; herdr pane run '/sp-loop --tick --id y''"));

    assert_eq!(rc(&e.run(&["tick-arm", "--harness", "zz"])), 1);
    assert_eq!(rc(&e.run(&["tick-arm"])), 1);
    assert_eq!(
        rc(&e.run(&["tick-arm", "--harness", "pi", "--delay", "0"])),
        1
    );
}

#[test]
fn tick_arm_pi_defaults_to_herdr_pane_and_errors_without_pane() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--count", "1", "--id", "z"])), 0);
    let o = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("SB_LOOPS_DIR", e.loops.path())
        .env("CLAUDE_CODE_SESSION_ID", "session-a")
        .env_remove("CLAUDE_PID")
        .env("KF_SP_ROOT", e.central.path())
        .env("HERDR_PANE_ID", "wN:p9Z")
        .env_remove("KF_PI_TICK_CMD")
        .arg("sp-loop")
        .args(["tick-arm", "--harness", "pi", "--id", "z", "--dry-run"])
        .arg("--root")
        .arg(e.root.path())
        .arg("--state-dir")
        .arg(e.state.path())
        .output()
        .unwrap();
    assert_eq!(rc(&o), 0, "{}", err(&o));
    let text = out(&o);
    assert!(text.contains(
        "action=sh -c 'sleep 60; herdr pane run \"$HERDR_PANE_ID\" \"/sp-loop --tick --id z\"'"
    ));

    let bare = e.run(&["tick-arm", "--harness", "pi", "--id", "z", "--dry-run"]);
    assert_eq!(rc(&bare), 0);
    assert!(out(&bare).contains("action=none"));

    let bad = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("SB_LOOPS_DIR", e.loops.path())
        .env("CLAUDE_CODE_SESSION_ID", "session-a")
        .env_remove("CLAUDE_PID")
        .env("KF_SP_ROOT", e.central.path())
        .env(
            "KF_PI_TICK_CMD",
            "herdr pane run \"$HERDR_PANE_ID\" '{prompt}'",
        )
        .env_remove("HERDR_PANE_ID")
        .arg("sp-loop")
        .args(["tick-arm", "--harness", "pi", "--id", "z", "--dry-run"])
        .arg("--root")
        .arg(e.root.path())
        .arg("--state-dir")
        .arg(e.state.path())
        .output()
        .unwrap();
    assert_eq!(rc(&bad), 1);
    assert!(String::from_utf8_lossy(&bad.stderr).contains("HERDR_PANE_ID not set"));
}

#[test]
fn closed_loop_drops_the_tick_with_one_line_and_never_rearms() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--count", "1", "--id", "kf"])), 0);
    let live = e.run(&["tick-check", "--id", "kf"]);
    assert_eq!(rc(&live), 0, "{}", err(&live));
    assert_eq!(out(&live).trim(), "sp-loop kf active");

    assert_eq!(rc(&e.run(&["stop", "--id", "kf"])), 0);
    let stopped = e.run(&["tick-check", "--id", "kf"]);
    assert_eq!(rc(&stopped), 0);
    assert_eq!(out(&stopped).trim(), "sp-loop kf closed; tick dropped");

    let armed = e.run(&["tick-arm", "--harness", "claude", "--id", "kf"]);
    assert_eq!(rc(&armed), 0);
    assert_eq!(out(&armed).trim(), "sp-loop kf closed; tick dropped");
    assert!(!out(&armed).contains("ScheduleWakeup"));

    let ghost = e.run(&["tick-check", "--id", "ghost"]);
    assert_eq!(rc(&ghost), 0);
    assert_eq!(out(&ghost).trim(), "sp-loop ghost closed; tick dropped");
    assert!(!e.state.path().join("sp-loop.ghost.json").exists());
}

#[test]
fn cleared_loop_state_key_closes_the_tick_even_with_state_file() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--count", "1", "--id", "kc"])), 0);
    let clear = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("CLAUDE_CODE_SESSION_ID", "session-a")
        .env_remove("CLAUDE_PID")
        .env("SB_LOOPS_DIR", e.loops.path())
        .args(["loop-state", "clear", "sp-loop-kc"])
        .output()
        .unwrap();
    assert_eq!(rc(&clear), 0);
    let o = e.run(&["tick-check", "--id", "kc"]);
    assert_eq!(out(&o).trim(), "sp-loop kc closed; tick dropped");
}

fn write_plan(e: &Env, body: &str) -> std::path::PathBuf {
    let dir = e
        .root
        .path()
        .join("knowledge/projects/proj/plans/_approved");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("_PLAN_1.md");
    fs::write(
        &path,
        format!(
            "---\nstatus: APPROVED\n---\n# plan for a\n## Risks\nx\n## Out of Scope\ny\n{body}"
        ),
    )
    .unwrap();
    path
}

#[test]
fn next_refuses_an_sp_whose_plan_has_no_cuts_section() {
    let e = Env::new();
    let plan = write_plan(&e, "");
    write_sp(e.central.path(), "TODO", "a", "date: 2026-12-28\n");
    let s = e.run(&["start", "--sps", "a"]);
    assert_eq!(rc(&s), 0, "{}", err(&s));
    let n = e.run(&["next"]);
    assert_eq!(rc(&n), 1, "{}", out(&n));
    let msg = err(&n);
    assert!(msg.contains(plan.to_str().unwrap()), "{msg}");
    assert!(msg.contains("Cortes"), "{msg}");
}

#[test]
fn next_runs_an_sp_whose_plan_has_cuts_including_nenhum() {
    for cuts in [
        "## Cortes\n- fase extra apagada\n",
        "## Cortes\n- nenhum: nada a cortar\n",
    ] {
        let e = Env::new();
        write_plan(&e, cuts);
        let s = e.run(&["start", "--sps", "a"]);
        assert_eq!(rc(&s), 0, "{}", err(&s));
        let n = e.run(&["next"]);
        assert_eq!(rc(&n), 0, "{}", err(&n));
        assert!(out(&n).contains("RUN a"));
    }
}

#[test]
fn next_runs_a_new_sp_only_with_the_three_steps_answered() {
    for (eliminated, expected) in [("- eliminado: c\n", 0), ("", 1)] {
        let e = Env::new();
        write_sp(e.central.path(), "TODO", "a", "date: 2030-01-01\n");
        let path = e.central.path().join("proj/TODO/a.md");
        let text = fs::read_to_string(&path).unwrap();
        let cuts = format!("## Cortes\n- requisitos: a (dono: B)\n{eliminated}- simplificado: d\n");
        fs::write(&path, text + &cuts).unwrap();
        let s = e.run(&["start", "--sps", "a"]);
        assert_eq!(rc(&s), 0, "{}", err(&s));
        let n = e.run(&["next"]);
        assert_eq!(rc(&n), expected, "{}", err(&n));
        assert_eq!(err(&n).contains("- eliminado:"), expected == 1);
    }
}

#[test]
fn check_respects_an_armed_wakeup() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--count", "1", "--id", "w"])), 0);
    let armed = e.run(&["wait", "--id", "w", "--delay", "600"]);
    assert_eq!(rc(&armed), 0, "{}", err(&armed));
    for _ in 0..5 {
        let c = e.run(&["check", "--id", "w"]);
        assert_eq!(rc(&c), 0, "{}", err(&c));
        assert!(err(&c).contains("wakeup armed"), "{}", err(&c));
        assert!(!err(&c).contains("Run the michi"));
    }
    let status = out(&e.run(&["status", "--id", "w"]));
    assert!(status.contains("running"), "{status}");
    let marker = e.state.path().join("sp-loop.w.wake");
    assert!(marker.exists());
    std::fs::write(&marker, "1").unwrap();
    let c = e.run(&["check", "--id", "w"]);
    assert_eq!(rc(&c), 2, "{}", err(&c));
    assert!(err(&c).contains("Run the michi"));
}

#[test]
fn tick_arm_claude_arms_the_wakeup_marker() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--count", "1", "--id", "t"])), 0);
    let c = e.run(&[
        "tick-arm",
        "--harness",
        "claude",
        "--id",
        "t",
        "--delay",
        "300",
    ]);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    let at: u64 = std::fs::read_to_string(e.state.path().join("sp-loop.t.wake"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(at > now() + 200 && at <= now() + 300);
}

fn check_with_input(e: &Env, session: &str, input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("CLAUDE_CODE_SESSION_ID", session)
        .env_remove("CLAUDE_PID")
        .env("KF_ROOT", e.root.path())
        .env_remove("KF_WT_REDIRECT")
        .env("SB_LOOPS_DIR", e.loops.path())
        .env("KF_SP_ROOT", e.central.path())
        .args(["sp-loop", "check", "--root"])
        .arg(e.root.path())
        .arg("--state-dir")
        .arg(e.state.path())
        .arg("--report-dir")
        .arg(e.reports.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn check_keeps_loop_permissions_targets_action_and_end() {
    let e = Env::new();
    assert_eq!(rc(&e.run_as(&["start", "--sps", "a,c"], "session-a")), 0);
    let end = now() + 3600;
    let path = e.loops.path().join("sp-loop.json");
    fs::write(
        &path,
        format!("{{\"skill\":\"sp-loop\",\"fim\":{end},\"perm\":\"auto\",\"acao\":\"merge\",\"alvos\":\"repo\",\"sessao\":\"session-a\"}}"),
    )
    .unwrap();
    assert_eq!(rc(&e.run_as(&["check"], "session-a")), 2);
    let kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(kept["fim"], end);
    assert_eq!(kept["perm"], "auto");
    assert_eq!(kept["acao"], "merge");
    assert_eq!(kept["alvos"], "repo");
    assert_eq!(kept["sessao"], "session-a");
}

#[test]
fn check_is_quiet_while_background_work_or_a_wakeup_is_pending() {
    let e = Env::new();
    assert_eq!(rc(&e.run_as(&["start", "--sps", "a,c"], "session-a")), 0);
    for input in [
        r#"{"background_tasks":[{"id":"x","status":"running"}]}"#,
        r#"{"session_crons":[{"prompt":"/sp-loop --tick"}]}"#,
        r#"{"session_crons":[{"prompt":"/sp-loop --tick --id default"}]}"#,
    ] {
        let c = check_with_input(&e, "session-a", input);
        assert_eq!(rc(&c), 0, "{input}: {}", err(&c));
        assert!(!err(&c).contains("next SP is"), "{input}: {}", err(&c));
        assert!(out(&c).is_empty());
    }
    for input in [
        "",
        "not json",
        r#"{"background_tasks":[{"status":"completed"}],"session_crons":[]}"#,
        r#"{"session_crons":[{"prompt":"/sp-loop --tick --id other"}]}"#,
        r#"{"session_crons":[{"prompt":"check the build"}]}"#,
    ] {
        let c = check_with_input(&e, "session-a", input);
        assert_eq!(rc(&c), 2, "{input}: {}", err(&c));
    }
}

#[test]
fn next_moves_an_approved_todo_sp_to_doing() {
    let e = Env::new();
    write_sp(
        e.central.path(),
        "TODO",
        "ok",
        "updated: 2026-12-01T00:00:00Z\naprovado: 2026-12-01T00:00:00Z\n",
    );
    assert_eq!(rc(&e.run(&["start", "--sps", "ok"])), 0);
    let n = e.run(&["next"]);
    assert_eq!(rc(&n), 0, "{}", err(&n));
    assert!(out(&n).contains("RUN ok"));
    assert!(e.central.path().join("proj/Doing/ok.md").is_file());
}

#[test]
fn next_warns_and_leaves_an_unapproved_sp_in_todo() {
    for approval in ["", "aprovado: \"\"\n"] {
        let e = Env::new();
        let extra = format!("date: 2026-12-01\nupdated: 2026-12-01T00:00:00Z\n{approval}");
        write_sp(e.central.path(), "TODO", "new", &extra);
        assert_eq!(rc(&e.run(&["start", "--sps", "new"])), 0);
        let n = e.run(&["next"]);
        assert_eq!(rc(&n), 0);
        assert!(err(&n).contains("not moved to Doing"), "{}", err(&n));
        assert!(e.central.path().join("proj/TODO/new.md").is_file());
    }
}

#[test]
fn next_moves_sps_that_need_no_approval() {
    for extra in ["date: 2026-11-01\n", "date: 2026-12-01\norigem: auto\n"] {
        let e = Env::new();
        let extra = format!("updated: 2026-12-01T00:00:00Z\n{extra}");
        write_sp(e.central.path(), "TODO", "old", &extra);
        assert_eq!(rc(&e.run(&["start", "--sps", "old"])), 0);
        let n = e.run(&["next"]);
        assert_eq!(rc(&n), 0, "{}", err(&n));
        assert!(
            e.central.path().join("proj/Doing/old.md").is_file(),
            "{extra}"
        );
    }
}

#[test]
fn add_accepts_the_sps_flag() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--sps", "a"])), 0);
    let a = e.run(&["add", "--sps", "c"]);
    assert_eq!(rc(&a), 0, "{}", err(&a));
    assert!(out(&e.run(&["status"])).contains("0/2 done"));
}

#[test]
fn stuck_loop_keeps_its_loop_state() {
    let e = Env::new();
    assert_eq!(
        rc(&e.run(&["start", "--sps", "a", "--max-attempts", "1"])),
        0
    );
    e.run(&["fail", "a", "--reason", "gate red"]);
    assert!(out(&e.run(&["status"])).contains("stuck"));
    let got = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("SB_LOOPS_DIR", e.loops.path())
        .args(["loop-state", "get", "sp-loop"])
        .output()
        .unwrap();
    assert_eq!(rc(&got), 0, "{}{}", out(&got), err(&got));
}

#[test]
fn fase_check_says_how_to_satisfy_each_missing_phase() {
    let dir = tempfile::tempdir().unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .args(["fase-check", "--slug", "nothing-done", "--raiz"])
        .arg(dir.path())
        .env("KF_SP_ROOT", dir.path())
        .output()
        .unwrap();
    assert_eq!(rc(&o), 1);
    assert!(out(&o).contains("fechar: close fechar"), "{}", out(&o));
    assert!(out(&o).contains("fazer: close"), "{}", out(&o));
}

#[test]
fn start_moves_the_first_sp_to_doing() {
    let e = Env::new();
    write_sp(
        e.central.path(),
        "TODO",
        "ok",
        "updated: 2026-12-01T00:00:00Z\n",
    );
    assert_eq!(rc(&e.run(&["start", "--sps", "ok"])), 0);
    assert!(e.central.path().join("proj/Doing/ok.md").is_file());
}

#[test]
fn close_guard_says_how_to_satisfy_each_missing_phase() {
    let e = Env::new();
    write_sp(e.central.path(), "Doing", "open", "");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .arg("sp-close-guard")
        .env("KF_SP_ROOT", e.central.path())
        .env("KF_ROOT", e.root.path())
        .current_dir(e.root.path())
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(
        &mut child.stdin.take().unwrap(),
        br#"{"tool_name":"Bash","tool_input":{"command":"kf sp-fechar open"}}"#,
    )
    .unwrap();
    let o = child.wait_with_output().unwrap();
    assert!(err(&o).contains("fechar: close fechar"), "{}", err(&o));
}

fn in_dir(e: &Env, cwd: &Path, data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .current_dir(cwd)
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("CLAUDE_CODE_SESSION_ID", "session-a")
        .env_remove("CLAUDE_PID")
        .env_remove("KF_ROOT")
        .env_remove("KF_STATE_DIR")
        .env_remove("KF_WT_REDIRECT")
        .env("XDG_DATA_HOME", data)
        .env("SB_LOOPS_DIR", e.loops.path())
        .env("KF_SP_ROOT", e.central.path())
        .arg("sp-loop")
        .args(args)
        .arg("--root")
        .arg(e.root.path())
        .arg("--report-dir")
        .arg(e.reports.path())
        .output()
        .unwrap()
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let o = kf_test::git_command_in(dir.path())
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(o.status.success());
    dir
}

#[test]
fn a_loop_keeps_its_state_across_repos_without_config() {
    let e = Env::new();
    let data = tempfile::tempdir().unwrap();
    let (one, two) = (repo(), repo());
    let run = |cwd: &Path, args: &[&str]| in_dir(&e, cwd, data.path(), args);
    let s = run(one.path(), &["start", "--sps", "a", "--id", "gym"]);
    assert_eq!(rc(&s), 0, "{}", err(&s));
    for args in [
        &["status", "--id", "gym"][..],
        &["next", "--id", "gym"],
        &["wait", "--delay", "60", "--id", "gym"],
        &["list"],
        &["stop", "--id", "gym"],
    ] {
        let o = run(two.path(), args);
        assert_eq!(rc(&o), 0, "{args:?}: {}", err(&o));
        assert!(out(&o).contains("gym") || args[0] != "list", "{}", out(&o));
    }
    assert!(!one.path().join(".kaizen/estado/sp-loop.gym.json").exists());
}

#[test]
fn a_loop_that_only_exists_locally_is_still_found() {
    let e = Env::new();
    let data = tempfile::tempdir().unwrap();
    let repo = repo();
    let local = repo.path().join(".kaizen/estado");
    let seed = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env("CLAUDE_CODE_SESSION_ID", "session-a")
        .env("SB_LOOPS_DIR", e.loops.path())
        .env("KF_SP_ROOT", e.central.path())
        .args(["sp-loop", "start", "--sps", "a", "--id", "old", "--root"])
        .arg(e.root.path())
        .arg("--state-dir")
        .arg(&local)
        .output()
        .unwrap();
    assert_eq!(rc(&seed), 0, "{}", err(&seed));
    let o = in_dir(&e, repo.path(), data.path(), &["status", "--id", "old"]);
    assert_eq!(rc(&o), 0, "{}", err(&o));
    let listed = in_dir(&e, repo.path(), data.path(), &["list"]);
    assert!(out(&listed).contains("old"), "{}", out(&listed));
    let elsewhere = tempfile::tempdir().unwrap();
    let o = in_dir(
        &e,
        repo.path(),
        data.path(),
        &[
            "status",
            "--id",
            "old",
            "--state-dir",
            elsewhere.path().to_str().unwrap(),
        ],
    );
    assert_eq!(rc(&o), 1, "--state-dir must win");
}

#[test]
fn check_marks_the_loop_stuck_after_repeated_blocks_without_progress() {
    let e = Env::new();
    assert_eq!(rc(&e.run(&["start", "--sps", "a"])), 0);
    let mut last = e.run(&["check"]);
    for _ in 0..20 {
        if rc(&last) != 2 {
            break;
        }
        last = e.run(&["check"]);
    }
    assert_eq!(rc(&last), 0, "{}", err(&last));
    assert!(
        err(&last).contains("stop attempts (next was a)"),
        "{}",
        err(&last)
    );
}

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn write_sp(root: &Path, folder: &str, slug: &str, extra: &str) {
    let dir = root.join("proj").join("sp").join(folder);
    fs::create_dir_all(&dir).unwrap();
    let text = format!(
        "---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n{extra}---\n# {slug}\n"
    );
    fs::write(dir.join(format!("{slug}.md")), text).unwrap();
}

fn close(root: &Path, slug: &str) {
    let from = root.join("proj/sp/TODO").join(format!("{slug}.md"));
    let dir = root.join("proj/sp/Done");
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
}

impl Env {
    fn new() -> Env {
        let e = Env {
            root: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            loops: tempfile::tempdir().unwrap(),
        };
        write_sp(e.root.path(), "TODO", "a", "");
        write_sp(e.root.path(), "TODO", "b", "depends_on: [a]\n");
        write_sp(e.root.path(), "TODO", "c", "");
        e
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_as(args, "session-a")
    }

    fn run_as(&self, args: &[&str], session: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kf"))
            .env("CLAUDE_CODE_SESSION_ID", session)
            .env_remove("CLAUDE_PID")
            .env_remove("KF_ROOT")
            .env_remove("KF_WT_REDIRECT")
            .env_remove("KF_BIN")
            .env("SB_LOOPS_DIR", self.loops.path())
            .arg("sp-loop")
            .args(args)
            .arg("--root")
            .arg(self.root.path())
            .arg("--state-dir")
            .arg(self.state.path())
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

    close(e.root.path(), "a");
    close(e.root.path(), "c");
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 2);
    assert!(err(&c).contains("next SP is b"));
    assert_eq!(out(&e.run(&["next"])).trim(), "RUN b");

    close(e.root.path(), "b");
    let c = e.run(&["check"]);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    assert!(err(&c).contains("complete"));
    assert!(!e.loops.path().join("sp-loop.json").exists());
    assert_eq!(out(&e.run(&["next"])).trim(), "COMPLETE");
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
fn program_selection_runs_children_before_mother() {
    let e = Env::new();
    write_sp(e.root.path(), "TODO", "m", "kind: program\n");
    write_sp(e.root.path(), "TODO", "k1", "parent: m\n");
    let s = e.run(&["start", "--program", "m"]);
    assert_eq!(rc(&s), 0, "{}", err(&s));
    assert!(out(&s).contains("RUN k1"));
    close(e.root.path(), "k1");
    assert_eq!(out(&e.run(&["next"])).trim(), "RUN m");
}

fn ask_block(e: &Env, session: &str) -> String {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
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

    close(e.root.path(), "a");
    let r = e.run_as(&["resume"], "session-b");
    assert_eq!(rc(&r), 0, "{}", err(&r));
    assert!(!out(&r).contains("RUN a"));
    assert!(ask_block(&e, "session-b").contains("deny"));

    let st = out(&e.run_as(&["status"], "session-b"));
    assert!(st.contains("a"), "{st}");
    assert_eq!(rc(&e.run_as(&["check"], "session-b")), 2);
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

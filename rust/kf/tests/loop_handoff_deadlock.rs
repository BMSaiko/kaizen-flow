#![cfg(test)]
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SESSION: &str = "session-a";
const FULL_CONTEXT: u64 = 155_000;

struct Env {
    root: tempfile::TempDir,
    state: tempfile::TempDir,
    loops: tempfile::TempDir,
    scratch: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let e = Env {
            root: tempfile::tempdir().unwrap(),
            state: tempfile::tempdir().unwrap(),
            loops: tempfile::tempdir().unwrap(),
            scratch: tempfile::tempdir().unwrap(),
        };
        let dir = e.root.path().join("proj/TODO");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("a.md"),
            "---\nstatus: TODO\nslug: a\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n---\n# a\n",
        )
        .unwrap();
        let start = e.sp_loop(&["start", "--sps", "a"]);
        assert_eq!(start.status.code(), Some(0));
        let set = e
            .base("loop-state")
            .args(["set", "sp-loop", "--fim", "8h"])
            .output()
            .unwrap();
        assert_eq!(set.status.code(), Some(0));
        e
    }

    fn base(&self, program: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kf"));
        c.env("CLAUDE_CODE_SESSION_ID", SESSION)
            .env_remove("CLAUDE_PID")
            .env_remove("KF_ROOT")
            .env_remove("KF_WT_REDIRECT")
            .env_remove("KF_BIN")
            .env_remove("CLAUDE_CONTEXT_LIMIT")
            .env("KF_SP_ROOT", self.root.path())
            .env("SB_LOOPS_DIR", self.loops.path())
            .env("TMPDIR", self.scratch.path())
            .arg(program);
        c
    }

    fn sp_loop(&self, args: &[&str]) -> Output {
        self.base("sp-loop")
            .args(args)
            .arg("--root")
            .arg(self.root.path())
            .arg("--state-dir")
            .arg(self.state.path())
            .output()
            .unwrap()
    }

    fn transcript(&self) -> PathBuf {
        let path = self.scratch.path().join("t.jsonl");
        fs::write(
            &path,
            format!(
                "{{\"type\": \"assistant\", \"message\": {{\"usage\": {{\"input_tokens\": {FULL_CONTEXT}}}}}}}\n"
            ),
        )
        .unwrap();
        path
    }

    fn guard_stop(&self) -> Output {
        let payload = format!(
            "{{\"session_id\": \"{SESSION}\", \"transcript_path\": {:?}, \"hook_event_name\": \"Stop\"}}",
            self.transcript().to_string_lossy()
        );
        let mut child = self
            .base("context-guard")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn marker(&self) -> PathBuf {
        self.loops.path().join("sp-loop.handoff")
    }

    fn write_marker(&self, age_seconds: u64, file: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let ts = now - age_seconds;
        fs::write(
            self.marker(),
            format!("{{\"ts\": {ts}, \"file\": {file:?}}}"),
        )
        .unwrap();
    }

    fn handoff_file(&self) -> PathBuf {
        let dir = self.scratch.path().join("handoffs");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("h.md");
        fs::write(&file, "# handoff\n").unwrap();
        file
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn rc(o: &Output) -> i32 {
    o.status.code().unwrap()
}

#[test]
fn without_pending_handoff_both_hooks_still_block() {
    let e = Env::new();
    let guard = e.guard_stop();
    assert_eq!(rc(&guard), 0, "{}", stderr(&guard));
    assert!(
        stdout(&guard).contains("\"decision\": \"block\""),
        "{}",
        stdout(&guard)
    );
    let check = e.sp_loop(&["check"]);
    assert_eq!(rc(&check), 2, "{}", stderr(&check));
}

#[test]
fn pending_handoff_lets_both_hooks_release_the_session() {
    let e = Env::new();
    let file = e.handoff_file();
    e.write_marker(5, &file.to_string_lossy());
    let guard = e.guard_stop();
    assert_eq!(rc(&guard), 0, "{}", stderr(&guard));
    assert_eq!(stdout(&guard).trim(), "", "guard must not block");
    let check = e.sp_loop(&["check"]);
    assert_eq!(rc(&check), 0, "{}", stderr(&check));
    assert!(
        stderr(&check).contains("handoff pending"),
        "{}",
        stderr(&check)
    );
    assert!(e.marker().exists());
}

#[test]
fn pending_handoff_does_not_burn_idle_blocks() {
    let e = Env::new();
    let file = e.handoff_file();
    e.write_marker(5, &file.to_string_lossy());
    for _ in 0..30 {
        assert_eq!(rc(&e.sp_loop(&["check"])), 0);
    }
    fs::remove_file(e.marker()).unwrap();
    assert_eq!(rc(&e.sp_loop(&["check"])), 2);
}

#[test]
fn expired_marker_blocks_once_with_a_clear_reason_in_the_guard() {
    let e = Env::new();
    let file = e.handoff_file();
    e.write_marker(3600, &file.to_string_lossy());
    let guard = e.guard_stop();
    assert!(
        stdout(&guard).contains("handoff n\\u00e3o consumido"),
        "{}",
        stdout(&guard)
    );
    assert!(stdout(&guard).contains("\"decision\": \"block\""));
    assert!(!e.marker().exists());
    let again = e.guard_stop();
    assert!(!stdout(&again).contains("handoff n\\u00e3o consumido"));
}

#[test]
fn expired_marker_blocks_once_with_a_clear_reason_in_sp_loop_check() {
    let e = Env::new();
    let file = e.handoff_file();
    e.write_marker(3600, &file.to_string_lossy());
    let check = e.sp_loop(&["check"]);
    assert_eq!(rc(&check), 2, "{}", stderr(&check));
    assert!(
        stderr(&check).contains("handoff not consumed"),
        "{}",
        stderr(&check)
    );
    assert!(!e.marker().exists());
}

#[test]
fn consuming_the_handoff_clears_the_marker_and_hooks_return_to_normal() {
    let e = Env::new();
    let file = e.handoff_file();
    e.write_marker(5, &file.to_string_lossy());
    let consume = e
        .base("handoff")
        .arg("--consume")
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(rc(&consume), 0, "{}", stderr(&consume));
    assert!(!e.marker().exists());
    assert!(!Path::new(&file).exists());
    assert_eq!(rc(&e.sp_loop(&["check"])), 2);
}

#[test]
fn sp_loop_resume_clears_the_marker() {
    let e = Env::new();
    let file = e.handoff_file();
    e.write_marker(5, &file.to_string_lossy());
    let resume = e.sp_loop(&["resume"]);
    assert!(!e.marker().exists(), "{}", stderr(&resume));
}

#[test]
fn marker_of_another_loop_does_not_release_sp_loop() {
    let e = Env::new();
    let file = e.handoff_file();
    fs::write(
        e.loops.path().join("ronda.handoff"),
        format!(
            "{{\"ts\": {}, \"file\": {:?}}}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            file.to_string_lossy()
        ),
    )
    .unwrap();
    assert_eq!(rc(&e.sp_loop(&["check"])), 2);
}

fn handoff_reading(e: &Env, target: &Path) -> Output {
    let body = e.scratch.path().join("body.md");
    fs::write(
        &body,
        format!(
            "Próximo passo: run the tests\nObjetivo: close the loop\nLer: {}:1-2\n",
            target.display()
        ),
    )
    .unwrap();
    e.base("loop-handoff")
        .current_dir(e.scratch.path())
        .args([
            "--loop",
            "sp-loop",
            "--slug",
            "moved",
            "--dry-run",
            "--file",
        ])
        .arg(&body)
        .arg("--dir")
        .arg(e.scratch.path().join("handoffs"))
        .output()
        .unwrap()
}

#[test]
fn a_handoff_follows_an_sp_that_left_todo() {
    for folder in ["Doing", "Done"] {
        let e = Env::new();
        let dir = e.root.path().join("proj").join(folder);
        fs::create_dir_all(&dir).unwrap();
        let now = dir.join("moved.md");
        fs::write(
            &now,
            format!("---\nstatus: {folder}\nslug: moved\nproject: proj\n---\n# moved\n"),
        )
        .unwrap();
        let old = e.root.path().join("proj/TODO/moved.md");
        let o = handoff_reading(&e, &old);
        let err = String::from_utf8_lossy(&o.stderr).to_string();
        assert_eq!(o.status.code(), Some(0), "{folder}: {err}");
        let stdout = String::from_utf8_lossy(&o.stdout);
        let written = fs::read_to_string(stdout.lines().next().unwrap()).unwrap();
        assert!(
            written.contains(&format!("{}:1-2", now.display())),
            "{written}"
        );
        assert!(!written.contains(&old.display().to_string()), "{written}");
        let missing = handoff_reading(&e, &e.root.path().join("proj/TODO/ghost.md"));
        assert_ne!(missing.status.code(), Some(0));
    }
}

#[test]
fn an_sp_loop_hands_over_without_a_dedicated_skill() {
    let e = Env::new();
    let target = e.handoff_file();
    fs::write(&target, "# handoff\nsecond line\n").unwrap();
    let o = handoff_reading(&e, &target);
    let out = stdout(&o);
    assert_eq!(rc(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    assert!(Path::new(out.lines().next().unwrap()).is_file(), "{out}");
    assert!(out.contains("/sp-loop --retoma"), "{out}");
}

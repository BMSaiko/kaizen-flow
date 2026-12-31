#![cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const T0: i64 = 1_800_000_000;
const STALL_SECONDS: i64 = 600;

fn iso_utc(epoch: i64) -> String {
    let z = epoch.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let (ano, mes, dia) = (if m <= 2 { y + 1 } else { y }, m, d);
    let t = epoch.rem_euclid(86_400);
    format!(
        "{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}",
        t / 3600,
        (t % 3600) / 60,
        t % 60
    )
}

fn write_sp(root: &Path, folder: &str, slug: &str) {
    let dir = root.join("proj").join(folder);
    fs::create_dir_all(&dir).unwrap();
    let text = format!(
        "---\nstatus: {folder}\nslug: {slug}\nproject: proj\npriority: P2\ncreated: 2026-12-01T00:00:00Z\n---\n# {slug}\n"
    );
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
        write_sp(e.central.path(), "TODO", "a");
        write_sp(e.central.path(), "TODO", "b");
        e
    }

    fn command(&self, now: i64) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kf"));
        c.env("CLAUDE_CODE_SESSION_ID", "session-a")
            .env_remove("CLAUDE_PID")
            .env("KF_ROOT", self.root.path())
            .env_remove("KF_WT_REDIRECT")
            .env_remove("KF_BIN")
            .env_remove("KF_PI_TICK_CMD")
            .env_remove("HERDR_PANE_ID")
            .env("KF_NOW", now.to_string())
            .env("KF_LOOP_STALL_SECONDS", STALL_SECONDS.to_string())
            .env("SB_LOOPS_DIR", self.loops.path())
            .env("KF_SP_ROOT", self.central.path())
            .arg("sp-loop");
        c
    }

    fn run_at(&self, now: i64, args: &[&str]) -> Output {
        self.run_at_dir(now, args, self.root.path())
    }

    fn run_at_dir(&self, now: i64, args: &[&str], cwd: &Path) -> Output {
        let mut c = self.command(now);
        c.args(args)
            .arg("--root")
            .arg(self.root.path())
            .arg("--state-dir")
            .arg(self.state.path())
            .arg("--report-dir")
            .arg(self.reports.path())
            .current_dir(cwd)
            .output()
            .unwrap()
    }

    fn started_at(now: i64, sps: &str) -> Env {
        let e = Env::new();
        let s = e.run_at_dir(now, &["start", "--sps", sps], e.root.path());
        assert_eq!(rc(&s), 0, "{}", err(&s));
        let set = Command::new(env!("CARGO_BIN_EXE_kf"))
            .env("CLAUDE_CODE_SESSION_ID", "session-a")
            .env_remove("CLAUDE_PID")
            .env("KF_NOW", now.to_string())
            .env("SB_LOOPS_DIR", e.loops.path())
            .args(["loop-state", "set", "sp-loop", "--fim", "8h"])
            .output()
            .unwrap();
        assert_eq!(rc(&set), 0, "{}", err(&set));
        e
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_at(T0, args)
    }

    fn started(sps: &str) -> Env {
        let e = Env::new();
        let s = e.run(&["start", "--sps", sps]);
        assert_eq!(rc(&s), 0, "{}", err(&s));
        let set = Command::new(env!("CARGO_BIN_EXE_kf"))
            .env("CLAUDE_CODE_SESSION_ID", "session-a")
            .env_remove("CLAUDE_PID")
            .env("KF_NOW", T0.to_string())
            .env("SB_LOOPS_DIR", e.loops.path())
            .args(["loop-state", "set", "sp-loop", "--fim", "8h"])
            .output()
            .unwrap();
        assert_eq!(rc(&set), 0, "{}", err(&set));
        e
    }

    fn state_path(&self) -> PathBuf {
        self.state.path().join("sp-loop.default.json")
    }

    fn state_json(&self) -> Option<Value> {
        let text = fs::read_to_string(self.state_path()).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn marker(&self) -> PathBuf {
        self.loops.path().join("sp-loop.handoff")
    }

    fn corrupt_copies(&self) -> usize {
        fs::read_dir(self.state.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt"))
            .count()
    }
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn rc(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

fn assert_invariants(e: &Env, id: &str, last: &Output) {
    let parseable = fs::read_dir(e.state.path()).unwrap().flatten().all(|f| {
        let name = f.file_name().to_string_lossy().to_string();
        if !name.starts_with(&format!("sp-loop.{id}.json")) || name.contains(".corrupt") {
            return true;
        }
        if name.ends_with(".tmp") {
            return false;
        }
        serde_json::from_str::<Value>(&fs::read_to_string(f.path()).unwrap_or_default()).is_ok()
    });
    assert!(parseable, "I4: state file unreadable or tmp left behind");

    if let Some(state) = e.state_json() {
        let phase = state["phase"].as_str().unwrap_or("");
        let reason = state["reason"].as_str().unwrap_or("");
        if phase == "stopped" || phase == "stuck" {
            assert!(!reason.trim().is_empty(), "I4: {phase} without reason");
        }
    }

    if rc(last) == 0 && out(last).trim().is_empty() && err(last).trim().is_empty() {
        panic!("silent rc 0 with no output and no recorded state");
    }

    let locks = e.loops.path();
    let owners: Vec<String> = fs::read_dir(locks)
        .map(|rd| {
            rd.flatten()
                .filter(|f| f.file_name().to_string_lossy().ends_with(".lock"))
                .map(|f| fs::read_to_string(f.path()).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    for o in owners {
        assert!(
            seen.insert(o.clone()) || o.is_empty(),
            "I1: two owners for one claim: {o}"
        );
    }
}

#[test]
fn lost_handoff_does_not_silence_the_loop() {
    let e = Env::started("a");
    let c = e.run_at(T0 + 30, &["check"]);
    assert_eq!(rc(&c), 2, "{}", err(&c));
    assert!(err(&c).contains("next SP is a"), "{}", err(&c));
    assert!(!e.marker().exists());
    assert_invariants(&e, "default", &c);
}

#[test]
fn dead_panel_and_failed_tick_arm_are_visible() {
    let e = Env::started("a");
    let armed = e.run(&["tick-arm", "--harness", "pi", "--dry-run"]);
    assert!(
        err(&armed).contains("no way to schedule"),
        "{}",
        err(&armed)
    );
    let mut with_pane = e.command(T0);
    let o = with_pane
        .env("KF_PI_TICK_CMD", "herdr pane run $HERDR_PANE_ID {prompt}")
        .args(["tick-arm", "--harness", "pi", "--dry-run"])
        .arg("--state-dir")
        .arg(e.state.path())
        .output()
        .unwrap();
    assert_ne!(rc(&o), 0);
    assert!(err(&o).contains("HERDR_PANE_ID"), "{}", err(&o));
    let c = e.run(&["check"]);
    assert_invariants(&e, "default", &c);
}

#[test]
fn duplicate_tick_is_harmless_and_never_corrupts_state() {
    let e = Env::started("a,b");
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let mut c = e.command(T0);
            c.args(["next", "--root"])
                .arg(e.root.path())
                .arg("--state-dir")
                .arg(e.state.path())
                .arg("--report-dir")
                .arg(e.reports.path())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut h in handles {
        let s = h.wait().unwrap();
        assert_eq!(s.code(), Some(0));
    }
    let last = e.run(&["next"]);
    assert_eq!(rc(&last), 0, "{}", err(&last));
    assert!(e.state_json().is_some());
    assert_invariants(&e, "default", &last);
}

#[test]
fn second_loop_cannot_claim_the_same_sp_while_first_holds_it() {
    let e = Env::started("a");
    let other = e.run(&["start", "--sps", "a", "--id", "second"]);
    assert_ne!(rc(&other), 0);
    assert!(
        err(&other).contains("already in another running loop"),
        "{}",
        err(&other)
    );
    assert_invariants(&e, "default", &other);
}

#[test]
fn exhausted_quota_goes_through_fail_with_reason_and_counts_attempts() {
    let e = Env::started("a");
    for _ in 0..3 {
        let f = e.run(&["fail", "a", "--reason", "quota exhausted"]);
        assert!(matches!(rc(&f), 0 | 3), "{}{}", out(&f), err(&f));
    }
    let state = e.state_json().expect("state kept while stuck");
    assert_eq!(state["entries"][0]["attempts"], 3);
    assert_eq!(state["phase"], "stuck");
    assert!(state["reason"]
        .as_str()
        .unwrap()
        .contains("quota exhausted"));
    let c = e.run(&["check"]);
    assert_invariants(&e, "default", &c);
}

#[test]
fn gate_failure_blocks_the_sp_and_resume_reopens_it() {
    let e = Env::started("a");
    let f = e.run(&["fail", "a", "--reason", "gate rc 101", "--block"]);
    assert!(matches!(rc(&f), 0 | 3), "{}{}", out(&f), err(&f));
    assert_eq!(e.state_json().unwrap()["phase"], "stuck");
    let u = e.run(&["unblock", "a"]);
    assert_eq!(rc(&u), 0, "{}", err(&u));
    assert_eq!(e.state_json().unwrap()["phase"], "running");
    assert_invariants(&e, "default", &u);
}

#[test]
fn killed_loop_process_leaves_a_state_that_resume_recovers() {
    let e = Env::started("a");
    let tmp = e
        .state
        .path()
        .join(format!("sp-loop.default.json.{}.tmp", 99999));
    fs::write(&tmp, "{\"phase\":\"runn").unwrap();
    for entry in fs::read_dir(e.loops.path()).unwrap().flatten() {
        if entry.file_name().to_string_lossy().ends_with(".lock") {
            fs::remove_file(entry.path()).ok();
        }
    }
    let r = e.run_at(T0 + 5, &["resume"]);
    assert_eq!(rc(&r), 0, "{}", err(&r));
    assert!(out(&r).contains("RUN a"), "{}", out(&r));
    assert!(
        !tmp.exists(),
        "I4: orphan tmp from a killed writer must be cleaned"
    );
    assert_invariants(&e, "default", &r);
}

#[test]
fn doing_sp_without_owner_can_always_be_resumed() {
    let e = Env::started("a");
    let dir = e.central.path().join("proj/Doing");
    fs::create_dir_all(&dir).unwrap();
    fs::rename(e.central.path().join("proj/TODO/a.md"), dir.join("a.md")).unwrap();
    let stop = e.run(&["stop"]);
    assert_eq!(rc(&stop), 0, "{}", err(&stop));
    let r = e.run(&["resume"]);
    assert_eq!(rc(&r), 0, "{}", err(&r));
    assert_eq!(e.state_json().unwrap()["phase"], "running");
    assert_invariants(&e, "default", &r);
}

#[test]
fn truncated_state_is_preserved_and_stops_with_a_visible_reason() {
    let e = Env::started("a");
    let text = fs::read_to_string(e.state_path()).unwrap();
    fs::write(e.state_path(), &text[..text.len() / 2]).unwrap();
    let c = e.run(&["check"]);
    assert_ne!(rc(&c), 0, "{}{}", out(&c), err(&c));
    assert!(err(&c).contains("corrupt"), "{}", err(&c));
    assert_eq!(e.corrupt_copies(), 1, "a .corrupt copy must be kept");
    assert!(!err(&c).contains("panicked"), "{}", err(&c));
}

#[test]
fn garbage_state_never_panics_and_keeps_a_copy() {
    let e = Env::started("a");
    fs::write(e.state_path(), "\u{0}\u{0}not json").unwrap();
    for cmd in ["next", "status", "resume"] {
        let o = e.run(&[cmd]);
        assert_ne!(rc(&o), 0, "{cmd}: {}{}", out(&o), err(&o));
        assert!(!err(&o).contains("panicked"), "{cmd}: {}", err(&o));
        assert!(err(&o).contains("corrupt"), "{cmd}: {}", err(&o));
    }
    assert!(e.corrupt_copies() >= 1);
}

#[test]
fn unreadable_or_future_handoff_marker_is_a_visible_failure() {
    let e = Env::started("a");
    fs::write(e.marker(), "not json").unwrap();
    let c = e.run(&["check"]);
    assert!(
        err(&c).contains("handoff marker") && err(&c).contains("unreadable"),
        "{}",
        err(&c)
    );
    fs::write(
        e.marker(),
        format!("{{\"ts\": {}, \"file\": \"/h/a.md\"}}", T0 + 86_400),
    )
    .unwrap();
    let c = e.run(&["check"]);
    assert!(
        err(&c).contains("handoff marker") && err(&c).contains("future"),
        "{}",
        err(&c)
    );
    assert_invariants(&e, "default", &c);
}

#[test]
fn clock_jump_backwards_never_blocks_and_forwards_trips_the_watchdog_once() {
    let e = Env::started("a");
    let back = e.run_at(T0 - 7_200, &["check"]);
    assert_eq!(rc(&back), 2, "{}", err(&back));
    assert!(e.state_json().unwrap()["phase"] == "running");

    let forward = e.run_at(T0 + STALL_SECONDS + 1, &["check"]);
    assert!(err(&forward).contains("stalled"), "{}", err(&forward));
    let state = e.state_json().unwrap();
    assert_eq!(state["phase"], "stuck");
    assert!(state["reason"].as_str().unwrap().contains("stalled"));
    let again = e.run_at(T0 + STALL_SECONDS + 2, &["check"]);
    assert_eq!(rc(&again), 0);
    assert!(err(&again).contains("stuck"), "{}", err(&again));
    assert_eq!(
        e.state_json().unwrap()["reason"],
        state["reason"],
        "watchdog fired twice"
    );
    assert_invariants(&e, "default", &again);
}

#[test]
fn stalled_loop_without_progress_is_never_a_silent_rc_zero() {
    let e = Env::started("a");
    let quiet = e.run_at(T0 + STALL_SECONDS - 1, &["check"]);
    assert_eq!(rc(&quiet), 2, "{}", err(&quiet));
    let stalled = e.run_at(T0 + STALL_SECONDS * 3, &["check"]);
    assert!(
        !err(&stalled).trim().is_empty() && err(&stalled).contains("stalled"),
        "{}",
        err(&stalled)
    );
    let resumed = e.run_at(T0 + STALL_SECONDS * 3 + 1, &["resume"]);
    assert_eq!(rc(&resumed), 2.min(rc(&resumed)));
    assert_eq!(e.state_json().unwrap()["phase"], "running");
    assert_invariants(&e, "default", &resumed);
}

#[test]
fn unwritable_state_dir_fails_loudly() {
    use std::os::unix::fs::PermissionsExt;
    let e = Env::started("a");
    let dir = e.state.path();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
    let writable = fs::write(dir.join("probe"), "x").is_ok();
    let o = e.run(&["next"]);
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    if writable {
        return;
    }
    assert_ne!(rc(&o), 0, "{}{}", out(&o), err(&o));
    assert!(err(&o).contains("cannot"), "{}", err(&o));
    assert!(e.state_json().is_some());
}

#[test]
fn painel_sem_heartbeat_fica_stuck_e_heartbeat_o_mantem_a_correr() {
    let real_now = kf_disco::agora() as i64;
    let agora = real_now + 2000;
    let sem_repo = tempfile::tempdir().unwrap();
    let cwd = sem_repo.path();

    let e = Env::started_at(agora, "a,b");
    let fila = e.root.path().join("fila-teste");
    fs::create_dir_all(&fila).unwrap();
    fs::write(
        fila.join("fila.json"),
        "{\"fila\": \"fila-teste\", \"criada\": \"2026-06-15T09:00:00\"}",
    )
    .unwrap();
    fs::write(
        fila.join("a.json"),
        "{\"slug\": \"a\", \"estado\": \"a-correr\", \"inicio\": null, \"pergunta\": null}",
    )
    .unwrap();
    let c = e.run_at_dir(agora, &["check"], cwd);
    assert_eq!(rc(&c), 0, "{}", err(&c));
    assert!(err(&c).contains("panel stopped"), "{}", err(&c));
    assert_eq!(e.state_json().unwrap()["phase"], "stuck");

    let e2 = Env::started_at(agora, "a,b");
    let fila2 = e2.root.path().join("fila-teste");
    fs::create_dir_all(&fila2).unwrap();
    fs::write(
        fila2.join("fila.json"),
        "{\"fila\": \"fila-teste\", \"criada\": \"2026-06-15T09:00:00\"}",
    )
    .unwrap();
    fs::write(
        fila2.join("a.json"),
        format!(
            "{{\"slug\": \"a\", \"estado\": \"a-correr\", \"inicio\": null, \"pergunta\": null, \"vivo\": \"{}\"}}",
            iso_utc(agora - 100)
        ),
    )
    .unwrap();
    let c2 = e2.run_at_dir(agora, &["check"], cwd);
    assert_eq!(rc(&c2), 2, "{}{}", out(&c2), err(&c2));
    assert_eq!(e2.state_json().unwrap()["phase"], "running");
}

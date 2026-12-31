#![cfg(test)]
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn finishes_with_stdin_open(args: &[&str]) {
    let home = std::env::temp_dir().join(format!("kf-stdin-{}-{}", std::process::id(), args[0]));
    std::fs::create_dir_all(&home).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .env("HOME", &home)
        .env("XDG_STATE_HOME", home.join("state"))
        .current_dir(&home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let held = child.stdin.take();
    let start = Instant::now();
    let finished = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if start.elapsed() > Duration::from_secs(10) {
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let _ = child.kill();
    let _ = child.wait();
    drop(held);
    let _ = std::fs::remove_dir_all(&home);
    assert!(finished, "kf {args:?} waited for stdin");
}

#[test]
fn disco_without_subcommand_does_not_wait_for_stdin() {
    finishes_with_stdin_open(&["disco"]);
}

#[test]
fn inflight_report_does_not_wait_for_stdin() {
    finishes_with_stdin_open(&["inflight", "report"]);
}

#[test]
fn guard_mirror_does_not_wait_for_stdin() {
    finishes_with_stdin_open(&["guard", "mirror"]);
}

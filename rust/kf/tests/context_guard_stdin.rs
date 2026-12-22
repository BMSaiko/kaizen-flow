use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn hook_mode_returns_when_stdin_never_closes() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
        .arg("context-guard")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let held = child.stdin.take();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if start.elapsed() > Duration::from_secs(10) {
            child.kill().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    drop(held);
    assert!(status.is_some_and(|s| s.success()), "context-guard hung");
}

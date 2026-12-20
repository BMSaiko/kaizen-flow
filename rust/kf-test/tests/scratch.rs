use kf_test::scratch::prune_dead_roots;
use std::process::Command;

#[test]
fn scratch_dirs_are_unique_and_writable() {
    let a = kf_test::scratch("a");
    let b = kf_test::scratch("a");
    assert_ne!(a, b);
    std::fs::write(a.join("f"), "x").unwrap();
}

#[test]
fn child_creates_scratch() {
    if std::env::var("KF_SCRATCH_CHILD").is_err() {
        return;
    }
    let d = kf_test::scratch("child");
    std::fs::write(d.join("f"), "x").unwrap();
    println!("SCRATCH={}", d.display());
}

#[test]
fn process_removes_its_scratch_root_on_exit() {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_creates_scratch", "--nocapture"])
        .env("KF_SCRATCH_CHILD", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    let path = text
        .lines()
        .find_map(|l| l.strip_prefix("SCRATCH="))
        .expect("child printed path");
    assert!(!std::path::Path::new(path).exists());
}

#[test]
fn prunes_roots_of_dead_pids_only() {
    let base = tempfile::tempdir().unwrap();
    let dead = base.path().join("kf-test-4000000000");
    let alive = base.path().join(format!("kf-test-{}", std::process::id()));
    std::fs::create_dir_all(&dead).unwrap();
    std::fs::create_dir_all(&alive).unwrap();
    assert_eq!(prune_dead_roots(base.path()), 1);
    assert!(!dead.exists());
    assert!(alive.exists());
}

#[test]
fn child_panics_with_scratch() {
    if std::env::var("KF_SCRATCH_PANIC_CHILD").is_err() {
        return;
    }
    let d = kf_test::scratch("panic");
    std::fs::write(d.join("f"), "x").unwrap();
    println!("SCRATCH={}", d.display());
    panic!("boom");
}

#[test]
fn process_removes_its_scratch_root_after_panic() {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_panics_with_scratch", "--nocapture"])
        .env("KF_SCRATCH_PANIC_CHILD", "1")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    let path = text
        .lines()
        .find_map(|l| l.strip_prefix("SCRATCH="))
        .expect("child printed path");
    assert!(!std::path::Path::new(path).exists());
}

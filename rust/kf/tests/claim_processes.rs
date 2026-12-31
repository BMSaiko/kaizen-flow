#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn loops_dir(name: &str) -> PathBuf {
    let d = kf_test::scratch(&format!("kf-claim-proc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn run(dir: &Path, ttl: Option<&str>, args: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_kf"));
    c.env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .env("SB_LOOPS_DIR", dir);
    if let Some(t) = ttl {
        c.env("KF_CLAIM_TTL", t);
    }
    c.args(args).output().unwrap()
}

fn rc(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn owner_of(dir: &Path, repo: &str) -> String {
    let slug: String = repo
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    std::fs::read_to_string(dir.join("locks").join(format!("{slug}.lock")))
        .unwrap()
        .lines()
        .next()
        .unwrap_or("")
        .to_string()
}

#[test]
fn exactly_one_of_n_processes_wins_the_claim() {
    let dir = loops_dir("conc");
    for i in 0..8 {
        let s = run(
            &dir,
            None,
            &["loop-state", "set", &format!("w{i}"), "--fim", "4102444800"],
        );
        assert_eq!(rc(&s), 0);
    }
    for round in 0..50 {
        let lock = dir.join("locks").join("sp-target.lock");
        let _ = std::fs::remove_file(&lock);
        let mut children = Vec::new();
        for i in 0..8 {
            children.push(
                Command::new(env!("CARGO_BIN_EXE_kf"))
                    .env_remove("KF_ROOT")
                    .env_remove("KF_WT_REDIRECT")
                    .env_remove("KF_BIN")
                    .env("SB_LOOPS_DIR", &dir)
                    .env("KF_CLAIM_TTL", "3600")
                    .args(["loop-state", "lock", &format!("w{i}"), "sp-target"])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .unwrap(),
            );
        }
        let mut wins = 0;
        for mut c in children {
            if c.wait().map(|s| s.success()).unwrap_or(false) {
                wins += 1;
            }
        }
        assert_eq!(wins, 1, "round {round}: {wins} winners");
        assert!(owner_of(&dir, "sp-target").starts_with('w'));
    }
}

#[test]
fn killed_owner_claim_expires_and_another_process_resumes() {
    let dir = loops_dir("crash");
    for w in ["w0", "w1"] {
        let s = run(&dir, None, &["loop-state", "set", w, "--fim", "4102444800"]);
        assert_eq!(rc(&s), 0);
    }
    let a = run(&dir, Some("1"), &["loop-state", "lock", "w0", "sp-target"]);
    assert_eq!(rc(&a), 0);
    assert_eq!(owner_of(&dir, "sp-target"), "w0");
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let b = run(&dir, Some("1"), &["loop-state", "lock", "w1", "sp-target"]);
    assert_eq!(rc(&b), 0, "claim did not expire after owner death");
    assert_eq!(owner_of(&dir, "sp-target"), "w1");
}

#[test]
fn fresh_heartbeat_blocks_other_processes() {
    let dir = loops_dir("fresh");
    for w in ["w0", "w1"] {
        let s = run(&dir, None, &["loop-state", "set", w, "--fim", "4102444800"]);
        assert_eq!(rc(&s), 0);
    }
    let a = run(
        &dir,
        Some("3600"),
        &["loop-state", "lock", "w0", "sp-target"],
    );
    assert_eq!(rc(&a), 0);
    let b = run(
        &dir,
        Some("3600"),
        &["loop-state", "lock", "w1", "sp-target"],
    );
    assert_eq!(rc(&b), 1);
    assert_eq!(owner_of(&dir, "sp-target"), "w0");
}

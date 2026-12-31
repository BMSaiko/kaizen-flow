#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {:?}", args);
}

fn vault(tag: &str, branch: &str) -> PathBuf {
    let root = kf_test::scratch(tag);
    git(&root, &["init", "-q", "-b", "master"]);
    std::fs::write(root.join("a.txt"), "a").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "base"]);
    if branch != "master" {
        git(&root, &["checkout", "-q", "-b", branch]);
    }
    root
}

fn run(cmd: &str, dir: &Path, project: Option<&Path>) -> (i32, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_kf"));
    c.arg(cmd)
        .arg("--help-not-a-flag")
        .current_dir(dir)
        .env_remove("KF_PROJECT_DIR")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("KF_WORKTREE_GUARD");
    if let Some(p) = project {
        c.env("KF_PROJECT_DIR", p);
    }
    let o = c.output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

const COMMANDS: [&str; 5] = [
    "auto-commit",
    "pr-fechar",
    "release",
    "sp-fechar",
    "sp-move",
];

#[test]
fn refuse_off_master_without_any_hook() {
    for cmd in COMMANDS {
        let v = vault(&format!("sc-{cmd}"), "feature");
        let (rc, err) = run(cmd, &v, Some(&v));
        assert_eq!(rc, 1, "{cmd}: {err}");
        assert!(err.contains("git checkout master"), "{cmd}: {err}");
    }
}

#[test]
fn allow_on_master() {
    for cmd in COMMANDS {
        let v = vault(&format!("sm-{cmd}"), "master");
        let (rc, err) = run(cmd, &v, Some(&v));
        assert!(!err.contains("bloqueado"), "{cmd}: {err}");
        let _ = rc;
    }
}

#[test]
fn skipped_without_project_dir() {
    let v = vault("sn", "feature");
    let (_, err) = run("auto-commit", &v, None);
    assert!(!err.contains("bloqueado"), "{err}");
}

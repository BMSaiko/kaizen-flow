#![cfg(test)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    assert!(out.status.success(), "git {args:?}");
}

fn vault() -> (PathBuf, PathBuf) {
    let root = kf_test::scratch("leave-master");
    let main = root.join("main");
    std::fs::create_dir_all(&main).unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    std::fs::write(main.join("a.txt"), "a").unwrap();
    git(&main, &["add", "."]);
    git(&main, &["commit", "-q", "-m", "base"]);
    git(&main, &["branch", "feature"]);
    let tree = root.join("tree");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/w",
            tree.to_str().unwrap(),
        ],
    );
    (main, tree)
}

fn blocked(project: &Path, cwd: &Path, command: &str) -> bool {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(["guard", "check", "--only", "branch"])
        .current_dir(cwd)
        .env("KF_PROJECT_DIR", project)
        .env("CLAUDE_PROJECT_DIR", project)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let event = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "cwd": cwd,
        "tool_input": { "command": command },
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(event.to_string().as_bytes())
        .unwrap();
    child.wait().unwrap().code() == Some(2)
}

#[test]
fn main_checkout_cannot_leave_master() {
    let (main, tree) = vault();
    for cmd in [
        "git checkout -b x",
        "git checkout feature",
        "git checkout --detach",
        "git checkout -",
        "git switch feature",
        "git switch -c x",
        "git add a.txt && git checkout -b x",
    ] {
        assert!(blocked(&main, &main, cmd), "{cmd}");
    }
    for cmd in [
        "git checkout master",
        "git switch master",
        "git checkout -- a.txt",
        "git checkout a.txt",
        "git checkout HEAD -- a.txt",
        "git checkout feature -- a.txt",
        "git add a.txt",
        "git status",
    ] {
        assert!(!blocked(&main, &main, cmd), "{cmd}");
    }
    assert!(!blocked(&main, &tree, "git checkout -b agent/z"));
}

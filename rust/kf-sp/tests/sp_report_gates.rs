#![cfg(test)]
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn gates_run_in_the_sp_worktree() {
    let base = tempfile::tempdir().unwrap();
    let repo = base.path().join("repo");
    let wt = base.path().join("wt");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/s-1",
            wt.to_str().unwrap(),
        ],
    );
    std::fs::write(wt.join("only-in-worktree"), "x").unwrap();
    let sp = base.path().join("s-1.md");
    std::fs::write(
        &sp,
        format!(
            "---\nslug: s-1\nrepo: {}\ngates:\n  - cmd: test -f only-in-worktree\n---\nbody\n",
            repo.display()
        ),
    )
    .unwrap();
    let args = [
        sp.to_str().unwrap().to_string(),
        "--gates".to_string(),
        "--root".to_string(),
        repo.to_str().unwrap().to_string(),
    ];
    let (out, err, _) = kf_sp::sp_report::run(&args);
    assert!(
        out.contains("`test -f only-in-worktree` rc=0"),
        "{out}{err}"
    );
}

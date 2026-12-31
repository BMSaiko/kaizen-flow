#![cfg(test)]

#[test]
fn gates_run_in_the_sp_worktree() {
    let base = tempfile::tempdir().unwrap();
    let repo = base.path().join("repo");
    let wt = base.path().join("wt");
    std::fs::create_dir(&repo).unwrap();
    kf_test::git(&repo, &["init", "-q", "-b", "main"]);
    kf_test::git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
    kf_test::git(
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

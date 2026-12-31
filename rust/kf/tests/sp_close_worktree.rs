#![cfg(test)]
use std::fs;
use std::process::Command;

#[test]
fn sp_fechar_gates_run_in_the_sp_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let repo = base.join("code/demo");
    fs::create_dir_all(&repo).unwrap();
    kf_test::git(&repo, &["init", "-q"]);
    kf_test::git(&repo, &["commit", "-q", "--allow-empty", "-m", "x"]);
    let sps = base.join("sps/demo/Doing");
    fs::create_dir_all(&sps).unwrap();
    let sp = sps.join("my-sp.md");
    fs::write(
        &sp,
        "---\nstatus: Doing\nslug: my-sp\nproject: demo\ngates:\n  - cmd: basename \"$PWD\"\n    cwd: .\n---\n# x\n",
    )
    .unwrap();
    for (branch, expected) in [("agent/my-sp", "mine"), ("agent/other-sp", "demo")] {
        let linked = base.join("mine");
        kf_test::git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                linked.to_str().unwrap(),
            ],
        );
        let out = Command::new(env!("CARGO_BIN_EXE_kf"))
            .args([
                "sp-fechar",
                "--check",
                "my-sp",
                "--sem-budget",
                "--sem-commit",
            ])
            .current_dir(&repo)
            .env("SB_CODE_ROOT", base.join("code"))
            .env("KF_SP_ROOT", base.join("sps"))
            .env("XDG_CACHE_HOME", base.join("cache"))
            .env("HOME", &base)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            text.lines().any(|l| l.trim() == expected),
            "{branch}: {text}"
        );
        kf_test::git(
            &repo,
            &["worktree", "remove", "--force", linked.to_str().unwrap()],
        );
    }
}

#![cfg(test)]
use kf_sp::sp_resolve::resolve_ref;
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn sp_root(main: &Path) -> PathBuf {
    main.join("knowledge/projects/kaizen")
}

#[test]
fn resolve_ref_finds_a_sp_that_only_exists_in_a_worktree() {
    let _lock = kf_test::env_guard::lock();
    let tmp = tempfile::tempdir().unwrap();
    let central = tempfile::tempdir().unwrap();
    std::env::set_var("KF_SP_ROOT", central.path());
    let main = tmp.path().join("main");
    std::fs::create_dir_all(main.join("knowledge/projects/kaizen/sp/TODO")).unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    std::fs::write(
        main.join("knowledge/projects/kaizen/sp/TODO/keep.md"),
        "---\nstatus: TODO\nslug: keep\nproject: demo\n---\n# keep\n",
    )
    .unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);

    let wt = tmp.path().join("wt");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/ghost",
            wt.to_str().unwrap(),
        ],
    );
    std::fs::create_dir_all(wt.join("knowledge/projects/kaizen/sp/Doing")).unwrap();
    let ghost = wt.join("knowledge/projects/kaizen/sp/Doing/ghost.md");
    std::fs::write(
        &ghost,
        "---\nstatus: Doing\nslug: ghost\nproject: demo\n---\n# ghost\n",
    )
    .unwrap();

    let r = resolve_ref(&sp_root(&main), "ghost").unwrap();
    assert_eq!(r.path, ghost);
    assert_eq!(r.status, "Doing");
}

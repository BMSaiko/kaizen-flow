use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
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

fn sp_md(slug: &str, status: &str) -> String {
    format!(
        "---\nstatus: {status}\ncreated: 2026-12-10T00:00:00Z\nupdated: 2026-12-10T00:00:00Z\nslug: {slug}\nproject: demo\n---\n# {slug}\n"
    )
}

fn sp_rel() -> PathBuf {
    PathBuf::from("knowledge/projects/kaizen/sp")
}

struct Env {
    main: PathBuf,
    _tmp: tempfile::TempDir,
    _central: tempfile::TempDir,
    _lock: std::sync::MutexGuard<'static, ()>,
}

fn setup(_name: &str) -> Env {
    let lock = kf_test::env_guard::lock();
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("main");
    std::fs::create_dir_all(main.join(sp_rel()).join("TODO")).unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    std::fs::write(
        main.join(sp_rel()).join("TODO/keep.md"),
        sp_md("keep", "TODO"),
    )
    .unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let central = tempfile::tempdir().unwrap();
    std::env::set_var("KF_SP_ROOT", central.path());
    Env {
        main,
        _tmp: tmp,
        _central: central,
        _lock: lock,
    }
}

fn add_worktree(e: &Env, dir_name: &str, branch: &str) -> PathBuf {
    let wt = e.main.parent().unwrap().join(dir_name);
    git(
        &e.main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            branch,
            wt.to_str().unwrap(),
        ],
    );
    std::fs::create_dir_all(wt.join(sp_rel()).join("TODO")).unwrap();
    wt
}

fn kf(dir: &Path, args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap(),
    )
}

#[test]
fn sp_list_shows_sp_that_only_exists_in_a_worktree() {
    let e = setup("list_wt");
    let wt = add_worktree(&e, "wt-list", "agent/ghost");
    std::fs::write(
        wt.join(sp_rel()).join("TODO/ghost.md"),
        sp_md("ghost", "TODO"),
    )
    .unwrap();
    let (out, err, rc) = kf(&e.main, &["sp-list", "--flat"]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("ghost"), "{out}");
    assert!(out.contains("@agent/ghost"), "{out}");
}

#[test]
fn sp_move_moves_a_worktree_only_sp_inside_its_worktree() {
    let e = setup("move_wt");
    let wt = add_worktree(&e, "wt-move", "agent/ghost");
    std::fs::write(
        wt.join(sp_rel()).join("TODO/ghost.md"),
        sp_md("ghost", "TODO"),
    )
    .unwrap();
    let (out, err, rc) = kf(&e.main, &["sp-move", "ghost", "doing"]);
    assert_eq!(rc, 0, "{out}{err}");
    let moved = wt.join(sp_rel()).join("Doing/ghost.md");
    assert!(moved.is_file(), "moved file missing: {}", moved.display());
    assert!(
        !wt.join(sp_rel()).join("TODO/ghost.md").exists(),
        "old file still present"
    );
    let body = std::fs::read_to_string(&moved).unwrap();
    assert!(body.contains("status: Doing"), "{body}");
    assert!(
        !e.main.join(sp_rel()).join("Doing/ghost.md").exists(),
        "master checkout must not receive a copy"
    );
}

#[test]
fn duplicate_slug_across_worktree_and_master_warns() {
    let e = setup("dup_warn");
    std::fs::write(
        e.main.join(sp_rel()).join("TODO/dup.md"),
        sp_md("dup", "TODO"),
    )
    .unwrap();
    git(&e.main, &["add", "-A"]);
    git(&e.main, &["commit", "-q", "-m", "dup"]);
    let wt = add_worktree(&e, "wt-dup", "agent/other");
    std::fs::write(
        wt.join(sp_rel()).join("TODO/dup.md"),
        sp_md("dup", "TODO"),
    )
    .unwrap();
    let (_out, err, rc) = kf(&e.main, &["sp-list", "--flat"]);
    assert_eq!(rc, 0);
    assert!(err.contains("aviso"), "{err}");
    assert!(err.contains("dup"), "{err}");
}
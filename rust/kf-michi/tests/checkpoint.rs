#![cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct World {
    _tmp: tempfile::TempDir,
    repo: PathBuf,
    store: PathBuf,
}

fn git(repo: &Path, args: &[&str]) {
    let st = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(st.status.success(), "git {args:?}: {:?}", st);
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let store = tmp.path().join("store");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    for (n, c) in [("a.txt", "a0"), ("b.txt", "b0"), ("c.txt", "c0")] {
        fs::write(repo.join(n), c).unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    World {
        _tmp: tmp,
        repo,
        store,
    }
}

fn kf(w: &World, cmd: &str, extra: &[&str]) -> (String, String, i32) {
    let mut a: Vec<String> = vec![
        cmd.into(),
        "--slug".into(),
        "s".into(),
        "--repo".into(),
        w.repo.display().to_string(),
        "--dir".into(),
        w.store.display().to_string(),
    ];
    a.extend(extra.iter().map(|s| s.to_string()));
    kf_michi::run(&a)
}

fn put(w: &World, name: &str, content: &str) {
    let p = w.repo.join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, content).unwrap();
}

fn get(w: &World, name: &str) -> String {
    fs::read_to_string(w.repo.join(name)).unwrap()
}

fn apply(w: &World) -> String {
    let (o, e, rc) = kf(w, "restore", &["--apply"]);
    assert_eq!(rc, 0, "{e}");
    o
}

#[test]
fn restores_change_creation_and_deletion() {
    let w = world();
    assert_eq!(kf(&w, "save", &[]).2, 0);
    put(&w, "a.txt", "a1");
    put(&w, "novo.txt", "n");
    fs::remove_file(w.repo.join("b.txt")).unwrap();
    let out = apply(&w);
    assert_eq!(get(&w, "a.txt"), "a0");
    assert_eq!(get(&w, "b.txt"), "b0");
    assert!(!w.repo.join("novo.txt").exists());
    assert!(out.starts_with("3 revertidos\n- a.txt\n- b.txt\n- novo.txt"));
}

#[test]
fn untouched_user_files_stay() {
    let w = world();
    put(&w, "c.txt", "c-user");
    put(&w, "user.txt", "meu");
    kf(&w, "save", &[]);
    put(&w, "a.txt", "a1");
    apply(&w);
    assert_eq!(get(&w, "c.txt"), "c-user");
    assert_eq!(get(&w, "user.txt"), "meu");
    assert_eq!(get(&w, "a.txt"), "a0");
}

#[test]
fn dirty_before_returns_to_dirty_state() {
    let w = world();
    put(&w, "a.txt", "a-user");
    kf(&w, "save", &[]);
    put(&w, "a.txt", "a-michi");
    apply(&w);
    assert_eq!(get(&w, "a.txt"), "a-user");
}

#[test]
fn deleted_before_checkpoint_stays_deleted() {
    let w = world();
    fs::remove_file(w.repo.join("b.txt")).unwrap();
    kf(&w, "save", &[]);
    put(&w, "b.txt", "michi");
    apply(&w);
    assert!(!w.repo.join("b.txt").exists());
}

#[test]
fn nothing_to_restore() {
    let w = world();
    kf(&w, "save", &[]);
    let (o, _, rc) = kf(&w, "restore", &["--apply"]);
    assert_eq!(rc, 0);
    assert_eq!(o, "0 revertidos\n");
}

#[test]
fn only_limits_restore() {
    let w = world();
    kf(&w, "save", &[]);
    put(&w, "a.txt", "a1");
    put(&w, "b.txt", "b1");
    let (o, _, rc) = kf(&w, "restore", &["--only", "a.txt", "--apply"]);
    assert_eq!(rc, 0);
    assert_eq!(o, "1 revertidos\n- a.txt\n");
    assert_eq!(get(&w, "b.txt"), "b1");
}

#[test]
fn dry_run_writes_nothing() {
    let w = world();
    kf(&w, "save", &[]);
    put(&w, "a.txt", "a1");
    put(&w, "novo.txt", "n");
    let (o, _, rc) = kf(&w, "restore", &[]);
    assert_eq!(rc, 0);
    assert_eq!(o, "2 a reverter (use --apply)\n- a.txt\n- novo.txt\n");
    assert_eq!(get(&w, "a.txt"), "a1");
    assert!(w.repo.join("novo.txt").exists());
}

#[test]
fn save_numbers_and_list_shows() {
    let w = world();
    assert!(kf(&w, "save", &[])
        .0
        .starts_with("checkpoint 1 guardado em "));
    assert!(kf(&w, "save", &[])
        .0
        .starts_with("checkpoint 2 guardado em "));
    let (o, _, rc) = kf(&w, "list", &[]);
    assert_eq!(rc, 0);
    let lines: Vec<&str> = o.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("1  HEAD ") && lines[0].ends_with("0 ficheiros sujos"));
}

#[test]
fn restore_uses_last_or_explicit_n() {
    let w = world();
    kf(&w, "save", &[]);
    put(&w, "a.txt", "a1");
    kf(&w, "save", &[]);
    put(&w, "a.txt", "a2");
    apply(&w);
    assert_eq!(get(&w, "a.txt"), "a1");
    let (_, e, rc) = kf(&w, "restore", &["--n", "1", "--apply"]);
    assert_eq!(rc, 0, "{e}");
    assert_eq!(get(&w, "a.txt"), "a0");
}

#[test]
fn unknown_n_fails() {
    let w = world();
    kf(&w, "save", &[]);
    let (_, e, rc) = kf(&w, "restore", &["--n", "9"]);
    assert_eq!(rc, 1);
    assert!(e.starts_with("erro: "));
}

#[test]
fn head_moved_refuses() {
    let w = world();
    kf(&w, "save", &[]);
    put(&w, "a.txt", "a1");
    git(&w.repo, &["commit", "-q", "-am", "x"]);
    let (_, e, rc) = kf(&w, "restore", &[]);
    assert_eq!(rc, 1);
    assert!(e.contains("HEAD"));
}

#[test]
fn no_checkpoint_and_bad_slug_fail() {
    let w = world();
    assert_eq!(kf(&w, "restore", &[]).2, 1);
    let a: Vec<String> = [
        "save",
        "--slug",
        "../x",
        "--repo",
        &w.repo.display().to_string(),
        "--dir",
        &w.store.display().to_string(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(kf_michi::run(&a).2, 1);
}

#[test]
fn only_outside_repo_refused() {
    let w = world();
    kf(&w, "save", &[]);
    let (_, _, rc) = kf(&w, "restore", &["--only", "../fora.txt"]);
    assert_eq!(rc, 1);
}

#[test]
fn unicode_and_subdirs() {
    let w = world();
    put(&w, "d/c.txt", "novo");
    put(&w, "é/ü.txt", "u");
    kf(&w, "save", &[]);
    put(&w, "d/c.txt", "outro");
    apply(&w);
    assert_eq!(get(&w, "d/c.txt"), "novo");
    assert_eq!(get(&w, "é/ü.txt"), "u");
}

#[test]
fn usage_errors_are_rc2() {
    let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(kf_michi::run(&a(&["save"])).2, 2);
    assert_eq!(kf_michi::run(&a(&["apagar", "--slug", "s"])).2, 2);
}

#[test]
fn non_git_repo_fails() {
    let w = world();
    let (_, _, rc) = kf_michi::run(&[
        "save".into(),
        "--slug".into(),
        "s".into(),
        "--repo".into(),
        w.store.display().to_string(),
        "--dir".into(),
        w.store.display().to_string(),
    ]);
    assert_eq!(rc, 1);
}

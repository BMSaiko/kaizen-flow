#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::Command;

const SLUG: &str = "kaizenflow-port-rust-handoff-2026-12-03";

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

fn sp(status: &str) -> String {
    format!("---\nstatus: {status}\ncreated: 2026-12-03T10:00:00Z\nupdated: 2026-12-03T10:00:00Z\nslug: {SLUG}\nproject: demo\n---\nx\n")
}

fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = kf_test::scratch(&format!(
        "kf-sb-worktree-resolve-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::create_dir_all(main.join("knowledge/projects/demo/sp/TODO")).unwrap();
    std::fs::write(main.join("scripts/sb.py"), "").unwrap();
    git_init(&main);
    let right = base.join("right");
    let dup = base.join("dup");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/kaizenflow-port-rust-handoff",
            right.to_str().unwrap(),
        ],
    );
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/kaizenflow-port-rust-handoff-20",
            dup.to_str().unwrap(),
        ],
    );
    git(
        &main,
        &[
            "config",
            "sbwt.kaizenflow-port-rust-handoff.slug",
            "kaizenflow-port-rust-handoff",
        ],
    );
    git(
        &main,
        &["config", "sbwt.kaizenflow-port-rust-handoff-20.slug", SLUG],
    );
    std::fs::create_dir_all(right.join("knowledge/projects/demo/sp/Done")).unwrap();
    std::fs::write(
        right.join(format!("knowledge/projects/demo/sp/Done/{SLUG}.md")),
        sp("Done"),
    )
    .unwrap();
    std::fs::create_dir_all(dup.join("knowledge/projects/demo/sp/Doing")).unwrap();
    std::fs::write(
        dup.join(format!("knowledge/projects/demo/sp/Doing/{SLUG}.md")),
        sp("Doing"),
    )
    .unwrap();
    (main, right, dup)
}

fn git_init(main: &Path) {
    git(main, &["init", "-q", "-b", "master"]);
    git(main, &["config", "user.email", "t@t"]);
    git(main, &["config", "user.name", "t"]);
    git(main, &["add", "-A"]);
    git(main, &["commit", "-q", "--allow-empty", "-m", "init"]);
}

fn kf(dir: &Path, args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap(),
    )
}

#[test]
fn dated_slug_resolves_to_the_worktree_holding_the_done_sp() {
    let (main, right, _dup) = setup("done");
    let (out, err, rc) = kf(&main, &["sb-worktree", "ensure", SLUG]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(
        PathBuf::from(out).canonicalize().unwrap(),
        right.canonicalize().unwrap()
    );
}

#[test]
fn dated_slug_falls_back_to_the_mapped_worktree_when_no_sp_is_done() {
    let (main, _right, dup) = setup("mapped");
    std::fs::remove_file(
        dup.parent()
            .unwrap()
            .join(format!("right/knowledge/projects/demo/sp/Done/{SLUG}.md")),
    )
    .unwrap();
    let (out, err, rc) = kf(&main, &["sb-worktree", "ensure", SLUG]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(
        PathBuf::from(out).canonicalize().unwrap(),
        dup.canonicalize().unwrap()
    );
}

#[test]
fn clean_all_removes_worktree_whose_name_differs_from_its_dated_slug() {
    let base = kf_test::scratch(&format!("kf-sb-worktree-cleanall-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join("scripts/sb.py"), "").unwrap();
    git_init(&main);
    let name = "infra-tokyo-horizon-theme-2026";
    let wt = base.join("wt");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &format!("agent/{name}"),
            wt.to_str().unwrap(),
        ],
    );
    git(
        &main,
        &[
            "config",
            &format!("sbwt.{name}.slug"),
            "infra-tokyo-horizon-theme-2026-12-06",
        ],
    );
    let (out, err, rc) = kf(&main, &["sb-worktree", "clean-all", "--yes"]);
    assert_eq!(rc, 0, "{err}");
    assert!(
        out.contains(&format!("{name}: agente '{name}' removido")),
        "{out}"
    );
    assert!(!wt.exists());
}

fn named_setup(tag: &str, name: &str, slug: &str) -> (PathBuf, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("kf-sb-worktree-named-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join("scripts/sb.py"), "").unwrap();
    git_init(&main);
    let wt = base.join("wt");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &format!("agent/{name}"),
            wt.to_str().unwrap(),
        ],
    );
    git(&main, &["config", &format!("sbwt.{name}.slug"), slug]);
    (main, wt)
}

#[test]
fn ensure_by_worktree_name_returns_the_same_worktree() {
    let name = "skills-study-feedback-loop-2026";
    let (main, wt) = named_setup("ensure", name, "skills-study-feedback-loop-2026-12-14");
    let (out, err, rc) = kf(&main, &["sb-worktree", "ensure", name]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(
        PathBuf::from(out).canonicalize().unwrap(),
        wt.canonicalize().unwrap()
    );
    let listed = Command::new("git")
        .arg("-C")
        .arg(&main)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .unwrap();
    let count = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter(|l| l.starts_with("worktree "))
        .count();
    assert_eq!(count, 2);
}

#[test]
fn clean_by_worktree_name_removes_the_integrated_worktree() {
    let name = "skills-study-feedback-loop-2026";
    let (main, wt) = named_setup("clean", name, "skills-study-feedback-loop-2026-12-14");
    let (out, err, rc) = kf(&main, &["sb-worktree", "clean", name]);
    assert_eq!(rc, 0, "{out} {err}");
    assert!(!wt.exists());
}

#[test]
fn clean_is_idempotent_when_the_worktree_is_gone() {
    let name = "skills-study-feedback-loop-2026";
    let (main, wt) = named_setup("idem", name, "skills-study-feedback-loop-2026-12-14");
    let (_o, e1, rc1) = kf(&main, &["sb-worktree", "clean", name]);
    assert_eq!(rc1, 0, "{e1}");
    assert!(!wt.exists());
    let (out, err, rc) = kf(&main, &["sb-worktree", "clean", name]);
    assert_eq!(rc, 0, "{out} {err}");
    assert!(out.contains("já não existe"), "{out} {err}");
}

#[test]
fn hashed_worktree_name_resolves_to_itself() {
    let name = "skills-study-feedback-lo-c72203";
    let (main, wt) = named_setup("hash", name, "skills-study-feedback-loop-2026-12-14");
    let (out, err, rc) = kf(&main, &["sb-worktree", "ensure", name]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(
        PathBuf::from(out).canonicalize().unwrap(),
        wt.canonicalize().unwrap()
    );
}

#[test]
fn dirty_worktree_is_never_removed_by_name() {
    let name = "skills-study-feedback-loop-2026";
    let (main, wt) = named_setup("dirty", name, "skills-study-feedback-loop-2026-12-14");
    std::fs::write(wt.join("dirty.txt"), "x").unwrap();
    let (_out, _err, _rc) = kf(&main, &["sb-worktree", "clean", name]);
    assert!(wt.exists());
}

#[test]
fn colliding_prefixes_resolve_to_their_own_worktrees() {
    let (main, wt_a) = named_setup(
        "collide",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-one-2026-12-14",
    );
    let wt_b = wt_a.parent().unwrap().join("wt-b");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/aaaaaaaaaaaaaaaaaaaaaaa-c0ffee",
            wt_b.to_str().unwrap(),
        ],
    );
    git(
        &main,
        &[
            "config",
            "sbwt.aaaaaaaaaaaaaaaaaaaaaaa-c0ffee.slug",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-two-2026-12-14",
        ],
    );
    let (out, err, rc) = kf(
        &main,
        &["sb-worktree", "ensure", "aaaaaaaaaaaaaaaaaaaaaaa-c0ffee"],
    );
    assert_eq!(rc, 0, "{err}");
    assert_eq!(
        PathBuf::from(out).canonicalize().unwrap(),
        wt_b.canonicalize().unwrap()
    );
    let (out, err, rc) = kf(
        &main,
        &[
            "sb-worktree",
            "ensure",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-one-2026-12-14",
        ],
    );
    assert_eq!(rc, 0, "{err}");
    assert_eq!(
        PathBuf::from(out).canonicalize().unwrap(),
        wt_a.canonicalize().unwrap()
    );
}

#[test]
fn ensure_on_a_repo_without_commits_says_what_to_do() {
    let base = kf_test::scratch(&format!("kf-sb-worktree-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    git(&base, &["init", "-q", "-b", "main"]);
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(["sb-worktree", "ensure", "demo"])
        .current_dir(&base)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("ainda não tem commits"), "{err}");
}

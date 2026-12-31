#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::Command;

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct Vault {
    dir: tempfile::TempDir,
}

impl Vault {
    fn new() -> Vault {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-b", "master"]);
        git(root, &["config", "user.email", "t@t"]);
        git(root, &["config", "user.name", "t"]);
        fs::write(root.join("README.md"), "x").unwrap();
        git(root, &["add", "README.md"]);
        git(root, &["commit", "-m", "init"]);
        Vault { dir }
    }

    fn add_worktree(&self, slug: &str) -> std::path::PathBuf {
        let name = slug.to_string();
        let wt = self.dir.path().join("wt");
        git(
            self.dir.path(),
            &[
                "worktree",
                "add",
                "-b",
                &format!("agent/{name}"),
                wt.to_str().unwrap(),
            ],
        );
        git(
            self.dir.path(),
            &["config", &format!("sbwt.{name}.slug"), slug],
        );
        wt
    }
}

fn kf(root: &Path, args: &[&str]) -> (i32, String, String) {
    kf_with_root(root, None, args)
}

fn kf_with_root(cwd: &Path, kf_root: Option<&Path>, args: &[&str]) -> (i32, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kf"));
    cmd.env(
        "KF_ERRLOG",
        concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
    );
    cmd.current_dir(cwd)
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN");
    if let Some(root) = kf_root {
        cmd.env("KF_ROOT", root);
    }
    let out = cmd.arg("sp-journal").args(args).output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn state_file(root: &Path, slug: &str) -> std::path::PathBuf {
    root.join(".kaizen")
        .join("estado")
        .join(format!("{slug}.json"))
}

#[test]
fn journal_from_main_checkout_writes_state_in_the_sp_worktree() {
    let v = Vault::new();
    let slug = "proj-teste-journal-2026-12-14";
    let wt = v.add_worktree(slug);

    let (rc, _, err) = kf(
        v.dir.path(),
        &["passo", "--slug", slug, "--fase", "DR", "--passo", "DR"],
    );
    assert_eq!(rc, 0, "{err}");

    assert!(
        !state_file(v.dir.path(), slug).exists(),
        "estado gravado no checkout principal"
    );
    assert!(
        state_file(&wt, slug).exists(),
        "estado ausente na worktree do SP"
    );
}

#[test]
fn explicit_raiz_still_wins() {
    let v = Vault::new();
    let slug = "proj-teste-journal-2026-12-14";
    let wt = v.add_worktree(slug);
    let other = v.dir.path().join("other");
    fs::create_dir(&other).unwrap();

    let (rc, _, err) = kf(
        v.dir.path(),
        &[
            "passo",
            "--slug",
            slug,
            "--raiz",
            other.to_str().unwrap(),
            "--fase",
            "DR",
            "--passo",
            "DR",
        ],
    );
    assert_eq!(rc, 0, "{err}");
    assert!(state_file(&other, slug).exists());
    assert!(!state_file(&wt, slug).exists());
}

#[test]
fn journal_without_worktree_stays_in_cwd() {
    let v = Vault::new();
    let slug = "proj-sem-worktree-2026-12-14";

    let (rc, _, err) = kf(
        v.dir.path(),
        &["passo", "--slug", slug, "--fase", "DR", "--passo", "DR"],
    );
    assert_eq!(rc, 0, "{err}");
    assert!(state_file(v.dir.path(), slug).exists());
}

#[test]
fn journal_outside_git_repo_has_no_warning() {
    let dir = tempfile::tempdir().unwrap();
    let slug = "proj-fora-git-2026-12-14";

    let (rc, _, err) = kf(
        dir.path(),
        &["passo", "--slug", slug, "--fase", "DR", "--passo", "DR"],
    );
    assert_eq!(rc, 0, "{err}");
    assert!(err.is_empty(), "aviso inesperado: {err}");
    assert!(state_file(dir.path(), slug).exists());
}

#[test]
fn journal_warns_when_worktree_resolution_fails() {
    let v = Vault::new();

    let (rc, _, err) = kf(
        v.dir.path(),
        &["passo", "--slug", "!!!", "--fase", "DR", "--passo", "DR"],
    );
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("aviso"), "aviso esperado: {err}");
    assert!(state_file(v.dir.path(), "!!!").exists());
}

#[test]
fn journal_from_a_subfolder_writes_at_the_repo_root() {
    let v = Vault::new();
    let sub = v.dir.path().join("a").join("b");
    fs::create_dir_all(&sub).unwrap();

    for slug in ["proj-subpasta-2026-12-24", "!!!"] {
        let (rc, _, err) = kf(
            &sub,
            &["passo", "--slug", slug, "--fase", "DR", "--passo", "DR"],
        );
        assert_eq!(rc, 0, "{err}");
        assert!(state_file(v.dir.path(), slug).exists(), "{slug}");
    }
    let (rc, out, err) = kf(&sub, &["lista"]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("proj-subpasta-2026-12-24"), "{out}");
    assert!(!sub.join(".kaizen").exists());
}

#[test]
fn kf_root_does_not_move_the_journal_out_of_the_current_repo() {
    let v = Vault::new();
    let sub = v.dir.path().join("a");
    fs::create_dir(&sub).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let slug = "proj-kf-root-2026-12-24";

    for (cwd, expected) in [
        (sub.as_path(), v.dir.path()),
        (outside.path(), outside.path()),
    ] {
        let (rc, _, err) = kf_with_root(
            cwd,
            Some(elsewhere.path()),
            &["passo", "--slug", slug, "--fase", "DR", "--passo", "DR"],
        );
        assert_eq!(rc, 0, "{err}");
        assert!(state_file(expected, slug).exists());
    }
    assert!(!elsewhere.path().join(".kaizen").exists());
}

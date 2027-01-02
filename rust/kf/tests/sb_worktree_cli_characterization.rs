#![cfg(test)]
use std::path::{Path, PathBuf};
use std::process::Command;

struct Env {
    _dir: tempfile::TempDir,
    home: PathBuf,
    repo: PathBuf,
}

impl Env {
    fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let repo = home.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        for args in [
            &["init", "-q", "-b", "master"][..],
            &["config", "user.email", "t@t"],
            &["config", "user.name", "t"],
            &["commit", "-q", "--allow-empty", "-m", "init"],
        ] {
            kf_test::git(&repo, args);
        }
        Env {
            _dir: dir,
            home,
            repo,
        }
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> (i32, String, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_kf"))
            .arg("sb-worktree")
            .args(args)
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("SB_CODE_ROOT", self.home.join("code"))
            .env("KF_ERRLOG", self.home.join("err.jsonl"))
            .output()
            .unwrap();
        (
            o.status.code().unwrap(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    }

    fn repo_arg(&self) -> &str {
        self.repo.to_str().unwrap()
    }
}

#[test]
fn no_command_prints_usage() {
    let e = Env::new();
    let (rc, out, err) = e.run(&e.repo, &[]);
    assert_eq!((rc, out.as_str()), (2, ""));
    assert!(
        err.starts_with("uso: kf sb-worktree <ensure|merge|"),
        "{err}"
    );
}

#[test]
fn missing_or_repeated_slug_is_rc2() {
    let e = Env::new();
    for args in [&["ensure"][..], &["merge", "a", "b"], &["bogus"]] {
        let (rc, _, err) = e.run(&e.repo, args);
        assert_eq!(rc, 2, "{args:?}");
        assert!(err.contains("erro: slug obrigatório"), "{err}");
    }
}

#[test]
fn outside_a_repo_every_repo_command_fails_rc1() {
    let e = Env::new();
    for args in [
        &["target-prune"][..],
        &["report"],
        &["clean-all"],
        &["list"],
        &["ensure", "x"],
    ] {
        let (rc, out, err) = e.run(&e.home, args);
        assert_eq!((rc, out.as_str()), (1, ""), "{args:?} {err}");
        assert!(err.starts_with("erro: "), "{args:?} {err}");
    }
}

#[test]
fn prune_commands_report_without_touching_anything() {
    let e = Env::new();
    let tmp = e.home.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let all = e.home.to_str().unwrap();
    for args in [
        &["target-prune", "--repo", e.repo_arg()][..],
        &["target-prune"],
        &["target-prune", "--all", all],
        &["tmp-prune", "--dir", tmp.to_str().unwrap()],
    ] {
        let (rc, _, err) = e.run(&e.repo, args);
        assert_eq!(rc, 0, "{args:?} {err}");
    }
}

#[test]
fn ensure_list_report_and_clean_a_worktree() {
    let e = Env::new();
    let (rc, wt, err) = e.run(&e.repo, &["ensure", "demo"]);
    assert_eq!(rc, 0, "{err}");
    let wt = PathBuf::from(wt.trim());
    assert!(wt.is_dir());

    let (rc, out, err) = e.run(&e.repo, &["ensure", "demo", "--map", "a.md b.md"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(
        out,
        format!(
            "{}\n{}\n",
            wt.join("a.md").display(),
            wt.join("b.md").display()
        )
    );

    let (rc, out, _) = e.run(&e.repo, &["list"]);
    assert_eq!(rc, 0);
    assert!(out.contains("demo"), "{out}");

    let (rc, out, _) = e.run(&e.repo, &["report"]);
    assert_eq!(rc, 0);
    assert!(out.starts_with("demo: "), "{out}");

    let (rc, out, _) = e.run(&e.repo, &["report", "--json"]);
    assert_eq!(rc, 0);
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rows[0]["slug"], "demo");
    for key in ["path", "decisao", "dirty", "ahead", "motivo"] {
        assert!(rows[0].get(key).is_some(), "{key}");
    }

    let (rc, _, _) = e.run(&e.repo, &["clean-all"]);
    assert_eq!(rc, 0);
    assert!(wt.is_dir());

    let (rc, _, err) = e.run(&e.repo, &["merge", "nothing-here"]);
    assert_eq!(rc, 1, "{err}");
    let (rc, _, err) = e.run(&e.repo, &["finish", "nothing-here"]);
    assert_eq!(rc, 1, "{err}");

    let (rc, _, err) = e.run(&e.repo, &["clean", "demo"]);
    assert_eq!(rc, 0, "{err}");
    assert!(!wt.exists());
}

#[test]
fn needs_and_slug_of_answer_from_paths() {
    let e = Env::new();
    let (rc, out, _) = e.run(&e.repo, &["needs"]);
    assert_eq!((rc, out.as_str()), (0, "\n"));
    let (rc, out, err) = e.run(&e.repo, &["slug-of"]);
    assert_eq!((rc, out.as_str()), (0, ""), "{err}");
}

#[test]
fn adopt_commits_staged_new_files_through_a_worktree() {
    let e = Env::new();
    std::fs::write(e.repo.join("new.txt"), "n\n").unwrap();
    std::fs::write(e.repo.join("loose.txt"), "l\n").unwrap();
    kf_test::git(&e.repo, &["add", "new.txt"]);
    let (rc, _, err) = e.run(
        &e.repo,
        &["adopt", "first", "-m", "chore: add", "--repo", e.repo_arg()],
    );
    assert_eq!(rc, 0, "{err}");
    let o = Command::new("git")
        .args(["log", "-1", "--name-only", "--format=%s"])
        .current_dir(&e.repo)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "chore: add\n\nnew.txt\n"
    );
    let o = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&e.repo)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout), "?? loose.txt\n");
}

#[test]
fn adopt_refuses_changes_to_tracked_files_and_an_empty_index() {
    let e = Env::new();
    let (rc, _, err) = e.run(&e.repo, &["adopt", "x", "-m", "m", "--repo", e.repo_arg()]);
    assert_ne!(rc, 0);
    assert!(err.contains("nada em stage"), "{err}");
    std::fs::write(e.repo.join("a.txt"), "1\n").unwrap();
    kf_test::git(&e.repo, &["add", "a.txt"]);
    kf_test::git(&e.repo, &["commit", "-qm", "a"]);
    std::fs::write(e.repo.join("a.txt"), "2\n").unwrap();
    kf_test::git(&e.repo, &["add", "a.txt"]);
    let (rc, _, err) = e.run(&e.repo, &["adopt", "x", "-m", "m", "--repo", e.repo_arg()]);
    assert_ne!(rc, 0);
    assert!(err.contains("só ficheiros novos"), "{err}");
}

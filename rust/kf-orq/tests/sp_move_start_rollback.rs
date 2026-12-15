use kf_orq::sp_move::run;
use std::path::{Path, PathBuf};
use std::process::Command;

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

struct Setup {
    base: PathBuf,
    repo: PathBuf,
}

fn setup(name: &str) -> Setup {
    setup_with_vault_sp(name, true)
}

fn setup_with_vault_sp(name: &str, with_vault_sp: bool) -> Setup {
    let base =
        std::env::temp_dir().join(format!("kf-sp-move-rollback-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    let remote = base.join("remote.git");
    let wt = base.join("wt");
    std::fs::create_dir_all(repo.join("scripts")).unwrap();
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@t"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("scripts/sb-agent.py"), "").unwrap();
    if with_vault_sp {
        std::fs::create_dir_all(repo.join("knowledge/projects/kaizen/atlas/sp/TODO")).unwrap();
        std::fs::write(
            repo.join("knowledge/projects/kaizen/atlas/sp/TODO/abc.md"),
            "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\n# abc\n",
        )
        .unwrap();
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/abc",
            wt.to_str().unwrap(),
        ],
    );
    Setup { base, repo }
}

fn arm_env(setup: &Setup, central: Option<&Path>) {
    std::env::remove_var("KF_ROOT");
    std::env::remove_var("KF_WT_REDIRECT");
    match central {
        Some(dir) => std::env::set_var("KF_SP_ROOT", dir),
        None => std::env::remove_var("KF_SP_ROOT"),
    }
    std::env::set_var("KF_BIN", "true");
    std::env::set_current_dir(&setup.repo).unwrap();
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn fail_commit_hook(repo: &Path) {
    let hooks = repo.join(".git").join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("pre-commit");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn sp_path(repo: &Path, folder: &str) -> PathBuf {
    repo.join(format!(
        "knowledge/projects/kaizen/atlas/sp/{folder}/abc.md"
    ))
}

#[test]
fn commit_failure_reverts_sp_to_todo_without_stage() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup("revert");
    arm_env(&s, None);
    fail_commit_hook(&s.repo);
    let original = std::fs::read(sp_path(&s.repo, "TODO")).unwrap();
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 2, "out={out} err={err}");
    assert_eq!(std::fs::read(sp_path(&s.repo, "TODO")).unwrap(), original);
    assert!(!sp_path(&s.repo, "Doing").exists());
    assert!(git(&s.repo, &["diff", "--cached", "--name-only"]).is_empty());
    assert!(!git(&s.repo, &["status", "--porcelain"]).contains("abc.md"));
    assert_eq!(git(&s.repo, &["log", "-1", "--format=%s"]), "init");
}

#[test]
fn retry_after_failure_finds_the_sp_and_starts_it() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup("retry");
    arm_env(&s, None);
    fail_commit_hook(&s.repo);
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 2, "out={out} err={err}");
    std::fs::remove_file(s.repo.join(".git").join("hooks").join("pre-commit")).unwrap();
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 0, "out={out} err={err}");
    assert!(sp_path(&s.repo, "Doing").exists() && !sp_path(&s.repo, "TODO").exists());
    assert_eq!(
        git(&s.repo, &["log", "-1", "--format=%s"]),
        "vault: SP abc para Doing"
    );
    assert_eq!(
        git(
            &s.repo,
            &[
                "ls-files",
                "knowledge/projects/kaizen/atlas/sp/Doing/abc.md"
            ]
        ),
        "knowledge/projects/kaizen/atlas/sp/Doing/abc.md"
    );
}

#[test]
fn central_sp_outside_repo_starts_without_commit() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup_with_vault_sp("central", false);
    let central = s.base.join("central");
    let todo = central.join("atlas").join("TODO");
    std::fs::create_dir_all(&todo).unwrap();
    std::fs::write(
        todo.join("abc.md"),
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\n# abc\n",
    )
    .unwrap();
    arm_env(&s, Some(&central));
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 0, "out={out} err={err}");
    assert!(central.join("atlas").join("Doing").join("abc.md").exists());
    assert!(!todo.join("abc.md").exists());
    assert_eq!(git(&s.repo, &["log", "-1", "--format=%s"]), "init");
    assert!(git(&s.repo, &["status", "--porcelain"]).is_empty());
}

#[test]
fn failed_start_leaves_sp_in_todo() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup("occupied");
    arm_env(&s, None);
    let doing = sp_path(&s.repo, "Doing");
    std::fs::create_dir_all(doing.parent().unwrap()).unwrap();
    std::fs::write(&doing, [0xff, 0xfe, 0xfd]).unwrap();
    let before = std::fs::read(sp_path(&s.repo, "TODO")).unwrap();
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 2, "out={out} err={err}");
    assert_eq!(std::fs::read(sp_path(&s.repo, "TODO")).unwrap(), before);
    assert!(git(&s.repo, &["diff", "--cached", "--name-only"]).is_empty());
    assert_eq!(git(&s.repo, &["log", "-1", "--format=%s"]), "init");
}

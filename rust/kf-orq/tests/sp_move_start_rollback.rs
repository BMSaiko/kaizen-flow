use kf_orq::sp_move::run;
use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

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
    repo: PathBuf,
    central: PathBuf,
}

fn setup(name: &str) -> Setup {
    let base =
        std::env::temp_dir().join(format!("kf-sp-move-rollback-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    let remote = base.join("remote.git");
    let wt = base.join("wt");
    let central = base.join("central");
    std::fs::create_dir_all(repo.join("scripts")).unwrap();
    std::fs::create_dir_all(&remote).unwrap();
    std::fs::create_dir_all(&central).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@t"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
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
    Setup { repo, central }
}

fn make_central_sp(central: &Path, folder: &str) -> PathBuf {
    let dir = central.join("atlas").join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("abc.md");
    std::fs::write(
        &path,
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\n# abc\n",
    )
    .unwrap();
    path
}

fn arm_env(setup: &Setup) {
    std::env::remove_var("KF_ROOT");
    std::env::remove_var("KF_WT_REDIRECT");
    std::env::set_var("KF_SP_ROOT", &setup.central);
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

fn central_path(setup: &Setup, folder: &str) -> PathBuf {
    setup.central.join("atlas").join(folder).join("abc.md")
}

#[test]
fn start_moves_central_sp_without_vault_commit() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup("revert");
    make_central_sp(&s.central, "TODO");
    arm_env(&s);
    fail_commit_hook(&s.repo);
    let original = std::fs::read(central_path(&s, "TODO")).unwrap();
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 0, "out={out} err={err}");
    assert!(central_path(&s, "Doing").exists());
    assert!(!central_path(&s, "TODO").exists());
    let moved = std::fs::read(central_path(&s, "Doing")).unwrap();
    let orig_str = String::from_utf8_lossy(&original).into_owned();
    let moved_str = String::from_utf8_lossy(&moved).into_owned();
    let orig_lines: Vec<&str> = orig_str.lines().collect();
    let moved_lines: Vec<&str> = moved_str.lines().collect();
    assert_eq!(orig_lines.len(), moved_lines.len());
    for (a, b) in orig_lines.iter().zip(moved_lines.iter()) {
        if !a.starts_with("updated:") && !a.starts_with("status:") {
            assert_eq!(a, b);
        }
    }
    assert!(moved_lines.iter().any(|l| l.starts_with("status: Doing")));
    assert_eq!(git(&s.repo, &["log", "-1", "--format=%s"]), "init");
    assert!(git(&s.repo, &["status", "--porcelain"]).is_empty());
}

#[test]
fn occupied_destination_fails_then_retry_succeeds() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup("retry");
    make_central_sp(&s.central, "TODO");
    arm_env(&s);
    let doing = s.central.join("atlas").join("Doing");
    std::fs::create_dir_all(&doing).unwrap();
    std::fs::write(doing.join("abc.md"), "ocupado").unwrap();
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 1, "out={out} err={err}");
    assert!(err.contains("ocupado"));
    assert!(central_path(&s, "TODO").exists());
    std::fs::remove_file(doing.join("abc.md")).unwrap();
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 0, "out={out} err={err}");
    assert!(central_path(&s, "Doing").exists() && !central_path(&s, "TODO").exists());
    assert_eq!(git(&s.repo, &["log", "-1", "--format=%s"]), "init");
}

#[test]
fn central_sp_outside_repo_starts_without_commit() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup("central");
    make_central_sp(&s.central, "TODO");
    arm_env(&s);
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 0, "out={out} err={err}");
    assert!(central_path(&s, "Doing").exists());
    assert!(!central_path(&s, "TODO").exists());
    assert_eq!(git(&s.repo, &["log", "-1", "--format=%s"]), "init");
    assert!(git(&s.repo, &["status", "--porcelain"]).is_empty());
}

#[test]
fn vault_only_sp_suggests_sp_migrate() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let s = setup("vault-only");
    let vault_sp = s
        .repo
        .join("knowledge/projects/kaizen/atlas/sp/TODO/abc.md");
    std::fs::create_dir_all(vault_sp.parent().unwrap()).unwrap();
    std::fs::write(
        &vault_sp,
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\n# abc\n",
    )
    .unwrap();
    git(&s.repo, &["add", "-A"]);
    git(&s.repo, &["commit", "-q", "-m", "sp"]);
    arm_env(&s);
    let (out, err, rc) = run(&args(&["abc", "--start"]));
    assert_eq!(rc, 1, "out={out} err={err}");
    assert!(err.contains("sp-migrate"));
    assert!(vault_sp.exists());
}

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

fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("kf-sp-move-agent-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::create_dir_all(main.join("vault/atlas/sp/TODO")).unwrap();
    std::fs::write(main.join("scripts/sb-agent.py"), "").unwrap();
    std::fs::write(
        main.join("vault/atlas/sp/TODO/abc.md"),
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\nx\n",
    )
    .unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let w1 = base.join("w1");
    let w2 = base.join("w2");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/w1",
            w1.to_str().unwrap(),
        ],
    );
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/w2",
            w2.to_str().unwrap(),
        ],
    );
    (main, w1, w2)
}

fn kf(dir: &Path, args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap(),
    )
}

#[test]
fn doing_claims_done_releases_and_other_agent_is_refused() {
    let (main, w1, w2) = setup("claims");
    let r1 = w1.join("vault").display().to_string();
    let r2 = w2.join("vault").display().to_string();
    let lock = main.join(".git/sb-claims/abc.lock");
    let (err, rc) = kf(&w1, &["sp-move", "--root", &r1, "abc", "doing"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(std::fs::read_to_string(&lock).unwrap().trim(), "w1");
    let (err, rc) = kf(&w2, &["sp-move", "--root", &r2, "abc", "doing"]);
    assert_eq!(rc, 1);
    assert!(err.contains("já reclamado por 'w1'"), "{err}");
    let (_, rc) = kf(&w1, &["sp-move", "--root", &r1, "abc", "done"]);
    assert_eq!(rc, 0);
    assert!(!lock.exists());
}

#[test]
fn explicit_root_ignores_kf_root_when_deciding_claims() {
    let base = std::env::temp_dir().join(format!("kf-sp-move-envroot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("vault/atlas/sp/TODO")).unwrap();
    std::fs::write(
        main.join("vault/atlas/sp/TODO/abc.md"),
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\nx\n",
    )
    .unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let wt = base.join("wt");
    git(
        &main,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/env",
            wt.to_str().unwrap(),
        ],
    );
    let decoy = base.join("decoy");
    std::fs::create_dir_all(decoy.join("scripts")).unwrap();
    std::fs::write(decoy.join("scripts/sb-agent.py"), "").unwrap();
    let root = wt.join("vault").display().to_string();
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .env("KF_ROOT", &decoy)
        .current_dir(&wt)
        .args(["sp-move", "--root", &root, "abc", "doing"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code().unwrap(), 0, "{err}");
    assert!(wt.join("vault/atlas/sp/Doing/abc.md").exists(), "{err}");
    assert!(!main.join(".git/sb-claims/abc.lock").exists(), "{err}");
}

#[test]
fn doing_outside_a_worktree_needs_no_claim() {
    let (main, _, _) = setup("main");
    let root = main.join("vault").display().to_string();
    let (err, rc) = kf(&main, &["sp-move", "--root", &root, "abc", "doing"]);
    assert_eq!(rc, 0, "{err}");
    assert!(!main.join(".git/sb-claims/abc.lock").exists());
}

fn start_scenario(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("kf-sp-move-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let remote = base.join("remote.git");
    let main = base.join("main");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "master"]);
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::create_dir_all(main.join("knowledge/projects/kaizen/atlas/sp/TODO")).unwrap();
    std::fs::write(main.join("scripts/sb-agent.py"), "").unwrap();
    std::fs::write(
        main.join("knowledge/projects/kaizen/atlas/sp/TODO/abc.md"),
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\nx\n",
    )
    .unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    git(
        &main,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    git(&main, &["push", "-q", "-u", "origin", "master"]);
    let stub = base.join("kf-stub.sh");
    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\nif [ \"$1\" = sb-worktree ]; then git -C {m} worktree add -q -b agent/abc {w} master >/dev/null 2>&1; echo {w}; exit 0; fi\nexec {kf} \"$@\"\n",
            m = main.display(),
            w = base.join("wt").display(),
            kf = env!("CARGO_BIN_EXE_kf")
        ),
    )
    .unwrap();
    Command::new("chmod").arg("+x").arg(&stub).status().unwrap();
    (base, main, stub)
}

fn run_start(main: &Path, stub: &Path) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .current_dir(main)
        .env("KF_BIN", stub)
        .args(["sp-move", "abc", "--start"])
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn start_in_main_commits_pushes_then_redirects_to_the_worktree() {
    let (base, main, stub) = start_scenario("ok");
    let remote = base.join("remote.git");
    let (rc, err) = run_start(&main, &stub);
    assert_eq!(rc, 0, "{err}");
    let log = Command::new("git")
        .arg("-C")
        .arg(&remote)
        .args(["log", "--format=%s", "master"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&log.stdout).contains("vault: SP abc para Doing"));
    assert!(main
        .join("knowledge/projects/kaizen/atlas/sp/Doing/abc.md")
        .exists());
    assert!(base
        .join("wt/knowledge/projects/kaizen/atlas/sp/Doing/abc.md")
        .exists());
}

#[test]
fn start_in_main_only_commits_the_sp() {
    let (_, main, stub) = start_scenario("only");
    std::fs::write(main.join("outro.txt"), "dirty").unwrap();
    let (rc, err) = run_start(&main, &stub);
    assert_eq!(rc, 0, "{err}");
    let status = Command::new("git")
        .arg("-C")
        .arg(&main)
        .args(["status", "--short"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&status.stdout).contains("outro.txt"));
}

#[test]
fn start_in_main_aborts_when_push_fails() {
    let (base, main, stub) = start_scenario("push");
    git(
        &main,
        &[
            "remote",
            "set-url",
            "origin",
            base.join("missing.git").to_str().unwrap(),
        ],
    );
    let (rc, err) = run_start(&main, &stub);
    assert_eq!(rc, 2);
    assert!(err.contains("push"), "{err}");
    assert!(!base.join("wt").exists());
}

#[test]
fn start_in_main_aborts_when_commit_fails() {
    let (base, main, stub) = start_scenario("commit");
    let hook = main.join(".git/hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    Command::new("chmod").arg("+x").arg(&hook).status().unwrap();
    let (rc, err) = run_start(&main, &stub);
    assert_eq!(rc, 2);
    assert!(err.contains("commit"), "{err}");
    assert!(!base.join("wt").exists());
}

#[test]
fn symlinked_cwd_roots_at_the_git_toplevel() {
    let base = std::env::temp_dir().join(format!("kf-sp-move-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let real = base.join("real");
    std::fs::create_dir_all(real.join("knowledge/projects/kaizen/atlas/sp/TODO")).unwrap();
    std::fs::write(
        real.join("knowledge/projects/kaizen/atlas/sp/TODO/abc.md"),
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\nx\n",
    )
    .unwrap();
    git(&real, &["init", "-q", "-b", "master"]);
    let link = base.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (err, rc) = kf(&link, &["sp-move", "abc", "doing"]);
    assert_eq!(rc, 0, "{err}");
    assert!(real
        .join("knowledge/projects/kaizen/atlas/sp/Doing/abc.md")
        .exists());
}

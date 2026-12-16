use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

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

fn git_out(dir: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(
        &Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap()
            .stdout,
    )
    .into_owned()
}

fn sp_md(slug: &str, status: &str) -> String {
    format!("---\nstatus: {status}\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: {slug}\nproject: atlas\n---\nx\n")
}

fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("kf-sp-move-agent-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let central = base.join("central");
    let todo = central.join("atlas").join("TODO");
    std::fs::create_dir_all(&todo).unwrap();
    std::fs::write(todo.join("abc.md"), sp_md("abc", "TODO")).unwrap();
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
    (base, main, w1, w2)
}

fn kf(central: &Path, dir: &Path, args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .env("KF_SP_ROOT", central)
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
    let (base, main, w1, w2) = setup("claims");
    let central = base.join("central");
    let lock = main.join(".git/sb-claims/abc.lock");
    let r1 = w1.display().to_string();
    let (err, rc) = kf(&central, &w1, &["sp-move", "--root", &r1, "abc", "doing"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(std::fs::read_to_string(&lock).unwrap().trim(), "w1");
    let (err, rc) = kf(&central, &w1, &["sp-move", "--root", &r1, "abc", "todo"]);
    assert_eq!(rc, 0, "{err}");
    let (err, rc) = kf(
        &central,
        &w2,
        &[
            "sp-move",
            "--root",
            &w2.display().to_string(),
            "abc",
            "doing",
        ],
    );
    assert_eq!(rc, 1);
    assert!(err.contains("já reclamado por 'w1'"), "{err}");
    let (err, rc) = kf(&central, &w1, &["sp-move", "--root", &r1, "abc", "done"]);
    assert_eq!(rc, 0, "{err}");
    assert!(!lock.exists());
    assert!(central.join("atlas").join("Done/abc.md").is_file());
}

#[test]
fn explicit_root_is_ignored_for_resolution() {
    let base = std::env::temp_dir().join(format!("kf-sp-move-envroot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["config", "user.email", "t@t"]);
    git(&main, &["config", "user.name", "t"]);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "init"]);
    let central = base.join("central");
    let todo = central.join("atlas").join("TODO");
    std::fs::create_dir_all(&todo).unwrap();
    std::fs::write(todo.join("abc.md"), sp_md("abc", "TODO")).unwrap();
    let decoy = base.join("decoy");
    std::fs::create_dir_all(decoy.join("scripts")).unwrap();
    std::fs::write(decoy.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
    let (err, rc) = kf(
        &central,
        &main,
        &[
            "sp-move",
            "--root",
            &decoy.display().to_string(),
            "abc",
            "doing",
        ],
    );
    assert_eq!(rc, 0, "{err}");
    assert!(
        central.join("atlas").join("Doing/abc.md").is_file(),
        "{err}"
    );
}

#[test]
fn doing_outside_a_worktree_needs_no_claim() {
    let (base, main, _, _) = setup("main");
    let central = base.join("central");
    let (err, rc) = kf(
        &central,
        &main,
        &[
            "sp-move",
            "--root",
            &main.display().to_string(),
            "abc",
            "doing",
        ],
    );
    assert_eq!(rc, 0, "{err}");
    assert!(!main.join(".git/sb-claims/abc.lock").exists());
    assert!(central.join("atlas").join("Doing/abc.md").is_file());
}

fn start_scenario(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("kf-sp-move-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let remote = base.join("remote.git");
    let main = base.join("main");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "master"]);
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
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
    let central = base.join("central");
    let todo = central.join("atlas").join("TODO");
    std::fs::create_dir_all(&todo).unwrap();
    std::fs::write(todo.join("abc.md"), sp_md("abc", "TODO")).unwrap();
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

fn run_start(main: &Path, central: &Path, stub: &Path) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .current_dir(main)
        .env("KF_SP_ROOT", central)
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
fn start_in_main_moves_central_sp_without_vault_commit() {
    let (base, main, stub) = start_scenario("ok");
    let central = base.join("central");
    let (rc, err) = run_start(&main, &central, &stub);
    assert_eq!(rc, 0, "{err}");
    assert!(central.join("atlas").join("Doing/abc.md").is_file());
    assert_eq!(git_out(&main, &["log", "--format=%s", "master"]), "init\n");
    assert!(git_out(&main, &["status", "--porcelain"]).is_empty());
    assert!(!base.join("wt").exists());
}

#[test]
fn start_in_main_leaves_dirty_vault_dirty() {
    let (base, main, stub) = start_scenario("only");
    let central = base.join("central");
    std::fs::write(main.join("outro.txt"), "dirty").unwrap();
    let (rc, err) = run_start(&main, &central, &stub);
    assert_eq!(rc, 0, "{err}");
    assert!(central.join("atlas").join("Doing/abc.md").is_file());
    let status = git_out(&main, &["status", "--short"]);
    assert!(status.contains("outro.txt"));
    assert_eq!(git_out(&main, &["log", "--format=%s", "master"]), "init\n");
}

#[test]
fn start_in_main_ignores_broken_remote() {
    let (base, main, stub) = start_scenario("push");
    let central = base.join("central");
    git(
        &main,
        &[
            "remote",
            "set-url",
            "origin",
            base.join("missing.git").to_str().unwrap(),
        ],
    );
    let (rc, err) = run_start(&main, &central, &stub);
    assert_eq!(rc, 0, "{err}");
    assert!(central.join("atlas").join("Doing/abc.md").is_file());
}

#[test]
fn start_in_main_ignores_pre_commit_hook() {
    let (base, main, stub) = start_scenario("commit");
    let central = base.join("central");
    let hook = main.join(".git/hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    Command::new("chmod").arg("+x").arg(&hook).status().unwrap();
    let (rc, err) = run_start(&main, &central, &stub);
    assert_eq!(rc, 0, "{err}");
    assert!(central.join("atlas").join("Doing/abc.md").is_file());
}

#[test]
fn symlinked_cwd_roots_at_the_git_toplevel() {
    let base = std::env::temp_dir().join(format!("kf-sp-move-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let real = base.join("real");
    std::fs::create_dir_all(real.join("scripts")).unwrap();
    std::fs::write(real.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
    git(&real, &["init", "-q", "-b", "master"]);
    let link = base.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let central = base.join("central");
    let todo = central.join("atlas").join("TODO");
    std::fs::create_dir_all(&todo).unwrap();
    std::fs::write(todo.join("abc.md"), sp_md("abc", "TODO")).unwrap();
    let (err, rc) = kf(&central, &link, &["sp-move", "abc", "doing"]);
    assert_eq!(rc, 0, "{err}");
    assert!(central.join("atlas").join("Doing/abc.md").is_file());
}

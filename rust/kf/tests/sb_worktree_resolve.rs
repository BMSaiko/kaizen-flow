use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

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
    let base = std::env::temp_dir().join(format!(
        "kf-sb-worktree-resolve-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::create_dir_all(main.join("knowledge/projects/demo/sp/TODO")).unwrap();
    std::fs::write(main.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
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
    let base = std::env::temp_dir().join(format!("kf-sb-worktree-cleanall-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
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

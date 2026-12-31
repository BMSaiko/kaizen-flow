#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::Command;

const SLUG: &str = "proj-auto-journal-2026-12-20";

struct Fx {
    dir: tempfile::TempDir,
    wt: std::path::PathBuf,
}

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn setup(gate_cmd: &str, with_slug: bool, with_worktree: bool) -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "master"]);
    let head = if with_slug {
        format!("slug: {SLUG}\n")
    } else {
        String::new()
    };
    fs::write(
        root.join("sp.md"),
        format!("---\n{head}gates:\n  - cmd: {gate_cmd}\n---\n# sp\n"),
    )
    .unwrap();
    git(root, &["add", "sp.md"]);
    git(root, &["commit", "-q", "-m", "init"]);
    let wt = root.join("wt");
    if with_worktree {
        git(
            root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                &format!("agent/{SLUG}"),
                wt.to_str().unwrap(),
            ],
        );
        git(root, &["config", &format!("sbwt.{SLUG}.slug"), SLUG]);
    }
    Fx { dir, wt }
}

fn kf(root: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn journal(root: &Path) -> String {
    fs::read_to_string(
        root.join(".kaizen")
            .join("estado")
            .join(format!("{SLUG}.journal.jsonl")),
    )
    .unwrap_or_default()
}

fn open_steps(root: &Path) -> u64 {
    let (rc, out, err) = kf(
        root,
        &["sp-tempos", "--raiz", root.to_str().unwrap(), "--json"],
    );
    assert_eq!(rc, 0, "{err}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    v["open_steps"].as_u64().unwrap()
}

#[test]
fn green_gates_are_journaled_and_leave_no_open_step() {
    let d = setup("echo ok", true, true);
    let (rc, _, err) = kf(d.dir.path(), &["sp-gates", "sp.md"]);
    assert_eq!(rc, 0, "{err}");
    let j = journal(&d.wt);
    assert!(j.contains("\"inicio\""), "{j}");
    assert!(j.contains("\"fim\""), "{j}");
    assert!(j.contains("gates"), "{j}");
    assert_eq!(open_steps(&d.wt), 0);
}

#[test]
fn red_gates_are_journaled_and_leave_no_open_step() {
    let d = setup("exit 3", true, true);
    let (rc, _, _) = kf(d.dir.path(), &["sp-gates", "sp.md"]);
    assert_eq!(rc, 1);
    let j = journal(&d.wt);
    assert!(
        j.contains("\"inicio\"") && j.contains("\"revertido\""),
        "{j}"
    );
    assert!(!j.contains("\"fim\""), "{j}");
    assert_eq!(open_steps(&d.wt), 0);
}

#[test]
fn checkpoint_state_file_is_not_created_by_the_gates_step() {
    let d = setup("echo ok", true, true);
    let (rc, _, err) = kf(d.dir.path(), &["sp-gates", "sp.md"]);
    assert_eq!(rc, 0, "{err}");
    let state =
        d.wt.join(".kaizen")
            .join("estado")
            .join(format!("{SLUG}.json"));
    assert!(!state.exists());
}

#[test]
fn existing_checkpoint_is_left_intact() {
    let d = setup("echo ok", true, true);
    let estado = d.wt.join(".kaizen").join("estado");
    fs::create_dir_all(&estado).unwrap();
    let state = estado.join(format!("{SLUG}.json"));
    let body = "{\"slug\":\"proj-auto-journal-2026-12-20\",\"phase\":\"dp\",\"step\":\"keep\"}";
    fs::write(&state, body).unwrap();
    let (rc, _, err) = kf(d.dir.path(), &["sp-gates", "sp.md"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(fs::read_to_string(&state).unwrap(), body);
}

#[test]
fn sp_without_slug_writes_no_journal() {
    let d = setup("echo ok", false, true);
    let (rc, _, err) = kf(d.dir.path(), &["sp-gates", "sp.md"]);
    assert_eq!(rc, 0, "{err}");
    assert!(!d.wt.join(".kaizen").exists());
    assert!(!d.dir.path().join(".kaizen").exists());
}

#[test]
fn sp_without_worktree_leaves_the_checkout_clean() {
    let d = setup("echo ok", true, false);
    let (rc, _, err) = kf(d.dir.path(), &["sp-gates", "sp.md"]);
    assert_eq!(rc, 0, "{err}");
    assert!(!d.dir.path().join(".kaizen").exists());
}

#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::Command;

fn step(central: &Path, repo: &Path, slug: &str) -> String {
    let init = Command::new("git")
        .args(["init", "-q"])
        .arg(repo)
        .status()
        .unwrap();
    assert!(init.success());
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env("KF_SP_ROOT", central)
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env_remove("KF_SLUG")
        .current_dir(repo)
        .args(["sp-journal", "passo", "fazer/da", "--slug", slug, "--raiz"])
        .arg(repo)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn write_sp(central: &Path, slug: &str, extra: &str) {
    let dir = central.join("proj/TODO");
    fs::create_dir_all(&dir).unwrap();
    let text = format!(
        "---\nstatus: TODO\nslug: {slug}\nproject: proj\npriority: P2\ndate: 2026-12-31\nupdated: 2026-12-31T00:00:00Z\n{extra}---\n# {slug}\n"
    );
    fs::write(dir.join(format!("{slug}.md")), text).unwrap();
}

#[test]
fn a_step_moves_an_approved_story_to_doing() {
    let central = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    write_sp(central.path(), "ready", "aprovado: 2026-12-31T00:00:00Z\n");
    step(central.path(), repo.path(), "ready");
    assert!(central.path().join("proj/Doing/ready.md").is_file());
}

#[test]
fn every_step_of_an_unapproved_story_says_to_move_it() {
    let central = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    write_sp(central.path(), "waiting", "");
    for _ in 0..2 {
        let err = step(central.path(), repo.path(), "waiting");
        assert!(err.contains("waiting not moved to Doing"), "{err}");
    }
    assert!(central.path().join("proj/TODO/waiting.md").is_file());
}

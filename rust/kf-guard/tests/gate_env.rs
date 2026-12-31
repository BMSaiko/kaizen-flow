#![cfg(test)]
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

#[test]
fn gate_commands_do_not_inherit_the_sp_slug() {
    let repo = kf_test::scratch("gate-env-slug");
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(
        repo.join("kaizen.config.json"),
        r#"{"gate":{"full":["test -z \"$KF_SLUG\""]}}"#,
    )
    .unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    std::env::set_var("KF_SLUG", "some-sp");
    let (_, err, rc) = kf_guard::gate::run(&[
        "--full".into(),
        "--repo".into(),
        repo.to_str().unwrap().into(),
    ]);
    assert_eq!(rc, 0, "{err}");
}

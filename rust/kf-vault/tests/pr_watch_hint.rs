#![cfg(test)]
use kf_vault::cmd::pr_watch_hint::hint;
use serde_json::json;
use std::path::{Path, PathBuf};

fn repo(name: &str, with_ci: bool) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-pr-hint-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    if with_ci {
        std::fs::create_dir_all(dir.join(".github/workflows")).unwrap();
        std::fs::write(dir.join(".github/workflows/ci.yml"), "on: push\n").unwrap();
    }
    dir
}

fn event(command: &str, cwd: &Path, stdout: &str) -> String {
    json!({
        "tool_name": "Bash",
        "cwd": cwd,
        "tool_input": {"command": command},
        "tool_response": {"stdout": stdout, "stderr": ""},
    })
    .to_string()
}

const URL: &str = "https://github.com/acme/app/pull/42\n";

#[test]
fn a_created_pr_orders_a_background_watch() {
    let ci = repo("ci", true);
    for command in [
        "gh pr create --base main --title x",
        "git push && gh pr create --fill",
        "kf pr-corpo sp.md --review r.json --criar",
    ] {
        let out = hint(&event(command, &ci, URL)).unwrap();
        assert!(out.contains("kf ci-watch 42 --repo acme/app"), "{out}");
        assert!(out.contains("run_in_background"), "{out}");
    }
}

#[test]
fn the_repo_entered_by_cd_or_named_by_flag_decides_the_ci() {
    let ci = repo("cd-ci", true);
    let bare = repo("cd-bare", false);
    let command = format!("cd {} && gh pr create --fill", ci.display());
    assert!(hint(&event(&command, &bare, URL)).is_some());
    assert!(hint(&event("gh pr create -R acme/app --fill", &bare, URL)).is_some());
    let nested = ci.join("src");
    std::fs::create_dir_all(&nested).unwrap();
    assert!(hint(&event("gh pr create --fill", &nested, URL)).is_some());
}

#[test]
fn nothing_is_ordered_without_a_created_pr_or_without_ci() {
    let ci = repo("quiet-ci", true);
    let bare = repo("quiet-bare", false);
    assert!(hint(&event("gh pr create --fill", &ci, "")).is_none());
    assert!(hint(&event("gh pr view 42", &ci, URL)).is_none());
    assert!(hint(&event("echo 'gh pr create'", &ci, URL)).is_none());
    assert!(hint(&event("kf pr-corpo sp.md --dry-run", &ci, URL)).is_none());
    assert!(hint(&event("gh pr create --fill", &bare, URL)).is_none());
    assert!(hint("not json").is_none());
}

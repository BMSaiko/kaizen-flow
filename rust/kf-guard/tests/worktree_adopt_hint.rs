#![cfg(test)]
#![cfg(unix)]
use kf_guard::repo_guard::check_worktree;
use serde_json::json;

#[test]
fn hint_is_adopt_for_new_files_only() {
    let root = std::fs::canonicalize(kf_test::scratch("kf-guard-adopt-hint")).unwrap();
    let repo = root.join("code").join("app");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("a.txt"), "1\n").unwrap();
    kf_test::git(&repo, &["init", "-q", "-b", "master"]);
    kf_test::git(&repo, &["add", "a.txt"]);
    kf_test::git(&repo, &["commit", "-qm", "seed"]);
    std::env::set_var("HOME", &root);
    std::env::set_var("WORKTREE_GUARD_ROOTS", root.join("code"));
    std::env::remove_var("KF_WORKTREE_GUARD");
    for var in kf_core::session::PROJECT_DIR_VARS {
        std::env::set_var(var, &repo);
    }
    let verdict = || {
        check_worktree(&json!({
            "tool_name": "Bash",
            "cwd": repo.to_str().unwrap(),
            "tool_input": {"command": "git commit -m x"},
        }))
        .unwrap_or_default()
    };
    std::fs::write(repo.join("new.txt"), "n\n").unwrap();
    kf_test::git(&repo, &["add", "new.txt"]);
    assert!(verdict().contains("kf sb-worktree adopt "), "{}", verdict());
    std::fs::write(repo.join("a.txt"), "2\n").unwrap();
    kf_test::git(&repo, &["add", "a.txt"]);
    assert!(
        verdict().contains("kf sb-worktree ensure "),
        "{}",
        verdict()
    );
}

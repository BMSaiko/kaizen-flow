#![cfg(test)]
#![cfg(unix)]
use kf_guard::repo_guard::check_worktree;
use serde_json::json;
use std::path::{Path, PathBuf};

const COMMANDS: &[&str] = &[
    "git status",
    "git merge --abort",
    "git merge --quit",
    "git merge agent/topic",
    "git merge -m msg feature",
    "git merge",
    "git commit -m x",
    "git commit -am x",
    "git commit --all",
    "git commit --message=a",
    "git -c a=b commit -m x",
    "git --no-pager commit -m x",
    "git add -A && git commit -m x",
    "git add . && git commit -m x",
    "git add --update && git commit -m x",
    "git add new.txt && git commit -m x",
    "git add -v tracked.txt && git commit -m x",
    "git add ../outside.txt && git commit -m x",
    "git add knowledge/projects/a/b/SP/TODO/new.md && git commit -m x",
    "cd sub && git add ../new.txt && git commit -m x",
    "cd -P sub && git commit -am x",
    "cd ~ && git commit -am x",
    "cd ~/vault && git commit -am x",
    "cd && git commit -am x",
    "set-location sub; git commit -am x",
    "D=$HOME/vault; cd $D && git commit -am x",
    "export D=$HOME/vault && cd ${D} && git commit -am x",
    "D=$HOME/vault git -C $D commit -am x",
    "cd $UNKNOWN && git commit -am x",
    "git -C $UNKNOWN merge agent/topic",
    "D='$HOME/vault'; git -C \"$D\" commit -am x",
    "git -C '$HOME/vault' commit -am x",
    "git -C ../plain commit -am x",
    "sudo git commit -am x",
    "git log; echo commit",
];

fn git(dir: &Path, args: &[&str]) {
    kf_test::git(dir, args);
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn vault(root: &Path) -> PathBuf {
    let vault = root.join("vault");
    write(&vault, ".claude/worktree-excecoes.json", "[\"free/**\"]");
    write(&vault, "tracked.txt", "one\n");
    write(
        &vault,
        "moved.txt",
        "a long enough body to be seen as a rename\n",
    );
    write(&vault, "sub/keep.txt", "k\n");
    write(&vault, "free/note.txt", "n\n");
    write(&vault, "knowledge/projects/a/b/SP/TODO/old.md", "o\n");
    git(&vault, &["init", "-q", "-b", "master"]);
    git(&vault, &["add", "-A"]);
    git(&vault, &["commit", "-qm", "seed"]);
    vault
}

fn verdict(root: &Path, tool: &str, key: &str, value: &str) -> String {
    let event = json!({
        "tool_name": tool,
        "cwd": root.join("vault").to_str().unwrap(),
        "tool_input": {key: value},
    });
    describe(root, check_worktree(&event))
}

fn describe(root: &Path, reason: Option<String>) -> String {
    reason
        .unwrap_or_else(|| "pass".into())
        .replace(root.to_str().unwrap(), "ROOT")
        .replace('\n', " | ")
}

fn commands(root: &Path, state: &str) -> String {
    COMMANDS
        .iter()
        .map(|c| format!("{state} {c:?} => {}\n", verdict(root, "Bash", "command", c)))
        .collect()
}

fn files(root: &Path) -> String {
    let cases = [
        ("Write", "tracked.txt"),
        ("Edit", "tracked.txt"),
        ("Write", "free/x.txt"),
        ("Write", "new.txt"),
        ("Write", "knowledge/projects/a/b/SP/TODO/new.md"),
        ("Edit", "knowledge/projects/a/b/SP/TODO/new.md"),
        ("Write", "knowledge/projects/a/b/SP/TODO/old.md"),
        ("Write", "knowledge/projects/a/b/SP/TODO/draft.md"),
        ("Edit", "knowledge/projects/a/b/SP/TODO/draft.md"),
        ("Read", "knowledge/projects/a/b/SP/TODO/draft.md"),
        ("Write", "../outside.txt"),
        ("Write", ""),
    ];
    cases
        .iter()
        .map(|(tool, file)| {
            format!(
                "{tool} {file:?} => {}\n",
                verdict(root, tool, "file_path", file)
            )
        })
        .collect()
}

#[test]
fn worktree_guard_keeps_its_recorded_decisions() {
    let root = std::fs::canonicalize(kf_test::scratch("kf-guard-worktree-golden")).unwrap();
    let vault = vault(&root);
    std::env::set_var("HOME", &root);
    std::env::set_var("WORKTREE_GUARD_ROOTS", root.join("code"));
    std::env::remove_var("KF_WORKTREE_GUARD");
    for var in kf_core::session::PROJECT_DIR_VARS {
        std::env::set_var(var, &vault);
    }
    std::env::set_current_dir(&vault).unwrap();

    let mut actual = commands(&root, "clean");
    write(&vault, "knowledge/projects/a/b/SP/TODO/draft.md", "d\n");
    actual += &commands(&root, "draft");
    actual += &files(&root);
    git(&vault, &["add", "knowledge/projects/a/b/SP/TODO/draft.md"]);
    actual += &commands(&root, "staged-draft");
    write(&vault, "free/note.txt", "changed\n");
    git(&vault, &["add", "free/note.txt"]);
    actual += &commands(&root, "staged-free");
    git(&vault, &["mv", "moved.txt", "renamed.txt"]);
    write(&vault, "tracked.txt", "two\n");
    write(&vault, "new.txt", "new\n");
    actual += &commands(&root, "dirty");
    std::env::set_var("KF_WORKTREE_GUARD", "off");
    actual += &format!(
        "off => {}\n",
        verdict(&root, "Bash", "command", "git commit -am x")
    );

    if std::env::var_os("KF_BLESS").is_some() {
        std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
        std::fs::write("tests/golden/worktree.txt", &actual).unwrap();
    }
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    let recorded = std::fs::read_to_string("tests/golden/worktree.txt").unwrap();
    assert_eq!(actual, recorded);
}

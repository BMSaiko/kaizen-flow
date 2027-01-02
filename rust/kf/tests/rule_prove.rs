#![cfg(test)]
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;

const RULE: &str =
    "id: no-star\nlanguage: TypeScript\nseverity: error\nrule:\n  pattern: $H.set('Origin', '*')\n";
const BAD: &str = "h.set('Origin', '*')\n";
const GOOD: &str = "h.set('Origin', app)\n";
const LINT: &str = "if grep -q BAD {files}; then echo '[{\"messages\":[{\"ruleId\":\"no-bad\"}]}]'; exit 1; else echo '[{\"messages\":[]}]'; fi";

fn write(repo: &Path, file: &str, text: &str) {
    let path = repo.join(file);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

fn commit(repo: &Path, message: &str) {
    kf_test::git(repo, &["add", "-A"]);
    kf_test::git(repo, &["commit", "-qm", message]);
}

fn config(lint: &str) -> String {
    serde_json::json!({
        "rules": {"dir": ".kaizen/rules", "lint": lint, "test": "sh {test}"},
        "gate": {"full": ["true"]},
        "desenvolvimento": {"ramo_principal": "main"}
    })
    .to_string()
}

fn repo(name: &str) -> PathBuf {
    let dir = kf_test::scratch(name);
    kf_test::git(&dir, &["init", "-q", "-b", "main"]);
    write(&dir, "kaizen.config.json", &config(LINT));
    write(&dir, ".kaizen/rules/no-star.yml", RULE);
    write(&dir, "app.ts", BAD);
    commit(&dir, "seed");
    dir
}

fn fix(dir: &Path, file: &str, text: &str, message: &str) {
    write(dir, file, text);
    commit(dir, message);
}

fn kf(dir: &Path, args: &[&str], path: Option<&Path>) -> (i32, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kf"));
    command.args(args).arg("--repo").arg(dir);
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let out = command.output().unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn prove(dir: &Path, rule: &str) -> (i32, String) {
    kf(dir, &["rule", "prove", "HEAD", "--rule", rule], None)
}

fn gate(dir: &Path) -> (i32, String) {
    kf(dir, &["gate", "--full"], None)
}

fn branch_with(name: &str, text: &str, message: &str) -> PathBuf {
    let dir = repo(name);
    kf_test::git(&dir, &["checkout", "-qb", "work"]);
    fix(&dir, "app.ts", text, message);
    dir
}

fn path_with_git_only(name: &str) -> PathBuf {
    let bin = kf_test::scratch(name);
    for tool in ["git", "sh"] {
        let found = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d| d.join(tool))
            .find(|p| p.is_file())
            .unwrap();
        std::os::unix::fs::symlink(found, bin.join(tool)).unwrap();
    }
    bin
}

#[test]
fn ast_grep_rule_is_proven_and_checkout_untouched() {
    let dir = branch_with("rule-good", GOOD, "fix: origin");
    write(&dir, "dirty.txt", "x\n");
    let before = kf_test::git(&dir, &["status", "--porcelain"]);
    let (rc, out) = prove(&dir, "ast-grep:no-star");
    assert_eq!(rc, 0, "{out}");
    assert_eq!(before, kf_test::git(&dir, &["status", "--porcelain"]));
}

#[test]
fn rule_that_passes_on_old_code_is_rejected() {
    let dir = repo("rule-never-fails");
    fix(&dir, "app.ts", GOOD, "fix: one");
    fix(&dir, "app.ts", "h.set('Origin', other)\n", "fix: two");
    let (rc, out) = prove(&dir, "ast-grep:no-star");
    assert_eq!(rc, 1, "{out}");
}

#[test]
fn rule_that_fails_on_fixed_code_is_rejected() {
    let dir = repo("rule-still-fails");
    fix(&dir, "app.ts", &format!("{BAD}{BAD}"), "fix: nothing");
    let (rc, out) = prove(&dir, "ast-grep:no-star");
    assert_eq!(rc, 1, "{out}");
}

#[test]
fn missing_ast_grep_is_an_error_in_prove_and_gate() {
    let dir = branch_with("rule-no-tool", GOOD, "chore: origin");
    let bin = path_with_git_only("rule-no-tool-bin");
    let args = ["rule", "prove", "HEAD", "--rule", "ast-grep:no-star"];
    let (rc, out) = kf(&dir, &args, Some(&bin));
    assert_eq!(rc, 2, "{out}");
    assert!(out.contains("install ast-grep"), "{out}");
    let (rc, out) = kf(&dir, &["gate", "--full"], Some(&bin));
    assert_ne!(rc, 0, "{out}");
    assert!(out.contains("install ast-grep"), "{out}");
}

#[test]
fn lint_rule_counts_only_the_requested_id() {
    let dir = repo("rule-lint");
    fix(&dir, "x.js", "BAD\n", "seed two");
    fix(&dir, "x.js", "fine\n", "fix: x");
    assert_eq!(prove(&dir, "lint:no-bad").0, 0);
    assert_eq!(prove(&dir, "lint:other").0, 1);
}

#[test]
fn lint_command_that_does_not_run_is_an_error() {
    let dir = repo("rule-lint-broken");
    write(
        &dir,
        "kaizen.config.json",
        &config("no-such-linter {files}"),
    );
    fix(&dir, "app.ts", GOOD, "fix: x");
    let (rc, out) = prove(&dir, "lint:no-bad");
    assert_eq!(rc, 2, "{out}");
}

#[test]
fn test_rule_runs_the_new_test_on_old_code() {
    let dir = repo("rule-test");
    write(&dir, "check.sh", "! grep -q \"'\\*'\" app.ts\n");
    fix(&dir, "app.ts", GOOD, "fix: origin");
    let (rc, out) = prove(&dir, "test:check.sh");
    assert_eq!(rc, 0, "{out}");
}

#[test]
fn gate_refuses_fix_without_rule_line_or_reason() {
    for (name, message) in [
        ("gate-bare", "fix: origin"),
        ("gate-no-reason", "fix: origin\n\nRule: none"),
        ("gate-empty-reason", "fix(api): origin\n\nRule: none ()"),
    ] {
        let dir = branch_with(name, GOOD, message);
        let (rc, out) = gate(&dir);
        assert_ne!(rc, 0, "{out}");
        assert!(out.contains("Rule: none (<reason>)"), "{out}");
    }
}

#[test]
fn gate_accepts_reason_and_proven_rule() {
    for (name, message) in [
        ("gate-none", "fix: style\n\nRule: none (css only)"),
        ("gate-proven", "fix: origin\n\nRule: ast-grep:no-star"),
    ] {
        let dir = branch_with(name, GOOD, message);
        let (rc, out) = gate(&dir);
        assert_eq!(rc, 0, "{out}");
    }
}

#[test]
fn gate_refuses_rejected_rule() {
    let dir = branch_with(
        "gate-rejected",
        "h.set('Origin', '*') \n",
        "fix: x\n\nRule: ast-grep:no-star",
    );
    let (rc, out) = gate(&dir);
    assert_ne!(rc, 0, "{out}");
    assert!(out.contains("rejected"), "{out}");
}

#[test]
fn gate_without_rules_key_is_unchanged() {
    let dir = repo("gate-off");
    write(
        &dir,
        "kaizen.config.json",
        r#"{"gate":{"full":["true"]},"desenvolvimento":{"ramo_principal":"main"}}"#,
    );
    commit(&dir, "off");
    kf_test::git(&dir, &["checkout", "-qb", "work"]);
    fix(&dir, "app.ts", GOOD, "fix: origin");
    let (rc, out) = gate(&dir);
    assert_eq!(rc, 0, "{out}");
}

#[test]
fn test_that_does_not_build_is_not_a_proof() {
    let dir = repo("rule-no-build");
    let mut value: serde_json::Value = serde_json::from_str(&config(LINT)).unwrap();
    value["rules"]["testBuild"] = "! grep -q \"'\\*'\" app.ts".into();
    write(&dir, "kaizen.config.json", &value.to_string());
    write(&dir, "check.sh", "true\n");
    fix(&dir, "app.ts", GOOD, "fix: origin");
    let (rc, out) = prove(&dir, "test:check.sh");
    assert_eq!(rc, 2, "{out}");
    assert!(out.contains("does not build"), "{out}");
}

#[test]
fn nested_compiler_code_counts_once() {
    let dir = repo("rule-nested-code");
    let lint = "if grep -q BAD {files}; then echo '{\"message\":{\"code\":{\"code\":\"clippy::x\"}}}'; exit 101; else echo '[]'; fi";
    write(&dir, "kaizen.config.json", &config(lint));
    fix(&dir, "x.rs", "BAD\n", "seed two");
    fix(&dir, "x.rs", "fine\n", "fix: x");
    let (rc, out) = prove(&dir, "lint:clippy::x");
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("1 before"), "{out}");
}

#[test]
fn help_flag_prints_usage_with_success() {
    let (out, err, code) = kf_guard::bug_rules::run(&["prove".to_string(), "--help".to_string()]);
    assert_eq!(code, 0, "{err}");
    assert!(out.starts_with("usage: kf rule prove"), "{out}");
}

#[test]
fn gate_refuses_untracked_rules_dir() {
    let dir = branch_with(
        "untracked_rules_dir",
        GOOD,
        "fix: style\n\nRule: none (css only)",
    );
    write(&dir, ".gitignore", ".kaizen/\n");
    kf_test::git(&dir, &["rm", "-rq", "--cached", ".kaizen"]);
    commit(&dir, "chore: hide the rules");
    let (rc, out) = gate(&dir);
    assert_ne!(rc, 0, "{out}");
    assert!(out.contains("not tracked by git"), "{out}");
}

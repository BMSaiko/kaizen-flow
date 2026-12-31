#![cfg(test)]
use kf_quality::neutrality::run_cli;
use std::fs;
use std::path::Path;

fn repo(source: &str, config: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("rust/core/src")).unwrap();
    fs::write(dir.path().join("rust/core/src/lib.rs"), source).unwrap();
    fs::write(dir.path().join("neutrality.json"), config).unwrap();
    dir
}

fn run(root: &Path, extra: &[&str]) -> (String, String, i32) {
    let mut args = vec!["--root".to_string(), root.to_string_lossy().into_owned()];
    args.extend(extra.iter().map(|a| a.to_string()));
    run_cli(&args)
}

#[test]
fn a_harness_or_model_name_in_the_core_fails() {
    for name in ["claude", "PI_SESSION_ID", "\"pi\"", "opus", "herdr_pane"] {
        let dir = repo(&format!("let x = {name};\n"), r#"{"adapters": []}"#);
        let (out, _, rc) = run(dir.path(), &[]);
        assert_eq!(rc, 1, "{name}: {out}");
        assert!(out.contains("rust/core/src/lib.rs"), "{out}");
    }
}

#[test]
fn adapters_layout_literals_and_test_modules_are_allowed() {
    let source = "let a = \".claude/skills\";\nlet b = \"CLAUDE.md\";\nlet pipe = api();\n#[cfg(test)]\nmod tests {\n    const C: &str = \"claude\";\n}\n";
    let dir = repo(source, r#"{"adapters": []}"#);
    assert_eq!(run(dir.path(), &[]).2, 0, "{}", run(dir.path(), &[]).0);
    let dir = repo("claude();\n", r#"{"adapters": ["rust/core/src/lib.rs"]}"#);
    assert_eq!(run(dir.path(), &[]).2, 0);
}

#[test]
fn code_after_a_test_module_is_still_checked() {
    let source = "#[cfg(test)]\nmod tests {\n}\nfn f() { claude(); }\n";
    let dir = repo(source, r#"{"adapters": []}"#);
    assert_eq!(run(dir.path(), &[]).2, 1);
}

#[test]
fn the_baseline_tolerates_old_debt_but_no_growth() {
    let dir = repo("claude();\n", r#"{"adapters": []}"#);
    assert_eq!(run(dir.path(), &["--write-baseline"]).2, 0);
    assert_eq!(run(dir.path(), &[]).2, 0);
    fs::write(
        dir.path().join("rust/core/src/lib.rs"),
        "claude();\nclaude();\n",
    )
    .unwrap();
    assert_eq!(run(dir.path(), &[]).2, 1);
}

#[test]
fn a_missing_config_is_an_error_and_this_repo_is_clean() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(run(dir.path(), &[]).2, 2);
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (out, err, rc) = run(&here, &[]);
    assert_eq!(rc, 0, "{out}{err}");
}

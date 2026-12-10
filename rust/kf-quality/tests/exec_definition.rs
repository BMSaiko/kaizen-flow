use kf_quality::auditar;

fn flagged(line: &str) -> bool {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("sample.rs"), format!("{line}\n")).unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["add", "-A"],
        vec!["commit", "-q", "-m", "init"],
    ] {
        let st = std::process::Command::new("git")
            .current_dir(tmp.path())
            .args(args)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(st.status.success());
    }
    let args = vec![
        "--repo".to_string(),
        tmp.path().to_string_lossy().to_string(),
        "--modo".to_string(),
        "total".to_string(),
        "--no-baseline".to_string(),
    ];
    let (out, _err, _rc) = auditar::run(&args);
    out.contains("eval/exec dinâmico")
}

#[test]
fn exec_call_is_flagged() {
    assert!(flagged("    exec(code);"));
    assert!(flagged("let x = eval (s);"));
}

#[test]
fn exec_method_call_is_not_flagged() {
    assert!(!flagged("cursor.exec(sql);"));
}

#[test]
fn fn_exec_definition_is_not_flagged() {
    assert!(!flagged(
        "pub fn exec(&self, argv: &[String]) -> Result<Output, String> {"
    ));
    assert!(!flagged("fn eval(x: i32) -> i32 {"));
}

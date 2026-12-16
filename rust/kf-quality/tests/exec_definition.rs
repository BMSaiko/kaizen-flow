use kf_quality::auditar;

const PY: &str = "py";

fn flagged(line: &str) -> bool {
    flagged_in("sample.rs", line)
}

fn flagged_in(name: &str, line: &str) -> bool {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join(name), format!("{line}\n")).unwrap();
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
    out.contains("| alto |")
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

#[test]
fn rust_string_literal_naming_a_check_is_not_flagged() {
    assert!(!flagged("\"shell=True ou os.system\","));
    assert!(!flagged("let m = \"eval(x)\";"));
}

#[test]
fn rust_code_after_a_string_is_still_flagged() {
    assert!(flagged("let a = \"x\"; exec(a);"));
    assert!(flagged("let a = \"esc \\\" q\"; os.system(a);"));
}

#[test]
fn python_fstring_interpolation_is_still_flagged() {
    assert!(flagged_in(&format!("sample.{PY}"), "print(f\"{eval(x)}\")"));
    assert!(flagged_in(
        &format!("sample.{PY}"),
        "x = \"a\"; os.system(x)"
    ));
}

#![cfg(test)]
use kf_quality::auditar;

fn medium_flagged(name: &str, line: &str) -> bool {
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
    out.contains("| medio |")
}

#[test]
fn literal_parent_path_is_flagged() {
    assert!(medium_flagged(
        "sample.rs",
        "let p = Path::new(\"../secret\");"
    ));
}

#[test]
fn parent_path_joined_to_cargo_manifest_dir_is_not_flagged() {
    assert!(!medium_flagged(
        "sample.rs",
        "let p = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"../../docs/a.md\");"
    ));
}

#![cfg(test)]
use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .arg("sp-forbidden")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).trim().to_string(),
    )
}

#[test]
fn force_push_is_forbidden() {
    assert_eq!(run(&["git push --force"]), (1, "--force".to_string()));
}

#[test]
fn plain_command_is_allowed() {
    assert_eq!(run(&["cargo test"]), (0, String::new()));
}

#[test]
fn missing_argument_is_a_usage_error() {
    assert_eq!(run(&[]).0, 2);
}

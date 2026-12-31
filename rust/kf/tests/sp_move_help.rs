#![cfg(test)]
use std::process::Command;

fn kf(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .output()
        .unwrap();
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn help_advertises_only_the_accepted_destination_syntax() {
    let (rc, help) = kf(&["sp-move", "--help"]);
    assert_eq!(rc, 0, "{help}");
    assert!(help.contains("todo|doing|done"), "{help}");
    assert!(!help.contains("--done"), "{help}");
    assert!(!help.contains("--todo"), "{help}");
}

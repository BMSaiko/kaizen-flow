#![cfg(test)]
use std::process::Command;

fn kf(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let s = kf_test::git_command()
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(s.success());
}

#[test]
fn secret_cli_blocks_staged_key_and_passes_clean() {
    let dir = kf_test::scratch(&format!("kf-secret-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    std::fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    git(&dir, &["add", "ok.txt"]);
    assert_eq!(
        kf(&dir, &["secret-scan", "--staged"]).status.code(),
        Some(0)
    );
    let key = format!("{}{}", "ghp_", "abcdefghijklmnop1234");
    std::fs::write(dir.join("bad.txt"), format!("k={key}\n")).unwrap();
    git(&dir, &["add", "bad.txt"]);
    let out = kf(&dir, &["secret-scan", "--staged"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("bad.txt:1 github-token"));
    assert!(!err.contains("abcdefghijklmnop"));
    std::fs::write(dir.join(".kf-secret-allow"), "path:bad.txt\n").unwrap();
    assert_eq!(
        kf(&dir, &["secret-scan", "--staged"]).status.code(),
        Some(0)
    );
    assert_eq!(
        kf(&dir, &["secret-scan", "--install"]).status.code(),
        Some(0)
    );
    assert!(dir.join(".git/hooks/pre-commit").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

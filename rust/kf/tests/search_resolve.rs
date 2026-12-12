use std::path::PathBuf;
use std::process::Command;

fn kf() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kf"))
}

#[test]
fn search_without_kf_search_binary_fails_with_install_hint() {
    let dir = tempfile::tempdir().unwrap();
    let lone = dir.path().join("kf");
    std::fs::copy(kf(), &lone).unwrap();
    let out = Command::new(&lone)
        .args(["search", "status"])
        .env("PATH", dir.path().join("empty"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("kf-search not found"), "{err}");
    assert!(err.contains("kf self-update"), "{err}");
}

#[test]
fn search_uses_the_sibling_binary_when_present() {
    let dir = tempfile::tempdir().unwrap();
    let lone = dir.path().join("kf");
    std::fs::copy(kf(), &lone).unwrap();
    let sibling = dir.path().join("kf-search");
    std::fs::write(&sibling, "#!/bin/sh\necho sibling-ran\nexit 7\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&sibling, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = Command::new(&lone)
        .args(["search", "status"])
        .env("PATH", dir.path().join("empty"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert!(String::from_utf8_lossy(&out.stdout).contains("sibling-ran"));
}

use std::path::PathBuf;
use std::process::Command;

#[test]
fn the_repo_gains_no_new_python_file() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let listed = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "*.py",
        ])
        .output()
        .expect("git runs");
    assert!(listed.status.success(), "git ls-files failed");
    let added: Vec<&str> = std::str::from_utf8(&listed.stdout)
        .expect("utf-8 paths")
        .lines()
        .collect();
    assert!(
        added.is_empty(),
        "usar Rust: .py novo {added:?} (exceção só com decisão do utilizador)"
    );
}

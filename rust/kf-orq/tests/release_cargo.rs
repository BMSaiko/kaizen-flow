#![cfg(test)]
#![cfg(unix)]

use kf_orq::release::run_cli;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

fn sh(dir: &Path, program: &str, args: &[&str]) -> String {
    let out = Command::new(program)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{program} {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn release(repo: &Path, args: &[&str]) -> (i32, String) {
    let mut all: Vec<String> = vec![args[0].into(), "--repo".into(), repo.display().to_string()];
    all.extend(args[1..].iter().map(|s| s.to_string()));
    let (out, _, rc) = run_cli(&all);
    (rc, out)
}

#[test]
fn cargo_workspace_release_without_package_json() {
    let root = kf_test::scratch(&format!("kf-release-cargo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let repo = root.join("r");
    let gh = root.join("bin/gh");
    write(&gh, "#!/bin/sh\necho https://github.com/a/b/pull/9\n");
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    kf_test::wait_until_executable(&gh);
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    std::env::set_var("PATH", path);
    std::env::set_var("GIT_AUTHOR_NAME", "t");
    std::env::set_var("GIT_AUTHOR_EMAIL", "t@t");
    std::env::set_var("GIT_COMMITTER_NAME", "t");
    std::env::set_var("GIT_COMMITTER_EMAIL", "t@t");
    std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
    std::env::set_var("GIT_CONFIG_SYSTEM", "/dev/null");

    sh(
        &root,
        "git",
        &["init", "-q", "--bare", "-b", "main", "o.git"],
    );
    sh(&root, "git", &["init", "-q", "-b", "main", "r"]);
    sh(&repo, "git", &["remote", "add", "origin", "../o.git"]);
    write(&repo.join(".gitignore"), "target/\n");
    write(
        &repo.join("rust/Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"b\"]\n\n[workspace.package]\nversion = \"1.0.0\"\n",
    );
    write(
        &repo.join("rust/a/Cargo.toml"),
        "[package]\nname = \"a\"\nversion.workspace = true\n",
    );
    write(
        &repo.join("rust/b/Cargo.toml"),
        "[package]\nname = \"b\"\nversion.workspace = true\n\n[dependencies]\na = { version = \"1.0.0\", path = \"../a\" }\n",
    );
    write(&repo.join("rust/a/src/lib.rs"), "");
    write(&repo.join("rust/b/src/lib.rs"), "");
    sh(
        &repo,
        "cargo",
        &[
            "generate-lockfile",
            "--offline",
            "--manifest-path",
            "rust/Cargo.toml",
        ],
    );
    write(&repo.join("CHANGELOG.md"), "# C\n\n## [Unreleased]\n");
    sh(&repo, "git", &["add", "."]);
    sh(&repo, "git", &["commit", "-q", "-m", "chore: init"]);
    sh(&repo, "git", &["tag", "-a", "v1.0.0", "-m", "v1.0.0"]);
    write(&repo.join("f.txt"), "x");
    sh(&repo, "git", &["add", "."]);
    sh(&repo, "git", &["commit", "-q", "-m", "feat: thing"]);
    sh(&repo, "git", &["push", "-q", "-u", "origin", "main"]);

    let (rc, out) = release(&repo, &["plan", "--data", "2026-02-02"]);
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("1.0.0 -> 1.1.0"), "{out}");

    let (rc, out) = release(
        &repo,
        &["prepare", "--data", "2026-02-02", "--gate", "true"],
    );
    assert_eq!(rc, 0, "{out}");
    assert!(sh(&repo, "git", &["status", "--porcelain"]).is_empty());
    let read = |p: &str| fs::read_to_string(repo.join(p)).unwrap();
    assert!(read("rust/Cargo.toml").contains("version = \"1.1.0\""));
    assert!(read("rust/b/Cargo.toml").contains("version = \"1.1.0\", path"));
    assert!(!read("rust/Cargo.lock").contains("1.0.0"));
    sh(
        &repo,
        "cargo",
        &[
            "metadata",
            "--locked",
            "--offline",
            "--manifest-path",
            "rust/Cargo.toml",
            "--format-version",
            "1",
        ],
    );

    sh(&repo, "git", &["switch", "-q", "main"]);
    sh(
        &repo,
        "git",
        &["merge", "-q", "--ff-only", "agent/release-1-1-0"],
    );
    sh(&repo, "git", &["push", "-q", "origin", "main"]);
    let (rc, out) = release(&repo, &["publish", "--confirmo"]);
    assert_eq!(rc, 0, "{out}");
    assert!(
        out.contains("v1.1.0") && out.contains("release.yml"),
        "{out}"
    );
}

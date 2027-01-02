use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn gate(repo: &Path, args: &[&str]) -> Result<(i32, String), Box<dyn std::error::Error>> {
    let path = format!("{}:{}", repo.join("bin").display(), std::env::var("PATH")?);
    let done = Command::new(env!("CARGO_BIN_EXE_kf"))
        .arg("release-gate")
        .args(args)
        .arg("--repo")
        .arg(repo)
        .env("PATH", path)
        .output()?;
    let text = [done.stdout, done.stderr].concat();
    Ok((done.status.code().unwrap_or(-1), String::from_utf8(text)?))
}

fn fake(repo: &Path, name: &str, body: &str) -> TestResult {
    let file = repo.join("bin").join(name);
    fs::write(&file, format!("#!/bin/sh\n{body}\n"))?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn repo() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    fs::create_dir_all(dir.path().join("bin"))?;
    fs::create_dir_all(dir.path().join("supabase/.temp"))?;
    fs::write(
        dir.path().join("kaizen.config.json"),
        r#"{"migrationBackup":{"path":"backups","dump":"supabase db dump"}}"#,
    )?;
    Ok(dir)
}

#[test]
fn backup_requires_link_and_non_empty_dump() -> TestResult {
    let dir = repo()?;
    let root = dir.path();
    fake(
        root,
        "supabase",
        "mkdir -p backups/a; echo x > backups/a/schema.sql",
    )?;

    let (rc, out) = gate(root, &["backup"])?;
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("not linked"), "{out}");
    assert!(!root.join("backups").exists());

    fs::write(root.join("supabase/.temp/project-ref"), "ref")?;
    fake(
        root,
        "supabase",
        "mkdir -p backups/a; : > backups/a/data.sql",
    )?;
    let (rc, out) = gate(root, &["backup"])?;
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("empty or missing"), "{out}");

    fake(root, "supabase", "exit 3")?;
    let (rc, out) = gate(root, &["backup"])?;
    assert_eq!(rc, 1, "{out}");
    assert!(out.contains("rc 3"), "{out}");

    fs::remove_dir_all(root.join("backups"))?;
    fake(
        root,
        "supabase",
        "mkdir -p backups/b; echo x > backups/b/schema.sql",
    )?;
    let (rc, out) = gate(root, &["backup"])?;
    assert_eq!(rc, 0, "{out}");
    Ok(())
}

#[test]
fn notes_require_every_released_version() -> TestResult {
    let dir = repo()?;
    let root = dir.path();
    fs::write(
        root.join("CHANGELOG.md"),
        "## [Unreleased]\n\n## [0.2.0] - 2027-01-02\n\n## [0.1.0] - 2026-12-01\n",
    )?;
    fake(
        root,
        "curl",
        "case \"$*\" in *0.1.0*) printf 404;; *) printf 200;; esac",
    )?;
    let (rc, out) = gate(root, &["notes", "--url", "https://example.test/"])?;
    assert_eq!(rc, 1, "{out}");
    assert!(
        out.contains("0.1.0 (http 404)") && !out.contains("0.2.0"),
        "{out}"
    );

    fake(root, "curl", "printf 200")?;
    let (rc, out) = gate(root, &["notes", "--url", "https://example.test"])?;
    assert_eq!(rc, 0, "{out}");
    assert!(out.contains("2 release notes"), "{out}");
    Ok(())
}

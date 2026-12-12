use std::path::{Path, PathBuf};
use std::process::Command;

const SLUG_PREFIX: &str = "kaizenflow-";
const CRATES: [&str; 2] = ["kf", "kf-search"];

pub fn applies(slug: Option<&str>) -> bool {
    match slug {
        Some(s) => s.starts_with(SLUG_PREFIX),
        None => true,
    }
}

pub fn default_repo() -> PathBuf {
    if let Ok(p) = std::env::var("KAIZEN_FLOW_REPO") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let root = std::env::var("SB_CODE_ROOT")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join("Documents")
                .join("code")
        });
    root.join("kaizen-flow")
}

fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn missing_manifest(repo: &Path) -> Option<String> {
    CRATES.iter().find_map(|name| {
        let manifest_dir = repo.join("rust").join(name);
        (!manifest_dir.join("Cargo.toml").is_file()).then(|| {
            format!(
                "self-update: {} has no Cargo.toml\n",
                manifest_dir.display()
            )
        })
    })
}

pub fn sync(repo: &Path) -> Result<(), String> {
    let run = |args: &[&str]| -> Result<(), String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .map_err(|e| format!("git not runnable: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    };
    run(&["fetch", "origin", "main"])?;
    run(&["merge", "--ff-only", "origin/main"])
}

pub fn install_args(manifest_dir: &Path) -> Vec<String> {
    vec![
        "install".into(),
        "--path".into(),
        manifest_dir.display().to_string(),
        "--force".into(),
        "--locked".into(),
    ]
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut slug: Option<String> = std::env::var("KAIZEN_SLUG").ok().filter(|s| !s.is_empty());
    let mut repo: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--slug" => match it.next() {
                Some(v) => slug = Some(v.clone()),
                None => {
                    return (
                        String::new(),
                        "usage: kf self-update [--slug S] [--repo PATH] [--dry-run]\n".into(),
                        2,
                    )
                }
            },
            "--repo" => match it.next() {
                Some(v) => repo = Some(PathBuf::from(v)),
                None => {
                    return (
                        String::new(),
                        "usage: kf self-update [--slug S] [--repo PATH] [--dry-run]\n".into(),
                        2,
                    )
                }
            },
            "--dry-run" => dry_run = true,
            _ => {
                return (
                    String::new(),
                    "usage: kf self-update [--slug S] [--repo PATH] [--dry-run]\n".into(),
                    2,
                )
            }
        }
    }
    if !applies(slug.as_deref()) {
        return (
            "self-update: skipped (not a kaizenflow SP)\n".into(),
            String::new(),
            0,
        );
    }
    let repo = repo.unwrap_or_else(default_repo);
    let is_git = git(&repo, &["rev-parse", "--git-dir"]).is_some();
    if !is_git {
        if let Some(e) = missing_manifest(&repo) {
            return (String::new(), e, 1);
        }
    }
    let branch = git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    if branch != "main" {
        return (
            String::new(),
            format!(
                "self-update: {} is on '{}', not main; install skipped\n",
                repo.display(),
                branch
            ),
            1,
        );
    }
    let plans: Vec<Vec<String>> = CRATES
        .iter()
        .map(|name| install_args(&repo.join("rust").join(name)))
        .collect();
    if dry_run {
        if let Some(e) = missing_manifest(&repo) {
            return (String::new(), e, 1);
        }
        let lines: String = plans
            .iter()
            .map(|a| format!("self-update: would run cargo {}\n", a.join(" ")))
            .collect();
        return (
            format!(
                "self-update: would sync {} to origin/main\n{lines}",
                repo.display()
            ),
            String::new(),
            0,
        );
    }
    if let Err(e) = sync(&repo) {
        return (
            String::new(),
            format!(
                "self-update: {} is not up to date with origin/main ({e}); install skipped\n",
                repo.display()
            ),
            1,
        );
    }
    if let Some(e) = missing_manifest(&repo) {
        return (String::new(), e, 1);
    }
    for cargo_args in &plans {
        let status = Command::new("cargo")
            .args(cargo_args)
            .current_dir(repo.join("rust"))
            .status();
        match status {
            Ok(s) if s.success() => {}
            Ok(s) => {
                return (
                    String::new(),
                    format!(
                        "self-update: cargo install failed (rc {})\n",
                        s.code().unwrap_or(-1)
                    ),
                    1,
                )
            }
            Err(e) => {
                return (
                    String::new(),
                    format!("self-update: cargo not runnable: {e}\n"),
                    1,
                )
            }
        }
    }
    let head = git(&repo, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    (
        format!("self-update: kf and kf-search installed from main@{head}\n"),
        String::new(),
        0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_only_to_kaizenflow_slugs_or_none() {
        assert!(applies(Some("kaizenflow-x-2026-12-04")));
        assert!(applies(None));
        assert!(!applies(Some("foodlister-x")));
    }

    #[test]
    fn install_args_are_locked_and_forced() {
        let a = install_args(Path::new("/r/rust/kf"));
        assert_eq!(
            a,
            ["install", "--path", "/r/rust/kf", "--force", "--locked"]
        );
    }

    #[test]
    fn skips_foreign_slug() {
        let (out, _, rc) = run(&["--slug".into(), "foodlister-a".into()]);
        assert_eq!(rc, 0);
        assert!(out.contains("skipped"));
    }

    #[test]
    fn missing_search_manifest_fails() {
        let dir = std::env::temp_dir().join(format!("kf-su-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("rust").join("kf")).unwrap();
        std::fs::write(dir.join("rust").join("kf").join("Cargo.toml"), "").unwrap();
        let (_, err, rc) = run(&[
            "--slug".into(),
            "kaizenflow-a".into(),
            "--repo".into(),
            dir.display().to_string(),
        ]);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(rc, 1);
        assert!(err.contains("kf-search"));
    }

    #[test]
    fn dry_run_plans_both_installs() {
        let dir = std::env::temp_dir().join(format!("kf-su-dry-{}", std::process::id()));
        for name in CRATES {
            std::fs::create_dir_all(dir.join("rust").join(name)).unwrap();
            std::fs::write(dir.join("rust").join(name).join("Cargo.toml"), "").unwrap();
        }
        Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["init", "-q", "-b", "main"])
            .status()
            .unwrap();
        Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t.t",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "x",
            ])
            .status()
            .unwrap();
        let (out, err, rc) = run(&[
            "--slug".into(),
            "kaizenflow-a".into(),
            "--repo".into(),
            dir.display().to_string(),
            "--dry-run".into(),
        ]);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(rc, 0, "{err}");
        assert!(out.contains("rust/kf --force"), "{out}");
        assert!(out.contains("rust/kf-search --force"), "{out}");
    }

    #[test]
    fn rejects_unknown_flag() {
        assert_eq!(run(&["--x".into()]).2, 2);
    }

    #[test]
    fn missing_manifest_fails() {
        let (_, err, rc) = run(&[
            "--slug".into(),
            "kaizenflow-a".into(),
            "--repo".into(),
            "/nonexistent-xyz".into(),
        ]);
        assert_eq!(rc, 1);
        assert!(err.contains("Cargo.toml"));
    }

    fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn fixture(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("kf-selfupd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let origin = base.join("origin.git");
        let seed = base.join("seed");
        let clone = base.join("clone");
        git_in(&base, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        git_in(&base, &["clone", "-q", "origin.git", "seed"]);
        git_in(&seed, &["checkout", "-q", "-b", "main"]);
        std::fs::write(seed.join("a"), "1").unwrap();
        git_in(&seed, &["add", "-A"]);
        git_in(&seed, &["commit", "-qm", "one"]);
        git_in(&seed, &["push", "-q", "origin", "main"]);
        git_in(&base, &["clone", "-q", origin.to_str().unwrap(), "clone"]);
        (seed, clone, origin)
    }

    #[test]
    fn sync_fast_forwards_a_clone_behind_origin() {
        let (seed, clone, _) = fixture("behind");
        std::fs::write(seed.join("b"), "2").unwrap();
        git_in(&seed, &["add", "-A"]);
        git_in(&seed, &["commit", "-qm", "two"]);
        git_in(&seed, &["push", "-q", "origin", "main"]);
        let want = git_in(&seed, &["rev-parse", "HEAD"]);
        assert_ne!(git_in(&clone, &["rev-parse", "HEAD"]), want);
        sync(&clone).unwrap();
        assert_eq!(git_in(&clone, &["rev-parse", "HEAD"]), want);
    }

    #[test]
    fn sync_errors_when_clone_diverged_and_keeps_local_commit() {
        let (seed, clone, _) = fixture("diverged");
        std::fs::write(seed.join("b"), "2").unwrap();
        git_in(&seed, &["add", "-A"]);
        git_in(&seed, &["commit", "-qm", "two"]);
        git_in(&seed, &["push", "-q", "origin", "main"]);
        std::fs::write(clone.join("c"), "3").unwrap();
        git_in(&clone, &["add", "-A"]);
        git_in(&clone, &["commit", "-qm", "local"]);
        let local = git_in(&clone, &["rev-parse", "HEAD"]);
        assert!(sync(&clone).is_err());
        assert_eq!(git_in(&clone, &["rev-parse", "HEAD"]), local);
    }

    #[test]
    fn sync_errors_without_origin() {
        let base = std::env::temp_dir().join(format!("kf-selfupd-noorigin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        git_in(&base, &["init", "-q", "-b", "main"]);
        assert!(sync(&base).is_err());
    }

    #[test]
    fn run_syncs_a_stale_clone_before_checking_manifests() {
        let (seed, clone, _) = fixture("run-stale");
        std::fs::create_dir_all(seed.join("rust").join("kf")).unwrap();
        std::fs::write(seed.join("rust").join("kf").join("Cargo.toml"), "").unwrap();
        git_in(&seed, &["add", "-A"]);
        git_in(&seed, &["commit", "-qm", "two"]);
        git_in(&seed, &["push", "-q", "origin", "main"]);
        let want = git_in(&seed, &["rev-parse", "HEAD"]);
        let (_, err, rc) = run(&[
            "--slug".into(),
            "kaizenflow-a".into(),
            "--repo".into(),
            clone.display().to_string(),
        ]);
        assert_eq!(rc, 1);
        assert!(err.contains("kf-search"), "{err}");
        assert_eq!(git_in(&clone, &["rev-parse", "HEAD"]), want);
    }
}

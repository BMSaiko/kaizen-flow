use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

const SLUG_PREFIX: &str = "kaizenflow-";
const CRATES: [&str; 1] = ["kf"];
const RELEASE_URL: &str = "https://github.com/BMSaiko/kaizen-flow/releases/latest/download";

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

pub(crate) fn asset_name(os: &str, arch: &str) -> Option<&'static str> {
    (os == "linux" && arch == "x86_64").then_some("kf-x86_64-unknown-linux-gnu")
}

fn from_release(explicit_repo: bool, env_repo: bool, default_exists: bool) -> bool {
    !explicit_repo && !env_repo && !default_exists
}

fn release_url() -> String {
    std::env::var("KAIZEN_FLOW_RELEASE_URL")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| RELEASE_URL.to_string())
}

fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let out = Command::new("curl")
        .args(["-fsSL", "--retry", "2", url])
        .output()
        .map_err(|e| format!("curl not runnable: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!(
            "download of {url} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn replace_binary(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let staged = target.with_extension(format!("new-{}", std::process::id()));
    let swapped = std::fs::write(&staged, bytes)
        .and_then(|()| make_executable(&staged))
        .and_then(|()| std::fs::rename(&staged, target));
    if swapped.is_err() {
        std::fs::remove_file(&staged).ok();
    }
    swapped
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> std::io::Result<()> {
    Ok(())
}

pub(crate) fn install_release(base_url: &str, asset: &str, target: &Path) -> Result<(), String> {
    let base = base_url.trim_end_matches('/');
    let binary = fetch(&format!("{base}/{asset}"))?;
    let listed = fetch(&format!("{base}/{asset}.sha256"))?;
    let listed = String::from_utf8_lossy(&listed);
    let expected = listed.split_whitespace().next().unwrap_or_default();
    if !expected.eq_ignore_ascii_case(&hex_sha256(&binary)) {
        return Err(format!("checksum mismatch for {asset}"));
    }
    replace_binary(target, &binary).map_err(|e| format!("cannot replace {}: {e}", target.display()))
}

fn update_from_release(dry_run: bool) -> (String, String, i32) {
    let fail = |e: String| (String::new(), format!("self-update: {e}\n"), 1);
    let Some(asset) = asset_name(std::env::consts::OS, std::env::consts::ARCH) else {
        return fail("no release binary for this platform".into());
    };
    let target = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return fail(format!("cannot locate the running binary: {e}")),
    };
    let url = release_url();
    if dry_run {
        return (
            format!(
                "self-update: would download {url}/{asset} to {}\n",
                target.display()
            ),
            String::new(),
            0,
        );
    }
    match install_release(&url, asset, &target) {
        Ok(()) => (
            format!("self-update: {} updated from {url}\n", target.display()),
            String::new(),
            0,
        ),
        Err(e) => fail(e),
    }
}

pub(crate) fn install_args(manifest_dir: &Path) -> Vec<String> {
    vec![
        "install".into(),
        "--path".into(),
        manifest_dir.display().to_string(),
        "--force".into(),
        "--locked".into(),
    ]
}

fn absolute(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}

fn refresh_home_links() -> String {
    let kf = std::env::var("KF_BIN")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "kf".into());
    match Command::new(kf)
        .args(["link", "--apply", "--home"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(o) => format!(
            "self-update: skills not refreshed: {}\n",
            String::from_utf8_lossy(&o.stderr).trim()
        ),
        Err(e) => format!("self-update: skills not refreshed: {e}\n"),
    }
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
            "--repo" => match it.next().filter(|v| !v.is_empty() && !v.starts_with('-')) {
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
    let env_repo = std::env::var_os("KAIZEN_FLOW_REPO").is_some_and(|v| !v.is_empty());
    if from_release(repo.is_some(), env_repo, default_repo().exists()) {
        return update_from_release(dry_run);
    }
    let repo = absolute(repo.unwrap_or_else(default_repo));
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
                "self-update: would sync {} to origin/main\n{lines}self-update: would run kf link --apply --home\n",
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
        format!(
            "self-update: kf installed from main@{head}\n{}",
            refresh_home_links()
        ),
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
    fn dry_run_plans_the_install() {
        let dir = kf_test::scratch(&format!("kf-su-dry-{}", std::process::id()));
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
        assert!(out.contains("kf link --apply --home"), "{out}");
    }

    #[test]
    fn relative_repo_becomes_absolute() {
        assert!(absolute(PathBuf::from(".")).is_absolute());
        assert_eq!(absolute(PathBuf::from("/r")), PathBuf::from("/r"));
    }

    #[test]
    fn rejects_empty_or_flag_like_repo() {
        assert_eq!(run(&["--repo".into(), String::new()]).2, 2);
        assert_eq!(run(&["--repo".into(), "--dry-run".into()]).2, 2);
    }

    #[test]
    fn rejects_unknown_flag() {
        assert_eq!(run(&["--x".into()]).2, 2);
    }

    #[test]
    fn asset_is_selected_only_for_linux_x86_64() {
        assert_eq!(
            asset_name("linux", "x86_64"),
            Some("kf-x86_64-unknown-linux-gnu")
        );
        assert_eq!(asset_name("macos", "x86_64"), None);
        assert_eq!(asset_name("linux", "aarch64"), None);
    }

    #[test]
    fn downloads_only_when_there_is_no_clone_and_none_was_asked_for() {
        assert!(from_release(false, false, false));
        assert!(!from_release(true, false, false));
        assert!(!from_release(false, true, false));
        assert!(!from_release(false, false, true));
    }

    fn release_fixture(name: &str, checksum: Option<&str>) -> (String, PathBuf) {
        let base = kf_test::scratch(&format!("kf-selfupd-rel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("assets")).unwrap();
        let asset = "kf-x86_64-unknown-linux-gnu";
        std::fs::write(base.join("assets").join(asset), "new binary").unwrap();
        let sum = checksum
            .map(str::to_string)
            .unwrap_or_else(|| hex_sha256(b"new binary"));
        std::fs::write(
            base.join("assets").join(format!("{asset}.sha256")),
            format!("{sum}  {asset}\n"),
        )
        .unwrap();
        let target = base.join("kf");
        std::fs::write(&target, "old binary").unwrap();
        (format!("file://{}", base.join("assets").display()), target)
    }

    #[test]
    fn release_download_replaces_the_binary_and_makes_it_executable() {
        use std::os::unix::fs::PermissionsExt;
        let (url, target) = release_fixture("ok", None);
        install_release(&url, "kf-x86_64-unknown-linux-gnu", &target).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new binary");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
    }

    #[test]
    fn release_checksum_mismatch_keeps_the_old_binary() {
        let (url, target) = release_fixture("bad", Some("00"));
        let err = install_release(&url, "kf-x86_64-unknown-linux-gnu", &target).unwrap_err();
        assert!(err.contains("checksum"), "{err}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old binary");
        assert_eq!(
            std::fs::read_dir(target.parent().unwrap()).unwrap().count(),
            2
        );
    }

    #[test]
    fn release_missing_asset_is_an_error() {
        let (url, target) = release_fixture("missing", None);
        assert!(install_release(&url, "nope", &target).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old binary");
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
        let base = kf_test::scratch(&format!("kf-selfupd-{name}-{}", std::process::id()));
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
        let base = kf_test::scratch(&format!("kf-selfupd-noorigin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        git_in(&base, &["init", "-q", "-b", "main"]);
        assert!(sync(&base).is_err());
    }

    #[test]
    fn run_syncs_a_stale_clone_before_checking_manifests() {
        let (seed, clone, _) = fixture("run-stale");
        std::fs::write(seed.join("marker"), "x").unwrap();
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
        assert!(err.contains("has no Cargo.toml"), "{err}");
        assert_eq!(git_in(&clone, &["rev-parse", "HEAD"]), want);
    }
}

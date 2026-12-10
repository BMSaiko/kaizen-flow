use std::path::{Path, PathBuf};

pub fn find_up(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|p| p.join("AGENTS.md").is_file() && p.join(".claude").is_dir())
        .map(Path::to_path_buf)
}

fn from_kf_root(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let p = PathBuf::from(value.filter(|v| !v.is_empty())?);
    p.is_dir().then_some(p)
}

pub fn kf_root() -> Option<PathBuf> {
    from_kf_root(std::env::var_os("KF_ROOT"))
}

pub fn git_toplevel(cwd: &Path) -> Option<PathBuf> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(cwd)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let top = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!top.is_empty()).then(|| PathBuf::from(top))
}

pub fn repo_root_at(cwd: &Path) -> Option<PathBuf> {
    from_kf_root(std::env::var_os("KF_ROOT"))
        .or_else(|| git_toplevel(cwd))
        .or_else(|| find_up(cwd))
}

pub fn repo_root() -> Option<PathBuf> {
    repo_root_at(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn vault_root() -> PathBuf {
    if let Ok(v) = std::env::var("KF_ROOT") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    find_up(&cwd).unwrap_or(cwd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kf_test::env_guard::{lock, KfRootGuard};

    fn lock_kf_root() -> std::sync::MutexGuard<'static, ()> {
        lock()
    }

    fn base_isolada() -> tempfile::TempDir {
        for cand in ["/tmp", "/var/tmp"] {
            let p = Path::new(cand);
            if !p.is_dir() {
                continue;
            }
            if git_toplevel(p).is_some() {
                continue;
            }
            if p.ancestors().any(|a| a.join("AGENTS.md").is_file() && a.join(".claude").is_dir())
            {
                continue;
            }
            return tempfile::tempdir_in(p).unwrap();
        }
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn kf_root_only_accepts_an_existing_directory() {
        let base = std::env::temp_dir().join(format!("kf-kf-root-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        assert_eq!(from_kf_root(None), None);
        assert_eq!(from_kf_root(Some(std::ffi::OsString::new())), None);
        assert_eq!(from_kf_root(Some(base.join("nope").into())), None);
        assert_eq!(from_kf_root(Some(base.clone().into())), Some(base.clone()));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn git_toplevel_resolves_a_git_repo_and_fails_elsewhere() {
        let _guard = lock_kf_root();
        let repo = tempfile::tempdir().unwrap();
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(repo.path())
            .status()
            .unwrap();
        assert_eq!(git_toplevel(repo.path()), Some(repo.path().to_path_buf()));
        let plain = tempfile::tempdir().unwrap();
        assert_eq!(git_toplevel(plain.path()), None);
    }

    #[test]
    fn repo_root_prefers_kf_root_over_git_and_marker() {
        let _guard = lock_kf_root();
        let base = tempfile::tempdir().unwrap();
        let _kf = KfRootGuard::set(base.path());
        assert_eq!(repo_root(), Some(base.path().to_path_buf()));
    }

    #[test]
    fn repo_root_falls_back_to_the_marker_outside_git() {
        let _guard = lock_kf_root();
        let _kf = KfRootGuard::remove();
        let base = base_isolada();
        std::fs::write(base.path().join("AGENTS.md"), "x").unwrap();
        std::fs::create_dir(base.path().join(".claude")).unwrap();
        assert_eq!(repo_root_at(base.path()), Some(base.path().to_path_buf()));
    }

    #[test]
    fn finds_root_from_nested_dir() {
        let base = std::env::temp_dir().join(format!("kf-root-{}", std::process::id()));
        let nested = base.join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(base.join(".claude")).unwrap();
        std::fs::write(base.join("AGENTS.md"), "x").unwrap();
        assert_eq!(find_up(&nested), Some(base.clone()));
        assert_eq!(find_up(Path::new("/")), None);
        std::fs::remove_dir_all(&base).unwrap();
    }
}

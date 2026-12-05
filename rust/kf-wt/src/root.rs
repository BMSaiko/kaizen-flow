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

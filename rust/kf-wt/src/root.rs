use std::path::{Path, PathBuf};

pub fn find_up(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|p| p.join("AGENTS.md").is_file() && p.join(".claude").is_dir())
        .map(Path::to_path_buf)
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

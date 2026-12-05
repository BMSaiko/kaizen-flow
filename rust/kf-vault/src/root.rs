use std::path::{Path, PathBuf};

pub fn kf_root() -> Option<PathBuf> {
    let v = std::env::var_os("KF_ROOT").filter(|v| !v.is_empty())?;
    let p = PathBuf::from(v);
    p.is_dir().then_some(p)
}

/// Raiz do checkout do vault: `KF_ROOT`, senão subindo a partir do cwd, senão o cwd.
pub fn vault_root() -> PathBuf {
    if let Ok(v) = std::env::var("KF_ROOT") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut dir = Some(cwd.as_path());
        while let Some(p) = dir {
            if p.join("AGENTS.md").is_file() && p.join(".claude").is_dir() {
                return p.to_path_buf();
            }
            dir = p.parent();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// `Path.read_text(encoding="utf-8")`: UTF-8 com `\r\n` e `\r` convertidos a `\n`.
pub fn read_text_lf(path: &Path) -> std::io::Result<String> {
    let raw = std::fs::read(path)?;
    let s = String::from_utf8_lossy(&raw).into_owned();
    Ok(s.replace("\r\n", "\n").replace('\r', "\n"))
}

/// `Path(root).join(rel)` com a raiz `"."` a desaparecer (como no pathlib).
pub fn full(root: &Path, rel: &str) -> PathBuf {
    if root == Path::new(".") {
        PathBuf::from(rel)
    } else {
        root.join(rel)
    }
}

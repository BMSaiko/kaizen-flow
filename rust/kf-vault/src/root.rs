//! Raiz do vault e leitura de ficheiros como o Python (UTF-8 com newlines universais).

use std::path::{Path, PathBuf};

/// Raiz do checkout do vault: `KF_ROOT`, senão subindo a partir do executável, senão o cwd.
pub fn vault_root() -> PathBuf {
    if let Ok(v) = std::env::var("KF_ROOT") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.as_path();
        while let Some(p) = dir.parent() {
            if p.join("AGENTS.md").is_file() && p.join("scripts").is_dir() {
                return p.to_path_buf();
            }
            dir = p;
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

use std::path::{Path, PathBuf};

pub fn kf_root() -> Option<PathBuf> {
    let v = std::env::var_os("KF_ROOT").filter(|v| !v.is_empty())?;
    let p = PathBuf::from(v);
    p.is_dir().then_some(p)
}

/// Raiz do checkout do vault: delega na canonica `kf_wt::root::vault_root`
/// (`KF_ROOT` → git toplevel do cwd sem canonicalizar symlinks → `find_up` → cwd).
pub fn vault_root() -> PathBuf {
    kf_wt::root::vault_root()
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

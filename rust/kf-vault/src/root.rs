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

/// `Path(root).join(rel)` com a raiz `"."` a desaparecer (como no pathlib).
pub fn full(root: &Path, rel: &str) -> PathBuf {
    if root == Path::new(".") {
        PathBuf::from(rel)
    } else {
        root.join(rel)
    }
}

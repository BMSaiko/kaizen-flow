use std::path::PathBuf;

pub fn vault_root() -> PathBuf {
    if let Ok(v) = std::env::var("KF_ROOT") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

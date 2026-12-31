#![cfg(test)]
use std::fs;
use std::path::Path;

pub(crate) fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

pub(crate) fn write_script(dir: &Path, name: &str, body: &str) -> String {
    let path = dir.join(name);
    let guard = "[ -n \"$KF_PROBE\" ] && exit 0";
    let guarded = match body.split_once('\n') {
        Some((head, rest)) if head.starts_with("#!") => {
            format!("{head}\n{guard}\n{rest}")
        }
        _ => format!("{guard}\n{body}"),
    };
    fs::write(&path, guarded).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    kf_test::wait_until_executable(&path);
    path.to_str().unwrap().to_string()
}

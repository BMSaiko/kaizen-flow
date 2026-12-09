#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::process::Command;

pub fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

pub fn write_script(dir: &Path, name: &str, body: &str) -> String {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    wait_until_executable(&path);
    path.to_str().unwrap().to_string()
}

fn wait_until_executable(path: &Path) {
    for _ in 0..200 {
        match Command::new(path).output() {
            Ok(_) => return,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => panic!("{}: {e}", path.display()),
        }
    }
    panic!("{}: still busy after 200 tries", path.display());
}

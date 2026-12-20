use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;

const ROOT_PREFIX: &str = "kf-test-";

static COUNTER: AtomicUsize = AtomicUsize::new(0);
static INIT: Once = Once::new();

fn root_of(pid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("{ROOT_PREFIX}{pid}"))
}

extern "C" fn cleanup() {
    let _ = fs::remove_dir_all(root_of(std::process::id()));
}

fn pid_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

pub fn prune_dead_roots(base: &Path) -> usize {
    let Ok(rd) = fs::read_dir(base) else { return 0 };
    let mut removed = 0;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(pid) = name
            .strip_prefix(ROOT_PREFIX)
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if !pid_alive(pid) && fs::remove_dir_all(e.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

pub fn scratch(tag: &str) -> PathBuf {
    INIT.call_once(|| {
        prune_dead_roots(&std::env::temp_dir());
        unsafe {
            libc::atexit(cleanup);
        }
    });
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = root_of(std::process::id()).join(format!("{tag}-{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

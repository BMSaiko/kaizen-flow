use crate::sp_journal::on_interrupt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static TARGET: OnceLock<(PathBuf, String)> = OnceLock::new();

#[cfg(unix)]
mod platform {
    use super::*;

    type SigSet = [u64; 16];

    extern "C" {
        fn sigemptyset(set: *mut SigSet) -> i32;
        fn sigaddset(set: *mut SigSet, signal: i32) -> i32;
        fn pthread_sigmask(how: i32, set: *const SigSet, old: *mut SigSet) -> i32;
        fn sigwait(set: *const SigSet, signal: *mut i32) -> i32;
    }

    #[cfg(target_os = "macos")]
    const SIG_BLOCK: i32 = 1;
    #[cfg(not(target_os = "macos"))]
    const SIG_BLOCK: i32 = 0;

    const SIGNALS: [i32; 3] = [1, 2, 15];

    pub fn install(root: &Path, slug: &str) -> bool {
        if TARGET.set((root.to_path_buf(), slug.to_string())).is_err() {
            return false;
        }
        let mut set: SigSet = [0; 16];
        unsafe {
            sigemptyset(&mut set);
            for signal in SIGNALS {
                sigaddset(&mut set, signal);
            }
            if pthread_sigmask(SIG_BLOCK, &set, std::ptr::null_mut()) != 0 {
                return false;
            }
        }
        std::thread::spawn(move || {
            let mut received = 0;
            let rc = unsafe { sigwait(&set, &mut received) };
            if rc == 0 {
                if let Some((root, slug)) = TARGET.get() {
                    on_interrupt(root, slug);
                }
                std::process::exit(128 + received);
            }
        });
        true
    }
}

#[cfg(windows)]
mod platform {
    use super::*;

    type Handler = unsafe extern "system" fn(u32) -> i32;

    extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<Handler>, add: i32) -> i32;
    }

    unsafe extern "system" fn handler(ctrl_type: u32) -> i32 {
        if matches!(ctrl_type, 2 | 5 | 6) {
            if let Some((root, slug)) = TARGET.get() {
                on_interrupt(root, slug);
            }
        }
        0
    }

    pub fn install(root: &Path, slug: &str) -> bool {
        if TARGET.set((root.to_path_buf(), slug.to_string())).is_err() {
            return false;
        }
        unsafe { SetConsoleCtrlHandler(Some(handler), 1) != 0 }
    }
}

pub fn install(root: &Path, slug: &str) -> bool {
    platform::install(root, slug)
}

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helper crate: a panic is how a test fails"
)]
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

pub mod env_guard;
pub mod scratch;

pub use scratch::scratch;

pub const PREFIX: &str = "pytest-";
pub const ENV_BASETEMP: &str = "KF_PYTEST_BASETEMP";

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_sigint(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

pub(crate) fn install_sigint_handler() {
    unsafe {
        // auditar: ok signal(2) exige chamada unsafe a FFI; pré-existente em main, fora do âmbito deste SP
        libc::signal(libc::SIGINT, on_sigint as *const () as libc::sighandler_t);
    }
}

pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

/// Barreira ETXTBSY: após escrever+chmod de um script falso, executar até deixar
/// de estar «Text file busy» (raça write+execve com inode reciclado). A sonda
/// corre com KF_PROBE=1: os scripts falsos devem começar com
/// `[ -n "$KF_PROBE" ] && exit 0` para a sonda não somar execuções aos
/// contadores de invocação dos testes.
pub fn wait_until_executable(path: &Path) {
    for _ in 0..200 {
        let probe = Command::new(path).env("KF_PROBE", "1").output();
        match probe {
            Ok(_) => return,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => panic!("{}: {e}", path.display()),
        }
    }
    panic!("{}: still busy after 200 tries", path.display());
}

/// Raiz do repo kaizen-flow (package.json presente); `None` fora dele (equivale ao
/// `pytestmark skipif` dos `.py` de paridade, que só correm no layout do repo).
pub fn layout_kaizen_flow() -> Option<PathBuf> {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)?;
    if raiz.join("package.json").is_file() {
        Some(raiz.to_path_buf())
    } else {
        None
    }
}

pub fn cache_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join(".cache")
}

pub(crate) fn slug_for(root: &Path) -> String {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let clean = clean.trim_matches('-').to_string();
    if clean.is_empty() {
        "vault".to_string()
    } else {
        clean
    }
}

pub(crate) fn is_safe_target(parent: &Path, target: &Path) -> bool {
    target.parent() == Some(parent)
        && target
            .file_name()
            .map(|n| n.to_string_lossy().starts_with(PREFIX))
            .unwrap_or(false)
}

pub(crate) struct Basetemp {
    parent: PathBuf,
    path: PathBuf,
    keep: bool,
}

impl Basetemp {
    pub(crate) fn create(parent: &Path, slug: &str, keep: bool) -> std::io::Result<Basetemp> {
        let path = parent.join(format!("{PREFIX}{slug}-{}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(Basetemp {
            parent: parent.to_path_buf(),
            path,
            keep,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn exists(&self) -> bool {
        self.path.exists()
    }
}

impl Drop for Basetemp {
    fn drop(&mut self) {
        if self.keep || !is_safe_target(&self.parent, &self.path) {
            return;
        }
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub struct Options {
    pub mode: String,
    pub keep: bool,
    pub extra: Vec<String>,
}

pub fn parse(args: &[String]) -> Result<Options, String> {
    let mut mode = "fast".to_string();
    let mut keep = false;
    let mut extra = Vec::new();
    let mut seen_mode = false;
    let mut iter = args.iter();
    while let Some(a) = iter.next() {
        match a.as_str() {
            "--keep-basetemp" => keep = true,
            "--" => {
                extra.extend(iter.by_ref().cloned());
                break;
            }
            "fast" | "full" if !seen_mode => {
                mode = a.clone();
                seen_mode = true;
            }
            other => return Err(format!("kf test: unexpected argument: {other}")),
        }
    }
    Ok(Options { mode, keep, extra })
}

pub fn run_in(
    parent: &Path,
    slug: &str,
    keep: bool,
    runner: impl FnOnce(&Path) -> i32,
) -> (i32, Option<PathBuf>) {
    let base = match Basetemp::create(parent, slug, keep) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("kf test: cannot create basetemp: {e}");
            return (2, None);
        }
    };
    let rc = runner(base.path());
    let kept = if keep && base.exists() {
        Some(base.path().to_path_buf())
    } else {
        None
    };
    (rc, kept)
}

fn native_marker(root: &Path) -> PathBuf {
    root.join("rust")
        .join("sb")
        .join("src")
        .join("test_fast.rs")
}

pub(crate) fn find_root(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(p) = dir {
        if p.join("scripts").join("test-fast.py").is_file() || native_marker(p).is_file() {
            return Some(p.to_path_buf());
        }
        dir = p.parent();
    }
    None
}

pub(crate) fn apply_env(cmd: &mut Command, base: &Path) {
    cmd.env(ENV_BASETEMP, base).env("TMPDIR", base);
}

pub fn run(args: &[String]) -> i32 {
    let opts = match parse(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let start = std::env::var("KF_ROOT")
        .map(PathBuf::from)
        .or_else(|_| std::env::current_dir())
        .unwrap_or_else(|_| PathBuf::from("."));
    let Some(root) = find_root(&start) else {
        eprintln!(
            "kf test: test-fast entry point not found from {}",
            start.display()
        );
        return 2;
    };
    install_sigint_handler();
    let parent = cache_dir();
    if fs::create_dir_all(&parent).is_err() {
        eprintln!("kf test: cannot create {}", parent.display());
        return 2;
    }
    let (rc, kept) = run_in(&parent, &slug_for(&root), opts.keep, |base| {
        let script = root.join("scripts").join("test-fast.py");
        let mut cmd = if script.is_file() {
            let python = std::env::var("KF_PYTHON").unwrap_or_else(|_| "python".to_string());
            let mut c = Command::new(python);
            c.arg("-I").arg(&script);
            c
        } else {
            let mut c = Command::new("sb");
            c.arg("test-fast");
            c
        };
        apply_env(&mut cmd, base);
        let status = cmd
            .arg(&opts.mode)
            .args(&opts.extra)
            .current_dir(&root)
            .status();
        match status {
            Ok(s) => s.code().unwrap_or(if interrupted() { 130 } else { 1 }),
            Err(e) => {
                eprintln!("kf test: cannot run test-fast.py: {e}");
                2
            }
        }
    });
    if let Some(p) = kept {
        println!("basetemp kept: {}", p.display());
    }
    rc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn find_root_accepts_the_native_marker() {
        let tmp = tempfile::tempdir().unwrap();
        let marker = native_marker(tmp.path());
        fs::create_dir_all(marker.parent().unwrap()).unwrap();
        fs::write(&marker, b"").unwrap();
        let nested = tmp.path().join("a").join("b");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_root(&nested).unwrap(), tmp.path());
    }

    #[test]
    fn cleans_up_after_success() {
        let tmp = tempfile::tempdir().unwrap();
        let mut seen = PathBuf::new();
        let (rc, kept) = run_in(tmp.path(), "vault", false, |b| {
            seen = b.to_path_buf();
            fs::write(b.join("big.bin"), b"x").unwrap();
            0
        });
        assert_eq!(rc, 0);
        assert!(kept.is_none());
        assert!(!seen.exists());
    }

    #[test]
    fn cleans_up_after_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let mut seen = PathBuf::new();
        let (rc, _) = run_in(tmp.path(), "vault", false, |b| {
            seen = b.to_path_buf();
            1
        });
        assert_eq!(rc, 1);
        assert!(!seen.exists());
    }

    #[test]
    fn cleans_up_after_panic() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().to_path_buf();
        let result = std::panic::catch_unwind(|| {
            run_in(&parent, "vault", false, |_| panic!("boom"));
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
    }

    #[test]
    fn keep_preserves_and_reports() {
        let tmp = tempfile::tempdir().unwrap();
        let (rc, kept) = run_in(tmp.path(), "vault", true, |_| 0);
        assert_eq!(rc, 0);
        let kept = kept.unwrap();
        assert!(kept.exists());
        assert!(kept
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with(PREFIX));
    }

    #[test]
    fn passes_unique_path_with_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let mut name = String::new();
        run_in(tmp.path(), "vault", false, |b| {
            name = b.file_name().unwrap().to_string_lossy().into_owned();
            0
        });
        assert!(name.starts_with("pytest-vault-"));
    }

    #[test]
    fn refuses_targets_outside_prefix_or_parent() {
        let parent = Path::new("/home/x/.cache");
        assert!(is_safe_target(parent, &parent.join("pytest-vault-1")));
        assert!(!is_safe_target(parent, &parent.join("uv")));
        assert!(!is_safe_target(parent, Path::new("/home/x/pytest-vault-1")));
        assert!(!is_safe_target(
            parent,
            &parent.join("a").join("pytest-vault-1")
        ));
        assert!(!is_safe_target(parent, parent));
    }

    #[test]
    fn slug_is_sanitised() {
        assert_eq!(slug_for(Path::new("/a/Second Brain")), "second-brain");
        assert_eq!(slug_for(Path::new("/")), "vault");
    }

    #[test]
    fn parses_modes_flags_and_extra() {
        let o = parse(&args(&["full", "--keep-basetemp", "--", "-k", "x"])).unwrap();
        assert_eq!(o.mode, "full");
        assert!(o.keep);
        assert_eq!(o.extra, args(&["-k", "x"]));
        assert_eq!(parse(&[]).unwrap().mode, "fast");
        assert!(parse(&args(&["bogus"])).is_err());
    }

    #[test]
    fn child_temp_dir_points_to_basetemp() {
        let base = scratch("apply-env");
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "printf %s \"$TMPDIR\""]);
        apply_env(&mut cmd, &base);
        let out = cmd.output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), base.to_string_lossy());
    }
}

pub fn git_command() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_AUTHOR_NAME", "kf-test")
        .env("GIT_AUTHOR_EMAIL", "kf-test@example.invalid")
        .env("GIT_COMMITTER_NAME", "kf-test")
        .env("GIT_COMMITTER_EMAIL", "kf-test@example.invalid");
    command
}

pub fn git_command_in(dir: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = git_command();
    command.arg("-C").arg(dir);
    command
}

pub fn git(dir: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> String {
    let out = git_command_in(dir)
        .args(args)
        .output()
        .expect("git did not start");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[cfg(test)]
mod git_tests {
    use super::*;

    #[test]
    fn git_returns_untrimmed_output_with_the_helper_identity() {
        let dir = scratch("kf-test-git");
        git(&dir, &["init", "-q"]);
        git(&dir, &["commit", "-q", "--allow-empty", "-m", "c"]);
        assert_eq!(git(&dir, &["log", "-1", "--format=%an"]), "kf-test\n");
    }

    #[test]
    #[should_panic(expected = "no-such-subcommand")]
    fn git_panics_with_stderr_on_failure() {
        let dir = scratch("kf-test-git-fail");
        git(&dir, &["no-such-subcommand"]);
    }
}

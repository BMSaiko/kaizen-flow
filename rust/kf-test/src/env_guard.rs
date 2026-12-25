//! Guards de ambiente partilhados pelos testes que mudam cwd ou `KF_ROOT`.
//!
//! `cargo test` corre os testes de um crate em paralelo e os de crates diferentes
//! em processos separados; qualquer teste que faça `set_current_dir` ou toque em
//! `KF_ROOT` tem de segurar `lock()` para serializar com os restantes.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

static LOCK: OnceLock<Mutex<()>> = OnceLock::new();

thread_local! {
    static LOCK_HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub struct EnvLock {
    _inner: MutexGuard<'static, ()>,
}

impl Drop for EnvLock {
    fn drop(&mut self) {
        LOCK_HELD.set(false);
    }
}

#[track_caller]
pub fn lock() -> EnvLock {
    assert!(
        !LOCK_HELD.get(),
        "env_guard: this thread already holds the test lock (lock() or CentralRoot); drop it first"
    );
    let inner = LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    LOCK_HELD.set(true);
    EnvLock { _inner: inner }
}

pub struct CwdGuard {
    prev: PathBuf,
}

impl CwdGuard {
    pub fn new(path: &Path) -> Self {
        let prev = env::current_dir().expect("cwd anterior");
        env::set_current_dir(path).expect("set_current_dir");
        CwdGuard { prev }
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        let _ = env::set_current_dir(&self.prev);
    }
}

pub struct KfRootGuard {
    prev: Option<std::ffi::OsString>,
}

impl KfRootGuard {
    pub fn set(path: &Path) -> Self {
        let prev = env::var_os("KF_ROOT");
        env::set_var("KF_ROOT", path);
        KfRootGuard { prev }
    }

    pub fn remove() -> Self {
        let prev = env::var_os("KF_ROOT");
        env::remove_var("KF_ROOT");
        KfRootGuard { prev }
    }
}

impl Drop for KfRootGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => env::set_var("KF_ROOT", v),
            None => env::remove_var("KF_ROOT"),
        }
    }
}

pub struct SpRootGuard {
    prev: Option<std::ffi::OsString>,
}

impl SpRootGuard {
    /// Aponta `KF_SP_ROOT` para um diretório vazio e inexistente, isolando a central real.
    pub fn at(path: &Path) -> Self {
        let prev = env::var_os("KF_SP_ROOT");
        env::set_var("KF_SP_ROOT", path);
        SpRootGuard { prev }
    }

    pub fn empty() -> Self {
        let prev = env::var_os("KF_SP_ROOT");
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = env::temp_dir().join(format!(
            "kf-sp-root-vazio-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        env::set_var("KF_SP_ROOT", &path);
        SpRootGuard { prev }
    }
}

impl Drop for SpRootGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => env::set_var("KF_SP_ROOT", v),
            None => env::remove_var("KF_SP_ROOT"),
        }
    }
}

/// Define uma variável de ambiente e repõe o valor anterior (ou remove-a) no Drop.
pub struct EnvGuard {
    key: &'static str,
    prev: Option<std::ffi::OsString>,
}

impl EnvGuard {
    pub fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        let prev = env::var_os(key);
        env::set_var(key, value);
        EnvGuard { key, prev }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => env::set_var(self.key, v),
            None => env::remove_var(self.key),
        }
    }
}

pub struct CentralRoot {
    path: PathBuf,
    _sp: SpRootGuard,
    _lock: EnvLock,
}

impl CentralRoot {
    #[track_caller]
    pub fn new(name: &str) -> Self {
        let lock = lock();
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = env::temp_dir().join(format!(
            "kf-central-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create central root");
        let prev = env::var_os("KF_SP_ROOT");
        env::set_var("KF_SP_ROOT", &path);
        CentralRoot {
            path,
            _sp: SpRootGuard { prev },
            _lock: lock,
        }
    }
}

impl std::ops::Deref for CentralRoot {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.path
    }
}

impl AsRef<Path> for CentralRoot {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for CentralRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Base de tempdirs fora de qualquer repo git e sem marcador do repo acima
/// (`/tmp` → `/var/tmp`); `None` se nenhuma candidata servir.
pub fn base_isolada() -> Option<PathBuf> {
    base_isolada_em(&[Path::new("/tmp"), Path::new("/var/tmp")])
}

/// Como `base_isolada` mas com a lista de candidatas explícita (testável).
pub(crate) fn base_isolada_em(candidatas: &[&Path]) -> Option<PathBuf> {
    for &p in candidatas {
        if !p.is_dir() {
            continue;
        }
        let em_repo = std::process::Command::new("git")
            .args(["rev-parse", "--show-toplevel"])
            .current_dir(p)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if em_repo {
            continue;
        }
        if p.ancestors()
            .any(|a| a.join("AGENTS.md").is_file() && a.join(".claude").is_dir())
        {
            continue;
        }
        return Some(p.to_path_buf());
    }
    None
}

/// Tempdir numa base isolada; falha com mensagem explícita se nenhuma
/// candidata (/tmp, /var/tmp) servir — sem fallback silencioso.
pub fn tempdir_isolada() -> tempfile::TempDir {
    let base = base_isolada()
        .expect("tempdir_isolada: nenhuma base isolada (/tmp, /var/tmp) fora de repo git e sem marcador acima");
    tempfile::tempdir_in(base).expect("tempdir na base isolada")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn cwd_guard_restores_the_previous_directory() {
        let _g = lock();
        let tmp = tempfile::tempdir().unwrap();
        let before = env::current_dir().unwrap();
        {
            let _c = CwdGuard::new(tmp.path());
            assert_eq!(env::current_dir().unwrap(), tmp.path());
        }
        assert_eq!(env::current_dir().unwrap(), before);
    }

    #[test]
    fn kf_root_guard_restores_the_previous_value() {
        let _g = lock();
        let tmp = tempfile::tempdir().unwrap();
        env::remove_var("KF_ROOT");
        {
            let _k = KfRootGuard::set(tmp.path());
            assert_eq!(
                env::var_os("KF_ROOT"),
                Some(tmp.path().as_os_str().to_owned())
            );
        }
        assert_eq!(env::var_os("KF_ROOT"), None);
        env::set_var("KF_ROOT", "/tmp/valor-x");
        {
            let _k = KfRootGuard::remove();
            assert_eq!(env::var_os("KF_ROOT"), None);
        }
        assert_eq!(
            env::var_os("KF_ROOT"),
            Some(std::ffi::OsString::from("/tmp/valor-x"))
        );
        env::remove_var("KF_ROOT");
    }

    #[test]
    fn env_guard_restores_the_previous_value() {
        let _g = lock();
        env::remove_var("KF_ENV_GUARD_TEST");
        {
            let _e = EnvGuard::set("KF_ENV_GUARD_TEST", "/tmp/a");
            assert_eq!(
                env::var_os("KF_ENV_GUARD_TEST"),
                Some(std::ffi::OsString::from("/tmp/a"))
            );
        }
        assert_eq!(env::var_os("KF_ENV_GUARD_TEST"), None);
        env::set_var("KF_ENV_GUARD_TEST", "/tmp/b");
        {
            let _e = EnvGuard::set("KF_ENV_GUARD_TEST", "/tmp/c");
            assert_eq!(
                env::var_os("KF_ENV_GUARD_TEST"),
                Some(std::ffi::OsString::from("/tmp/c"))
            );
        }
        assert_eq!(
            env::var_os("KF_ENV_GUARD_TEST"),
            Some(std::ffi::OsString::from("/tmp/b"))
        );
        env::remove_var("KF_ENV_GUARD_TEST");
    }

    #[test]
    fn lock_serializes_between_threads() {
        let a = lock();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = std::sync::Arc::clone(&done);
        let t = std::thread::spawn(move || {
            let _g = lock();
            d.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!done.load(std::sync::atomic::Ordering::SeqCst));
        drop(a);
        t.join().unwrap();
        assert!(done.load(std::sync::atomic::Ordering::SeqCst));
        let _c = lock();
    }

    fn repo_git(dir: &Path) {
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .expect("git init");
    }

    #[test]
    fn base_isolada_salta_candidato_nao_diretorio() {
        let tmp = tempfile::tempdir().unwrap();
        let ficheiro = tmp.path().join("nao-e-dir");
        fs::write(&ficheiro, "x").unwrap();
        let boa = tempfile::tempdir().unwrap();
        let out = base_isolada_em(&[&ficheiro, boa.path()]);
        assert_eq!(out.as_deref(), Some(boa.path()));
    }

    #[test]
    fn base_isolada_salta_candidato_em_repo_git() {
        let repo = tempfile::tempdir().unwrap();
        repo_git(repo.path());
        let boa = tempfile::tempdir().unwrap();
        let out = base_isolada_em(&[repo.path(), boa.path()]);
        assert_eq!(out.as_deref(), Some(boa.path()));
    }

    #[test]
    fn base_isolada_salta_candidato_com_marcador() {
        let marcado = tempfile::tempdir().unwrap();
        fs::write(marcado.path().join("AGENTS.md"), "x").unwrap();
        fs::create_dir(marcado.path().join(".claude")).unwrap();
        let boa = tempfile::tempdir().unwrap();
        let out = base_isolada_em(&[marcado.path(), boa.path()]);
        assert_eq!(out.as_deref(), Some(boa.path()));
    }

    #[test]
    fn base_isolada_devolve_none_sem_candidata_valida() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        repo_git(a.path());
        repo_git(b.path());
        assert_eq!(base_isolada_em(&[a.path(), b.path()]), None);
    }
}

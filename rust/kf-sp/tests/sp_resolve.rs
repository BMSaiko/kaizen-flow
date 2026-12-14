use kf_sp::sp_resolve::{resolve_ref, Resolved};
use std::path::{Path, PathBuf};

struct Env {
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl Env {
    fn new() -> Self {
        Self {
            _lock: kf_test::env_guard::lock(),
        }
    }
}

struct Fixtures {
    _env: Env,
    vault: PathBuf,
    sp_root: PathBuf,
    code_root: PathBuf,
    _tmp_vault: tempfile::TempDir,
    _tmp_sp_root: tempfile::TempDir,
    _tmp_code: tempfile::TempDir,
}

fn sp_md(slug: &str, extra: &str) -> String {
    format!(
        "---\nstatus: TODO\nslug: {slug}\npriority: P2\n{extra}---\n# SP\n"
    )
}

fn write_sp(path: &Path, slug: &str, extra: &str, status: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let body = sp_md(slug, extra).replace("status: TODO", &format!("status: {status}"));
    std::fs::write(path, body).unwrap();
}

fn fixtures() -> Fixtures {
    let env = Env::new();
    let vault = tempfile::tempdir().unwrap();
    let sp_root = tempfile::tempdir().unwrap();
    let code = tempfile::tempdir().unwrap();
    std::env::set_var("KF_SP_ROOT", sp_root.path());
    std::env::set_var("SB_CODE_ROOT", code.path());
    Fixtures {
        _env: env,
        vault: vault.path().to_path_buf(),
        sp_root: sp_root.path().to_path_buf(),
        code_root: code.path().to_path_buf(),
        _tmp_vault: vault,
        _tmp_sp_root: sp_root,
        _tmp_code: code,
    }
}

fn vault_sp_dir(f: &Fixtures, project: &str, state: &str) -> PathBuf {
    f.vault
        .join("knowledge/projects/heimdall")
        .join(project)
        .join("sp")
        .join(state)
}

fn central_sp_dir(f: &Fixtures, project: &str, state: &str) -> PathBuf {
    f.sp_root.join(project).join(state)
}

#[test]
fn slug_no_vault_resolve_para_ficheiro_e_repo_do_vault() {
    let f = fixtures();
    let slug = "atlas-coisa-2026-12-14";
    let path = vault_sp_dir(&f, "atlas", "TODO").join(format!("{slug}.md"));
    write_sp(&path, slug, "", "TODO");

    let r: Resolved = resolve_ref(&f.vault, slug).unwrap();
    assert_eq!(r.slug, slug);
    assert_eq!(r.path, path);
    assert_eq!(r.status, "TODO");
    assert_eq!(r.repo_root, f.vault);
    assert!(!r.via_stub);
}

#[test]
fn slug_na_pasta_central_resolve_para_repo_de_codigo() {
    let f = fixtures();
    let slug = "study-migrado-2026-12-14";
    let path = central_sp_dir(&f, "study", "Doing").join(format!("{slug}.md"));
    write_sp(&path, slug, "", "Doing");

    let r = resolve_ref(&f.vault, slug).unwrap();
    assert_eq!(r.path, path);
    assert_eq!(r.status, "Doing");
    assert_eq!(r.repo_root, f.code_root.join("study"));
    assert!(!r.via_stub);
}

#[test]
fn slug_via_stub_segue_para_ficheiro_real() {
    let f = fixtures();
    let slug = "spboard-central-2026-12-14";
    let real = central_sp_dir(&f, "spboard", "TODO").join(format!("{slug}.md"));
    write_sp(&real, slug, "", "TODO");
    let stub = vault_sp_dir(&f, "spboard", "TODO").join(format!("{slug}.md"));
    write_sp(&stub, slug, "repo: spboard\n", "TODO");

    let r = resolve_ref(&f.vault, slug).unwrap();
    assert_eq!(r.path, real);
    assert!(r.via_stub);
    assert_eq!(r.repo_root, f.code_root.join("spboard"));
}

#[test]
fn slug_duplicado_da_erro_com_os_dois_caminhos() {
    let f = fixtures();
    let slug = "duplicado-2026-12-14";
    let in_vault = vault_sp_dir(&f, "atlas", "TODO").join(format!("{slug}.md"));
    write_sp(&in_vault, slug, "", "TODO");
    let in_central = central_sp_dir(&f, "atlas", "TODO").join(format!("{slug}.md"));
    write_sp(&in_central, slug, "", "TODO");

    let err = resolve_ref(&f.vault, slug).unwrap_err();
    assert!(err.contains(&in_vault.display().to_string()), "{err}");
    assert!(err.contains(&in_central.display().to_string()), "{err}");
}

#[test]
fn slug_inexistente_da_erro_claro_sem_panic() {
    let f = fixtures();
    let err = resolve_ref(&f.vault, "nao-existe-2026-12-14").unwrap_err();
    assert!(err.contains("nao-existe-2026-12-14"), "{err}");
}

#[test]
fn worktree_com_symlinks_resolve_sem_loop() {
    let f = fixtures();
    let slug = "symlink-2026-12-14";
    let sp_dir = vault_sp_dir(&f, "atlas", "TODO");
    write_sp(&sp_dir.join(format!("{slug}.md")), slug, "", "TODO");
    std::os::unix::fs::symlink(&sp_dir, sp_dir.join("loop")).unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), sp_dir.join("fora")).unwrap();

    let r = resolve_ref(&f.vault, slug).unwrap();
    assert_eq!(r.path, sp_dir.join(format!("{slug}.md")));

    let wt = tempfile::tempdir().unwrap();
    let wt_link = wt.path().join("vault");
    std::os::unix::fs::symlink(&f.vault, &wt_link).unwrap();
    let r2 = resolve_ref(&wt_link, slug).unwrap();
    assert_eq!(r2.slug, slug);
}
#![cfg(test)]
use kf_sp::sp_find;
use std::path::{Path, PathBuf};

struct Env {
    _lock: kf_test::env_guard::EnvLock,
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

fn sp_md(slug: &str, extra: &str, status: &str) -> String {
    format!("---\nstatus: {status}\nslug: {slug}\npriority: P2\n{extra}---\n# SP\n")
}

fn write_sp(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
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

fn central_sp_dir(f: &Fixtures, project: &str, state: &str) -> PathBuf {
    f.sp_root.join(project).join(state)
}

#[test]
fn locate_encontra_sp_na_pasta_central() {
    let f = fixtures();
    let slug = "atlas-coisa-2026-12-14";
    let real = central_sp_dir(&f, "atlas", "Doing").join(format!("{slug}.md"));
    write_sp(&real, &sp_md(slug, "", "Doing"));

    let loc = sp_find::locate(&f.vault, slug);
    assert_eq!(loc.sps.len(), 1, "SP central não encontrado por locate");
    assert_eq!(loc.sps[0].path, real);
    assert_eq!(loc.sps[0].status, "Doing");
}

#[test]
fn locate_stub_devolve_ficheiro_real() {
    let f = fixtures();
    let slug = "atlas-coisa-2026-12-14";
    let real = central_sp_dir(&f, "atlas", "Doing").join(format!("{slug}.md"));
    write_sp(&real, &sp_md(slug, "", "Doing"));
    let stub = f
        .vault
        .join("knowledge/projects/tester/atlas/sp/Doing")
        .join(format!("{slug}.md"));
    write_sp(&stub, &sp_md(slug, "repo: atlas\n", "Doing"));

    let loc = sp_find::locate(&f.vault, slug);
    assert_eq!(
        loc.sps.len(),
        1,
        "stub + central não resolve para 1 resultado"
    );
    assert_eq!(loc.sps[0].path, real, "stub deve devolver o ficheiro real");
}

#[test]
fn sp_gates_corre_no_repo_do_sp() {
    let f = fixtures();
    let slug = "atlas-coisa-2026-12-14";
    let repo = f.code_root.join("atlas");
    std::fs::create_dir_all(&repo).unwrap();
    let real = central_sp_dir(&f, "atlas", "Doing").join(format!("{slug}.md"));
    write_sp(
        &real,
        &format!(
            "---\nstatus: Doing\nslug: {slug}\npriority: P2\ngates:\n  - cmd: pwd\n---\n# SP\n"
        ),
    );
    let cache = f.vault.join(".sp-gates-cache.json");

    let (out, _err, rc) =
        kf_sp::sp_gates::run_in(&[slug.to_string()], std::slice::from_ref(&f.vault), &cache);
    let expected = std::fs::canonicalize(&repo).unwrap();
    assert_eq!(rc, 0, "sp-gates falhou: {out}");
    assert!(
        out.contains(&expected.to_string_lossy().into_owned()),
        "gate corre fora do repo do SP: {out}"
    );
}

#[test]
fn sp_new_projeto_com_repo_cria_na_pasta_central() {
    let f = fixtures();
    let repo = f.code_root.join("atlas");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let slug = "atlas-coisa-2026-12-14";

    let (out, err, rc) = kf_sp::sp_new::run(&[
        "--project".into(),
        "atlas".into(),
        "--slug".into(),
        "coisa".into(),
        "--priority".into(),
        "P2".into(),
        "--root".into(),
        f.vault.to_string_lossy().into_owned(),
        "--date".into(),
        "2026-12-14".into(),
    ]);
    assert_eq!(rc, 0, "sp-new falhou: {err} {out}");
    let central = central_sp_dir(&f, "atlas", "TODO").join(format!("{slug}.md"));
    assert!(
        central.is_file(),
        "SP não criado em {}: {}",
        central.display(),
        out
    );
    let in_vault = f.vault.join("atlas/sp/TODO").join(format!("{slug}.md"));
    assert!(
        !in_vault.exists(),
        "SP criado no vault em vez da pasta central"
    );
}

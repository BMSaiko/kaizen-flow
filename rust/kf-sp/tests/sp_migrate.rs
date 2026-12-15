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
    _code_root: PathBuf,
    _tmp_vault: tempfile::TempDir,
    _tmp_sp_root: tempfile::TempDir,
    _tmp_code: tempfile::TempDir,
}

fn sp_md(slug: &str, status: &str) -> String {
    format!("---\nstatus: {status}\nslug: {slug}\npriority: P2\n---\n# SP {slug}\n")
}

fn write_sp(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn fixtures(with_repo: bool) -> Fixtures {
    let env = Env::new();
    let vault = tempfile::tempdir().unwrap();
    let sp_root = tempfile::tempdir().unwrap();
    let code = tempfile::tempdir().unwrap();
    std::env::set_var("KF_SP_ROOT", sp_root.path());
    std::env::set_var("SB_CODE_ROOT", code.path());
    std::fs::write(
        vault.path().join("kaizen.config.json"),
        "{\"spRoot\": \"knowledge/projects/tester\"}",
    )
    .unwrap();
    let proj_vault = vault
        .path()
        .join("knowledge/projects/tester/atlas")
        .join("sp");
    write_sp(
        &proj_vault.join("TODO/atlas-coisa-2026-12-14.md"),
        &sp_md("atlas-coisa-2026-12-14", "TODO"),
    );
    write_sp(
        &proj_vault.join("Doing/atlas-outra-2026-12-13.md"),
        &sp_md("atlas-outra-2026-12-13", "Doing"),
    );
    write_sp(
        &proj_vault.join("Done/atlas-feita-2026-12-12.md"),
        &sp_md("atlas-feita-2026-12-12", "Done"),
    );
    if with_repo {
        std::fs::create_dir_all(code.path().join("atlas").join(".git")).unwrap();
    }
    Fixtures {
        _env: env,
        vault: vault.path().to_path_buf(),
        sp_root: sp_root.path().to_path_buf(),
        _code_root: code.path().to_path_buf(),
        _tmp_vault: vault,
        _tmp_sp_root: sp_root,
        _tmp_code: code,
    }
}

fn run(f: &Fixtures, args: &[&str]) -> (String, String, i32) {
    let a: Vec<String> = std::iter::once("--root".to_string())
        .chain(std::iter::once(f.vault.to_string_lossy().into_owned()))
        .chain(args.iter().map(|s| s.to_string()))
        .collect();
    kf_sp::sp_migrate::run(&a)
}

fn read_tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((
                    p.strip_prefix(dir).unwrap().to_string_lossy().into_owned(),
                    std::fs::read(&p).unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn dry_run_lista_origem_destino_sem_escrever() {
    let f = fixtures(true);
    let (out, err, rc) = run(&f, &["atlas"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(out.contains("atlas-coisa-2026-12-14"), "stdout: {out}");
    assert!(out.contains("atlas-outra-2026-12-13"), "stdout: {out}");
    assert!(out.contains("atlas-feita-2026-12-12"), "stdout: {out}");
    assert!(err.is_empty(), "stderr: {err}");
    assert!(
        !f.sp_root.join("atlas").exists(),
        "dry-run escreveu na pasta central"
    );
    assert_eq!(
        read_tree(&f.vault.join("knowledge/projects/tester/atlas/sp")).len(),
        3,
        "dry-run escreveu no vault"
    );
}

#[test]
fn aceita_projeto_sem_repo() {
    let f = fixtures(false);
    let (out, err, rc) = run(&f, &["atlas"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(out.contains("atlas-coisa-2026-12-14"), "stdout: {out}");
    assert!(err.is_empty(), "stderr: {err}");
}

#[test]
fn sem_stubs_copia_central_e_remove_sp_do_vault() {
    let f = fixtures(false);
    let (out, err, rc) = run(&f, &["atlas", "--apply", "--sem-stubs"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(err.is_empty(), "stderr: {err}");
    assert!(out.contains("sp/ do vault removido"), "stdout: {out}");
    assert!(
        !f.vault.join("knowledge/projects/tester/atlas/sp").exists(),
        "sp/ do vault continua lá"
    );
    for (estado, nome) in [
        ("TODO", "atlas-coisa-2026-12-14.md"),
        ("Doing", "atlas-outra-2026-12-13.md"),
        ("Done", "atlas-feita-2026-12-12.md"),
    ] {
        assert!(
            f.sp_root.join("atlas").join(estado).join(nome).exists(),
            "falta {estado}/{nome} na central"
        );
    }
    assert!(f.sp_root.join("_backups").is_dir(), "sem backup");
}

#[test]
fn recusa_projeto_inexistente_no_vault() {
    let f = fixtures(true);
    let (_out, err, rc) = run(&f, &["nao-existe"]);
    assert_ne!(rc, 0);
    assert!(err.contains("nao-existe"), "stderr: {err}");
}

#[test]
fn apply_move_stub_e_arquivo() {
    let f = fixtures(true);
    let (out, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(!out.is_empty());
    let central = f.sp_root.join("atlas");
    assert!(central.join("TODO/atlas-coisa-2026-12-14.md").is_file());
    assert!(central.join("Doing/atlas-outra-2026-12-13.md").is_file());
    assert!(central.join("Done/atlas-feita-2026-12-12.md").is_file());
    let proj_vault = f.vault.join("knowledge/projects/tester/atlas/sp");
    let stub = std::fs::read_to_string(proj_vault.join("TODO/atlas-coisa-2026-12-14.md")).unwrap();
    assert!(stub.contains("repo: atlas"), "stub: {stub}");
    assert!(stub.contains("path: "), "stub: {stub}");
    assert!(
        stub.contains("slug: atlas-coisa-2026-12-14"),
        "stub: {stub}"
    );
    assert!(
        proj_vault
            .join("arquivo/atlas-feita-2026-12-12.md")
            .is_file(),
        "Done não copiado para o arquivo"
    );
    let backups = std::fs::read_dir(f.sp_root.join("_backups")).unwrap();
    assert!(backups.flatten().count() >= 1, "sem backup em _backups");
}

#[test]
fn apply_idempotente_segunda_execucao_sem_alteracoes() {
    let f = fixtures(true);
    let (_o1, e1, rc1) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc1, 0, "stderr: {e1}");
    let antes = read_tree(&f.vault.join("knowledge/projects/tester/atlas/sp"));
    let antes_c = read_tree(&f.sp_root.join("atlas"));
    let (out, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(out.contains("sem alterações"), "stdout: {out}");
    assert_eq!(
        read_tree(&f.vault.join("knowledge/projects/tester/atlas/sp")),
        antes
    );
    assert_eq!(read_tree(&f.sp_root.join("atlas")), antes_c);
}

#[test]
fn revert_restaura_estado_inicial_byte_a_byte() {
    let f = fixtures(true);
    let proj_vault = f.vault.join("knowledge/projects/tester/atlas/sp");
    let antes = read_tree(&proj_vault);
    let (_o, e, rc) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc, 0, "stderr: {e}");
    assert!(f
        .sp_root
        .join("atlas/TODO/atlas-coisa-2026-12-14.md")
        .is_file());
    let (out, err, rc) = run(&f, &["atlas", "--revert"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(!out.is_empty());
    assert_eq!(
        read_tree(&proj_vault),
        antes,
        "vault não restaurado byte a byte"
    );
    assert!(
        !f.sp_root.join("atlas").exists(),
        "pasta central não removida no revert"
    );
}

#[test]
fn revert_sem_backup_recusa() {
    let f = fixtures(true);
    let (_out, err, rc) = run(&f, &["atlas", "--revert"]);
    assert_ne!(rc, 0);
    assert!(err.contains("backup"), "stderr: {err}");
}

#[test]
fn recusa_sp_root_dentro_do_vault() {
    let f = fixtures(true);
    std::env::set_var("KF_SP_ROOT", f.vault.join("knowledge"));
    let (_out, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_ne!(rc, 0);
    assert!(err.contains("sp_root"), "stderr: {err}");
}

#[test]
fn recusa_sp_root_dentro_de_repo_de_codigo() {
    let f = fixtures(true);
    std::env::set_var("KF_SP_ROOT", f._code_root.join("atlas"));
    let (_out, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_ne!(rc, 0);
    assert!(err.contains("sp_root"), "stderr: {err}");
}

#[test]
fn recusa_slug_duplicado_na_pasta_central() {
    let f = fixtures(true);
    write_sp(
        &f.sp_root.join("outro/TODO/atlas-coisa-2026-12-14.md"),
        &sp_md("atlas-coisa-2026-12-14", "TODO"),
    );
    let (_out, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_ne!(rc, 0);
    assert!(err.contains("duplicado"), "stderr: {err}");
    assert!(
        !f.sp_root
            .join("atlas/TODO/atlas-coisa-2026-12-14.md")
            .exists(),
        "moveu apesar do slug duplicado"
    );
}

#[test]
fn repo_sujo_nao_e_motivo_de_recusa() {
    let f = fixtures(true);
    std::fs::write(f._code_root.join("atlas".to_string() + "/sujo.txt"), "x").unwrap();
    let (_out, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc, 0, "stderr: {err}");
}

#[test]
fn repo_resolvido_por_nome_normalizado() {
    let f = fixtures(true);
    std::fs::remove_dir_all(f._code_root.join("atlas")).unwrap();
    std::fs::create_dir_all(f._code_root.join("at-las").join(".git")).unwrap();
    let repo = kf_sp::sp_migrate::project_repo("atlas");
    assert_eq!(repo, Some(f._code_root.join("at-las")));
}

#[test]
fn stub_resolve_para_ficheiro_central() {
    let f = fixtures(true);
    let (_o, e, rc) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc, 0, "stderr: {e}");
    let stub = f
        .vault
        .join("knowledge/projects/tester/atlas/sp/Doing/atlas-outra-2026-12-13.md");
    let real = kf_sp::sp_resolve::stub_real(&stub, "Doing", "atlas-outra-2026-12-13");
    assert!(real.is_some(), "stub não resolveu");
    assert_eq!(
        real.unwrap(),
        f.sp_root.join("atlas/Doing/atlas-outra-2026-12-13.md")
    );
}

#[test]
fn stub_keeps_trailing_newline() {
    let f = fixtures(true);
    let (_, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc, 0, "stderr: {err}");
    let proj_vault = f.vault.join("knowledge/projects/tester/atlas/sp");
    let stub = std::fs::read_to_string(proj_vault.join("TODO/atlas-coisa-2026-12-14.md")).unwrap();
    assert!(stub.ends_with('\n'), "stub: {stub:?}");
}

#[test]
fn collect_with_central_uses_real_file_fields() {
    let f = fixtures(true);
    let (_, err, rc) = run(&f, &["atlas", "--apply"]);
    assert_eq!(rc, 0, "stderr: {err}");
    let real = f.sp_root.join("atlas/TODO/atlas-coisa-2026-12-14.md");
    let text = std::fs::read_to_string(&real)
        .unwrap()
        .replace("priority: P2", "priority: P1\nkind: program");
    std::fs::write(&real, text).unwrap();
    let sps = kf_sp::sp_find::collect_with_central(&f.vault.join("knowledge/projects/tester"));
    let sp = sps
        .iter()
        .find(|s| s.slug == "atlas-coisa-2026-12-14")
        .expect("sp present");
    assert_eq!(sp.path, real);
    assert_eq!(sp.priority, "P1");
    assert_eq!(sp.kind, "program");
}

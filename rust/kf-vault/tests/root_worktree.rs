#![cfg(test)]
use std::path::{Path, PathBuf};

use kf_test::env_guard::{lock, CwdGuard, KfRootGuard};

struct Cen {
    base: tempfile::TempDir,
    home: PathBuf,
    vault: PathBuf,
    wt: PathBuf,
}

fn marcadores(dir: &Path) {
    std::fs::create_dir_all(dir.join(".claude")).unwrap();
    std::fs::write(dir.join("AGENTS.md"), "# agents\n").unwrap();
}

fn cen() -> Cen {
    let base_td = tempfile::tempdir().unwrap();
    let base = base_td.path().to_path_buf();
    let home = base.join("home");
    let vault = base.join("vault");
    let wt = base.join("wt");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&vault).unwrap();
    marcadores(&base);
    std::fs::create_dir_all(vault.join("scripts")).unwrap();
    std::fs::write(vault.join("scripts/sb.py"), "").unwrap();
    std::fs::write(
        vault.join("kaizen.config.json"),
        r#"{"spRoot":"sps","userName":"T"}"#,
    )
    .unwrap();
    std::fs::create_dir_all(vault.join("sps/proj/Doing")).unwrap();
    std::fs::write(
        vault.join("sps/proj/Doing/mae.md"),
        "---\nslug: proj-mae-2026-12-16\nkind: program\nstatus: Doing\nchildren:\n---\n# Mae\n",
    )
    .unwrap();
    kf_test::git(&vault, &["init", "-q", "-b", "main"]);
    kf_test::git(&vault, &["config", "user.email", "t@t"]);
    kf_test::git(&vault, &["config", "user.name", "T"]);
    kf_test::git(&vault, &["add", "."]);
    kf_test::git(&vault, &["commit", "-qm", "init"]);
    kf_test::git(
        &vault,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/t",
            wt.to_str().unwrap(),
        ],
    );
    Cen {
        base: base_td,
        home,
        vault,
        wt,
    }
}

fn master_limpo(c: &Cen) {
    let out = kf_test::git_command()
        .args(["status", "--porcelain"])
        .current_dir(&c.vault)
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(s.is_empty(), "checkout principal sujo:\n{s}");
}

fn run(cmd: &str, args: &[&str]) -> (String, String, i32) {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match cmd {
        "sp-new" => kf_sp::sp_new::run(&a),
        "sp-estado" => kf_sp::sp_state::run(&a),
        "sp-move" => kf_orq::sp_move::run(&a),
        "sp-fechar" => kf_orq::sp_close::run(&a),
        _ => panic!("comando desconhecido {cmd}"),
    }
}

#[test]
fn vault_root_prefers_git_toplevel_over_find_up() {
    let _g = lock();
    let c = cen();
    let _kf = KfRootGuard::remove();
    let _cwd = CwdGuard::new(&c.vault);
    assert_eq!(
        kf_vault::root::vault_root(),
        c.vault,
        "vault_root deve usar o git toplevel, nao find_up (marcadores no pai)"
    );
}

#[test]
fn vault_root_inside_worktree_stays_in_the_worktree() {
    let _g = lock();
    let c = cen();
    let _kf = KfRootGuard::remove();
    let _cwd = CwdGuard::new(&c.wt);
    assert_eq!(kf_vault::root::vault_root(), c.wt);
    assert_eq!(kf_wt::root::vault_root(), c.wt);
    assert_eq!(
        kf_wt::root::repo_root_at(&c.wt),
        Some(c.wt.clone()),
        "repo_root_at deve devolver a worktree"
    );
}

#[test]
fn sb_root_default_delegates_to_the_canonical_vault_root() {
    let _g = lock();
    let c = cen();
    let _kf = KfRootGuard::remove();
    let _cwd = CwdGuard::new(&c.wt);
    let home_antigo = std::env::var("HOME").unwrap_or_default();
    std::env::set_var("HOME", &c.home);
    std::env::remove_var("SB_ROOT");
    let sb = kf_sp::pane_names::sb_root();
    std::env::set_var("HOME", home_antigo);
    assert_ne!(sb, format!("{}/Documents/Second Brain", c.home.display()));
    assert_eq!(
        sb,
        c.wt.to_string_lossy(),
        "sb_root delega na raiz canonica"
    );
}

#[test]
fn sp_handoff_default_dir_resolves_inside_the_worktree() {
    let _g = lock();
    let c = cen();
    let _kf = KfRootGuard::remove();
    let _cwd = CwdGuard::new(&c.wt);
    let dir = kf_vault::cmd::handoff::default_dir();
    assert!(
        dir.starts_with(&c.wt),
        "default_dir resolveu fora da worktree: {}",
        dir.display()
    );
}

#[test]
fn sp_commands_write_inside_the_worktree_and_leave_master_clean() {
    let _g = lock();
    let c = cen();
    let _kf = KfRootGuard::remove();
    let home_antigo = std::env::var("HOME").unwrap_or_default();
    std::env::set_var("HOME", &c.home);
    std::env::set_var("KF_SP_ROOT", c.wt.join("sps"));
    let _cwd = CwdGuard::new(&c.wt);
    assert!(c.vault.starts_with(c.base.path()));
    creates_sps_in_the_worktree(&c);
    moves_and_reads_state_in_the_worktree(&c);
    hands_off_from_the_worktree(&c);
    closes_in_the_worktree(&c);
    std::env::set_var("HOME", home_antigo);
}

fn creates_sps_in_the_worktree(c: &Cen) {
    let (_o, e, rc) = run(
        "sp-new",
        &[
            "--project",
            "proj",
            "--slug",
            "filho",
            "--priority",
            "P2",
            "--date",
            "2026-12-16",
        ],
    );
    assert_eq!(rc, 0, "sp-new falhou: {e}");
    let novo = c.wt.join("sps/proj/TODO/proj-filho-2026-12-16.md");
    assert!(
        novo.exists(),
        "sp-new nao escreveu na worktree: {:?}",
        std::fs::read_dir(c.wt.join("sps/proj/TODO"))
            .map(|r| r
                .filter_map(|x| x.ok())
                .map(|x| x.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>())
            .unwrap_or_default()
    );
    master_limpo(c);

    let (_o, e, rc) = run(
        "sp-new",
        &[
            "--project",
            "proj",
            "--slug",
            "filho2",
            "--priority",
            "P2",
            "--date",
            "2026-12-16",
            "--parent",
            "mae",
        ],
    );
    assert_eq!(rc, 0, "sp-new --parent falhou: {e}");
    let mae = std::fs::read_to_string(c.wt.join("sps/proj/Doing/mae.md")).unwrap();
    assert!(
        mae.contains("- slug: proj-filho2-2026-12-16"),
        "--parent nao ligou o filho ao programa na worktree"
    );
    master_limpo(c);
}

fn moves_and_reads_state_in_the_worktree(c: &Cen) {
    let (_o, e, rc) = run("sp-move", &["proj-filho-2026-12-16", "doing"]);
    assert_eq!(rc, 0, "sp-move falhou: {e}");
    assert!(
        c.wt.join("sps/proj/Doing/proj-filho-2026-12-16.md")
            .exists(),
        "sp-move nao moveu dentro da worktree"
    );
    master_limpo(c);

    let (_o, e, rc) = run("sp-estado", &["proj-filho-2026-12-16"]);
    assert_eq!(rc, 0, "sp-estado falhou: {e}");
    master_limpo(c);
}

fn hands_off_from_the_worktree(c: &Cen) {
    let rc = kf_vault::cmd::sp_handoff::run(&[
        "--resolve".to_string(),
        "proj-filho-2026-12-16".to_string(),
    ]);
    assert_eq!(rc, 0, "sp-handoff falhou");
    let agent = kf_orq::sp_progress::worktree_agent(&c.wt);
    let claims = kf_orq::sp_progress::agent_claims(&c.wt, agent.as_deref());
    let sp_root = kf_vault::cmd::sp_handoff::sp_root_for(agent.as_deref(), &c.wt);
    let resolvido = kf_orq::sp_progress::resolve(
        &sp_root,
        Some("proj-filho-2026-12-16"),
        claims.as_ref(),
        agent.as_deref(),
    )
    .unwrap();
    assert!(
        resolvido.starts_with(&c.wt),
        "sp-handoff resolveu fora da worktree: {}",
        resolvido.display()
    );
    master_limpo(c);
}

fn closes_in_the_worktree(c: &Cen) {
    let sp_path = c.wt.join("sps/proj/Doing/proj-filho-2026-12-16.md");
    let sp_texto = std::fs::read_to_string(&sp_path).unwrap();
    let sp_texto = sp_texto.replace("---\n# ", "gates:\n  - cmd: true\n---\n# ");
    std::fs::write(
        &sp_path,
        format!(
            "{sp_texto}\n## Decisões\n\nteste\n\n## Reflect\n\nReflect da: teste\n\n## Prova de done\n\nDocs: skip — teste\n"
        ),
    )
    .unwrap();

    let (o, e, rc) = run(
        "sp-fechar",
        &[
            "proj-filho-2026-12-16",
            "--sem-prova",
            "teste-integracao",
            "--sem-testes",
            "--sem-commit",
            "--sem-fases",
            "teste-integracao",
        ],
    );
    assert_eq!(rc, 0, "sp-fechar falhou: {e}{o}");
    assert!(
        c.wt.join("sps/proj/Done/proj-filho-2026-12-16.md").exists()
            || c.wt
                .join("sps/proj/Doing/proj-filho-2026-12-16.md")
                .exists(),
        "sp-fechar nao tocou o SP na worktree"
    );
    master_limpo(c);
}

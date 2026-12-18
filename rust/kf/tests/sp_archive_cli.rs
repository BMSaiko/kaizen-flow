use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Env {
    central: PathBuf,
    vault: PathBuf,
}

fn env(name: &str) -> Env {
    let base =
        std::env::temp_dir().join(format!("kf-sp-arquivar-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let e = Env {
        central: base.join("central"),
        vault: base.join("vault"),
    };
    std::fs::create_dir_all(&e.central).unwrap();
    std::fs::create_dir_all(&e.vault).unwrap();
    e
}

fn sp(central: &Path, proj: &str, nome: &str) -> PathBuf {
    let dir = central.join(proj).join("Done");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{nome}.md"));
    std::fs::write(&p, "---\nstatus: Done\n---\n\n# SP\n").unwrap();
    p
}

fn run(e: &Env, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env("KF_SP_ROOT", &e.central)
        .arg("sp-arquivar")
        .args(args)
        .output()
        .unwrap()
}

fn rc(o: &Output) -> i32 {
    o.status.code().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn dry_run_lista_apenas_os_nomeados_e_nao_move() {
    let e = env("dry");
    sp(&e.central, "alpha", "um");
    sp(&e.central, "alpha", "dois");

    let o = run(&e, &["um", "--root", e.vault.to_str().unwrap()]);
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("arquivaria alpha/um"), "{saida}");
    assert!(!saida.contains("dois"), "{saida}");
    assert!(e.central.join("alpha/Done/um.md").is_file());
    assert!(!e.vault.join("_archive/sps/alpha/um.md").exists());
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

#[test]
fn apply_move_para_o_archivo() {
    let e = env("apply");
    sp(&e.central, "alpha", "um");

    let o = run(
        &e,
        &["um.md", "--root", e.vault.to_str().unwrap(), "--apply"],
    );
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("arquivado alpha/um"), "{saida}");
    assert!(!e.central.join("alpha/Done/um.md").exists());
    assert!(e.vault.join("_archive/sps/alpha/um.md").is_file());
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

#[test]
fn project_estreita_a_resolucao() {
    let e = env("project");
    sp(&e.central, "alpha", "rep");
    sp(&e.central, "beta", "rep");

    let o = run(
        &e,
        &[
            "rep",
            "--root",
            e.vault.to_str().unwrap(),
            "--project",
            "beta",
        ],
    );
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("arquivaria beta/rep"), "{saida}");
    assert!(!saida.contains("alpha"), "{saida}");
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

#[test]
fn ausente_e_ambiguo_falham_sem_mover() {
    let e = env("erros");
    sp(&e.central, "alpha", "rep");
    sp(&e.central, "beta", "rep");

    let o = run(&e, &["desconhecido", "--root", e.vault.to_str().unwrap()]);
    let saida = out(&o);
    assert_eq!(rc(&o), 1, "{saida}");
    assert!(saida.contains("não encontrado: desconhecido"), "{saida}");

    let o = run(&e, &["rep", "--root", e.vault.to_str().unwrap()]);
    let saida = out(&o);
    assert_eq!(rc(&o), 1, "{saida}");
    assert!(saida.contains("ambíguo: rep"), "{saida}");

    let o = run(
        &e,
        &[
            "rep",
            "--root",
            e.vault.to_str().unwrap(),
            "--project",
            "beta",
        ],
    );
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("arquivaria beta/rep"), "{saida}");
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

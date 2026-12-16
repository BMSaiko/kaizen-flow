use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

struct Env {
    central: PathBuf,
    vault: PathBuf,
}

fn hoje_data() -> String {
    let seg = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let d = kf_sp::sp_list::Data::de_epoca(seg);
    format!("{}-{:02}-{:02}T00:00:00Z", d.0, d.1, d.2)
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

fn sp(central: &Path, proj: &str, nome: &str, updated: &str) -> PathBuf {
    let dir = central.join(proj).join("Done");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{nome}.md"));
    std::fs::write(
        &p,
        format!("---\nstatus: Done\nupdated: {updated}\n---\n\n# SP\n"),
    )
    .unwrap();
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
fn dry_run_lista_so_velho_e_nao_move() {
    let e = env("dry");
    sp(&e.central, "alpha", "velho", "2020-01-01T00:00:00Z");
    sp(&e.central, "alpha", "novo", &hoje_data());

    let o = run(&e, &["--root", e.vault.to_str().unwrap()]);
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("arquivaria alpha/velho"), "{saida}");
    assert!(!saida.contains("novo"), "{saida}");
    assert!(e.central.join("alpha/Done/velho.md").is_file());
    assert!(!e.vault.join("_archive/sps/alpha/velho.md").exists());
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

#[test]
fn apply_move_para_o_archivo() {
    let e = env("apply");
    sp(&e.central, "alpha", "velho", "2020-01-01T00:00:00Z");

    let o = run(&e, &["--root", e.vault.to_str().unwrap(), "--apply"]);
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("arquivado alpha/velho"), "{saida}");
    assert!(!e.central.join("alpha/Done/velho.md").exists());
    assert!(e.vault.join("_archive/sps/alpha/velho.md").is_file());
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

#[test]
fn project_filtra_por_projeto() {
    let e = env("project");
    sp(&e.central, "alpha", "velho", "2020-01-01T00:00:00Z");
    sp(&e.central, "beta", "velho", "2020-01-01T00:00:00Z");

    let o = run(
        &e,
        &["--root", e.vault.to_str().unwrap(), "--project", "beta"],
    );
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("arquivaria beta/velho"), "{saida}");
    assert!(!saida.contains("alpha"), "{saida}");
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

#[test]
fn dias_grande_nao_deixa_nada_elegivel() {
    let e = env("dias");
    sp(&e.central, "alpha", "velho", "2020-01-01T00:00:00Z");

    let o = run(
        &e,
        &["--root", e.vault.to_str().unwrap(), "--dias", "999999"],
    );
    let saida = out(&o);
    assert_eq!(rc(&o), 0, "{saida}");
    assert!(saida.contains("dry-run: 0 SP(s)"), "{saida}");
    assert!(e.central.join("alpha/Done/velho.md").is_file());
    let _ = std::fs::remove_dir_all(e.vault.parent().unwrap());
}

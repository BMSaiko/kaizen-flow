#![cfg(test)]
use std::process::Command;

fn kf(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .args(args)
        .output()
        .expect("kf corre")
}

#[test]
fn version_imprime_json_com_rc_0() {
    let out = kf(&["version"]);
    assert_eq!(out.status.code(), Some(0));
    let esperado = format!("{{\"version\": \"{}\"}}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(String::from_utf8_lossy(&out.stdout), esperado);
}

#[test]
fn comando_desconhecido_falha_com_rc_2() {
    let out = kf(&["nao-existe"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("nao-existe"));
}

#[test]
fn sem_argumentos_falha_com_rc_2() {
    assert_eq!(kf(&[]).status.code(), Some(2));
}

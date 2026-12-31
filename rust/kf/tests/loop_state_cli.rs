#![cfg(test)]
use std::path::PathBuf;
use std::process::{Command, Output};

fn loops_dir(name: &str) -> PathBuf {
    let d = kf_test::scratch(&format!("kf-loopstate-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn run(dir: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .env("SB_LOOPS_DIR", dir)
        .args(args)
        .output()
        .unwrap()
}

fn run_with_owner(dir: &PathBuf, sessao: &str, pid: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .env("SB_LOOPS_DIR", dir)
        .env("CLAUDE_CODE_SESSION_ID", sessao)
        .env("CLAUDE_PID", pid)
        .args(args)
        .output()
        .unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

#[test]
fn set_get_clear_roundtrip() {
    let dir = loops_dir("roundtrip");
    let set = run(
        &dir,
        &[
            "loop-state",
            "set",
            "ronda",
            "--fim",
            "1h",
            "--perm",
            "SB: commit",
        ],
    );
    assert_eq!(set.status.code(), Some(0));
    assert!(stdout(&set).contains("\"skill\": \"ronda\""));
    assert!(stdout(&set).contains("\"perm\": \"SB: commit\""));
    let get = run(&dir, &["loop-state", "get", "ronda"]);
    assert_eq!(get.status.code(), Some(0));
    assert!(stdout(&get).contains("\"skill\": \"ronda\""));
    let clear = run(&dir, &["loop-state", "clear", "ronda"]);
    assert_eq!(clear.status.code(), Some(0));
    let clear2 = run(&dir, &["loop-state", "clear", "ronda"]);
    assert_eq!(clear2.status.code(), Some(0));
    let get2 = run(&dir, &["loop-state", "get", "ronda"]);
    assert_eq!(get2.status.code(), Some(1));
}

#[test]
fn log_tentativa_lock_unlock() {
    let dir = loops_dir("loglock");
    assert_eq!(
        run(&dir, &["loop-state", "set", "ronda", "--fim", "1h"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        run(&dir, &["loop-state", "log", "ronda", "volta 1"])
            .status
            .code(),
        Some(0)
    );
    let t1 = run(&dir, &["loop-state", "tentativa", "ronda", "k"]);
    assert_eq!(t1.status.code(), Some(0));
    assert_eq!(stdout(&t1), "1");
    for _ in 2..=5 {
        assert_eq!(
            run(&dir, &["loop-state", "tentativa", "ronda", "k"])
                .status
                .code(),
            Some(0)
        );
    }
    let t6 = run(&dir, &["loop-state", "tentativa", "ronda", "k"]);
    assert_eq!(t6.status.code(), Some(1));
    assert_eq!(stdout(&t6), "6");
    assert_eq!(
        run(&dir, &["loop-state", "lock", "ronda", "SB"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        run(&dir, &["loop-state", "lock", "manutencao", "SB"])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(
        run(&dir, &["loop-state", "unlock", "ronda", "SB"])
            .status
            .code(),
        Some(0)
    );
}

#[test]
fn dono_do_env_e_adotar_transfere() {
    let dir = loops_dir("dono");
    let set = run_with_owner(
        &dir,
        "s1",
        "999999992",
        &["loop-state", "set", "ronda", "--fim", "1h"],
    );
    assert_eq!(set.status.code(), Some(0));
    assert!(stdout(&set).contains("\"sessao\": \"s1\""));
    assert!(stdout(&set).contains("\"pid\": 999999992"));
    let adotar = run_with_owner(&dir, "s2", "999999993", &["loop-state", "adotar", "ronda"]);
    assert_eq!(adotar.status.code(), Some(0));
    assert!(stdout(&adotar).contains("\"sessao\": \"s2\""));
    let set2 = run_with_owner(
        &dir,
        "s2",
        "999999993",
        &[
            "loop-state",
            "set",
            "ronda",
            "--fim",
            "1h",
            "--acao",
            "limpar",
        ],
    );
    assert_eq!(set2.status.code(), Some(0));
    assert!(stdout(&set2).contains("\"sessao\": \"s2\""));
    let set3 = run_with_owner(
        &dir,
        "s3",
        "999999994",
        &["loop-state", "set", "ronda", "--fim", "1h"],
    );
    assert_eq!(set3.status.code(), Some(0));
    assert!(stdout(&set3).contains("\"sessao\": \"s2\""));
}

#[test]
fn ativos_e_usage() {
    let dir = loops_dir("ativos");
    run(&dir, &["loop-state", "set", "ronda", "--fim", "1h"]);
    let ativos = run(&dir, &["loop-state", "ativos"]);
    assert_eq!(ativos.status.code(), Some(0));
    assert!(stdout(&ativos).contains("\"skill\": \"ronda\""));
    let usage = run(&dir, &["loop-state"]);
    assert_eq!(usage.status.code(), Some(2));
    let invalido = run(&dir, &["loop-state", "lixo"]);
    assert_eq!(invalido.status.code(), Some(2));
    let help = run(&dir, &["loop-state", "--help"]);
    assert_eq!(help.status.code(), Some(0));
}

#[test]
fn set_without_fim_updates_existing_state_and_keeps_fields() {
    let dir = loops_dir("nofim");
    let missing = run(&dir, &["loop-state", "set", "ronda", "--acao", "x"]);
    assert_ne!(missing.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--fim is required"));
    let first = run(
        &dir,
        &[
            "loop-state",
            "set",
            "ronda",
            "--fim",
            "1h",
            "--perm",
            "SB: commit",
        ],
    );
    assert_eq!(first.status.code(), Some(0));
    let update = run(&dir, &["loop-state", "set", "ronda", "--acao", "ci-wait"]);
    assert_eq!(
        update.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&update.stderr)
    );
    let out = stdout(&update);
    assert!(out.contains("\"acao\": \"ci-wait\""), "{out}");
    assert!(out.contains("\"perm\": \"SB: commit\""), "{out}");
}

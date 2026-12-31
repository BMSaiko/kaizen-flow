#![cfg(test)]
#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

fn tmp(tag: &str) -> std::path::PathBuf {
    let d = kf_test::scratch(&format!("kf-journal-sig-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn kf(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .args(args)
        .output()
        .unwrap()
}

fn interrupt_with(signal: &str, expected_rc: i32, tag: &str) {
    let root = tmp(tag);
    let root_text = root.to_string_lossy().into_owned();
    for fase in ["dr", "grill", "dp"] {
        let out = kf(&[
            "sp-journal",
            "skip",
            "--slug",
            "sp-sig",
            "--raiz",
            &root_text,
            "--fase",
            fase,
            "--passo",
            "p1",
            "--motivo",
            "teste",
        ]);
        assert!(
            out.status.success(),
            "skip {fase}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .args([
            "sp-journal",
            "hold",
            "--slug",
            "sp-sig",
            "--raiz",
            &root_text,
            "--fase",
            "da",
            "--passo",
            "p1",
            "--painel",
            "pf",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line.trim(), "pronto");
    let lock = root.join(".kaizen/estado/sp-sig.lock.json");
    assert!(lock.exists());
    Command::new("kill")
        .args([signal, &child.id().to_string()])
        .status()
        .unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(expected_rc));
    assert!(!lock.exists());
    let checkpoint = std::fs::read_to_string(root.join(".kaizen/estado/sp-sig.json")).unwrap();
    assert!(checkpoint.contains("\"interrompido\": true"));
    assert!(checkpoint.contains("\"fase\": \"da\""));
    assert!(checkpoint.contains("\"passo\": \"p1\""));
    let out = kf(&[
        "sp-journal",
        "estado",
        "--slug",
        "sp-sig",
        "--raiz",
        &root_text,
    ]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"interrompido\": true"));
    let resume = kf(&["sp-resume", "--raiz", &root_text]);
    assert!(String::from_utf8_lossy(&resume.stdout).contains("retomar sp-sig em da"));
}

#[test]
fn sigterm_writes_the_checkpoint_frees_the_lock_and_exits_143() {
    interrupt_with("-TERM", 143, "term");
}

#[test]
fn sighup_writes_the_checkpoint_and_exits_129() {
    interrupt_with("-HUP", 129, "hup");
}

#[test]
fn sigint_writes_the_checkpoint_and_exits_130() {
    interrupt_with("-INT", 130, "int");
}

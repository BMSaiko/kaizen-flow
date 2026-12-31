#![cfg(test)]
use std::process::Command;

fn commands() -> Vec<String> {
    let src = include_str!("../src/commands.rs");
    let start = src.find("const COMMANDS").unwrap();
    let body = &src[start..];
    let end = body.find("];").unwrap();
    body[..end]
        .lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix('"')?
                .strip_suffix("\",")
                .map(str::to_string)
        })
        .collect()
}

fn run(args: &[&str]) -> (i32, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .current_dir(dir.path())
        .env("HOME", dir.path())
        .env_remove("KF_ROOT")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn command_list_is_parsed() {
    assert!(commands().len() > 100);
}

#[test]
fn every_command_answers_long_help() {
    for c in commands() {
        let (rc, out, _) = run(&[&c, "--help"]);
        assert_eq!(rc, 0, "{c} --help rc");
        assert!(out.contains("usage: kf "), "{c} --help stdout: {out}");
    }
}

#[test]
fn every_command_answers_short_help() {
    for c in commands() {
        let (rc, out, _) = run(&[&c, "-h"]);
        assert_eq!(rc, 0, "{c} -h rc");
        assert!(out.contains(&format!("kf {c}")), "{c} -h stdout: {out}");
    }
}

#[test]
fn help_has_no_side_effects() {
    let dir = tempfile::tempdir().unwrap();
    for c in [
        "health",
        "gate",
        "test",
        "self-update",
        "sp-fechar",
        "sp-new",
        "handoff",
    ] {
        let o = Command::new(env!("CARGO_BIN_EXE_kf"))
            .args([c, "--help"])
            .current_dir(dir.path())
            .env("HOME", dir.path())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(o.status.success(), "{c}");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn root_help_lists_every_command() {
    for flag in ["--help", "-h", "help"] {
        let (rc, out, _) = run(&[flag]);
        assert_eq!(rc, 0, "{flag}");
        for c in commands() {
            assert!(out.contains(&format!("  {c} ")), "{flag} missing {c}");
        }
    }
}

#[test]
fn unknown_command_still_fails() {
    let (rc, _, err) = run(&["nope-xyz", "--help"]);
    assert_eq!(rc, 2);
    assert!(err.contains("desconhecido"));
}

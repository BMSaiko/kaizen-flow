#![cfg(test)]
use std::fmt::Write;
use std::process::{Command, Stdio};

const SKIPPED: [&str; 1] = ["health"];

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

fn invoke(args: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("PATH", &root)
        .env("TMPDIR", &root)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let clean = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .replace(root.to_str().unwrap(), "<tmp>")
            .replace(env!("CARGO_PKG_VERSION"), "<version>")
    };
    format!(
        "## {}\nrc={}\n[stdout]\n{}[stderr]\n{}\n",
        args.join(" "),
        output.status.code().unwrap_or(-1),
        clean(&output.stdout),
        clean(&output.stderr)
    )
}

#[test]
fn dispatch_keeps_rc_stdout_and_stderr_per_command() {
    let mut actual = String::new();
    for command in commands() {
        if SKIPPED.contains(&command.as_str()) {
            continue;
        }
        actual
            .write_str(&invoke(&[&command, "--kf-unknown-flag"]))
            .unwrap();
    }
    let golden = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/dispatch.txt");
    if std::env::var_os("KF_BLESS").is_some() {
        std::fs::write(golden, &actual).unwrap();
    }
    assert_eq!(actual, std::fs::read_to_string(golden).unwrap());
}

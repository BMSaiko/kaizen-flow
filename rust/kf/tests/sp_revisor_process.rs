#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

const FAKE: &str = r#"#!/bin/sh
printf '%s\n' "$@" > "$FAKE_LOG/argv"
pwd -P > "$FAKE_LOG/cwd"
cat > "$FAKE_LOG/stdin"
[ -n "$FAKE_SLEEP" ] && exec sleep "$FAKE_SLEEP"
echo '[bloqueante] a.txt:1 partido | verificar: ler'
echo 'VEREDICTO: 1 bloqueantes, 0 menores'
"#;

fn git(repo: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(ok.status.success(), "{ok:?}");
}

fn setup() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    for d in ["repo", "bin", "log"] {
        std::fs::create_dir(dir.path().join(d)).unwrap();
    }
    let fake = dir.path().join("bin/claude");
    std::fs::write(&fake, FAKE).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        dir.path().join("sp.md"),
        "---\nslug: x\n---\n\n## 3. Objective\nFazer X.\n",
    )
    .unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "a"]);
    dir
}

fn review(dir: &Path, extra: &[&str], sleep: &str) -> Output {
    let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/.claude/modelos.json");
    let path = std::env::var("PATH").unwrap_or_default();
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .arg("sp-revisor")
        .arg("--sp")
        .arg(dir.join("sp.md"))
        .arg("--achados")
        .arg(dir.join("a.md"))
        .args(["--base", "main", "--cwd"])
        .arg(dir.join("repo"))
        .arg("--modelos")
        .arg(models)
        .args(extra)
        .env("PATH", format!("{}:{path}", dir.join("bin").display()))
        .env("FAKE_LOG", dir.join("log"))
        .env("FAKE_SLEEP", sleep)
        .output()
        .unwrap()
}

#[test]
fn the_real_process_gets_the_prompt_the_folder_and_the_session() {
    let dir = setup();
    let o = review(dir.path(), &[], "");
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert_eq!(o.status.code(), Some(0), "{err}");
    let log = |n: &str| std::fs::read_to_string(dir.path().join("log").join(n)).unwrap();
    assert!(log("stdin").contains("Fazer X."));
    let repo = dir.path().join("repo").canonicalize().unwrap();
    assert_eq!(log("cwd").trim(), repo.to_string_lossy());
    let argv = log("argv");
    let session = argv
        .lines()
        .skip_while(|l| *l != "--session-id")
        .nth(1)
        .unwrap();
    assert!(err.contains(session), "{err}");
    let saved = std::fs::read_to_string(dir.path().join("a.md")).unwrap();
    assert_eq!(saved, "[bloqueante] a.txt:1 partido | verificar: ler\n");
}

#[test]
fn a_slow_process_is_stopped_with_rc_3_and_no_findings() {
    let dir = setup();
    let o = review(dir.path(), &["--timeout", "1"], "30");
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    assert!(!dir.path().join("a.md").exists());
}

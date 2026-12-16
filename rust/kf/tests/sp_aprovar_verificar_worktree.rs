use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn setup() -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("kf-aprovar-wt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    let sp_dir = main.join("knowledge/projects/kaizen/p/sp/Doing");
    std::fs::create_dir_all(&sp_dir).unwrap();
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
    std::fs::write(
        sp_dir.join("s.md"),
        "---\nstatus: Doing\ncreated: 2026-12-12T00:00:00Z\nupdated: 2026-12-12T00:00:00Z\nslug: s\nproject: p\ndate: 2026-12-12\n---\nbody\n",
    )
    .unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-qm", "seed"]);
    (base, main)
}

fn kf(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_kf"))
        .current_dir(cwd)
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env_remove("KF_BIN")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn verify_sees_approval_written_in_the_sp_worktree() {
    let (_base, main) = setup();
    let ens = kf(&main, &["sb-worktree", "ensure", "s"]);
    assert!(
        ens.status.success(),
        "{}",
        String::from_utf8_lossy(&ens.stderr)
    );
    assert_eq!(
        kf(&main, &["sp-aprovar", "s", "--verificar"]).status.code(),
        Some(1)
    );
    let ap = kf(&main, &["sp-aprovar", "s", "--rondas", "1"]);
    assert_eq!(
        ap.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ap.stderr)
    );
    let v = kf(&main, &["sp-aprovar", "s", "--verificar"]);
    assert_eq!(
        v.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&v.stderr)
    );
}

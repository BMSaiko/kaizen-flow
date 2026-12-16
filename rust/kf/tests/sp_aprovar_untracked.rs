use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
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

fn setup() -> (PathBuf, PathBuf, &'static str) {
    let base = std::env::temp_dir().join(format!("kf-aprovar-untracked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let main = base.join("main");
    std::fs::create_dir_all(main.join("knowledge/projects/kaizen/p/sp/TODO")).unwrap();
    std::fs::create_dir_all(main.join("scripts")).unwrap();
    std::fs::write(main.join(format!("scripts/sb-agent.{PY}")), "").unwrap();
    git(&main, &["init", "-q", "-b", "master"]);
    std::fs::write(main.join("seed.txt"), "x").unwrap();
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-qm", "seed"]);
    let rel = "knowledge/projects/kaizen/p/sp/TODO/u.md";
    std::fs::write(
        main.join(rel),
        "---\nstatus: TODO\ncreated: 2026-12-12T00:00:00Z\nupdated: 2026-12-12T00:00:00Z\nslug: u\nproject: p\ndate: 2026-12-12\n---\nbody\n",
    )
    .unwrap();
    (base, main, rel)
}

#[test]
fn approving_a_never_committed_sp_carries_it_to_its_worktree() {
    let (_base, main, rel) = setup();
    let ens = kf(&main, &["sb-worktree", "ensure", "u"]);
    assert!(
        ens.status.success(),
        "{}",
        String::from_utf8_lossy(&ens.stderr)
    );
    let ap = kf(&main, &["sp-aprovar", "u", "--rondas", "1"]);
    assert_eq!(
        ap.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&ap.stderr)
    );
    assert!(!main.join(rel).exists());
    let wt = Command::new("git")
        .arg("-C")
        .arg(&main)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .unwrap();
    let listing = String::from_utf8_lossy(&wt.stdout).into_owned();
    let wt_path = listing
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .find(|p| Path::new(p) != main.canonicalize().unwrap())
        .expect("worktree");
    let carried = std::fs::read_to_string(Path::new(wt_path).join(rel)).unwrap();
    assert!(carried.contains("slug: u"));
    let verify = kf(&main, &["sp-aprovar", "u", "--verificar"]);
    assert_eq!(
        verify.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&verify.stderr)
    );
}

use kf_orq::sp_move::run;
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn start_commits_an_sp_that_was_never_committed() {
    std::env::remove_var("KF_ROOT");
    std::env::remove_var("KF_WT_REDIRECT");
    let base = std::env::temp_dir().join(format!("kf-sp-move-untracked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    let remote = base.join("remote.git");
    let wt = base.join("wt");
    std::fs::create_dir_all(repo.join("scripts")).unwrap();
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "t"]);
    git(&repo, &["config", "user.email", "t@t"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("scripts/sb-agent.py"), "").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent/abc",
            wt.to_str().unwrap(),
        ],
    );
    let sp = repo.join("knowledge/projects/kaizen/atlas/sp/TODO/abc.md");
    std::fs::create_dir_all(sp.parent().unwrap()).unwrap();
    std::fs::write(
        &sp,
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\n# abc\n",
    )
    .unwrap();
    std::env::set_var("KF_BIN", "true");
    std::env::set_current_dir(&repo).unwrap();
    let args: Vec<String> = ["abc", "--start"].iter().map(|s| s.to_string()).collect();
    let (out, err, rc) = run(&args);
    assert_eq!(rc, 0, "out={out} err={err}");
    assert!(repo
        .join("knowledge/projects/kaizen/atlas/sp/Doing/abc.md")
        .exists());
    assert!(!sp.exists());
    assert_eq!(
        git(&repo, &["log", "-1", "--format=%s"]),
        "vault: SP abc para Doing"
    );
    assert_eq!(
        git(
            &repo,
            &[
                "ls-files",
                "knowledge/projects/kaizen/atlas/sp/Doing/abc.md"
            ]
        ),
        "knowledge/projects/kaizen/atlas/sp/Doing/abc.md"
    );
}

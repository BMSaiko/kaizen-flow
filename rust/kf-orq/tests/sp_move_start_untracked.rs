#![cfg(test)]
use kf_orq::sp_move::run;
use std::path::Path;

fn git_trimmed(dir: &Path, args: &[&str]) -> String {
    kf_test::git(dir, args).trim().to_string()
}

#[test]
fn start_moves_a_central_sp_and_leaves_the_vault_untouched() {
    std::env::remove_var("KF_ROOT");
    std::env::remove_var("KF_WT_REDIRECT");
    let base = kf_test::scratch(&format!("kf-sp-move-untracked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    let remote = base.join("remote.git");
    let wt = base.join("wt");
    let central = base.join("central");
    std::fs::create_dir_all(repo.join("scripts")).unwrap();
    std::fs::create_dir_all(&remote).unwrap();
    std::fs::create_dir_all(central.join("atlas").join("TODO")).unwrap();
    git_trimmed(&remote, &["init", "-q", "--bare"]);
    git_trimmed(&repo, &["init", "-q", "-b", "main"]);
    git_trimmed(&repo, &["config", "user.name", "t"]);
    git_trimmed(&repo, &["config", "user.email", "t@t"]);
    git_trimmed(&repo, &["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("scripts/sb.py"), "").unwrap();
    git_trimmed(&repo, &["add", "-A"]);
    git_trimmed(&repo, &["commit", "-q", "-m", "init"]);
    git_trimmed(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git_trimmed(&repo, &["push", "-q", "-u", "origin", "main"]);
    git_trimmed(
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
    let sp = central.join("atlas").join("TODO").join("abc.md");
    std::fs::write(
        &sp,
        "---\nstatus: TODO\ncreated: 2026-10-01T10:00:00Z\nupdated: 2026-10-01T10:00:00Z\nslug: abc\nproject: atlas\n---\n# abc\n",
    )
    .unwrap();
    std::env::set_var("KF_SP_ROOT", &central);
    std::env::set_var("KF_BIN", "true");
    std::env::set_current_dir(&repo).unwrap();
    let args: Vec<String> = ["abc", "--start"].iter().map(|s| s.to_string()).collect();
    let (out, err, rc) = run(&args);
    assert_eq!(rc, 0, "out={out} err={err}");
    assert!(central.join("atlas").join("Doing").join("abc.md").exists());
    assert!(!sp.exists());
    assert_eq!(git_trimmed(&repo, &["log", "-1", "--format=%s"]), "init");
    assert!(git_trimmed(&repo, &["status", "--porcelain"]).is_empty());
}

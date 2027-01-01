use std::path::PathBuf;

fn repo(branch: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("analise-fixes-{branch}"));
    kf_test::git(&dir, &["init", "-q", "-b", branch]);
    std::fs::write(dir.join("a.rs"), "fn a() {}\n").ok();
    kf_test::git(&dir, &["add", "a.rs"]);
    kf_test::git(
        &dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "a",
        ],
    );
    dir
}

#[test]
fn default_branch_follows_the_repository() {
    assert_eq!(kf_git::default_branch(repo("master")), "master");
    assert_eq!(kf_git::default_branch(repo("main")), "main");
}

#[test]
fn comments_check_rejects_only_added_comments() {
    let dir = repo("master");
    let path = dir.to_string_lossy().into_owned();
    let run = || {
        let args: Vec<String> = ["diff", "--comments", "--repo", &path, "--base", "HEAD"]
            .map(String::from)
            .to_vec();
        kf_guard::run(&args, b"")
    };
    std::fs::write(dir.join("a.rs"), "fn a() {}\nfn b() {}\n").ok();
    assert_eq!(run().2, 0);
    std::fs::write(dir.join("a.rs"), "fn a() {}\n// note\n").ok();
    let (_, err, code) = run();
    assert_eq!(code, 1);
    assert!(err.contains("a.rs:2"), "{err}");
}

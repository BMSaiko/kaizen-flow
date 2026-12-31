#![cfg(test)]
#![cfg(unix)]
use serde_json::json;

fn run(args: &[&str], stdin: &str) -> String {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (out, err, rc) = kf_guard::run(&args, stdin.as_bytes());
    format!("{args:?} rc={rc} out={out:?} err={err:?}\n")
}

fn hook(tool: &str, key: &str, value: &str) -> String {
    let event = json!({"tool_name": tool, "tool_input": {key: value}});
    format!("{tool} {value:?} {}", run(&[], &event.to_string()))
}

fn hooks() -> String {
    [
        hook("Bash", "command", "ls"),
        hook("Bash", "command", "git push --force origin main"),
        hook("Bash", "command", "git stash"),
        hook("Bash", "command", "rm -rf build"),
        hook("Bash", "command", "cat .env"),
        hook("Write", "file_path", "/etc/kf-outside"),
        hook("Write", "file_path", "CLAUDE.md"),
    ]
    .concat()
}

#[test]
fn run_keeps_its_recorded_exits() {
    let root = std::fs::canonicalize(kf_test::scratch("kf-guard-run-exits")).unwrap();
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    kf_test::git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("CLAUDE.md"), "rules\n").unwrap();
    kf_test::git(&repo, &["add", "-A"]);
    kf_test::git(&repo, &["commit", "-qm", "seed"]);
    std::env::set_var("HOME", &root);
    std::env::remove_var("KAIZEN_ALLOW_PROTECTED");
    for var in kf_core::session::PROJECT_DIR_VARS {
        std::env::set_var(var, &repo);
    }
    std::env::set_current_dir(&repo).unwrap();

    let dir = repo.to_str().unwrap();
    let mut actual = run(&["mirror", "--repo", dir], "");
    actual += &run(&["mirror"], "");
    actual += &run(&["diff", "--repo", dir, "--base", "HEAD"], "");
    std::fs::write(repo.join("CLAUDE.md"), "changed\n").unwrap();
    actual += &run(&["diff", "--repo", dir, "--base", "HEAD"], "");
    actual += &run(&["diff", "--base", "HEAD"], "");
    actual += &run(&["check", "--command", "ls", "--cwd", dir], "");
    actual += &run(&[], "not json");
    actual += &run(&[], "[1]");
    for mode in ["enforce", "shadow", "off"] {
        std::env::set_var("KF_GUARD", mode);
        actual += &format!("mode {mode}\n{}", hooks());
    }

    let actual = actual.replace(root.to_str().unwrap(), "ROOT");
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    if std::env::var_os("KF_BLESS").is_some() {
        std::fs::write("tests/golden/run.txt", &actual).unwrap();
    }
    let recorded = std::fs::read_to_string("tests/golden/run.txt").unwrap();
    assert_eq!(actual, recorded);
}

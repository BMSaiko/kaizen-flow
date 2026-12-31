#![cfg(test)]
use std::fs;
use std::process::Command;

fn gate(command: &str) -> (String, String, i32) {
    let repo = tempfile::tempdir().unwrap();
    let ok = Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .args(["init", "-q"])
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let config = format!("{{\"gate\":{{\"full\":[\"{command}\"]}}}}");
    fs::write(repo.path().join("kaizen.config.json"), config).unwrap();
    let args = [
        "--full".to_string(),
        "--repo".to_string(),
        repo.path().display().to_string(),
    ];
    kf_guard::gate::run(&args)
}

#[test]
fn gate_runs_the_commands_in_a_repo_without_commits() {
    let (out, err, rc) = gate("true");
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("rc=0 true"), "{out}");
    let (_, err, rc) = gate("false");
    assert_eq!(rc, 1, "{err}");
}

#[test]
fn gate_passes_on_a_first_commit_without_origin_or_base_branch() {
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let ok = Command::new("git")
            .arg("-C")
            .arg(repo.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "core.hooksPath=/dev/null"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q", "-b", "trunk"]);
    let config = "{\"gate\":{\"full\":[\"true\"]}}";
    fs::write(repo.path().join("kaizen.config.json"), config).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    let args = ["--full", "--repo", &repo.path().display().to_string()].map(String::from);
    let (out, err, rc) = kf_guard::gate::run(&args);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("selo "), "{out}");
}

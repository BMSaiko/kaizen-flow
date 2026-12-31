#![cfg(test)]
#![cfg(unix)]
use kf_guard::repo_guard::check_branch;
use std::path::Path;
use std::process::Command;

fn init(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    for args in [
        &["init", "-q", "-b", "master"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "seed",
        ][..],
    ] {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }
}

#[test]
fn home_relative_paths_reach_the_other_repository() {
    let root = kf_test::scratch("kf-guard-branch-home");
    let (vault, other) = (root.join("vault"), root.join("other"));
    init(&vault);
    init(&other);
    std::env::set_var("HOME", &root);
    for var in kf_core::session::PROJECT_DIR_VARS {
        std::env::set_var(var, &vault);
    }
    let cwd = vault.to_str().unwrap();
    for command in [
        "cd ~/other && git switch -c topic",
        "cd $HOME/other && git checkout -b topic",
        "git -C ~/other switch -c topic",
    ] {
        assert_eq!(check_branch(command, cwd), None, "{command}");
    }
    for command in [
        "git switch -c topic",
        "cd ~/vault && git checkout -b topic",
        "git -C ~/vault switch -c topic",
    ] {
        assert!(check_branch(command, cwd).is_some(), "{command}");
    }
}

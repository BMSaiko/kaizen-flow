use std::path::Path;
use std::time::Duration;

use crate::cli;
use crate::cmd::deploy_commit_hook::find_repos;
use crate::root::vault_root;

const REQUIRED_EMAIL: &str = "1221514@isep.ipp.pt";
const REQUIRED_NAME: &str = "Bruno Silva";

fn run_cmd(cmd: &[String], cwd: &Path) -> (i32, String, String) {
    let refs: Vec<&str> = cmd.iter().map(String::as_str).collect();
    match kf_orq::proc::run(&refs, Some(&cwd.to_string_lossy()), Duration::from_secs(30)) {
        Ok(s) => (s.rc, s.stdout, s.stderr),
        Err(e) => (-1, String::new(), e),
    }
}

fn set_repo_config(repo: &Path) -> (bool, String) {
    let email = [
        "git".to_string(),
        "-C".to_string(),
        repo.to_string_lossy().to_string(),
        "config".to_string(),
        "user.email".to_string(),
        REQUIRED_EMAIL.to_string(),
    ];
    let (rc, _, _) = run_cmd(&email, repo);
    if rc != 0 {
        return (false, format!("Failed to set email: {}", repo.display()));
    }
    let name = [
        "git".to_string(),
        "-C".to_string(),
        repo.to_string_lossy().to_string(),
        "config".to_string(),
        "user.name".to_string(),
        REQUIRED_NAME.to_string(),
    ];
    let (rc, _, _) = run_cmd(&name, repo);
    if rc != 0 {
        return (false, format!("Failed to set name: {}", repo.display()));
    }
    (true, String::new())
}

fn check_repo_config(repo: &Path) -> (bool, String) {
    let email = [
        "git".to_string(),
        "-C".to_string(),
        repo.to_string_lossy().to_string(),
        "config".to_string(),
        "user.email".to_string(),
    ];
    let (rc, stdout, _) = run_cmd(&email, repo);
    if rc != 0 || stdout.trim() != REQUIRED_EMAIL {
        return (false, format!("Wrong email: {}", stdout.trim()));
    }
    let name = [
        "git".to_string(),
        "-C".to_string(),
        repo.to_string_lossy().to_string(),
        "config".to_string(),
        "user.name".to_string(),
    ];
    let (rc, stdout, _) = run_cmd(&name, repo);
    if rc != 0 || stdout.trim() != REQUIRED_NAME {
        return (false, format!("Wrong name: {}", stdout.trim()));
    }
    (true, String::new())
}

pub fn run(args: &[String]) -> u8 {
    let raiz = vault_root();
    let repos = match cli::valor(args, "--repo") {
        Some(r) => {
            let repo_path = raiz.join(r);
            if repo_path.exists() {
                vec![repo_path]
            } else {
                vec![]
            }
        }
        None => find_repos(&raiz),
    };
    println!("Processing {} repo(s)...", repos.len());
    if cli::tem(args, "--check") {
        let mut ok_count = 0usize;
        for repo in &repos {
            let (ok, msg) = check_repo_config(repo);
            if ok {
                ok_count += 1;
            } else {
                let rel = repo.strip_prefix(&raiz).unwrap_or(repo);
                println!("  FAIL: {} - {msg}", rel.display());
            }
        }
        println!();
        println!("OK: {ok_count}/{}", repos.len());
    } else {
        for repo in &repos {
            let (ok, msg) = set_repo_config(repo);
            let rel = repo.strip_prefix(&raiz).unwrap_or(repo);
            if ok {
                println!("  OK: {}", rel.display());
            } else {
                println!("  FAIL: {} - {msg}", rel.display());
            }
        }
    }
    0
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::path::PathBuf;

    fn repo_fake(dir: &Path, name: &str) -> PathBuf {
        let repo = dir.join(name);
        std::fs::create_dir_all(&repo).unwrap();
        let (rc, _, _) = run_cmd(
            &["git".to_string(), "init".to_string(), "-q".to_string()],
            &repo,
        );
        assert_eq!(rc, 0);
        repo
    }

    #[test]
    fn set_e_check_config_num_repo_git() {
        let dir =
            std::env::temp_dir().join(format!("setup-git-author-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let repo = repo_fake(&dir, "r1");
        let (ok, _) = set_repo_config(&repo);
        assert!(ok);
        let (ok, msg) = check_repo_config(&repo);
        assert!(ok, "{msg}");
        let (rc, stdout, _) = run_cmd(
            &[
                "git".to_string(),
                "-C".to_string(),
                repo.to_string_lossy().to_string(),
                "config".to_string(),
                "user.email".to_string(),
            ],
            &repo,
        );
        assert_eq!(rc, 0);
        assert_eq!(stdout.trim(), REQUIRED_EMAIL);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_falha_com_email_errado() {
        let dir =
            std::env::temp_dir().join(format!("setup-git-author-test2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let repo = repo_fake(&dir, "r1");
        let (rc, _, _) = run_cmd(
            &[
                "git".to_string(),
                "-C".to_string(),
                repo.to_string_lossy().to_string(),
                "config".to_string(),
                "user.email".to_string(),
                "outro@exemplo.com".to_string(),
            ],
            &repo,
        );
        assert_eq!(rc, 0);
        let (ok, msg) = check_repo_config(&repo);
        assert!(!ok);
        assert!(msg.contains("Wrong email"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

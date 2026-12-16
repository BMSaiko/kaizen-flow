use std::path::{Path, PathBuf};

use crate::root::vault_root;

pub(crate) fn find_repos(raiz: &Path) -> Vec<PathBuf> {
    let mut repos: Vec<PathBuf> = vec![];
    fn walk(dir: &Path, repos: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == ".git") {
                    repos.push(p.parent().map(Path::to_path_buf).unwrap_or_default());
                }
                walk(&p, repos);
            }
        }
    }
    walk(raiz, &mut repos);
    repos.sort();
    repos.dedup();
    repos
}

fn deploy_hook(template: &Path, repo: &Path) -> bool {
    let hook = repo.join(".git").join("hooks").join("commit-msg");
    match std::fs::copy(template, &hook) {
        Ok(_) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755));
            }
            true
        }
        Err(e) => {
            println!("Error deploying to {}: {e}", repo.display());
            false
        }
    }
}

pub fn run(args: &[String]) -> u8 {
    let raiz = vault_root();
    let template = raiz
        .join("knowledge")
        .join("infra")
        .join("templates")
        .join("commit-msg-hook");
    if !template.exists() {
        println!("ERROR: Hook template not found: {}", template.display());
        return 1;
    }
    let repos = match crate::cli::valor(args, "--repo") {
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
    println!("Deploying hook to {} repo(s)...", repos.len());
    let mut ok = 0usize;
    for repo in &repos {
        if deploy_hook(&template, repo) {
            ok += 1;
            let rel = repo.strip_prefix(&raiz).unwrap_or(repo);
            println!("  OK: {}", rel.display());
        } else {
            let rel = repo.strip_prefix(&raiz).unwrap_or(repo);
            println!("  FAIL: {}", rel.display());
        }
    }
    println!();
    println!("Deployed to {ok}/{} repos", repos.len());
    0
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn find_repos_encontra_git_dirs_e_ignora_git_files() {
        let dir = std::env::temp_dir().join(format!("deploy-hook-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("repo-a/.git/hooks")).unwrap();
        std::fs::create_dir_all(dir.join("repo-b/.git")).unwrap();
        std::fs::create_dir_all(dir.join("nao-repo")).unwrap();
        std::fs::write(dir.join("repo-b/.git-file"), b"x").unwrap();
        let repos = find_repos(&dir);
        assert_eq!(repos.len(), 2);
        assert!(repos[0].ends_with("repo-a"));
        assert!(repos[1].ends_with("repo-b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn deploy_hook_copia_e_torna_executavel() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("deploy-hook-test2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git/hooks")).unwrap();
        std::fs::write(dir.join("template"), b"#!/bin/sh\nexit 0\n").unwrap();
        assert!(deploy_hook(&dir.join("template"), &dir));
        let hook = dir.join(".git/hooks/commit-msg");
        assert!(hook.is_file());
        let mode = std::fs::metadata(&hook).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deploy_hook_falha_quando_hooks_ausente() {
        let dir = std::env::temp_dir().join(format!("deploy-hook-test3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("repo/.git")).unwrap();
        std::fs::write(dir.join("template"), b"x").unwrap();
        assert!(!deploy_hook(&dir.join("template"), &dir.join("repo")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

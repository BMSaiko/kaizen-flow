use std::path::{Path, PathBuf};

const KF_PROJECT: &str = "kaizenflow";
const KF_REPO: &str = "kaizen-flow";

pub fn front_value(text: &str, key: &str) -> String {
    let head = text.split("---").nth(1).unwrap_or("");
    head.lines()
        .find_map(|l| l.strip_prefix(&format!("{key}:")))
        .and_then(|v| v.split_whitespace().next())
        .unwrap_or("")
        .to_string()
}

fn code_root() -> PathBuf {
    let env = std::env::var("SB_CODE_ROOT").unwrap_or_default();
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let t = env.trim();
    if t.is_empty() {
        home.join("Documents/code")
    } else {
        match t.strip_prefix("~/") {
            Some(r) => home.join(r),
            None => PathBuf::from(t),
        }
    }
}

pub fn gates_repo(project: &str, declared: &str) -> Option<PathBuf> {
    let name = if !declared.is_empty() {
        declared
    } else if project == KF_PROJECT {
        KF_REPO
    } else {
        project
    };
    if name.is_empty() || name.starts_with('.') {
        return None;
    }
    let direct = PathBuf::from(name);
    let dir = if direct.is_absolute() {
        direct
    } else if name.contains('/') {
        return None;
    } else {
        code_root().join(name)
    };
    dir.is_dir().then_some(dir)
}

pub fn repo_of_sp(sp_path: &std::path::Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(sp_path).ok()?;
    let project = front_value(&text, "project");
    let declared = front_value(&text, "repo");
    gates_repo(&project, &declared)
}

pub fn gates_repo_for_sp(sp_path: &std::path::Path) -> Option<PathBuf> {
    let repo = repo_of_sp(sp_path)?;
    let slug = sp_path.file_stem()?.to_string_lossy().into_owned();
    crate::sb_worktree::worktree_for_slug(&repo, &slug)
        .ok()
        .flatten()
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .and_then(|cwd| worktree_containing(&repo, &cwd))
                .filter(|top| {
                    let ours = branch_of(top).is_some_and(|b| branch_matches(&b, &slug));
                    if !ours {
                        eprintln!(
                            "warning: {} is not the worktree of {slug}; gates run in {}",
                            top.display(),
                            repo.display()
                        );
                    }
                    ours
                })
        })
        .or(Some(repo))
}

fn branch_of(dir: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn without_date(slug: &str) -> &str {
    let Some(at) = slug
        .len()
        .checked_sub(11)
        .filter(|&i| slug.is_char_boundary(i))
    else {
        return slug;
    };
    let dated = slug[at..].chars().enumerate().all(|(i, c)| match i {
        0 | 5 | 8 => c == '-',
        _ => c.is_ascii_digit(),
    });
    if dated {
        &slug[..at]
    } else {
        slug
    }
}

fn branch_matches(branch: &str, slug: &str) -> bool {
    let name = without_date(branch.rsplit('/').next().unwrap_or(branch));
    let stem = without_date(slug);
    name == stem || (name.contains('-') && stem.ends_with(&format!("-{name}")))
}

pub fn worktree_containing(repo: &Path, dir: &Path) -> Option<PathBuf> {
    let main = crate::sb_worktree::main_worktree(repo)?;
    if crate::sb_worktree::main_worktree(dir)? != main {
        return None;
    }
    let top = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let top = PathBuf::from(String::from_utf8_lossy(&top.stdout).trim());
    (top != main).then_some(top)
}

pub fn gate_cwd(cwd: &str, repo: &Path) -> String {
    let p = Path::new(cwd);
    if p.is_absolute() {
        return cwd.to_string();
    }
    if cwd == "." {
        return repo.to_string_lossy().into_owned();
    }
    repo.join(p).to_string_lossy().into_owned()
}

#[cfg(test)]
mod worktree_tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    #[test]
    fn only_the_branch_of_the_sp_matches() {
        let slug = "improvement-backlog-kf-bugs-loop-2026-12-22";
        assert!(branch_matches("agent/kf-bugs-loop", slug));
        assert!(branch_matches(&format!("agent/{slug}"), slug));
        assert!(!branch_matches("agent/other-sp", slug));
        assert!(!branch_matches("agent/loop", slug));
    }

    #[test]
    fn current_worktree_of_the_same_repo_wins_over_main() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().canonicalize().unwrap().join("repo");
        let linked = repo.with_file_name("linked");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["commit", "-q", "--allow-empty", "-m", "x"]);
        git(&repo, &["worktree", "add", "-q", linked.to_str().unwrap()]);
        assert_eq!(worktree_containing(&repo, &linked), Some(linked.clone()));
        assert_eq!(worktree_containing(&repo, &repo), None);
        assert_eq!(worktree_containing(&repo, tmp.path()), None);
    }
}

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
        .or_else(|| matching_worktree(&repo, &slug))
        .or(Some(repo))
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

pub fn matching_worktree(repo: &Path, slug: &str) -> Option<PathBuf> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let found: Vec<PathBuf> = text
        .split("\n\n")
        .skip(1)
        .filter_map(|block| {
            let path = block.lines().find_map(|l| l.strip_prefix("worktree "))?;
            let branch = block
                .lines()
                .find_map(|l| l.strip_prefix("branch refs/heads/"))?;
            branch_matches(branch, slug).then(|| PathBuf::from(path))
        })
        .collect();
    match found.as_slice() {
        [one] => Some(one.clone()),
        [] => None,
        many => {
            eprintln!(
                "warning: {} worktrees match {slug}; gates run in {}",
                many.len(),
                repo.display()
            );
            None
        }
    }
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

    #[test]
    fn only_the_branch_of_the_sp_matches() {
        let slug = "improvement-backlog-kf-bugs-loop-2026-12-22";
        assert!(branch_matches("agent/kf-bugs-loop", slug));
        assert!(branch_matches(&format!("agent/{slug}"), slug));
        assert!(!branch_matches("agent/other-sp", slug));
        assert!(!branch_matches("agent/loop", slug));
    }
}

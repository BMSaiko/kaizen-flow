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
        .or(Some(repo))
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

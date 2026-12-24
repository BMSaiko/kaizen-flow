use crate::plan_validate::errors_cutouts;
use std::path::{Path, PathBuf};

const PLAN_FOLDERS: [&str; 2] = ["_approved", "_draft"];

pub fn plan_dirs(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    if let Some(main) = kf_wt::sb_worktree::main_worktree(root) {
        if !roots.contains(&main) {
            roots.push(main);
        }
    }
    let mut dirs = Vec::new();
    for base in roots {
        let projects = base.join("knowledge").join("projects");
        let Ok(entries) = std::fs::read_dir(&projects) else {
            continue;
        };
        let mut names: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        names.sort();
        for project in names {
            for folder in PLAN_FOLDERS {
                dirs.push(project.join("plans").join(folder));
            }
        }
    }
    dirs
}

fn central_plan_dirs(sp_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(sp_root) else {
        return Vec::new();
    };
    let mut names: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    names.sort();
    names
        .iter()
        .flat_map(|project| PLAN_FOLDERS.map(|folder| project.join("plans").join(folder)))
        .filter(|dir| dir.is_dir())
        .collect()
}

pub fn plan_dirs_for(root: &Path, slug: &str) -> Vec<PathBuf> {
    let mut dirs = plan_dirs(root);
    dirs.extend(central_plan_dirs(&crate::sp_resolve::sp_root()));
    if let Ok(Some(worktree)) = kf_wt::sb_worktree::worktree_for_slug(root, slug) {
        for dir in plan_dirs(&worktree) {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

fn searched_roots(dirs: &[PathBuf]) -> String {
    let mut roots: Vec<String> = dirs
        .iter()
        .filter_map(|d| d.ancestors().nth(3))
        .map(|p| p.display().to_string())
        .collect();
    roots.sort();
    roots.dedup();
    if roots.is_empty() {
        "no directory with a knowledge/projects folder".to_string()
    } else {
        roots.join(", ")
    }
}

pub fn find_plan(dirs: &[PathBuf], slug: &str) -> Option<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with("_PLAN_") || !name.ends_with(".md") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if text.contains(slug) {
                let at = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                found.push((at, path));
            }
        }
    }
    found.sort();
    found.pop().map(|(_, p)| p)
}

pub fn cuts_error(plan: &Path) -> Option<String> {
    let text = std::fs::read_to_string(plan).ok()?;
    let errors = errors_cutouts(&text);
    if errors.is_empty() {
        return None;
    }
    Some(format!(
        "order 1-5 (requirements, delete, simplify, speed up, automate): step 2 missing in {}: {}; add `## Cortes` with at least one item or `- nenhum: <razão>`, then `kf plan-validate {}`",
        plan.display(),
        errors.join("; "),
        plan.display()
    ))
}

pub fn plan_error(dirs: &[PathBuf], slug: &str) -> Option<String> {
    cuts_error(&find_plan(dirs, slug)?)
}

pub fn da_error(dirs: &[PathBuf], slug: &str) -> Option<String> {
    match find_plan(dirs, slug) {
        Some(plan) => cuts_error(&plan),
        None => Some(format!(
            "order 1-5: no dp found for {slug}: no _PLAN_*.md mentioning it in <root>/knowledge/projects/*/plans/{{_approved,_draft}} or <sp root>/<project>/plans/{{_approved,_draft}} (searched: {}); write the plan with a `## Cortes` section (phase dp) before phase da",
            searched_roots(dirs)
        )),
    }
}

pub fn modo_of(sp_text: &str) -> String {
    let mut inside = false;
    for line in sp_text.lines() {
        let t = line.trim();
        if t == "---" {
            if inside {
                break;
            }
            inside = true;
            continue;
        }
        if inside {
            if let Some(v) = t.strip_prefix("modo:") {
                return v
                    .trim()
                    .trim_matches(|c| c == '"' || c == '\'')
                    .to_lowercase();
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(cuts: &str) -> String {
        format!("---\nstatus: draft\n---\n# t\nslug-x\n## Risks\nx\n## Out of Scope\ny\n{cuts}")
    }

    fn setup(cuts: Option<&str>) -> (tempfile::TempDir, Vec<PathBuf>) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("knowledge/projects/p/plans/_approved");
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(c) = cuts {
            std::fs::write(dir.join("_PLAN_1.md"), plan(c)).unwrap();
        }
        let dirs = vec![dir];
        (t, dirs)
    }

    #[test]
    fn plan_without_cuts_is_refused_with_path_and_step() {
        let (_t, dirs) = setup(Some(""));
        let msg = plan_error(&dirs, "slug-x").unwrap();
        assert!(msg.contains("_PLAN_1.md") && msg.contains("step 2"));
        assert!(da_error(&dirs, "slug-x").is_some());
    }

    #[test]
    fn plan_with_cuts_or_nenhum_passes() {
        for c in [
            "## Cortes\n- fase extra\n",
            "## Cortes\n- nenhum: nada a cortar\n",
        ] {
            let (_t, dirs) = setup(Some(c));
            assert!(plan_error(&dirs, "slug-x").is_none());
            assert!(da_error(&dirs, "slug-x").is_none());
        }
    }

    #[test]
    fn missing_plan_passes_preflight_but_blocks_da() {
        let (_t, dirs) = setup(None);
        assert!(plan_error(&dirs, "slug-x").is_none());
        let msg = da_error(&dirs, "slug-x").unwrap();
        assert!(msg.contains("no dp found"));
        assert!(msg.contains("<sp root>/<project>/plans"));
    }

    #[test]
    fn frontmatter_readers() {
        let t = "---\nmodo: Auto\n---\nbody modo: x\n";
        assert_eq!(modo_of(t), "auto");
        assert_eq!(modo_of("no frontmatter"), "");
    }
}

#[cfg(test)]
mod worktree_plan_tests {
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
    fn finds_the_plan_in_the_sp_worktree_and_names_searched_roots() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().canonicalize().unwrap().join("vault");
        let linked = repo.with_file_name("linked");
        std::fs::create_dir_all(repo.join("knowledge/projects/p")).unwrap();
        std::fs::write(repo.join("knowledge/projects/p/a.md"), "a").unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "x"]);
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "agent/my-sp",
                linked.to_str().unwrap(),
            ],
        );
        let plans = linked.join("knowledge/projects/p/plans/_approved");
        std::fs::create_dir_all(&plans).unwrap();
        std::fs::write(plans.join("_PLAN_x.md"), "my-sp").unwrap();

        let dirs = plan_dirs_for(&repo, "my-sp");
        assert_eq!(find_plan(&dirs, "my-sp"), Some(plans.join("_PLAN_x.md")));
        let message = da_error(&dirs, "absent").unwrap();
        assert!(message.contains("searched:"), "{message}");
        assert!(message.contains(&repo.display().to_string()), "{message}");
    }

    #[test]
    fn plan_of_a_central_sp_is_found_next_to_the_sp() {
        let store = tempfile::tempdir().unwrap();
        let plans = store.path().join("proj/plans/_approved");
        std::fs::create_dir_all(&plans).unwrap();
        std::fs::write(plans.join("_PLAN_x.md"), "central-sp").unwrap();

        let dirs = central_plan_dirs(store.path());

        assert_eq!(
            find_plan(&dirs, "central-sp"),
            Some(plans.join("_PLAN_x.md"))
        );
    }
}

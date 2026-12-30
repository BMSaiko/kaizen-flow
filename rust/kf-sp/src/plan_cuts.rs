use crate::plan_validate::{cutouts_body, errors_cutouts};
use std::path::{Path, PathBuf};

const PLAN_FOLDERS: [&str; 2] = ["_approved", "_draft"];

pub const REQUIRED_STEPS: [(&str, &str); 3] = [
    ("requisitos", "<o que se pede> (dono: <nome da pessoa>)"),
    ("eliminado", "<o que se cortou>"),
    ("simplificado", "<o que ficou mais simples>"),
];
const LATER_STEPS: [&str; 2] = ["acelerado", "automatizado"];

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
    if let Some(vault) = crate::sp_metrics::configured_reports_root() {
        for dir in plan_dirs(&vault) {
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

#[derive(Debug, PartialEq)]
pub struct CutsGap {
    pub blocking: bool,
    pub message: String,
    pub detail: String,
}

impl CutsGap {
    pub fn detailed(&self) -> String {
        format!("{} ({})", self.message, self.detail)
    }
}

fn step_value<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let item = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?;
    Some(item.trim().strip_prefix(label)?.strip_prefix(':')?.trim())
}

fn answered(label: &str, value: &str) -> bool {
    if value == "nenhum" || value.starts_with("nenhum:") {
        return value
            .strip_prefix("nenhum:")
            .is_some_and(|reason| !reason.trim().is_empty());
    }
    if label != REQUIRED_STEPS[0].0 {
        return !value.is_empty();
    }
    value
        .strip_suffix(')')
        .and_then(|v| v.rsplit_once("(dono:"))
        .is_some_and(|(what, owner)| !what.trim().is_empty() && !owner.trim().is_empty())
}

fn step_problems(sp_text: &str) -> Vec<String> {
    let mut given = [false; REQUIRED_STEPS.len()];
    let mut wrong = [false; REQUIRED_STEPS.len()];
    let mut early = None;
    for line in cutouts_body(sp_text).unwrap_or("").lines().map(str::trim) {
        for (index, (label, _)) in REQUIRED_STEPS.iter().enumerate() {
            if let Some(value) = step_value(line, label) {
                let ok = answered(label, value);
                given[index] |= ok;
                wrong[index] |= !ok;
            }
        }
        for label in LATER_STEPS {
            let filled = step_value(line, label).is_some_and(|v| !v.is_empty());
            if filled && !given.iter().all(|g| *g) {
                early.get_or_insert(label);
            }
        }
    }
    let mut problems: Vec<String> = REQUIRED_STEPS
        .iter()
        .enumerate()
        .filter(|(index, _)| !given[*index] || wrong[*index])
        .map(|(_, (label, hint))| {
            format!("write `- {label}: {hint}` or `- {label}: nenhum: <razão>`")
        })
        .collect();
    if let Some(label) = early {
        problems.push(format!(
            "move `- {label}:` after the requisitos, eliminado and simplificado lines"
        ));
    }
    problems
}

pub fn cuts_gap(sp_text: &str, dirs: &[PathBuf], slug: &str) -> Option<CutsGap> {
    if crate::schema::cuts_steps_required(sp_text) {
        let problems = step_problems(sp_text);
        if problems.is_empty() {
            return None;
        }
        return Some(CutsGap {
            blocking: true,
            message: format!(
                "order 1-5: {slug} has unanswered steps in `## Cortes`: {}",
                problems.join("; ")
            ),
            detail: "a dp plan does not answer them".to_string(),
        });
    }
    if errors_cutouts(sp_text).is_empty() {
        return None;
    }
    let plan_error = match find_plan(dirs, slug) {
        Some(plan) => Some(cuts_error(&plan)?),
        None => None,
    };
    Some(CutsGap {
        blocking: crate::schema::cuts_required(sp_text),
        message: format!(
            "order 1-5: {slug} lists no cuts: add `## Cortes` to the SP with at least one item or `- nenhum: <razão>`"
        ),
        detail: plan_error.unwrap_or_else(|| format!("searched: {}", searched_roots(dirs))),
    })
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

    const NEW_SP: &str = "---\ndate: 2026-12-28\n---\n# t\n";
    const STEPS_SP: &str = "---\ndate: 2030-01-01\n---\n# t\n";
    const ANSWERS: [&str; 3] = [
        "- requisitos: x (dono: Ana Silva)",
        "- eliminado: y",
        "- simplificado: z",
    ];

    fn steps(lines: &[&str]) -> Option<CutsGap> {
        let (_t, dirs) = setup(Some("## Cortes\n- extra phase\n"));
        let sp = format!("{STEPS_SP}## Cortes\n{}\n", lines.join("\n"));
        cuts_gap(&sp, &dirs, "slug-x")
    }

    #[test]
    fn answered_steps_pass() {
        assert_eq!(steps(&ANSWERS), None);
        assert_eq!(
            steps(&[
                "- requisitos: nenhum: internal tidy",
                "- eliminado: nenhum: nothing to drop",
                "- simplificado: nenhum: already minimal",
            ]),
            None
        );
        let mut more = ANSWERS.to_vec();
        more.extend([
            "- eliminado: w",
            "- free item",
            "- acelerado: a",
            "- automatizado: b",
        ]);
        assert_eq!(steps(&more), None);
        let mut blank = ANSWERS.to_vec();
        blank.insert(0, "- acelerado:");
        assert_eq!(steps(&blank), None);
    }

    #[test]
    fn each_missing_step_is_refused_and_named() {
        for (skip, label) in ["requisitos", "eliminado", "simplificado"]
            .iter()
            .enumerate()
        {
            let mut lines = ANSWERS.to_vec();
            lines.remove(skip);
            let gap = steps(&lines).unwrap();
            assert!(gap.blocking);
            let line = format!("`- {label}: ");
            assert!(gap.message.contains(&line), "{}", gap.message);
        }
    }

    #[test]
    fn bad_answers_are_refused() {
        for (index, bad) in [
            (1, "- eliminado:"),
            (2, "- simplificado: nenhum:"),
            (2, "- simplificado: nenhum"),
            (0, "- requisitos: x"),
            (0, "- requisitos: x (dono: )"),
            (0, "- requisitos: (dono: Ana Silva)"),
        ] {
            let mut lines = ANSWERS.to_vec();
            lines[index] = bad;
            assert!(steps(&lines).is_some(), "{bad}");
        }
        let mut extra = ANSWERS.to_vec();
        extra.push("- eliminado:");
        assert!(steps(&extra).is_some());
    }

    #[test]
    fn speed_up_and_automate_come_after_the_first_three() {
        for late in ["- acelerado: a", "- automatizado: b"] {
            let mut lines = ANSWERS.to_vec();
            lines.insert(2, late);
            let gap = steps(&lines).unwrap();
            assert!(gap.message.contains("after"), "{}", gap.message);
        }
    }

    #[test]
    fn exempt_sps_keep_the_old_rule() {
        let (_t, dirs) = setup(None);
        for field in ["origem: auditar:x", "kind: program"] {
            let sp = format!("---\ndate: 2030-01-01\n{field}\n---\n## Cortes\n- x\n");
            assert_eq!(cuts_gap(&sp, &dirs, "slug-x"), None);
        }
        let old = format!("{OLD_SP}## Cortes\n- x\n");
        assert_eq!(cuts_gap(&old, &dirs, "slug-x"), None);
    }
    const OLD_SP: &str = "---\ndate: 2026-01-01\n---\n# t\n";

    #[test]
    fn cuts_in_the_sp_need_no_plan() {
        let (_t, dirs) = setup(None);
        for cuts in ["## Cortes\n- extra phase\n", "## Cortes\n- nenhum: nada\n"] {
            assert_eq!(cuts_gap(&format!("{NEW_SP}{cuts}"), &dirs, "slug-x"), None);
        }
    }

    #[test]
    fn cuts_in_a_dp_plan_still_count() {
        let (_t, dirs) = setup(Some("## Cortes\n- extra phase\n"));
        assert_eq!(cuts_gap(NEW_SP, &dirs, "slug-x"), None);
    }

    #[test]
    fn missing_cuts_block_a_new_sp_and_only_warn_an_old_one() {
        for plan in [None, Some("")] {
            let (_t, dirs) = setup(plan);
            assert!(cuts_gap(NEW_SP, &dirs, "slug-x").unwrap().blocking);
            assert!(!cuts_gap(OLD_SP, &dirs, "slug-x").unwrap().blocking);
            let empty = format!("{NEW_SP}## Cortes\n\n");
            assert!(cuts_gap(&empty, &dirs, "slug-x").unwrap().blocking);
        }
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
        let message = cuts_gap("", &dirs, "absent").unwrap().detailed();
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

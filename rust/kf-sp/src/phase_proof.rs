use std::path::{Path, PathBuf};

const EXPLICIT: [(&str, &str, &str); 11] = [
    ("preparar", "preparar", "preparar"),
    ("entender", "preparar", "entender"),
    ("dr", "preparar", "dr"),
    ("grill", "preparar", "grill"),
    ("plano", "preparar", "plano"),
    ("dp", "preparar", "dp"),
    ("fazer", "fazer", "fazer"),
    ("da", "fazer", "da"),
    ("docs", "fechar", "docs"),
    ("report", "fechar", "report"),
    ("reflect", "fechar", "reflect"),
];

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn toplevel(root: &Path) -> Option<PathBuf> {
    kf_git::stdout_in(root, &["rev-parse", "--show-toplevel"])
        .map(|s| canonical(Path::new(s.trim())))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Origin {
    Checkout,
    Repository,
}

fn main_of(path: &Path) -> PathBuf {
    kf_wt::sb_worktree::main_worktree(path).map_or_else(|| canonical(path), |p| canonical(&p))
}

fn slug_of(sp: &str) -> String {
    let path = Path::new(sp);
    crate::sp_journal::frontmatter_slug(path).unwrap_or_else(|| {
        path.file_name()
            .map(|n| n.to_string_lossy().trim_end_matches(".md").to_string())
            .unwrap_or_default()
    })
}

fn doing_sp_of(here: &Path, sp: Option<&str>, origin: Origin) -> Result<String, String> {
    let wanted = sp
        .map(slug_of)
        .or_else(|| std::env::var("KF_SLUG").ok())
        .filter(|s| !s.is_empty());
    let home = main_of(here);
    let mut found: Vec<String> = crate::sp_find::collect_with_central(here)
        .into_iter()
        .filter(|s| s.status == "Doing")
        .filter(|s| wanted.as_ref().is_none_or(|w| *w == s.slug))
        .filter(|s| {
            let own_checkout = kf_wt::gates_repo::gates_repo_for_sp(&s.path)
                .is_some_and(|p| canonical(&p) == here);
            own_checkout
                || (origin == Origin::Repository
                    && (wanted.is_some() || home == here)
                    && kf_wt::gates_repo::repo_of_sp(&s.path).is_some_and(|p| main_of(&p) == home))
        })
        .map(|s| s.slug)
        .collect();
    found.sort();
    found.dedup();
    match (found.as_slice(), wanted) {
        ([slug], _) => Ok(slug.clone()),
        ([], Some(w)) => Err(format!(
            "SP {w} is not in Doing for this checkout; if it is in TODO: kf sp-move {w} --start"
        )),
        ([], None) => Err("no SP in Doing for this checkout".into()),
        (many, _) => Err(format!(
            "several SPs in Doing for this repository: {}",
            many.join(", ")
        )),
    }
}

pub fn sp_on_branch(root: &Path, branch: &str) -> Result<String, String> {
    let here = toplevel(root).ok_or("not a git repository")?;
    let home = main_of(&here);
    let name = branch.strip_prefix("agent/").unwrap_or(branch);
    let key = format!("sbwt.{name}.slug");
    let owner = crate::sp_report::git_line(&here, &["config", "--get", &key]);
    let mut found: Vec<String> = crate::sp_find::collect_with_central(&here)
        .into_iter()
        .filter(|s| s.status == "Doing")
        .filter(|s| kf_wt::gates_repo::branch_matches(branch, &s.slug) || s.slug == owner)
        .filter(|s| kf_wt::gates_repo::repo_of_sp(&s.path).is_some_and(|p| main_of(&p) == home))
        .map(|s| s.slug)
        .collect();
    found.sort();
    found.dedup();
    match found.as_slice() {
        [slug] => Ok(slug.clone()),
        _ => Err(format!(
            "branch {branch} does not identify one SP in Doing; use --sp <slug>"
        )),
    }
}

pub fn covers_branch(root: &Path, base: &str) -> Result<(), String> {
    let here = toplevel(root).ok_or("not a git repository")?;
    let config = kf_config::ler(&here);
    let main = config
        .get("desenvolvimento")
        .and_then(|d| d.get("ramo_principal"))
        .and_then(|b| b.as_str())
        .filter(|b| !b.is_empty())
        .map_or_else(|| kf_git::default_branch(&here), str::to_string);
    let remote = format!("origin/{main}");
    let fork = |other: &str| {
        kf_git::stdout_in(&here, &["merge-base", other, "HEAD"]).map(|s| s.trim().to_string())
    };
    let covered = match (fork(base), fork(&remote)) {
        (Some(b), Some(m)) => {
            kf_git::stdout_in(&here, &["merge-base", "--is-ancestor", &b, &m]).is_some()
        }
        _ => false,
    };
    if covered {
        Ok(())
    } else {
        Err(format!(
            "base {base} leaves out commits of this branch; use --base {remote}"
        ))
    }
}

pub fn code_changed(root: &Path) -> bool {
    let Some(here) = toplevel(root) else {
        return false;
    };
    let config = kf_config::ler(&here);
    let main = config
        .get("desenvolvimento")
        .and_then(|d| d.get("ramo_principal"))
        .and_then(|b| b.as_str())
        .filter(|b| !b.is_empty())
        .map_or_else(|| kf_git::default_branch(&here), str::to_string);
    let range = format!("origin/{main}...HEAD");
    kf_git::stdout_in(&here, &["diff", "--name-only", &range])
        .is_some_and(|files| files.lines().any(|f| !f.ends_with(".md")))
}

pub fn not_recorded(command: &str, reason: &str) -> String {
    format!("warning: phase not recorded ({command}): {reason}\n")
}

pub fn record(
    root: &Path,
    sp: Option<&str>,
    origin: Origin,
    (phase, step): (&str, &str),
    command: &str,
    reference: &str,
) -> String {
    let Some(here) = toplevel(root) else {
        return not_recorded(command, "not a git repository");
    };
    doing_sp_of(&here, sp, origin)
        .and_then(|slug| {
            crate::sp_journal::evidence_step(
                &here,
                &slug,
                (phase, Some(step)),
                command,
                0,
                reference,
            )
        })
        .map_or_else(|e| not_recorded(command, &e), |()| String::new())
}

pub fn revoke_gates(root: &Path, slug: &str) -> String {
    let journal = crate::sp_journal::paths(root, slug).1;
    let Some((events, _)) = crate::sp_journal::read_journal(&journal) else {
        return String::new();
    };
    let mut warning = String::new();
    for phase in ["fechar", "verificar", "gates"] {
        let proven = events
            .iter()
            .rev()
            .find(|e| e.phase == phase && e.step == "gates")
            .is_some_and(|e| e.event == "fim");
        if proven {
            if let Err(e) = crate::sp_journal::append_event(root, slug, phase, "gates", "revertido")
            {
                warning.push_str(&format!("warning: stale gates proof kept: {e}\n"));
            }
        }
    }
    warning
}

pub fn revoke_gates_of_checkout(root: &Path) -> String {
    toplevel(root)
        .and_then(|here| {
            doing_sp_of(&here, None, Origin::Checkout)
                .ok()
                .map(|slug| revoke_gates(&here, &slug))
        })
        .unwrap_or_default()
}

pub(crate) fn done(root: &Path, slug: &str, phase: &str, evidence: &str) -> Result<(), String> {
    let wanted = phase.to_lowercase();
    let target = EXPLICIT
        .iter()
        .find(|(name, _, _)| *name == wanted)
        .map(|(_, phase, step)| (*phase, *step))
        .ok_or_else(|| {
            format!(
                "phase '{phase}' is proven by its command (kf gate --full, kf auditar, kf pr-fechar, kf ci-watch), not by sp-journal done"
            )
        })?;
    if evidence.trim().is_empty() {
        return Err("--evidencia must not be empty".to_string());
    }
    if !crate::sp_find::collect_with_central(root)
        .iter()
        .any(|s| s.slug == slug && s.status == "Doing")
    {
        return Err(format!("phase not recorded: SP {slug} is not in Doing"));
    }
    crate::sp_journal::evidence_step(
        &toplevel(root).unwrap_or_else(|| root.to_path_buf()),
        slug,
        (target.0, Some(target.1)),
        "sp-journal done",
        0,
        evidence,
    )
}

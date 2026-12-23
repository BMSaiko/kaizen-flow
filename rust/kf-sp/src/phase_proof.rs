use std::path::{Path, PathBuf};

const EXPLICIT: [(&str, &str, &str); 10] = [
    ("entender", "entender", "entender"),
    ("dr", "entender", "dr"),
    ("grill", "entender", "grill"),
    ("plano", "plano", "plano"),
    ("dp", "plano", "dp"),
    ("fazer", "fazer", "fazer"),
    ("da", "fazer", "da"),
    ("docs", "ship", "docs"),
    ("report", "ship", "report"),
    ("reflect", "ship", "reflect"),
];

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn toplevel(root: &Path) -> Option<PathBuf> {
    crate::sp_report::git_out(root, &["rev-parse", "--show-toplevel"])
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
        ([], Some(w)) => Err(format!("SP {w} is not in Doing for this checkout")),
        ([], None) => Err("no SP in Doing for this checkout".into()),
        (many, _) => Err(format!(
            "several SPs in Doing for this repository: {}",
            many.join(", ")
        )),
    }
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

fn approved(evidence: &str) -> bool {
    std::fs::read_to_string(evidence)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .is_some_and(|v| v["veredicto"] == "APROVADO")
}

pub(crate) fn done(root: &Path, slug: &str, phase: &str, evidence: &str) -> Result<(), String> {
    let wanted = phase.to_lowercase();
    let target = if wanted == "review" {
        if !approved(evidence) {
            return Err(
                "review needs --evidencia <verdict.json> with veredicto APROVADO".to_string(),
            );
        }
        ("verificar", "review")
    } else {
        EXPLICIT
            .iter()
            .find(|(name, _, _)| *name == wanted)
            .map(|(_, phase, step)| (*phase, *step))
            .ok_or_else(|| {
                format!(
                    "phase '{phase}' is proven by its command (kf gate --full, kf auditar, kf pr-fechar, kf ci-watch), not by sp-journal done"
                )
            })?
    };
    if evidence.trim().is_empty() {
        return Err("--evidencia must not be empty".to_string());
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

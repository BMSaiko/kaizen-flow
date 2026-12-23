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

fn doing_sp_of(root: &Path) -> Result<String, String> {
    if let Ok(slug) = std::env::var("KF_SLUG") {
        if !slug.is_empty() {
            return Ok(slug);
        }
    }
    let Some(here) = toplevel(root) else {
        return Err("not a git repository".into());
    };
    let main = kf_wt::sb_worktree::main_worktree(&here).map(|p| canonical(&p));
    let doing: Vec<_> = crate::sp_find::collect_with_central(&here)
        .into_iter()
        .filter(|s| s.status == "Doing")
        .collect();
    let mut found: Vec<String> = doing
        .iter()
        .filter(|s| {
            kf_wt::gates_repo::gates_repo_for_sp(&s.path).is_some_and(|p| canonical(&p) == here)
        })
        .map(|s| s.slug.clone())
        .collect();
    if found.is_empty() && main.as_ref() == Some(&here) {
        found = doing
            .iter()
            .filter(|s| {
                kf_wt::gates_repo::repo_of_sp(&s.path).is_some_and(|p| canonical(&p) == here)
            })
            .map(|s| s.slug.clone())
            .collect();
    }
    found.sort();
    found.dedup();
    match found.as_slice() {
        [slug] => Ok(slug.clone()),
        [] => Err("no SP in Doing for this repository".into()),
        many => Err(format!(
            "several SPs in Doing for this repository: {}",
            many.join(", ")
        )),
    }
}

pub fn record(
    root: &Path,
    slug: Option<String>,
    (phase, step): (&str, &str),
    command: &str,
    reference: &str,
) -> String {
    let slug = match slug.map_or_else(|| doing_sp_of(root), Ok) {
        Ok(s) => s,
        Err(e) => return format!("warning: phase not recorded ({command}): {e}\n"),
    };
    let home = toplevel(root).unwrap_or_else(|| root.to_path_buf());
    match crate::sp_journal::evidence_step(&home, &slug, (phase, Some(step)), command, 0, reference)
    {
        Ok(()) => String::new(),
        Err(e) => format!("warning: phase not recorded ({command}): {e}\n"),
    }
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

use crate::pr_watch::{classify, fetch};
use crate::proc;
use crate::sp_close::{faltas_texto, pr_url, reflect_pendentes};
use kf_sp::next_step::{decide, Audit, Facts, Pr, Remote, Review, Step};
use kf_sp::phases::{front_field, journals_for, progress, review_required, REQUIRED};
use kf_sp::pyargs::{parse as parse_args, Opt, AJUDA};
use kf_sp::sp_list::{eligibility, Sp};
use kf_sp::sp_report::{git_line, git_out};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const USAGE: &str = "usage: kf next [-h] [--json] [sp]\n";

fn authorized(text: &str, key: &str) -> bool {
    front_field(text, key).as_deref() == Some("auto")
}

fn report_url(text: &str) -> Option<String> {
    let at = text.find("## Report")?;
    let section = &text[at..];
    let end = section.find("\n## ").unwrap_or(section.len());
    pr_url(&section[..end])
}

fn waits(sps: &[Sp], sp: &Sp) -> Vec<String> {
    let (_, blocked) = eligibility(sps);
    blocked
        .into_iter()
        .find(|(i, _)| sps[*i].path == sp.path)
        .map(|(_, by)| by)
        .unwrap_or_default()
}

fn child_of<'a>(sps: &'a [Sp], program: &Sp) -> Option<&'a Sp> {
    let (ready, blocked) = eligibility(sps);
    ready
        .into_iter()
        .chain(blocked.into_iter().map(|(i, _)| i))
        .map(|i| &sps[i])
        .find(|s| s.parent == program.slug)
}

fn current<'a>(sps: &'a [Sp], cwd: &Path) -> Option<&'a Sp> {
    let branch = git_line(cwd, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let slug = std::env::var("KF_SLUG")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| kf_sp::phase_proof::sp_on_branch(cwd, &branch).ok())?;
    sps.iter().find(|s| s.slug == slug && s.status == "Doing")
}

fn next_todo(sps: &[Sp]) -> Option<&Sp> {
    let (ready, _) = eligibility(sps);
    ready
        .into_iter()
        .map(|i| &sps[i])
        .find(|s| s.status == "TODO")
}

fn choose<'a>(sps: &'a [Sp], wanted: Option<&str>, cwd: &Path) -> Result<Option<&'a Sp>, String> {
    let Some(raw) = wanted else {
        if let Some(sp) = current(sps, cwd) {
            return Ok(Some(sp));
        }
        let doing: Vec<&Sp> = sps
            .iter()
            .filter(|s| s.status == "Doing" && s.kind != "program")
            .collect();
        return match doing.as_slice() {
            [] => Ok(next_todo(sps)),
            [sp] => Ok(Some(sp)),
            many => Err(format!(
                "{} SPs em Doing, escolher com `kf next <slug>`: {}",
                many.len(),
                many.iter()
                    .map(|s| s.slug.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        };
    };
    let slug = kf_sp::sp_summary::normalize_ref(sps, raw);
    let found = kf_sp::sp_find::find(sps, &slug, "");
    match found.as_slice() {
        [] => Err(format!("SP '{raw}' não encontrado; ver kf sp-list")),
        [sp] => Ok(Some(sp)),
        many => Err(format!(
            "SP '{raw}' ambíguo: {}",
            many.iter()
                .map(|s| s.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn review_of(root: &Path, slug: &str) -> Review {
    let dir = kf_disco::state_dir(root);
    let findings = dir.join(format!("{slug}.achados.md"));
    let verdict_file = dir.join(format!("{slug}.veredicto"));
    let verdict = std::fs::read_to_string(&verdict_file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["veredicto"].as_str().map(String::from));
    let findings_pending = match (modified(&findings), modified(&verdict_file)) {
        (Some(f), Some(v)) => f > v && verdict.as_deref() == Some("CORRIGIR"),
        (Some(_), None) => true,
        _ => false,
    };
    Review {
        findings: findings.to_string_lossy().into_owned(),
        verdict_file: verdict_file.to_string_lossy().into_owned(),
        verdict,
        findings_pending,
        place: None,
    }
}

fn latest_pr(dir: &str, branch: &str) -> Result<Option<String>, String> {
    let out = proc::run(
        &[
            "gh", "pr", "list", "--head", branch, "--state", "all", "--limit", "1", "--json", "url",
        ],
        Some(dir),
        Duration::from_secs(30),
    )?;
    if out.rc != 0 {
        return Err(out.stderr.trim().to_string());
    }
    let v: Value = serde_json::from_str(&out.stdout).map_err(|e| e.to_string())?;
    Ok(v[0]["url"].as_str().map(String::from))
}

fn split_url(url: &str) -> (String, String) {
    let clean = url.trim_end_matches('/');
    let (repo, id) = clean.split_once("/pull/").unwrap_or((clean, ""));
    let name = repo
        .trim_start_matches("https://")
        .split('/')
        .skip(1)
        .collect::<Vec<_>>()
        .join("/");
    (name, id.to_string())
}

fn pr_state(url: &str, dir: &str) -> Pr {
    match fetch(url, Some(dir)) {
        Err(e) => Pr::Unknown(format!("{url}: {}", e.0)),
        Ok(v) => match classify(&v) {
            ("merged", _) => Pr::Merged,
            ("closed", _) => Pr::Closed,
            (state, detail) => Pr::Open {
                state: state.into(),
                detail,
            },
        },
    }
}

fn pull_request(dir: &str, text: &str, has_worktree: bool) -> (Pr, String, String) {
    let branch = git_line(Path::new(dir), &["rev-parse", "--abbrev-ref", "HEAD"]);
    let found = match report_url(text) {
        Some(url) => Ok(Some(url)),
        None if has_worktree => latest_pr(dir, &branch),
        None => Ok(None),
    };
    match found {
        Err(e) => (Pr::Unknown(e), String::new(), String::new()),
        Ok(Some(url)) => {
            let (repo, id) = split_url(&url);
            (pr_state(&url, dir), id, repo)
        }
        Ok(None) => {
            let head = git_line(Path::new(dir), &["rev-parse", "HEAD"]);
            let remote = git_line(
                Path::new(dir),
                &["rev-parse", "--verify", "-q", &format!("origin/{branch}")],
            );
            let pushed = !head.is_empty() && head == remote;
            (Pr::Missing { pushed }, String::new(), String::new())
        }
    }
}

fn dirty(dir: &Path) -> bool {
    git_out(dir, &["status", "--porcelain", "-uall"])
        .unwrap_or_default()
        .lines()
        .any(|l| !l.is_empty() && !l.get(3..).unwrap_or("").starts_with(".kaizen/"))
}

fn ahead(dir: &Path, range: &str) -> bool {
    !matches!(
        git_line(dir, &["rev-list", "--count", range]).as_str(),
        "" | "0"
    )
}

fn sealed(dir: &Path) -> bool {
    let git_dir = git_line(dir, &["rev-parse", "--absolute-git-dir"]);
    let head = git_line(dir, &["rev-parse", "HEAD"]);
    std::fs::read_to_string(Path::new(&git_dir).join("kf-gate-seal"))
        .is_ok_and(|seal| seal.trim() == head)
}

fn audit_of(dir: &Path, report: &Path) -> Audit {
    let clean =
        std::fs::read_to_string(report).is_ok_and(|t| t.lines().any(|l| l == "sem achados"));
    let commit = git_line(dir, &["log", "-1", "--format=%ct"])
        .parse::<u64>()
        .unwrap_or(u64::MAX);
    let written = modified(report)
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Audit {
        report: report.to_string_lossy().into_owned(),
        done: clean && written >= commit,
    }
}

fn remote_of(
    repo: &Path,
    worktree: Option<&Path>,
    text: &str,
    shipping: bool,
    report: &Path,
) -> Remote {
    let dir = worktree.unwrap_or(repo);
    let config = kf_config::ler(dir);
    let method = kf_config::desenvolvimento(&config);
    let quality = kf_config::qualidade(&config);
    let proof = |phase: &str| {
        quality["fases"]
            .as_array()
            .is_some_and(|a| a.iter().any(|f| f == phase))
    };
    let base = kf_sp::sp_preflight::main_branch(repo, &repo.to_string_lossy())
        .unwrap_or_else(|| "main".into());
    let has_origin = !git_line(repo, &["remote", "get-url", "origin"]).is_empty();
    let place = dir.to_string_lossy().into_owned();
    let (pr, pr_id, pr_repo) = if !has_origin || method["metodo"] == "worktree-merge" {
        (Pr::Local, String::new(), String::new())
    } else if shipping {
        pull_request(&place, text, worktree.is_some())
    } else {
        (Pr::Missing { pushed: false }, String::new(), String::new())
    };
    let base = if has_origin {
        format!("origin/{base}")
    } else {
        base
    };
    let full_gate = config
        .get("gate")
        .and_then(|g| g.get("full"))
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    let branch = git_line(dir, &["rev-parse", "--abbrev-ref", "HEAD"]);
    Remote {
        behind: worktree.is_some() && ahead(dir, &format!("HEAD..{base}")),
        stale: worktree.is_some() && full_gate && !sealed(dir),
        unpushed: worktree.is_some() && has_origin && ahead(dir, &format!("origin/{branch}..HEAD")),
        base,
        dirty: worktree.is_some_and(dirty),
        full_gate,
        method: method["metodo"] == "worktree-pr",
        auto_merge: method["pr_merge"] == "auto-se-verde",
        audit: proof("auditar").then(|| audit_of(dir, report)),
        review_proof: proof("review"),
        dir: place,
        pr,
        pr_id,
        pr_repo,
    }
}

fn worktree_of(repo: &Path, slug: &str) -> Option<PathBuf> {
    kf_wt::gates_repo::matching_worktree(repo, slug).or_else(|| {
        kf_wt::sb_worktree::worktree_for_slug(repo, slug)
            .ok()
            .flatten()
    })
}

fn gaps_of(sp: &Sp, text: &str) -> Vec<String> {
    let mut gaps = faltas_texto(text, false);
    gaps.extend(
        reflect_pendentes(text)
            .into_iter()
            .map(|l| format!("reflect por resolver: {l}")),
    );
    let needs_pr =
        crate::sp_close::ship_blocker(text, &sp.project, |_| Err(String::new())).is_some();
    if needs_pr && report_url(text).is_none() {
        gaps.push("FALTA: URL do PR em '## Report'".into());
    }
    gaps
}

fn facts_of(sps: &[Sp], sp: &Sp, cwd: &Path) -> Result<Facts, String> {
    let text =
        std::fs::read_to_string(&sp.path).map_err(|e| format!("{}: {e}", sp.path.display()))?;
    let field = |k: &str| front_field(&text, k).unwrap_or_default();
    let mut f = Facts {
        slug: sp.slug.clone(),
        sp: sp.path.to_string_lossy().into_owned(),
        status: sp.status.clone(),
        needs_approval: kf_sp::sp_approval::pending(
            &field("date"),
            &field("aprovado"),
            &field("origem"),
        ),
        waiting: waits(sps, sp),
        gates_declared: !kf_sp::sp_gates::parse_run_gates(&text).is_empty(),
        push_allowed: authorized(&text, "push"),
        pr_allowed: authorized(&text, "pr"),
        merge_allowed: authorized(&text, "merge"),
        ..Facts::default()
    };
    if sp.status != "Doing" || sp.kind == "program" {
        return Ok(f);
    }
    let repo = kf_wt::gates_repo::repo_of_sp(&sp.path)
        .filter(|r| kf_wt::sb_worktree::main_worktree(r).is_some());
    let by_branch = repo.as_deref().and_then(|r| worktree_of(r, &sp.slug));
    let (worktree, branch) = match by_branch {
        Some(w) => {
            let branch = git_line(&w, &["rev-parse", "--abbrev-ref", "HEAD"]);
            (Some(w), Some(branch))
        }
        None => repo
            .as_deref()
            .and_then(|r| kf_wt::sb_worktree::worktree_in_folder(r, &sp.slug))
            .map_or((None, None), |(w, b)| (Some(w), b)),
    };
    let root = worktree
        .as_deref()
        .or(repo.as_deref())
        .unwrap_or(cwd)
        .to_path_buf();
    let journals = journals_for(&root, Some(cwd), &sp.slug);
    f.review_required = review_required(Some(&sp.path), &sp.slug, &root);
    let p = progress(&journals, f.review_required);
    f.missing = if journals.is_empty() {
        REQUIRED.into_iter().map(String::from).collect()
    } else {
        p.missing
    };
    f.open = p.open;
    f.gated = p.gated;
    f.reviewed = p.reviewed;
    f.gates_green = field("gates_verde") == "sim" && !p.gates_revoked;
    let phase = f.missing.first().map(String::as_str);
    if field("modo") != "manual" && phase == Some("fazer") {
        let dirs = kf_sp::plan_cuts::plan_dirs_for(&root, &sp.slug);
        f.plan_gap = kf_sp::plan_cuts::cuts_gap(&text, &dirs, &sp.slug)
            .filter(|gap| gap.blocking)
            .map(|gap| gap.detailed());
    }
    if let Some(repo) = repo.as_deref() {
        f.remote = Some(remote_of(
            repo,
            worktree.as_deref(),
            &text,
            phase == Some("ship"),
            &kf_disco::state_dir(&root).join(format!("{}.auditoria.md", sp.slug)),
        ));
        f.repairs = kf_sp::sp_preflight::repairs(
            worktree.as_deref().unwrap_or(repo),
            &sp.slug,
            branch.as_deref(),
        );
    }
    f.review = review_of(&root, &sp.slug);
    if f.remote.is_none() {
        f.review.place = kf_wt::sb_worktree::main_worktree(&root)
            .and_then(|main| kf_sp::sp_preflight::main_branch(&root, &main.to_string_lossy()))
            .map(|base| (base, root.to_string_lossy().into_owned()));
    }
    if phase.is_none() {
        f.gaps = gaps_of(sp, &text);
    }
    Ok(f)
}

pub fn next(wanted: Option<&str>, cwd: &Path) -> Result<Step, String> {
    let sps = kf_sp::sp_resolve::central_sps();
    let Some(mut sp) = choose(&sps, wanted, cwd)? else {
        return Ok(Step::nothing("nada a fazer"));
    };
    while sp.kind == "program" && sp.status != "Done" {
        match child_of(&sps, sp) {
            Some(child) => sp = child,
            None => break,
        }
    }
    Ok(decide(&facts_of(&sps, sp, cwd)?))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    std::env::set_var("GIT_OPTIONAL_LOCKS", "0");
    let opts = [Opt {
        nome: "json",
        valor: false,
        obrigatoria: false,
    }];
    let a = match parse_args(args, &opts, &["sp"], 0, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => return (String::new(), format!("{USAGE}kf next: error: {e}\n"), 2),
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match next(a.posicionais.first().map(String::as_str), &cwd) {
        Ok(step) if a.flag("json") => (format!("{}\n", step.to_json()), String::new(), 0),
        Ok(step) => (step.to_text(), String::new(), 0),
        Err(e) => (
            String::new(),
            format!("kf next: {e}\nPróximo: kf sp-list\n"),
            1,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::authorized;

    #[test]
    fn only_auto_authorizes_publishing() {
        for key in ["push", "pr", "merge"] {
            assert!(authorized(&format!("---\n{key}: auto\n---\n"), key));
            for other in [
                format!("{key}: pergunta\n"),
                format!("{key}: nunca\n"),
                String::new(),
            ] {
                assert!(
                    !authorized(&format!("---\n{other}---\n"), key),
                    "{key} {other}"
                );
            }
        }
    }
}

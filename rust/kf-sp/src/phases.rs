use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::sp_journal::{self, Event};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const CANONICAL: [&str; 5] = ["entender", "plano", "fazer", "verificar", "ship"];

pub const TIERS: [&str; 3] = ["pequena", "media", "grande"];

const LEGACY: [(&str, &str); 12] = [
    ("dr", "entender"),
    ("grill", "entender"),
    ("dp", "plano"),
    ("da", "fazer"),
    ("gates", "verificar"),
    ("auditar", "verificar"),
    ("review", "verificar"),
    ("docs", "ship"),
    ("pr", "ship"),
    ("report", "ship"),
    ("reflect", "ship"),
    ("commit", "ship"),
];

pub fn canonical_of(phase: &str) -> Option<&'static str> {
    let lower = phase.to_lowercase();
    CANONICAL.iter().copied().find(|p| *p == lower).or_else(|| {
        LEGACY
            .iter()
            .find(|(old, _)| *old == lower)
            .map(|(_, new)| *new)
    })
}

pub fn required_for(tier: &str) -> Vec<&'static str> {
    CANONICAL
        .iter()
        .copied()
        .filter(|p| match tier {
            "pequena" => !matches!(*p, "entender" | "plano"),
            "media" => *p != "plano",
            _ => true,
        })
        .collect()
}

pub fn work_of(phase: &str) -> (&'static str, &'static str) {
    match phase {
        "entender" => ("dr", "dr"),
        "plano" => ("dp", "dp"),
        "fazer" => ("da", "da"),
        "verificar" => ("gates", "auditar"),
        _ => ("pr", "kf-ship"),
    }
}

pub fn how_to_satisfy(phase: &str, tier: &str) -> &'static str {
    match phase {
        "entender" => "close a step in entender: kf sp-journal done --fase dr --evidencia \"<proof>\"",
        "plano" => "close a step in plano: kf sp-journal done --fase dp --evidencia \"<proof>\"",
        "fazer" => "close a step in fazer: kf sp-journal done --fase da --evidencia \"<proof>\"",
        "verificar" if tier == "pequena" => "close verificar/gates: kf gate --full",
        "verificar" => "close verificar/gates and verificar/review: kf gate --full, then kf sp-journal done --fase review --evidencia <verdict.json>",
        _ => "close ship/pr (docs, report and reflect do not count): kf pr-fechar <pr> --sp <slug>; without PRs: kf sp-journal passo ship/commit, then kf sp-journal fim",
    }
}

pub fn hints(missing: &[String], tier: &str) -> String {
    missing
        .iter()
        .map(|p| format!("  {p}: {}\n", how_to_satisfy(p, tier)))
        .collect()
}

pub fn front_field(text: &str, key: &str) -> Option<String> {
    let mut head = false;
    for l in text.lines() {
        let t = l.trim();
        if !head {
            head = t == "---";
            continue;
        }
        if t == "---" {
            break;
        }
        if let Some(v) = t
            .strip_prefix(key)
            .and_then(|r| r.strip_prefix(':'))
            .and_then(|v| v.split_whitespace().next())
        {
            let v = v.trim_matches(|c| c == '"' || c == '\'').to_lowercase();
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

pub fn escalao_de_texto(text: &str) -> String {
    if let Some(tier) = front_field(text, "escalao").filter(|t| TIERS.contains(&t.as_str())) {
        return tier;
    }
    match front_field(text, "michi_modelo").as_deref() {
        Some("simples") => "pequena".to_string(),
        _ => "grande".to_string(),
    }
}

pub(crate) fn normalise_phase(phase: &str) -> String {
    let lower = phase.to_lowercase();
    if canonical_of(&lower).is_some() {
        lower
    } else {
        phase.to_string()
    }
}

pub(crate) fn sp_escalao(slug: &str) -> String {
    let sps = crate::sp_resolve::central_sps();
    sps.iter()
        .find(|s| s.slug == slug)
        .map_or_else(|| "grande".to_string(), |s| escalao_em_arquivo(&s.path))
}

pub(crate) fn escalao_em_arquivo(path: &Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(t) => escalao_de_texto(&t),
        Err(e) => {
            if path.exists() {
                eprintln!(
                    "aviso: ficheiro '{}' ilegível ({e}); a usar escalão 'grande'",
                    path.display()
                );
            }
            "grande".to_string()
        }
    }
}

fn is_closing_step(phase: &str, step: &str) -> bool {
    phase == "commit" || (phase == "ship" && matches!(step, "fechar" | "commit"))
}

fn satisfied(events: &[Event]) -> HashSet<String> {
    let mut last: HashMap<(String, String), (String, usize)> = HashMap::new();
    let mut skip_at: HashMap<String, usize> = HashMap::new();
    for (i, e) in events.iter().enumerate() {
        let fase = e.phase.to_lowercase();
        last.insert((fase.clone(), e.step.clone()), (e.event.clone(), i));
        if e.event == "skip" {
            skip_at
                .entry(fase)
                .and_modify(|m| *m = (*m).max(i))
                .or_insert(i);
        }
    }
    let mut done: HashSet<String> = HashSet::new();
    let mut open: HashSet<String> = HashSet::new();
    for ((fase, step), (ev, idx)) in &last {
        match ev.as_str() {
            "fim" | "skip" => {
                done.insert(fase.clone());
            }
            "inicio" => {
                let closed_by_skip = [Some(fase.as_str()), canonical_of(fase)]
                    .into_iter()
                    .flatten()
                    .any(|f| skip_at.get(f).is_some_and(|si| *si > *idx));
                if !closed_by_skip && !is_closing_step(fase, &step.to_lowercase()) {
                    open.insert(fase.clone());
                }
            }
            _ => {}
        }
    }
    let mapped = |f: &String| canonical_of(f).map(String::from);
    let open: HashSet<String> = open.iter().filter_map(mapped).collect();
    done.iter()
        .filter_map(mapped)
        .filter(|f| !open.contains(f))
        .collect()
}

fn closed_steps(events: &[Event]) -> Vec<(String, String, String)> {
    let mut last: HashMap<(String, String), &str> = HashMap::new();
    for e in events {
        last.insert(
            (e.phase.to_lowercase(), e.step.to_lowercase()),
            e.event.as_str(),
        );
    }
    last.into_iter()
        .filter(|(_, ev)| matches!(*ev, "fim" | "skip"))
        .map(|((phase, step), ev)| (phase, step, ev.to_string()))
        .collect()
}

fn reviewed(events: &[Event]) -> bool {
    closed_steps(events)
        .iter()
        .any(|(phase, step, ev)| match phase.as_str() {
            "review" => true,
            "verificar" => step.contains("review") || (ev == "skip" && step == "verificar"),
            _ => false,
        })
}

fn gated(events: &[Event]) -> bool {
    closed_steps(events)
        .iter()
        .any(|(phase, step, _)| match phase.as_str() {
            "gates" => true,
            "verificar" => step == "verificar" || step.contains("gates"),
            _ => false,
        })
}

fn shipped(events: &[Event]) -> bool {
    closed_steps(events)
        .iter()
        .any(|(phase, step, _)| match phase.as_str() {
            "pr" | "commit" => true,
            "ship" => !matches!(step.as_str(), "docs" | "report" | "reflect"),
            _ => false,
        })
}

pub(crate) fn satisfied_for(events: &[Event], tier: &str) -> HashSet<String> {
    let mut done = satisfied(events);
    if !gated(events) {
        done.remove("verificar");
    }
    if tier == "pequena" {
        let started = events
            .iter()
            .any(|e| canonical_of(&e.phase) == Some("fazer"));
        if done.contains("verificar") && !started {
            done.insert("fazer".to_string());
        }
    } else if !reviewed(events) {
        done.remove("verificar");
    }
    if !shipped(events) {
        done.remove("ship");
    }
    done
}

pub fn journals_for(root: &Path, extra: Option<&Path>, slug: &str) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    if let Some(e) = extra {
        if !roots.contains(&e.to_path_buf()) {
            roots.push(e.to_path_buf());
        }
    }
    if let Some(main) = kf_wt::sb_worktree::main_worktree(root) {
        if !roots.contains(&main) {
            roots.push(main);
        }
    }
    if let Ok(Some(wt)) = kf_wt::sb_worktree::worktree_for_slug(root, slug) {
        if !roots.contains(&wt) {
            roots.push(wt);
        }
    }
    roots
        .iter()
        .map(|r| sp_journal::paths(r, slug).1)
        .filter(|p| p.exists())
        .collect()
}

fn eventos_de_journal(journal: &Path) -> Vec<Event> {
    if !journal.exists() {
        return Vec::new();
    }
    sp_journal::read_journal(journal).map_or(Vec::new(), |(e, _)| e)
}

pub(crate) fn missing_em_journal(journal: &Path, tier: &str) -> Vec<String> {
    missing_in_journals(&[journal.to_path_buf()], tier)
}

fn eventos_cronologicos(journals: &[PathBuf]) -> Vec<Event> {
    let mut sorted: Vec<&PathBuf> = journals.iter().collect();
    sorted.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let mut events = Vec::new();
    for p in sorted {
        events.extend(eventos_de_journal(p));
    }
    events
}

pub fn missing_in_journals(journals: &[PathBuf], tier: &str) -> Vec<String> {
    missing_in(&eventos_cronologicos(journals), tier)
        .into_iter()
        .map(String::from)
        .collect()
}

pub(crate) fn missing_in(events: &[Event], tier: &str) -> Vec<&'static str> {
    let done = satisfied_for(events, tier);
    required_for(tier)
        .into_iter()
        .filter(|p| !done.contains(*p))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Progress {
    pub missing: Vec<String>,
    pub open: Option<(String, String, bool)>,
    pub gated: bool,
    pub gates_revoked: bool,
    pub reviewed: bool,
}

pub fn progress(journals: &[PathBuf], tier: &str) -> Progress {
    let events = eventos_cronologicos(journals);
    Progress {
        missing: missing_in(&events, tier)
            .into_iter()
            .map(String::from)
            .collect(),
        open: sp_journal::open_steps(&events).pop(),
        gated: gated(&events),
        gates_revoked: events
            .iter()
            .rfind(|e| e.step == "gates")
            .is_some_and(|e| e.event == "revertido"),
        reviewed: reviewed(&events),
    }
}

pub fn missing(root: &Path, slug: &str, tier: &str) -> Vec<String> {
    missing_em_journal(&sp_journal::paths(root, slug).1, tier)
}

pub fn order_error(
    root: &Path,
    extra: Option<&Path>,
    slug: &str,
    tier: &str,
    fase: &str,
) -> Option<String> {
    let fase = fase.to_lowercase();
    let target = canonical_of(&fase)?;
    let idx = CANONICAL.iter().position(|p| *p == target)?;
    let events = eventos_cronologicos(&journals_for(root, extra, slug));
    let done = satisfied_for(&events, tier);
    let falta = required_for(tier).into_iter().find(|p| {
        !(tier == "pequena" && *p == "fazer" && target == "verificar")
            && CANONICAL
                .iter()
                .position(|q| q == p)
                .is_some_and(|pi| pi < idx)
            && !done.contains(*p)
    })?;
    Some(format!(
        "fase obrigatória anterior '{falta}' sem 'fim' nem 'skip'; corre: kf sp-journal skip --slug {slug} --fase {falta} --motivo \"<motivo>\""
    ))
}

const USAGE: &str = "usage: kf fase-check [-h] --slug SLUG [--raiz RAIZ] [--sp FILE]\n";

pub fn run(args: &[String]) -> (String, String, i32) {
    crate::kf_errlog::wrap("fase-check", args, run_inner(args))
}

fn run_inner(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "slug",
            valor: true,
            obrigatoria: true,
        },
        Opt {
            nome: "raiz",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "sp",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &[], 0, 0) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => {
            return (
                String::new(),
                format!("{USAGE}kf fase-check: error: {e}\n"),
                2,
            )
        }
    };
    let slug = a.get("slug").unwrap_or_default();
    if !crate::sp_resume::valid_slug(slug) {
        return (
            String::new(),
            format!(
                "{USAGE}kf fase-check: slug inválido «{slug}» (o slug é um nome de ficheiro, sem /, \\ nem :)\n"
            ),
            2,
        );
    }
    let root: PathBuf = a
        .get("raiz")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let tier = a
        .get("sp")
        .map_or_else(|| sp_escalao(slug), |p| escalao_em_arquivo(Path::new(p)));
    let req = required_for(&tier);
    let journals = journals_for(&root, None, slug);
    let falta = if journals.is_empty() {
        req.iter().map(|p| p.to_string()).collect()
    } else {
        missing_in_journals(&journals, &tier)
    };
    if falta.is_empty() {
        return (
            format!(
                "escalão: {tier} · todas as {} fases obrigatórias feitas ou saltadas\n",
                req.len()
            ),
            String::new(),
            0,
        );
    }
    (
        format!(
            "escalão: {tier} · {} fases obrigatórias\nEM FALTA: {}\n{}",
            req.len(),
            falta.join(", "),
            hints(&falta, &tier)
        ),
        String::new(),
        1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_ship_says_which_step_counts() {
        let text = hints(&["ship".to_string()], "media");
        assert!(text.contains("ship/pr"), "{text}");
        assert!(text.contains("report"), "{text}");
    }

    #[test]
    fn escalao_reads_the_frontmatter() {
        assert_eq!(escalao_de_texto("---\nescalao: media\n---\n"), "media");
        assert_eq!(escalao_de_texto("sem frontmatter"), "grande");
        assert_eq!(escalao_de_texto("---\nescalao:\n---\n"), "grande");
    }

    #[test]
    fn order_error_none_para_fase_freeform() {
        let d = kf_test::scratch(&format!("kf-fases-oe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(order_error(&d, None, "s", "default", "minha-fase").is_none());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn newer_journal_wins_over_stale_inicio_in_older_journal() {
        let d = tempfile::tempdir().unwrap();
        let line = |ev: &str| {
            format!(
                "{{\"ts\": \"2026-12-17T08:00:00.000+00:00\", \"pid\": 1, \"fase\": \"dr\", \"passo\": \"dr\", \"evento\": \"{ev}\", \"idempotente\": true}}\n"
            )
        };
        let old = d.path().join("old.jsonl");
        let new = d.path().join("new.jsonl");
        std::fs::write(&old, line("inicio")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::write(&new, line("fim")).unwrap();
        let events = eventos_cronologicos(&[new, old]);
        assert!(satisfied(&events).contains("entender"));
    }
}

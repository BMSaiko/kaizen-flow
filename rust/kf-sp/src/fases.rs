use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::sp_journal::{self, Event};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const CANONICAL: [&str; 12] = [
    "dr", "grill", "dp", "da", "gates", "auditar", "review", "docs", "pr", "report", "reflect",
    "commit",
];

pub fn required_for(michi: &str) -> Vec<&'static str> {
    CANONICAL
        .iter()
        .copied()
        .filter(|p| *p != "commit" && (michi != "simples" || (*p != "dr" && *p != "grill")))
        .collect()
}

pub fn michi_de_texto(text: &str) -> String {
    let mut head = false;
    for l in text.lines() {
        let t = l.trim();
        if !head {
            if t == "---" {
                head = true;
            }
            continue;
        }
        if t == "---" {
            break;
        }
        if let Some(v) = t
            .strip_prefix("michi_modelo:")
            .and_then(|v| v.split_whitespace().next())
        {
            let v = v.trim_matches(|c| c == '"' || c == '\'').to_lowercase();
            if !v.is_empty() {
                return v;
            }
        }
    }
    "default".to_string()
}

pub fn normalise_phase(phase: &str) -> String {
    let lower = phase.to_lowercase();
    if CANONICAL.contains(&lower.as_str()) {
        lower
    } else {
        phase.to_string()
    }
}

pub fn michi_do_sp(slug: &str) -> String {
    let sps = crate::sp_resolve::central_sps();
    let sp = sps.iter().find(|s| s.slug == slug);
    match sp {
        Some(s) => match std::fs::read_to_string(&s.path) {
            Ok(t) => michi_de_texto(&t),
            Err(e) => {
                eprintln!(
                    "aviso: SP '{}' ilegível ({e}); a usar michi 'default'",
                    s.path.display()
                );
                "default".to_string()
            }
        },
        None => "default".to_string(),
    }
}

pub fn michi_em_arquivo(path: &Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(t) => michi_de_texto(&t),
        Err(e) => {
            if path.exists() {
                eprintln!(
                    "aviso: ficheiro '{}' ilegível ({e}); a usar michi 'default'",
                    path.display()
                );
            }
            "default".to_string()
        }
    }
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
    for ((fase, _), (ev, idx)) in &last {
        match ev.as_str() {
            "fim" | "skip" => {
                done.insert(fase.clone());
            }
            "inicio" => {
                let closed_by_skip = skip_at.get(fase).is_some_and(|si| *si > *idx);
                if !closed_by_skip {
                    open.insert(fase.clone());
                }
            }
            _ => {}
        }
    }
    done.difference(&open).cloned().collect()
}

pub fn journals_para(root: &Path, extra: Option<&Path>, slug: &str) -> Vec<PathBuf> {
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

pub fn journal_para(root: &Path, extra: Option<&Path>, slug: &str) -> Option<PathBuf> {
    journals_para(root, extra, slug).into_iter().next()
}

fn eventos_de_journal(journal: &Path) -> Vec<Event> {
    if !journal.exists() {
        return Vec::new();
    }
    sp_journal::read_journal(journal).map_or(Vec::new(), |(e, _)| e)
}

pub fn missing_em_journal(journal: &Path, michi: &str) -> Vec<String> {
    missing_em_journals(&[journal.to_path_buf()], michi)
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

pub fn missing_em_journals(journals: &[PathBuf], michi: &str) -> Vec<String> {
    let events = eventos_cronologicos(journals);
    let done = satisfied(&events);
    required_for(michi)
        .into_iter()
        .filter(|p| !done.contains(*p))
        .map(String::from)
        .collect()
}

pub fn missing(root: &Path, slug: &str, michi: &str) -> Vec<String> {
    missing_em_journal(&sp_journal::paths(root, slug).1, michi)
}

pub fn order_error(
    root: &Path,
    extra: Option<&Path>,
    slug: &str,
    michi: &str,
    fase: &str,
) -> Option<String> {
    let fase = fase.to_lowercase();
    let idx = CANONICAL.iter().position(|p| *p == fase)?;
    let events = eventos_cronologicos(&journals_para(root, extra, slug));
    let done = satisfied(&events);
    let falta = required_for(michi).into_iter().find(|p| {
        CANONICAL
            .iter()
            .position(|q| q == p)
            .is_some_and(|pi| pi < idx)
            && !done.contains(*p)
    })?;
    Some(format!(
        "fase obrigatória anterior '{falta}' sem 'fim' nem 'skip'; corre: kf sp-journal skip --slug {slug} --fase {falta} --motivo \"<motivo>\""
    ))
}

const USAGE: &str = "usage: kf fase-check [-h] --slug SLUG [--raiz RAIZ]\n";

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
    let michi = michi_do_sp(slug);
    let req = required_for(&michi);
    let journals = journals_para(&root, None, slug);
    let falta = if journals.is_empty() {
        req.iter().map(|p| p.to_string()).collect()
    } else {
        missing_em_journals(&journals, &michi)
    };
    if falta.is_empty() {
        return (
            format!(
                "michi: {michi} · todas as {} fases obrigatórias feitas ou saltadas\n",
                req.len()
            ),
            String::new(),
            0,
        );
    }
    (
        format!(
            "michi: {michi} · {} fases obrigatórias\nEM FALTA: {}\n",
            req.len(),
            falta.join(", ")
        ),
        String::new(),
        1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn michi_de_texto_le_o_frontmatter() {
        let t = "---\nslug: x\nmichi_modelo: simples\n---\n";
        assert_eq!(michi_de_texto(t), "simples");
        assert_eq!(michi_de_texto("---\nslug: x\n---\n"), "default");
        assert_eq!(michi_de_texto("sem frontmatter"), "default");
        assert_eq!(michi_de_texto("---\nmichi_modelo:\n---\n"), "default");
    }

    #[test]
    fn order_error_none_para_fase_freeform() {
        let d = std::env::temp_dir().join(format!("kf-fases-oe-{}", std::process::id()));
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
        assert!(satisfied(&events).contains("dr"));
    }
}

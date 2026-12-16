use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::sp_journal::{self, Event};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const CANONICAL: [&str; 12] = [
    "dr",
    "grill",
    "dp",
    "da",
    "gates",
    "auditar",
    "review",
    "docs",
    "pr",
    "report",
    "reflect",
    "commit",
];

pub fn required_for(michi: &str) -> Vec<&'static str> {
    if michi == "simples" {
        CANONICAL
            .iter()
            .copied()
            .filter(|p| *p != "dr" && *p != "grill")
            .collect()
    } else {
        CANONICAL.to_vec()
    }
}

pub fn michi_de_texto(text: &str) -> String {
    let head = text.split("---").nth(1).unwrap_or("");
    head.lines()
        .find_map(|l| l.strip_prefix("michi_modelo:"))
        .and_then(|v| v.split_whitespace().next())
        .filter(|v| !v.is_empty())
        .unwrap_or("default")
        .to_string()
}

pub fn michi_do_sp(slug: &str) -> String {
    crate::sp_resolve::central_sps()
        .iter()
        .find(|s| s.slug == slug)
        .and_then(|s| std::fs::read_to_string(&s.path).ok())
        .map(|t| michi_de_texto(&t))
        .unwrap_or_else(|| "default".to_string())
}

pub fn michi_em_arquivo(path: &Path) -> String {
    std::fs::read_to_string(path)
        .map(|t| michi_de_texto(&t))
        .unwrap_or_else(|_| "default".to_string())
}

fn satisfied(events: &[Event]) -> HashSet<String> {
    let mut done: HashSet<String> = HashSet::new();
    for e in events {
        match e.event.as_str() {
            "fim" | "skip" => {
                done.insert(e.phase.clone());
            }
            "revertido" => {
                done.remove(&e.phase);
            }
            _ => {}
        }
    }
    done
}

pub fn journal_para(root: &Path, extra: Option<&Path>, slug: &str) -> Option<PathBuf> {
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
        .find(|p| p.exists())
}

fn eventos_de_journal(journal: &Path) -> Vec<Event> {
    if !journal.exists() {
        return Vec::new();
    }
    sp_journal::read_journal(journal).map_or(Vec::new(), |(e, _)| e)
}

pub fn missing_em_journal(journal: &Path, michi: &str) -> Vec<String> {
    let done = satisfied(&eventos_de_journal(journal));
    required_for(michi)
        .into_iter()
        .filter(|p| !done.contains(*p))
        .map(String::from)
        .collect()
}

pub fn missing(root: &Path, slug: &str, michi: &str) -> Vec<String> {
    missing_em_journal(&sp_journal::paths(root, slug).1, michi)
}

pub fn order_error(root: &Path, slug: &str, michi: &str, fase: &str, passo: &str) -> Option<String> {
    let idx = CANONICAL.iter().position(|p| *p == fase)?;
    let done = satisfied(&eventos_de_journal(&sp_journal::paths(root, slug).1));
    let falta = required_for(michi).into_iter().find(|p| {
        CANONICAL.iter().position(|q| q == p).is_some_and(|pi| pi < idx) && !done.contains(*p)
    })?;
    Some(format!(
        "fase obrigatória anterior '{falta}' sem 'fim' nem 'skip'; corre: kf sp-journal skip --slug {slug} --fase {falta} --passo {passo} --motivo \"<motivo>\""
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
        Err(e) => return (String::new(), format!("{USAGE}kf fase-check: error: {e}\n"), 2),
    };
    let slug = a.get("slug").unwrap_or_default();
    let root: PathBuf = a
        .get("raiz")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let michi = michi_do_sp(slug);
    let req = required_for(&michi);
    let falta = match journal_para(&root, None, slug) {
        Some(p) => missing_em_journal(&p, &michi),
        None => req.iter().map(|p| p.to_string()).collect(),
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
        assert!(order_error(&d, "s", "default", "minha-fase", "p1").is_none());
        std::fs::remove_dir_all(&d).ok();
    }
}

use crate::sp_list::{Data, Sp};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const OLDEST_SHOWN: usize = 5;

fn group(sp: &Sp) -> &str {
    if sp.parent.is_empty() {
        &sp.slug
    } else {
        &sp.parent
    }
}

pub fn counts(sps: &[Sp]) -> BTreeMap<&str, usize> {
    let mut groups: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for sp in sps.iter().filter(|s| s.status == "TODO") {
        groups.entry(&sp.project).or_default().insert(group(sp));
    }
    groups.into_iter().map(|(p, g)| (p, g.len())).collect()
}

fn config_repo() -> PathBuf {
    kf_wt::root::git_toplevel_cwd().unwrap_or_else(|| PathBuf::from("."))
}

pub fn summary_line(sps: &[Sp]) -> Option<String> {
    let cfg = kf_config::ler(&config_repo());
    let parts: Vec<String> = counts(sps)
        .into_iter()
        .map(|(p, n)| format!("{p} {n}/{}", kf_config::todo_limit(&cfg, p)))
        .collect();
    (!parts.is_empty()).then(|| format!("TODO/limite: {}", parts.join(" · ")))
}

pub struct Replaced {
    source: PathBuf,
    target: PathBuf,
}

fn replaceable(sp: &Sp) -> bool {
    sp.status == "TODO" && sp.parent.is_empty() && sp.kind != "program"
}

fn replacement(sps: &[Sp], project: &str, names: &[&str]) -> Result<Replaced, String> {
    let sp = sps
        .iter()
        .find(|s| s.project == project && replaceable(s) && names.contains(&s.slug.as_str()))
        .ok_or_else(|| {
            format!(
                "--substitui '{}': não é um SP solto em TODO no projeto '{project}' (programas e sub-SPs não libertam lugar)",
                names[0]
            )
        })?;
    let file = sp.path.file_name().ok_or("--substitui: caminho sem nome")?;
    let state_root = sp
        .path
        .parent()
        .and_then(Path::parent)
        .ok_or("--substitui: caminho fora da pasta central")?;
    let target = state_root.join("Done").join(file);
    if target.exists() {
        return Err(format!("--substitui: já existe {}", target.display()));
    }
    Ok(Replaced {
        source: sp.path.clone(),
        target,
    })
}

fn refusal(sps: &[Sp], project: &str, count: usize, limit: usize) -> String {
    let mut open: Vec<&Sp> = sps
        .iter()
        .filter(|s| s.project == project && replaceable(s))
        .collect();
    open.sort_by_key(|s| {
        (
            s.created.is_none(),
            s.created.unwrap_or(Data(1, 1, 1)),
            s.slug.clone(),
        )
    });
    let oldest: Vec<String> = open
        .iter()
        .take(OLDEST_SHOWN)
        .map(|s| format!("  {}", s.slug))
        .collect();
    format!(
        "EC-058 O quê: o projeto '{project}' está no limite de TODO ({count}/{limit})\n  Porquê: mais SPs por fazer atrasam a entrega\n  Estado guardado: nada alterado\n  Próximo: --substitui <slug> ou --forcar <motivo>; os TODO mais antigos:\n{}",
        oldest.join("\n")
    )
}

pub fn admit(
    project: &str,
    parent: Option<&str>,
    replaces: Option<&[&str]>,
    forced: bool,
) -> Result<Option<Replaced>, String> {
    let sps = crate::sp_resolve::central_sps();
    if let Some(names) = replaces {
        return replacement(&sps, project, names).map(Some);
    }
    if forced {
        return Ok(None);
    }
    let joins_group = parent.is_some_and(|p| {
        sps.iter()
            .any(|s| s.project == project && s.status == "TODO" && group(s) == p)
    });
    let count = counts(&sps).get(project).copied().unwrap_or(0);
    let limit = kf_config::todo_limit(&kf_config::ler(&config_repo()), project);
    if joins_group || count < limit {
        return Ok(None);
    }
    Err(refusal(&sps, project, count, limit))
}

pub fn retire(replaced: &Replaced, by: &str, today: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(&replaced.source).map_err(|e| e.to_string())?;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split(eol).map(String::from).collect();
    let end = lines
        .iter()
        .skip(1)
        .position(|l| l == "---")
        .map(|i| i + 1)
        .ok_or("--substitui: SP sem frontmatter")?;
    let mut head: Vec<String> = lines
        .drain(..end)
        .filter(|l| {
            !["status:", "updated:", "closed_reason:"]
                .iter()
                .any(|k| l.starts_with(k))
        })
        .collect();
    head.extend([
        "status: Done".to_string(),
        format!("updated: {today}T00:00:00Z"),
        format!("closed_reason: replaced by {by}"),
    ]);
    head.extend(lines);
    crate::sp_new::write_atomic(&replaced.source, &head.join(eol))?;
    if let Some(dir) = replaced.target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&replaced.source, &replaced.target).map_err(|e| e.to_string())
}

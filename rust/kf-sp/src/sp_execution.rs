use crate::frontmatter::parse;
use crate::pyargs::{parse as parse_args, Opt, AJUDA};
use crate::sp_approval::write_fields;
use crate::sp_find::{default_root, locate};
use crate::sp_list::Sp;
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: sp-execucao.py [-h] [--project PROJECT] slug [modo]\n";
pub const DEFAULT_MODE: &str = "sequencial";
const MODES: [&str; 2] = [DEFAULT_MODE, "paralelo"];

fn mother<'a>(sps: &'a [Sp], slug: &str, project: &str) -> Result<(&'a Sp, String), String> {
    let found: Vec<&Sp> = sps
        .iter()
        .filter(|s| s.slug == slug && (project.is_empty() || s.project == project))
        .collect();
    let sp = match found.len() {
        0 => {
            return Err(format!(
                "SP '{slug}' não encontrado; ver scripts/sp-list.py"
            ))
        }
        1 => found[0],
        _ => return Err(format!("SP '{slug}' ambíguo; usar --project")),
    };
    let text = std::fs::read(&sp.path)
        .map_err(|e| e.to_string())
        .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))?;
    let fm = parse(&text).unwrap_or_default();
    if fm.get("kind") != Some("program") {
        return Err(format!(
            "'{slug}' não é um programa (falta kind: program): a execução (sequencial|paralelo) só existe em SP-mãe com filhos; para mudar o estado usa kf sp-move {slug} todo|doing|done"
        ));
    }
    Ok((sp, fm.texto("execucao").to_string()))
}

pub fn read(root: &Path, slug: &str, project: &str) -> Result<String, String> {
    let loc = locate(root, slug);
    let (_, mode) = mother(&loc.sps, slug, project)?;
    Ok(if mode.is_empty() {
        DEFAULT_MODE.to_string()
    } else {
        mode
    })
}

pub fn write(root: &Path, slug: &str, mode: &str, project: &str) -> Result<String, String> {
    if !MODES.contains(&mode) {
        return Err(format!("execucao '{mode}' inválido ({})", MODES.join("|")));
    }
    let loc = locate(root, slug);
    let (sp, current) = mother(&loc.sps, slug, project)?;
    if current == mode {
        return Ok(format!("{slug}: execucao já é {mode}"));
    }
    write_fields(&sp.path, &[("execucao", mode.to_string())])?;
    Ok(format!("{slug}: execucao = {mode}"))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "root",
            valor: true,
            obrigatoria: false,
        },
    ];
    let a = match parse_args(args, &opts, &["slug", "modo"], 1, 2) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => {
            return (
                String::new(),
                format!("{USAGE}sp-execucao.py: error: {e}\n"),
                2,
            )
        }
    };
    let explicit_root = a.get("root").map(PathBuf::from);
    let root = explicit_root.clone().unwrap_or_else(default_root);
    let project = a.get("project").unwrap_or("");
    let slug = locate(&root, &a.posicionais[0]).slug;
    let mode = a.posicionais.get(1).filter(|m| !m.is_empty());
    if mode.is_some() && explicit_root.is_none() {
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
        let mut fwd = vec!["sp-execucao".to_string()];
        fwd.extend(args.iter().cloned());
        let repo = crate::sp_report::repo_root().unwrap_or_else(|| PathBuf::from("."));
        if let Some(rc) = kf_wt::redirect::redirect(&repo, &slug, &program, &fwd) {
            return (String::new(), String::new(), rc);
        }
    }
    let res = match mode {
        Some(m) => write(&root, &slug, m, project),
        None => read(&root, &slug, project),
    };
    match res {
        Ok(m) => (format!("{m}\n"), String::new(), 0),
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
    }
}

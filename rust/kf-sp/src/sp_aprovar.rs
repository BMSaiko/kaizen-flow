use crate::frontmatter::parse;
use crate::pyargs::{parse as parse_args, py_int, Opt, AJUDA};
use crate::sp_aprovacao::{eight_sections, now, pending, write_fields, MIN_ROUNDS};
use crate::sp_find::{default_root, find, locate};
use crate::sp_list::Sp;
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: sp-aprovar.py [-h] [--programa] [--rondas RONDAS] [--verificar] [--project PROJECT] slug\n";

fn read(sp: &Sp) -> Result<String, String> {
    std::fs::read(&sp.path)
        .map_err(|e| e.to_string())
        .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
}

fn pick<'a>(sps: &'a [Sp], slug: &str, project: &str) -> Result<&'a Sp, String> {
    let found = find(sps, slug, project);
    match found.len() {
        0 => Err(format!(
            "SP '{slug}' não encontrado; ver scripts/sp-list.py"
        )),
        1 => Ok(found[0]),
        _ => Err(format!(
            "SP '{slug}' ambíguo ({}); usar o slug completo ou --project",
            found
                .iter()
                .map(|s| s.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn field(text: &str, key: &str) -> String {
    parse(text).unwrap_or_default().texto(key).to_string()
}

pub fn verify(root: &Path, slug: &str, project: &str) -> (i32, String) {
    let loc = locate(root, slug);
    let sp = match pick(&loc.sps, slug, project) {
        Ok(s) => s,
        Err(e) => return (1, format!("erro: {e}")),
    };
    let text = read(sp).unwrap_or_default();
    if pending(
        &field(&text, "date"),
        &field(&text, "aprovado"),
        &field(&text, "origem"),
    ) {
        return (
            1,
            format!(
                "{slug}: por aprovar. Correr `kf sp-resumo {slug}`, mostrar o resumo ao user e, com o «sim», `python -I scripts/sp-aprovar.py {slug} --rondas N`"
            ),
        );
    }
    (0, format!("{slug}: aprovado"))
}

pub fn approve(
    root: &Path,
    slug: &str,
    rounds: i64,
    program: bool,
    project: &str,
) -> Result<String, String> {
    let loc = locate(root, slug);
    let sp = pick(&loc.sps, slug, project)?;
    let slug = sp.slug.clone();
    let text = read(sp)?;
    if rounds < MIN_ROUNDS && !(rounds == 0 && eight_sections(&text)) {
        return Err(format!(
            "grill-me obrigatório: mínimo {MIN_ROUNDS} ronda (--rondas); `--rondas 0` só com as 8 secções do SP preenchidas"
        ));
    }
    let mut targets: Vec<&Sp> = vec![sp];
    if program {
        targets.extend(
            loc.sps
                .iter()
                .filter(|s| s.project == sp.project && s.parent == slug),
        );
    }
    let mut done = 0;
    for s in targets {
        let t = read(s)?;
        if !field(&t, "aprovado").is_empty() && field(&t, "grill") == rounds.to_string() {
            continue;
        }
        write_fields(
            &s.path,
            &[("aprovado", now()), ("grill", rounds.to_string())],
        )?;
        done += 1;
    }
    Ok(format!(
        "{slug}: aprovado ({done} SP gravados, grill {rounds})"
    ))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "programa",
            valor: false,
            obrigatoria: false,
        },
        Opt {
            nome: "rondas",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "verificar",
            valor: false,
            obrigatoria: false,
        },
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
    let a = match parse_args(args, &opts, &["slug"], 1, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USAGE.to_string(), String::new(), 0),
        Err(e) => {
            return (
                String::new(),
                format!("{USAGE}sp-aprovar.py: error: {e}\n"),
                2,
            )
        }
    };
    let rounds = match a.get("rondas") {
        None => 0,
        Some(v) => match py_int(v) {
            Some(n) => n,
            None => {
                return (
                    String::new(),
                    format!(
                    "{USAGE}sp-aprovar.py: error: argument --rondas: invalid int value: '{v}'\n"
                ),
                    2,
                )
            }
        },
    };
    let explicit_root = a.get("root").map(PathBuf::from);
    let root = explicit_root.clone().unwrap_or_else(default_root);
    let project = a.get("project").unwrap_or("");
    let slug = locate(&root, &a.posicionais[0]).slug;
    if a.flag("verificar") {
        let verify_root = if explicit_root.is_none() {
            crate::sp_report::repo_root()
                .and_then(|repo| kf_wt::redirect::worktree_of_sp(&repo, &slug))
                .map(|wt| crate::sp_report::sp_root_of(&wt))
                .unwrap_or_else(|| root.clone())
        } else {
            root.clone()
        };
        let (rc, msg) = verify(&verify_root, &slug, project);
        return if rc == 0 {
            (format!("{msg}\n"), String::new(), 0)
        } else {
            (String::new(), format!("{msg}\n"), rc)
        };
    }
    if explicit_root.is_none() {
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kf"));
        let mut fwd = vec!["sp-aprovar".to_string()];
        fwd.extend(args.iter().cloned());
        let repo = crate::sp_report::repo_root().unwrap_or_else(|| PathBuf::from("."));
        if let Some(rc) = kf_wt::redirect::redirect(&repo, &slug, &program, &fwd) {
            return (String::new(), String::new(), rc);
        }
    }
    match approve(&root, &slug, rounds, a.flag("programa"), project) {
        Ok(m) => (format!("{m}\n"), String::new(), 0),
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
    }
}

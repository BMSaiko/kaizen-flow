//! `kf health [--detalhe] [--json] [--fix [--aplicar]] [--hook] [--refresh] [--dias N] [--repo DIR]`: health-check do vault.
//! Referência: `scripts/health.py`. Delegações via subprocesso `kf` (context-budget, guard audit, links-check, engine frontmatter, sp-list).
//! `--hook` nunca falha: erro = silêncio e rc 0; refresca a cache em segundo plano.

mod checks;
mod fix;
mod hooks;
mod report;
mod scripts;

use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;

use crate::cli;
use crate::cmd::links_check;
use crate::root::vault_root;

pub(crate) type R<T> = Result<T, String>;
pub(crate) type Resposta = (Vec<String>, i32, String, String);

pub(crate) const DIAS: i64 = 7;
pub(crate) const CACHE_TTL: i64 = 600;
pub(crate) const LIMITE_B: i64 = 15 * 1024;

thread_local! {
    pub(crate) static KF_FALSO: RefCell<Option<Vec<Resposta>>> = const { RefCell::new(None) };
    pub(crate) static KF_AUSENTE: RefCell<bool> = const { RefCell::new(false) };
    pub(crate) static SPAWN_FALSO: RefCell<Option<Vec<(PathBuf, i64)>>> = const { RefCell::new(None) };
    pub(crate) static FALHA_LINKS: RefCell<Option<String>> = const { RefCell::new(None) };
}

#[derive(Clone, Debug)]
pub(crate) struct Res {
    nome: String,
    nivel: String,
    resumo: String,
    detalhe: Vec<String>,
    corrigivel: i64,
}

pub(crate) fn res(
    nome: &str,
    nivel: &str,
    resumo: &str,
    detalhe: Vec<String>,
    corrigivel: i64,
) -> Res {
    Res {
        nome: nome.to_string(),
        nivel: nivel.to_string(),
        resumo: resumo.to_string(),
        detalhe,
        corrigivel,
    }
}

fn kf_bin() -> String {
    std::env::var("KF_BIN")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "kf".into())
}

fn dispatch_in_process(
    args: &[String],
    env: Option<(&str, &str)>,
) -> Option<(i32, String, String)> {
    match args.first().map(|s| s.as_str())? {
        "context-budget" => {
            let (out, rc) = kf_core::context_budget::run(|k| match env {
                Some((ek, ev)) if ek == k => Some(ev.to_string()),
                _ => std::env::var(k).ok(),
            });
            Some((rc, out, String::new()))
        }
        "guard" => {
            let (out, err, rc) = kf_guard::run(&args[1..], &[]);
            Some((rc, out, err))
        }
        "links-check" => {
            let raiz = cli::valor(args, "--root")
                .map(PathBuf::from)
                .unwrap_or_else(vault_root);
            if !raiz.is_dir() {
                return Some((
                    2,
                    String::new(),
                    format!("kf links-check: raiz inexistente: {}", raiz.display()),
                ));
            }
            Some((
                0,
                links_check::formatar(&links_check::links_partidos(&raiz), true),
                String::new(),
            ))
        }
        "config" => {
            let (out, err, rc) = kf_config::run(&args[1..]);
            Some((rc, out, err))
        }
        "sp-list" => {
            let (out, err, rc) = kf_sp::sp_list::run(&args[1..]);
            Some((rc, out, err))
        }
        "engine" => {
            let (out, err, rc) = kf_engine::run(&args[1..], kf_sp::gates::forbidden);
            Some((rc, out, err))
        }
        _ => None,
    }
}

pub(crate) fn run_kf(args: &[String], env: Option<(&str, &str)>) -> Option<(i32, String, String)> {
    if KF_AUSENTE.with(|a| *a.borrow()) {
        return None;
    }
    if let Some(respostas) = KF_FALSO.with(|f| f.borrow().clone()) {
        return Some(
            respostas
                .into_iter()
                .find(|(a, _, _, _)| *a == args)
                .map(|(_, rc, out, err)| (rc, out, err))
                .unwrap_or((0, String::new(), String::new())),
        );
    }
    if let Some(r) = dispatch_in_process(args, env) {
        return Some(r);
    }
    let mut c = Command::new(kf_bin());
    c.args(args);
    if let Some((k, v)) = env {
        c.env(k, v);
    }
    match c.output() {
        Ok(o) => Some((
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )),
        Err(_) => None,
    }
}

pub fn executar(args: &[String]) -> (String, String, i32) {
    let dias = match cli::valor(args, "--dias") {
        Some(v) => match v.parse::<i64>() {
            Ok(d) => d,
            Err(_) => return (String::new(), format!("health: --dias inválido: {v}\n"), 2),
        },
        None => DIAS,
    };
    let repo = PathBuf::from(
        cli::valor(args, "--repo").unwrap_or_else(|| vault_root().to_string_lossy().into_owned()),
    );
    if cli::tem(args, "--hook") {
        let (out, rc) = fix::hook(&repo, dias);
        return (out, String::new(), rc);
    }
    if cli::tem(args, "--refresh") {
        return (String::new(), String::new(), fix::refresh(&repo, dias));
    }
    if cli::tem(args, "--fix") {
        let aplicar = cli::tem(args, "--aplicar");
        return match fix::corrigir(&repo, aplicar) {
            Err(e) => (String::new(), format!("erro: {e}\n"), 1),
            Ok(out) => {
                let mut saida = out.join("\n");
                if !aplicar {
                    saida.push_str("\ndry-run: repetir com --aplicar para confirmar");
                }
                (format!("{saida}\n"), String::new(), 0)
            }
        };
    }
    let resultados = checks::verificar(&repo, dias);
    let rc = if resultados.iter().any(|r| r.nivel == "falha") {
        1
    } else {
        0
    };
    if cli::tem(args, "--json") {
        (report::json_res(&resultados), String::new(), rc)
    } else {
        (
            report::texto_res(&resultados, cli::tem(args, "--detalhe")),
            String::new(),
            rc,
        )
    }
}

pub fn run(args: &[String]) -> u8 {
    let (out, err, rc) = executar(args);
    if !out.is_empty() {
        print!("{out}");
    }
    if !err.is_empty() {
        eprint!("{err}");
    }
    rc as u8
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::{Resposta, KF_AUSENTE, KF_FALSO};
    use std::fs;

    pub fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    pub fn vault() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("scripts")).unwrap();
        fs::create_dir_all(d.path().join("knowledge/infra/real")).unwrap();
        fs::write(d.path().join("knowledge/infra/real/nota.md"), "# nota\n").unwrap();
        fs::write(
            d.path().join("knowledge/a.md"),
            "[[nota]] [[knowledge/infra/real/nota|alias]] `[[ignorado]]`\n```\n[[em-bloco]]\n```\n",
        )
        .unwrap();
        d
    }

    pub fn kf_falso(respostas: Vec<Resposta>) {
        KF_FALSO.with(|f| *f.borrow_mut() = Some(respostas));
    }

    pub fn kf_ausente() {
        KF_AUSENTE.with(|a| *a.borrow_mut() = true);
    }
}

#[cfg(test)]
mod tests {
    use super::executar;
    use super::testutil::*;

    #[test]
    fn rc_falha_so_com_contexto() {
        let v = vault();
        kf_falso(vec![(
            vec!["context-budget".into()],
            0,
            "TOTAL | 20000 | limite 15360\nFALHA: AGENTS.md 9000 B\n".into(),
            "".into(),
        )]);
        let (_, _, rc) = executar(&args(&["--repo", &v.path().to_string_lossy()]));
        assert_eq!(rc, 1);
        kf_falso(vec![(
            vec!["context-budget".into()],
            0,
            "TOTAL | 100 | limite 15360\n".into(),
            "".into(),
        )]);
        let (_, _, rc) = executar(&args(&["--repo", &v.path().to_string_lossy()]));
        assert_eq!(rc, 0);
    }
}

//! Os dois comandos (`kf sp-validate`, `kf sp-validate-hook`) como funções puras: devolvem `(stdout, stderr, rc)`
//! com o mesmo contrato dos scripts `sp-validate.py` e `sp-validate-hook.py`.

use crate::pytext::universal_newlines;
use crate::schema::{validate, warnings, Sp, FOLDERS};
use kf_core::agent_out::AgentOut;
use std::io::ErrorKind;
use std::path::Path;

const USO: &str = "usage: kf sp-validate [-h] paths [paths ...]\n";

fn classe_erro(e: &std::io::Error) -> &'static str {
    match e.kind() {
        ErrorKind::NotFound => "FileNotFoundError",
        ErrorKind::PermissionDenied => "PermissionError",
        _ if e.raw_os_error() == Some(21) => "IsADirectoryError",
        _ => "OSError",
    }
}

fn docs_notice(sp: &Sp) -> Option<String> {
    let project = sp.fm.get("project")?;
    let declared = sp.fm.get("repo").unwrap_or("");
    let repo = kf_wt::gates_repo::gates_repo(project, declared)?;
    let config = kf_config::ler(&repo);
    let settings = kf_config::docs_settings(&config).ok()?;
    let nivel = settings
        .get("nivel")
        .and_then(|v| v.as_str())
        .and_then(kf_projdocs::spec::Nivel::parse)
        .unwrap_or(kf_projdocs::spec::Nivel::Padrao);
    if nivel < kf_projdocs::spec::Nivel::Padrao || sp.fm.tem("docs") {
        return None;
    }
    if kf_projdocs::index::build(&repo).is_empty() {
        return None;
    }
    let seams = crate::schema::sections(sp.texto)
        .get(&6)
        .cloned()
        .unwrap_or_default()
        .to_lowercase();
    if seams.contains("feature map") || seams.contains("feature-map") {
        return None;
    }
    Some(format!(
        "projeto '{project}' nivel {} e o SP não tem docs: nem linha do feature map em §6; considera kf sp-new --docs",
        nivel.name()
    ))
}

/// `kf sp-validate [--json] <SP.md...>`: rc 0 válido, 1 problemas, 2 uso.
/// Com `--json` o stdout é o esquema `{ok, reason, next}` numa linha; sem `--json`, texto humano.
pub fn sp_validate(args: &[String]) -> (String, String, i32) {
    let json = args.iter().any(|a| a == "--json");
    let args: Vec<String> = args
        .iter()
        .filter(|a| a.as_str() != "--json")
        .cloned()
        .collect();
    if args.is_empty() {
        let err =
            format!("{USO}kf sp-validate: error: the following arguments are required: paths\n");
        return (String::new(), err, 2);
    }
    let (mut out, mut err, mut rc) = (String::new(), String::new(), 0);
    let mut falhas: Vec<String> = Vec::new();
    for raw in &args {
        let path = Path::new(raw);
        let texto = match std::fs::read(path) {
            Ok(b) => match String::from_utf8(b) {
                Ok(t) => universal_newlines(&t),
                Err(_) => {
                    err.push_str(&format!("{raw}: erro de leitura (UnicodeDecodeError)\n"));
                    rc = 1;
                    falhas.push(format!("{raw}: erro de leitura"));
                    continue;
                }
            },
            Err(e) => {
                err.push_str(&format!("{raw}: erro de leitura ({})\n", classe_erro(&e)));
                rc = 1;
                falhas.push(format!("{raw}: erro de leitura ({})", classe_erro(&e)));
                continue;
            }
        };
        let nome = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let pasta = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .filter(|n| FOLDERS.contains(n));
        let sp = Sp::new(&texto, pasta);
        let errors = validate(&sp);
        for w in warnings(&sp) {
            err.push_str(&format!("{nome}: aviso: {w}\n"));
        }
        if let Some(w) = docs_notice(&sp) {
            err.push_str(&format!("{nome}: aviso: {w}\n"));
        }
        if errors.is_empty() {
            out.push_str(&format!("{nome}: ok\n"));
        } else {
            rc = 1;
            for e in &errors {
                err.push_str(&format!("{nome}: {e}\n"));
            }
            falhas.push(format!("{nome}: {}", errors.join("; ")));
        }
    }
    if json {
        let saida = AgentOut::new(
            falhas.is_empty(),
            if falhas.is_empty() {
                format!("{} ficheiros válidos", args.len())
            } else {
                falhas.join("; ")
            },
            if falhas.is_empty() {
                "continua"
            } else {
                "corrige os erros listados e volta a validar"
            },
        );
        return (format!("{}\n", saida.json()), err, rc);
    }
    (out, err, rc)
}

/// `kf sp-validate-hook`: lê o JSON do hook; rc 0 sem problemas ou fora de um SP, 2 SP inválido.
pub fn sp_validate_hook(stdin: &[u8]) -> (String, String, i32) {
    let vazio = (String::new(), String::new(), 0);
    let Ok(data) = serde_json::from_slice::<serde_json::Value>(stdin) else {
        return vazio;
    };
    let Some(file_path) = data
        .get("tool_input")
        .and_then(|t| t.get("file_path"))
        .and_then(|f| f.as_str())
    else {
        return vazio;
    };
    let path = Path::new(file_path);
    let pasta = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let nome = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let tem_sp = path.components().any(|c| c.as_os_str() == "sp");
    if path.extension().and_then(|e| e.to_str()) != Some("md")
        || !tem_sp
        || !FOLDERS.contains(&pasta)
        || nome.starts_with('_')
    {
        return vazio;
    }
    if !path.is_file() {
        return vazio;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return vazio;
    };
    let Ok(texto) = String::from_utf8(bytes) else {
        return vazio;
    };
    let texto = universal_newlines(&texto);
    let errors = validate(&Sp::new(&texto, Some(pasta)));
    if errors.is_empty() {
        return vazio;
    }
    (String::new(), format!("{nome}: {}\n", errors.join("; ")), 2)
}

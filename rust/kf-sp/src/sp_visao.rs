//! `kf sp-visao`: porte de `core/scripts/sp-visao.py` (`init`, `validate`, `resumo` de um `VISION.md`).

use crate::frontmatter::parse;
use crate::pytext::{splitlines, strip, universal_newlines};
use regex::Regex;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

const SECCOES: [&str; 6] = ["Goal", "Users", "Success criteria", "Constraints", "Non-goals", "Milestones"];
const CAMPOS: [&str; 5] = ["projeto", "ui", "stack", "design_system", "orcamento"];
const SEM_DS: [&str; 6] = ["", "nenhum", "nao", "não", "none", "-"];
const USO: &str = "uso: sp-visao.py init <projeto> [--dir DIR] [--force] | validate <ficheiro> | resumo <ficheiro>";

const ESQUELETO: &str = "---
projeto: {projeto}
ui: nao
stack: TBD
design_system: nenhum
orcamento: TBD
---
# {projeto}: visão

Objetivo de alto nível para a factory. Validar: `kaizen vision validate`. Substituir cada `TBD`.
`ui: sim` exige `design_system` (caminho do `DESIGN.md`, ver `kaizen ds init`). `orcamento`: teto por SP e por dia, com números (ex.: `5 USD por SP, 20 USD por dia`).

## Goal
TBD

## Users
- TBD

## Success criteria
- [ ] TBD (um comando em `código`, ou «Observação: ...»)

## Constraints
- TBD

## Non-goals
- TBD

## Milestones
1. TBD
";

fn re(p: &str) -> Regex {
    Regex::new(p).expect("regex fixa válida")
}

fn placeholder(s: &str) -> bool {
    re(r"(?i)^\W*(tbd|todo|preencher|fixme|xxx|\.\.\.|…)\W*$|^[(<\[]\s*(preencher|tbd|todo)[^)>\]]*[)>\]]$").is_match(s)
}

/// `Path(p)` do Python como texto: sem `.` nem barra final.
fn norm(p: &str) -> String {
    let c: PathBuf = Path::new(p).components().filter(|c| !matches!(c, Component::CurDir)).collect();
    if c.as_os_str().is_empty() { ".".to_string() } else { c.to_string_lossy().into_owned() }
}

fn ler(caminho: &str) -> Result<String, String> {
    let p = Path::new(caminho);
    if !p.is_file() {
        return Err(format!("ficheiro não encontrado: {}", norm(caminho)));
    }
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    let texto = String::from_utf8(bytes).map_err(|e| format!("'utf-8' codec can't decode: {e}"))?;
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    Ok(universal_newlines(texto))
}

fn seccoes(texto: &str) -> HashMap<String, Vec<String>> {
    let corpo = if texto.starts_with("---") { texto.split_once("\n---\n").map_or(texto, |(_, r)| r) } else { texto };
    let titulo = re(r"^##\s+(.+?)\s*$");
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let mut atual: Option<String> = None;
    for linha in splitlines(corpo) {
        if let Some(m) = titulo.captures(linha) {
            let t = m[1].to_string();
            out.entry(t.clone()).or_default();
            atual = Some(t);
        } else if let Some(a) = &atual {
            out.get_mut(a).expect("secção criada").push(linha.to_string());
        }
    }
    out
}

fn util(linhas: &[String]) -> Vec<String> {
    let marca = re(r"^\s*(?:[-*]|\d+[.)])\s*(?:\[[ xX]\]\s*)?");
    linhas
        .iter()
        .map(|l| strip(&marca.replace(l, "")).to_string())
        .filter(|s| !s.is_empty() && !placeholder(s))
        .collect()
}

fn verificavel(t: &str) -> bool {
    re(r"`[^`]+`").is_match(t) || re(r"(?i)^observa[cç][aã]o\s*:\s*\S").is_match(t)
}

fn problemas_criterios(s: &HashMap<String, Vec<String>>) -> Vec<String> {
    let mut p = Vec::new();
    let Some(sec) = s.get("Success criteria") else { return p };
    let crit = re(r"^\s*[-*]\s*\[[ xX]\]\s*(.*)$");
    let criterios: Vec<String> = sec.iter().filter_map(|l| crit.captures(l).map(|m| strip(&m[1]).to_string())).collect();
    if !util(sec).is_empty() && criterios.is_empty() {
        p.push("Success criteria: usar a lista `- [ ] critério`".to_string());
    }
    for c in criterios {
        if !c.is_empty() && !placeholder(&c) && !verificavel(&c) {
            p.push(format!("critério sem comando nem «Observação:»: {c}"));
        }
    }
    p
}

fn problemas_campos(campos: &crate::frontmatter::Frontmatter) -> Vec<String> {
    let mut p = Vec::new();
    for c in CAMPOS {
        let v = strip(campos.texto(c));
        if v.is_empty() || placeholder(v) {
            p.push(format!("frontmatter: `{c}` por preencher"));
        }
    }
    let ui = strip(campos.texto("ui")).to_lowercase();
    if !ui.is_empty() && ui != "sim" && ui != "nao" && !placeholder(&ui) {
        p.push("frontmatter: `ui` tem de ser `sim` ou `nao`".to_string());
    } else if ui == "sim" && SEM_DS.contains(&strip(campos.texto("design_system")).to_lowercase().as_str()) {
        p.push("frontmatter: `design_system` obrigatório com `ui: sim`".to_string());
    }
    let orc = strip(campos.texto("orcamento"));
    if !orc.is_empty() && !placeholder(orc) && !re(r"\d").is_match(orc) {
        p.push("frontmatter: `orcamento` sem número (teto por SP e por dia)".to_string());
    }
    p
}

type Analise = (crate::frontmatter::Frontmatter, HashMap<String, Vec<String>>, Vec<String>);

fn analisar(texto: &str) -> Analise {
    if !texto.starts_with("---") {
        return (Default::default(), HashMap::new(), vec!["frontmatter em falta (o ficheiro tem de abrir com `---`)".to_string()]);
    }
    let campos = parse(texto).unwrap_or_default();
    let mut problemas = problemas_campos(&campos);
    let s = seccoes(texto);
    for sec in SECCOES {
        match s.get(sec) {
            None => problemas.push(format!("secção em falta: {sec}")),
            Some(l) if util(l).is_empty() => problemas.push(format!("secção por preencher: {sec}")),
            _ => {}
        }
    }
    problemas.extend(problemas_criterios(&s));
    (campos, s, problemas)
}

type Saida = (String, String, i32);

fn cmd_init(projeto: &str, base: &str, force: bool) -> Saida {
    if !re(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$").is_match(projeto) {
        return (String::new(), "erro: nome de projeto inválido (letras, dígitos, `.`, `_`, `-`; sem caminhos)\n".to_string(), 2);
    }
    let alvo = Path::new(&norm(base)).join(projeto).join("VISION.md");
    let alvo = if base.is_empty() || norm(base) == "." { PathBuf::from(projeto).join("VISION.md") } else { alvo };
    if alvo.exists() && !force {
        return (String::new(), format!("erro: já existe {} (usar --force)\n", alvo.display()), 1);
    }
    let escrito = alvo.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&alvo, ESQUELETO.replace("{projeto}", projeto)));
    match escrito {
        Ok(()) => (format!("criado {}\n", alvo.display()), String::new(), 0),
        Err(e) => (String::new(), format!("erro: {e}\n"), 1),
    }
}

fn cmd_validate(ficheiro: &str) -> Saida {
    let texto = match ler(ficheiro) {
        Ok(t) => t,
        Err(e) => return (String::new(), format!("erro: {e}\n"), 1),
    };
    let (_, _, problemas) = analisar(&texto);
    if problemas.is_empty() {
        return (format!("{ficheiro}: ok\n"), String::new(), 0);
    }
    let mut err = format!("{ficheiro}: {} problema(s)\n", problemas.len());
    for p in &problemas {
        err.push_str(&format!("  - {p}\n"));
    }
    (String::new(), err, 1)
}

fn cmd_resumo(ficheiro: &str) -> Saida {
    let texto = match ler(ficheiro) {
        Ok(t) => t,
        Err(e) => return (String::new(), format!("erro: {e}\n"), 1),
    };
    let (campos, s, problemas) = analisar(&texto);
    if !problemas.is_empty() {
        return (String::new(), format!("erro: VISION.md inválido ({} problema(s); correr validate)\n", problemas.len()), 1);
    }
    let crit = re(r"^\s*[-*]\s*\[[ xX]\]\s*(.*)$");
    let n = s["Success criteria"].iter().filter(|l| crit.is_match(l)).count();
    let marcos = util(&s["Milestones"]);
    let mut out = format!(
        "{} · ui: {} · stack: {} · orçamento: {}\n",
        campos.texto("projeto"),
        campos.texto("ui"),
        campos.texto("stack"),
        campos.texto("orcamento")
    );
    out.push_str(&format!("Goal: {}\n", util(&s["Goal"]).join(" ")));
    out.push_str(&format!("{n} critérios · Milestones: {}\n", marcos.len()));
    for m in marcos {
        out.push_str(&format!("  - {m}\n"));
    }
    (out, String::new(), 0)
}

fn uso() -> Saida {
    (String::new(), format!("{USO}\n"), 2)
}

/// `kf sp-visao init|validate|resumo ...` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> Saida {
    let Some(sub) = args.first().map(String::as_str).filter(|s| ["init", "validate", "resumo"].contains(s)) else { return uso() };
    let resto = &args[1..];
    if sub == "init" {
        let (mut base, mut force, mut pos) = (".".to_string(), false, Vec::new());
        let mut i = 0;
        while i < resto.len() {
            if resto[i] == "--force" {
                force = true;
            } else if resto[i] == "--dir" && i + 1 < resto.len() {
                base = resto[i + 1].clone();
                i += 1;
            } else {
                pos.push(resto[i].clone());
            }
            i += 1;
        }
        return if pos.len() == 1 { cmd_init(&pos[0], &base, force) } else { uso() };
    }
    if resto.len() != 1 {
        return uso();
    }
    if sub == "validate" { cmd_validate(&resto[0]) } else { cmd_resumo(&resto[0]) }
}

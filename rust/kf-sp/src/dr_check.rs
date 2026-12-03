//! `kf dr-check <brief.md>`: porte de `core/scripts/dr-check.py` (Scope Gate, Orçamento, Síntese com fontes).

use crate::pytext::{splitlines, strip, universal_newlines};
use regex::Regex;

const MAX_LINHAS: usize = 25;
const MIN_FONTES: usize = 3;
const GATES: [&str; 3] = ["Full", "Delta", "Skipped"];

const USO: &str = "Valida um Research Brief do DR: Scope Gate, Orçamento, Síntese ≤25 linhas com fontes `ficheiro:linha`.\n\nUso: python -I scripts/dr-check.py <brief.md>   (rc 0 ok, 1 erros)\nrc: 0 ok, 1 há erros, 2 número de argumentos errado\n\n";

/// Erros do brief, pela mesma ordem e texto do `.py`.
pub fn check(texto: &str) -> Vec<String> {
    let mut erros = Vec::new();
    let gate = Regex::new(r"Scope Gate:\*\*\s*(\S+)").unwrap();
    match gate.captures(texto) {
        Some(c) if GATES.contains(&&c[1]) => {}
        _ => erros.push("Scope Gate em falta ou inválido (Full/Delta/Skipped)".to_string()),
    }
    if !Regex::new(r"Orçamento:\*\*[ \t]*\S")
        .unwrap()
        .is_match(texto)
    {
        erros.push("Orçamento em falta (nº de leituras/greps e porque parou)".to_string());
    }
    let Some(cab) = Regex::new(r"(?m)^## Síntese\s*\n").unwrap().find(texto) else {
        erros.push("secção ## Síntese em falta".to_string());
        return erros;
    };
    let resto = &texto[cab.end()..];
    // `(.*?)(?=^## |\Z)`: até ao primeiro `## ` no início de linha, ou ao fim
    let fim = Regex::new(r"(?m)^## ")
        .unwrap()
        .find(resto)
        .map_or(resto.len(), |m| m.start());
    let sintese = &resto[..fim];
    let linhas = splitlines(sintese)
        .into_iter()
        .filter(|l| !strip(l).is_empty())
        .count();
    if linhas > MAX_LINHAS {
        erros.push(format!("Síntese com {linhas} linhas (máx {MAX_LINHAS})"));
    }
    let n = Regex::new(r"`[^`\s]+:\d+(?:-\d+)?`")
        .unwrap()
        .find_iter(sintese)
        .count();
    if n < MIN_FONTES {
        erros.push(format!(
            "Síntese com {n} fontes `ficheiro:linha` (mín {MIN_FONTES})"
        ));
    }
    erros
}

/// `kf dr-check <brief.md>` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    if args.len() != 1 {
        return (USO.to_string(), String::new(), 2);
    }
    let texto = match std::fs::read(&args[0]).map(String::from_utf8) {
        Ok(Ok(t)) => universal_newlines(&t),
        _ => {
            return (
                String::new(),
                format!("dr-check: erro de leitura de {}\n", args[0]),
                1,
            )
        }
    };
    let erros = check(&texto);
    let mut out = String::new();
    for e in &erros {
        out.push_str(&format!("ERRO: {e}\n"));
    }
    if erros.is_empty() {
        out.push_str("OK\n");
    }
    (out, String::new(), i32::from(!erros.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONTES: &str = "- a `a.py:10`\n- b `AGENTS.md:5`\n- c `x/y.md:7-9`\n";

    fn brief(gate: &str, orc: &str, sintese: &str) -> String {
        format!("# R\n\n> **Scope Gate:** {gate}\n> **Orçamento:** {orc}\n\n## Síntese\n{sintese}\n## Lacunas\n- nada\n")
    }

    #[test]
    fn valido_passa() {
        assert!(check(&brief("Delta", "3 leituras", FONTES)).is_empty());
    }

    #[test]
    fn sem_fontes_gate_invalido_e_sem_orcamento() {
        let e = check(&brief("Talvez", "", "- vago\n"));
        assert_eq!(e.len(), 3);
        assert!(
            e[0].starts_with("Scope Gate")
                && e[1].starts_with("Orçamento")
                && e[2].contains("0 fontes")
        );
    }

    #[test]
    fn sintese_longa_e_em_falta() {
        let longa = format!("{FONTES}{}", "- l\n".repeat(30));
        assert!(check(&brief("Full", "x", &longa))
            .iter()
            .any(|e| e.contains("33 linhas")));
        assert_eq!(
            check("> **Scope Gate:** Full\n> **Orçamento:** 1\n"),
            vec!["secção ## Síntese em falta"]
        );
    }

    #[test]
    fn run_usa_o_contrato_da_cli() {
        assert_eq!(run(&[]).2, 2);
        assert!(run(&[]).0.ends_with("errado\n\n"));
        assert_eq!(run(&["/nao/existe.md".into()]).2, 1);
    }
}

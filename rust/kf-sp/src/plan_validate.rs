//! `kf plan-validate <plano.md> [--gates]`: porte de `core/scripts/plan-validate.py` (valida um `_PLAN_*.md` do DP).

use crate::pytext::{strip, universal_newlines};
use regex::Regex;

const FM_KEYS: [&str; 5] = [
    "status",
    "project",
    "scope-gate",
    "research-brief",
    "created",
];
const FIELDS: [&str; 3] = ["Done when", "Gate", "Risco"];
const PLACEHOLDER: [&str; 8] = ["", "tbd", "todo", "n/a", "na", "-", "?", "..."];

const USO: &str = "Valida um `_PLAN_*.md` do DP: frontmatter, 2-7 fases, cada fase com Done when, Gate e Risco.\n\nUso:\n  kf plan-validate <plano.md>          # rc 0 = válido, 1 = erros (um por linha)\n  kf plan-validate <plano.md> --gates  # imprime os gates como bloco `gates:` do SP\nrc: 0 válido, 1 há erros, 2 número de argumentos errado\n\n";

fn re(p: &str) -> Regex {
    Regex::new(p).expect("regex válida")
}

/// Fases `### N. título` dentro de `## Phases`: `(número, corpo)`.
fn fases(texto: &str) -> Vec<(i64, String)> {
    let Some(cab) = kf_core::rx!(r"(?m)^## Phases\s*$").find(texto) else {
        return Vec::new();
    };
    let fim = kf_core::rx!(r"(?m)^## ")
        .find_at(texto, cab.end())
        .map_or(texto.len(), |m| m.start());
    let corpo = &texto[cab.end()..fim];
    let cabs: Vec<(i64, usize, usize)> = kf_core::rx!(r"(?m)^### (\d+)\.[^\n]*\n")
        .captures_iter(corpo)
        .map(|c| {
            let m = c.get(0).expect("match");
            (c[1].parse().unwrap_or(0), m.start(), m.end())
        })
        .collect();
    cabs.iter()
        .enumerate()
        .map(|(i, (n, _, fim_cab))| {
            let ate = cabs.get(i + 1).map_or(corpo.len(), |x| x.1);
            (*n, corpo[*fim_cab..ate].to_string())
        })
        .collect()
}

fn campo(corpo: &str, nome: &str) -> Option<String> {
    re(&format!(
        r"(?m)^- \*\*{}:\*\*[ \t]*(.*)$",
        regex::escape(nome)
    ))
    .captures(corpo)
    .map(|c| strip(&c[1]).to_string())
}

fn cmd(valor: &str) -> String {
    strip(strip(valor).trim_matches('`')).to_string()
}

fn errors_frontmatter(texto: &str) -> Vec<String> {
    let Some(fm) = kf_core::rx!(r"(?s)\A---\n(.*?)\n---\n").captures(texto) else {
        return vec!["frontmatter em falta".to_string()];
    };
    FM_KEYS
        .iter()
        .filter(|k| !re(&format!(r"(?m)^{k}:\s*\S")).is_match(&fm[1]))
        .map(|k| format!("frontmatter sem {k}"))
        .collect()
}

fn errors_phase(n: i64, corpo: &str) -> Vec<String> {
    let mut erros = Vec::new();
    for nome in FIELDS {
        match campo(corpo, nome) {
            None => erros.push(format!("fase {n}: falta {nome}")),
            Some(v) if nome == "Gate" && PLACEHOLDER.contains(&cmd(&v).to_lowercase().as_str()) => {
                erros.push(format!("fase {n}: Gate vazio/placeholder"))
            }
            Some(v) if nome != "Gate" && PLACEHOLDER.contains(&v.to_lowercase().as_str()) => {
                erros.push(format!("fase {n}: {nome} vazio"))
            }
            _ => {}
        }
    }
    erros
}

/// Erros do plano, pela mesma ordem e texto do `.py`.
pub fn validate(texto: &str) -> Vec<String> {
    let mut erros = errors_frontmatter(texto);
    let fs = fases(texto);
    if !(2..=7).contains(&fs.len()) {
        erros.push(format!("{} fases (esperado 2-7)", fs.len()));
    }
    for (n, corpo) in &fs {
        erros.extend(errors_phase(*n, corpo));
    }
    for sec in ["Risks", "Out of Scope"] {
        if !re(&format!(r"(?m)^## {sec}\s*$")).is_match(texto) {
            erros.push(format!("falta a secção {sec}"));
        }
    }
    erros.extend(errors_cutouts(texto));
    erros
}

pub(crate) fn cutouts_body(texto: &str) -> Option<&str> {
    let inicio = kf_core::rx!(r"(?m)^## Cortes\s*$").find(texto)?;
    let resto = &texto[inicio.end()..];
    Some(match kf_core::rx!(r"(?m)^## ").find(resto) {
        Some(m) => &resto[..m.start()],
        None => resto,
    })
}

pub fn errors_cutouts(texto: &str) -> Vec<String> {
    let Some(corpo) = cutouts_body(texto) else {
        return vec!["falta a secção Cortes".to_string()];
    };
    let valido = corpo.lines().map(str::trim).any(|l| {
        let item = l.strip_prefix("- ").or_else(|| l.strip_prefix("* "));
        match item {
            Some(t) => !t.trim().is_empty(),
            None => false,
        }
    });
    if valido {
        Vec::new()
    } else {
        vec!["secção Cortes vazia (item ou «nenhum: <razão>»)".to_string()]
    }
}

/// Avisos (nunca erros): plano de código cuja fase 1 não é o walking skeleton.
pub fn avisos(texto: &str) -> Vec<String> {
    let fs = fases(texto);
    if fs.is_empty() {
        return Vec::new();
    }
    let caminho = kf_core::rx!(r"[\w.\-]+/[\w./\-]*");
    let codigo = fs.iter().any(|(_, corpo)| {
        let scope = campo(corpo, "Scope").unwrap_or_default();
        caminho
            .find_iter(&scope)
            .any(|m| !m.as_str().replace('\\', "/").starts_with("knowledge/"))
    });
    if !codigo {
        return Vec::new();
    }
    let titulo = kf_core::rx!(r"(?m)^### 1\.([^\n]*)\n")
        .captures(texto)
        .map_or(String::new(), |c| c[1].to_string());
    let fase1 = format!("{titulo}{}", fs[0].1).to_lowercase();
    if fase1.contains("skeleton") || fase1.contains("ponta a ponta") {
        return Vec::new();
    }
    vec![
        "aviso: plano de código sem walking skeleton na fase 1 (fluxo mais fino ponta a ponta)"
            .to_string(),
    ]
}

/// Gates (comandos) distintos, pela ordem das fases.
pub fn gates(texto: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, corpo) in fases(texto) {
        if let Some(g) = campo(&corpo, "Gate") {
            let c = cmd(&g);
            if !g.is_empty()
                && !PLACEHOLDER.contains(&c.to_lowercase().as_str())
                && !out.contains(&c)
            {
                out.push(c);
            }
        }
    }
    out
}

/// `kf plan-validate <plano.md> [--gates]` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if pos.len() != 1 {
        return (USO.to_string(), String::new(), 2);
    }
    let texto = match std::fs::read(pos[0]).map(String::from_utf8) {
        Ok(Ok(t)) => universal_newlines(&t),
        _ => {
            return (
                String::new(),
                format!("plan-validate: erro de leitura de {}\n", pos[0]),
                1,
            )
        }
    };
    let erros = validate(&texto);
    let mut out: String = erros.iter().map(|e| format!("{e}\n")).collect();
    if !erros.is_empty() {
        return (out, String::new(), 1);
    }
    for a in avisos(&texto) {
        out.push_str(&format!("{a}\n"));
    }
    if args.iter().any(|a| a == "--gates") {
        out.push_str("gates:\n");
        for g in gates(&texto) {
            out.push_str(&format!("  - cmd: {g}\n    timeout: 120\n"));
        }
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOM: &str = "---\nstatus: draft\nproject: p\nscope-gate: Full\nresearch-brief: x\ncreated: 2026-01-01\n---\n# t\n## Phases\n### 1. Skeleton\n- **Done when:** a\n- **Gate:** `cargo test`\n- **Risco:** r\n### 2. Fim\n- **Done when:** b\n- **Gate:** `cargo test`\n- **Risco:** r\n## Risks\nx\n## Out of Scope\ny\n## Cortes\n- fase extra apagada\n";

    #[test]
    fn plano_bom() {
        assert!(validate(BOM).is_empty());
        assert_eq!(gates(BOM), vec!["cargo test".to_string()]);
    }

    #[test]
    fn erros_de_fase_e_seccoes() {
        let t = BOM
            .replace(
                "- **Gate:** `cargo test`\n- **Risco:** r\n### 2",
                "- **Gate:** TBD\n### 2",
            )
            .replace("## Risks\n", "");
        let e = validate(&t);
        assert_eq!(
            e,
            vec![
                "fase 1: Gate vazio/placeholder",
                "fase 1: falta Risco",
                "falta a secção Risks"
            ]
        );
    }

    #[test]
    fn cortes_em_falta_vazia_ou_com_itens() {
        let sem = BOM.replace("## Cortes\n- fase extra apagada\n", "");
        assert_eq!(validate(&sem), vec!["falta a secção Cortes"]);
        let vazia = BOM.replace("- fase extra apagada\n", "\n");
        assert_eq!(
            validate(&vazia),
            vec!["secção Cortes vazia (item ou «nenhum: <razão>»)"]
        );
        let nenhum = BOM.replace("- fase extra apagada", "- nenhum: escopo já mínimo");
        assert!(validate(&nenhum).is_empty());
        let no_meio = BOM.replace(
            "## Cortes\n- fase extra apagada\n",
            "## Cortes\n- a\n## Extra\nx\n",
        );
        assert!(validate(&no_meio).is_empty());
    }

    #[test]
    fn sem_frontmatter_e_poucas_fases() {
        let e = validate(
            "# x\n## Phases\n### 1. a\n- **Done when:** a\n- **Gate:** g\n- **Risco:** r\n",
        );
        assert_eq!(e[0], "frontmatter em falta");
        assert_eq!(e[1], "1 fases (esperado 2-7)");
    }

    #[test]
    fn aviso_sem_skeleton_em_plano_de_codigo() {
        let t = BOM.replace("Skeleton", "Base").replace(
            "- **Done when:** a",
            "- **Done when:** a\n- **Scope:** src/x.rs",
        );
        assert_eq!(avisos(&t).len(), 1);
        assert!(avisos(BOM).is_empty());
    }

    #[test]
    fn argumentos_errados_rc2() {
        assert_eq!(run(&[]).2, 2);
        assert_eq!(run(&["a".into(), "b".into()]).2, 2);
    }
}

//! Bloco `gates:` do frontmatter e comandos proibidos (porte de `sp-gates`: `parse_gates`, `problems`, `forbidden`).

use crate::frontmatter::{linhas, remover_aspas};
use crate::pytext::{is_space, strip};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

/// Gate declarado no SP (só o comando conta para a validação).
#[derive(Debug, PartialEq, Eq)]
pub struct Gate {
    pub cmd: String,
}

struct Proibicoes {
    force_git: Regex,
    outras: Vec<(Regex, &'static str)>,
}

fn proibicoes() -> &'static Proibicoes {
    static P: OnceLock<Proibicoes> = OnceLock::new();
    P.get_or_init(|| {
        let r = |s: &str| Regex::new(s).expect("regex fixa válida");
        Proibicoes {
            force_git: r(r"\bgit\s+push\b.*\s-f\b"),
            outras: vec![
                (r(r"\bgit\s+reset\s+--hard\b"), "git reset --hard"),
                (r(r"\bgit\s+clean\b.*\s-\w*f"), "git clean -f"),
                (r(r"\bgit\s+add\s+(-A\b|--all\b|\.(\s|$))"), "git add -A/."),
                (
                    r(r"\.env(\.|\b)|\.(key|pem|p12|pfx)\b|\bid_rsa|\bsecrets?\.|\.secrets"),
                    "leitura de segredos",
                ),
            ],
        }
    })
}

fn palavra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `(?<![\w-])--force(?![\w-])`: `--force` isolado (não `--force-with-lease`, não `x--force`).
fn tem_force(cmd: &str) -> bool {
    cmd.match_indices("--force").any(|(i, m)| {
        let antes = cmd[..i].chars().next_back();
        let depois = cmd[i + m.len()..].chars().next();
        !antes.is_some_and(|c| palavra(c) || c == '-')
            && !depois.is_some_and(|c| palavra(c) || c == '-')
    })
}

/// Nome da proibição em que `cmd` cai, ou `None`.
pub fn forbidden(cmd: &str) -> Option<&'static str> {
    let p = proibicoes();
    if tem_force(cmd) || p.force_git.is_match(cmd) {
        return Some("--force");
    }
    p.outras
        .iter()
        .find(|(rx, _)| rx.is_match(cmd))
        .map(|(_, nome)| *nome)
}

/// Valor de `^\s*-\s*cmd:\s*(.*?)\s*$` numa linha, se casa; aspas externas removidas (coerente com `valor_limpo`).
pub(crate) fn comando(linha: &str) -> Option<String> {
    let resto = linha.trim_start_matches(is_space).strip_prefix('-')?;
    let resto = resto.trim_start_matches(is_space).strip_prefix("cmd:")?;
    Some(remover_aspas(strip(resto)).into_owned())
}

/// Gates do frontmatter, pela ordem em que aparecem (`gates:` seguido de `- cmd:` indentados).
pub fn parse_gates(texto: &str) -> Vec<Gate> {
    let mut gates = Vec::new();
    let mut em_gates = false;
    for linha in linhas(texto) {
        if !em_gates {
            em_gates = linha
                .strip_prefix("gates:")
                .is_some_and(|r| strip(r).is_empty());
            continue;
        }
        if linha
            .strip_prefix("gates:")
            .is_some_and(|r| strip(r).is_empty())
        {
            continue;
        }
        if linha.chars().next().is_some_and(|c| !is_space(c)) {
            break;
        }
        if let Some(cmd) = comando(linha) {
            gates.push(Gate { cmd });
        }
    }
    gates
}

/// Problemas dos gates: comando vazio, duplicado ou proibido.
pub fn problems(gates: &[Gate]) -> Vec<String> {
    let mut found = Vec::new();
    let mut vistos = HashSet::new();
    for (i, g) in gates.iter().enumerate() {
        let n = i + 1;
        let cmd = strip(&g.cmd);
        if cmd.is_empty() {
            found.push(format!("gate {n}: comando vazio"));
            continue;
        }
        if vistos.contains(cmd) {
            found.push(format!("gate {n}: comando duplicado '{cmd}'"));
        }
        vistos.insert(cmd);
        if let Some(mau) = forbidden(cmd) {
            found.push(format!("gate {n}: comando proibido ({mau}): {cmd}"));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proibidos_conhecidos() {
        assert_eq!(forbidden("git reset --hard"), Some("git reset --hard"));
        assert_eq!(forbidden("git push -f origin x"), Some("--force"));
        assert_eq!(forbidden("a --force"), Some("--force"));
        assert_eq!(forbidden("git clean -fd"), Some("git clean -f"));
        assert_eq!(forbidden("git add -A"), Some("git add -A/."));
        assert_eq!(forbidden("git add ."), Some("git add -A/."));
        assert_eq!(forbidden("cat .env.local"), Some("leitura de segredos"));
        assert_eq!(forbidden("cat id_rsa"), Some("leitura de segredos"));
    }

    #[test]
    fn permitidos_parecidos() {
        for ok in [
            "a --force-with-lease",
            "a --no-force",
            "git add src",
            "echo .environment",
            "echo .keyboard",
            "cargo test",
        ] {
            assert_eq!(forbidden(ok), None, "{ok}");
        }
    }

    #[test]
    fn gates_do_frontmatter() {
        let t = "---\nstatus: TODO\ngates:\n  - cmd: cargo test\n    timeout: 60\n  - cmd: npm test\nperfil: x\n  - cmd: fora\n---\n";
        let cmds: Vec<_> = parse_gates(t).into_iter().map(|g| g.cmd).collect();
        assert_eq!(cmds, vec!["cargo test", "npm test"]);
        assert!(parse_gates("---\na: 1\n---\n").is_empty());
        assert!(parse_gates("sem frontmatter").is_empty());
    }

    #[test]
    fn comando_remove_aspas_externas() {
        assert_eq!(comando("  - cmd: \"! foo\"").as_deref(), Some("! foo"));
        assert_eq!(comando("  - cmd: '! foo'").as_deref(), Some("! foo"));
        assert_eq!(
            comando("  - cmd: \"cargo test\"").as_deref(),
            Some("cargo test")
        );
        assert_eq!(
            comando("  - cmd: cargo test").as_deref(),
            Some("cargo test")
        );
        assert_eq!(
            comando("  - cmd: \"echo 'x' y\"").as_deref(),
            Some("echo 'x' y")
        );
        assert_eq!(comando("  - cmd: \"\"").as_deref(), Some(""));
        assert_eq!(
            comando("  - cmd: \"aspas \"internas\"".to_string().as_str()),
            Some("aspas \"internas".to_string())
        );
    }

    #[test]
    fn comando_so_remove_par_correspondente_e_desescapeia() {
        assert_eq!(
            comando("  - cmd: \"! git grep -I -q '\\\\.rs\\\\b'\""),
            Some("! git grep -I -q '\\.rs\\b'".to_string())
        );
        assert_eq!(comando("  - cmd: 'foo\""), Some("'foo\"".to_string()));
        assert_eq!(comando("  - cmd: \"foo'"), Some("\"foo'".to_string()));
        assert_eq!(comando("  - cmd: \"a\\\"b\""), Some("a\"b".to_string()));
        assert_eq!(comando("  - cmd: \"'\""), Some("'".to_string()));
    }

    #[test]
    fn parse_gates_remove_aspas_externas() {
        let t = "---\ngates:\n  - cmd: \"! git grep -nE 'x' -- y\"\n  - cmd: 'cargo test'\n  - cmd: cargo clippy\n---\n";
        let cmds: Vec<_> = parse_gates(t).into_iter().map(|g| g.cmd).collect();
        assert_eq!(
            cmds,
            vec!["! git grep -nE 'x' -- y", "cargo test", "cargo clippy"]
        );
    }

    #[test]
    fn problemas_vazio_duplicado_proibido() {
        let g = |s: &str| Gate { cmd: s.to_string() };
        assert_eq!(
            problems(&[g("npm test"), g("npm test")]),
            vec!["gate 2: comando duplicado 'npm test'"]
        );
        assert_eq!(problems(&[g("")]), vec!["gate 1: comando vazio"]);
        assert_eq!(
            problems(&[g("git reset --hard")]),
            vec!["gate 1: comando proibido (git reset --hard): git reset --hard"]
        );
        assert!(problems(&[g("cargo test")]).is_empty());
    }
}

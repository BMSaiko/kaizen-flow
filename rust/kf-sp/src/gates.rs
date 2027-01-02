//! Bloco `gates:` do frontmatter e comandos proibidos (porte de `sp-gates.py`: `parse_gates`, `problems`, `forbidden`).

use crate::frontmatter::linhas;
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
    force_git: &'static Regex,
    outras: Vec<(&'static Regex, &'static str)>,
}

fn proibicoes() -> &'static Proibicoes {
    static P: OnceLock<Proibicoes> = OnceLock::new();
    P.get_or_init(|| Proibicoes {
        force_git: kf_core::rx!(r"\bgit\s+push\b.*\s-f\b"),
        outras: vec![
            (
                kf_core::rx!(r"\bgit\s+reset\s+--hard\b"),
                "git reset --hard",
            ),
            (kf_core::rx!(r"\bgit\s+clean\b.*\s-\w*f"), "git clean -f"),
            (
                kf_core::rx!(r"\bgit\s+add\s+(-A\b|--all\b|\.(\s|$))"),
                "git add -A/.",
            ),
            (
                kf_core::rx!(r"\.env(\.|\b)|\.(key|pem|p12|pfx)\b|\bid_rsa|\bsecrets?\.|\.secrets"),
                "leitura de segredos",
            ),
        ],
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
#[cfg(test)]
pub(crate) fn comando(linha: &str) -> Option<&str> {
    let resto = linha.trim_start_matches(is_space).strip_prefix('-')?;
    let resto = resto.trim_start_matches(is_space).strip_prefix("cmd:")?;
    Some(strip(resto).trim_matches(|c| c == '\'' || c == '"'))
}

/// Como `comando`, mas com unescape de citações YAML (`''`, `\"`, `\\`) — para valores escritos por `yaml_citar`.
pub(crate) fn command_unquoted(linha: &str) -> Option<String> {
    let resto = linha.trim_start_matches(is_space).strip_prefix('-')?;
    let resto = resto.trim_start_matches(is_space).strip_prefix("cmd:")?;
    Some(crate::frontmatter::desasparar(strip(resto)))
}

fn block_joiner(value: &str) -> Option<&'static str> {
    match value {
        "|" | "|-" => Some("\n"),
        ">" | ">-" => Some(" "),
        _ => None,
    }
}

/// Gates do frontmatter, pela ordem em que aparecem (`gates:` seguido de `- cmd:` indentados).
pub fn parse_gates(texto: &str) -> Vec<Gate> {
    let mut gates = Vec::new();
    let mut em_gates = false;
    let mut all = linhas(texto).into_iter().peekable();
    while let Some(linha) = all.next() {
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
        let Some(mut cmd) = command_unquoted(linha) else {
            continue;
        };
        if let Some(joiner) = block_joiner(&cmd) {
            let indent = |l: &str| l.len() - l.trim_start_matches(is_space).len();
            let key_indent = indent(linha) + 2;
            let mut body = Vec::new();
            while let Some(next) = all.next_if(|l| indent(l) > key_indent) {
                body.push(strip(next));
            }
            cmd = body.join(joiner);
        }
        gates.push(Gate { cmd });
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
        assert_eq!(comando("  - cmd: \"! foo\""), Some("! foo"));
        assert_eq!(comando("  - cmd: '! foo'"), Some("! foo"));
        assert_eq!(comando("  - cmd: \"cargo test\""), Some("cargo test"));
        assert_eq!(comando("  - cmd: cargo test"), Some("cargo test"));
        assert_eq!(comando("  - cmd: \"echo 'x' y\""), Some("echo 'x' y"));
        assert_eq!(comando("  - cmd: \"\""), Some(""));
        assert_eq!(
            comando("  - cmd: \"aspas \"internas\""),
            Some("aspas \"internas")
        );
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

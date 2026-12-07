//! `kf da-stop`: porte de `core/scripts/da-stop.py` (mesmo stdout e rc).
//! Decide tentar/parar numa falha de gate segundo o perfil do SP. rc 0 tentar, 1 parar.

use std::collections::HashMap;
use std::fs;

const PROXIMO_DEFEITO: &str = "rever a causa com o user";

/// Tentativas e condições de paragem de um perfil (`normal` para um perfil desconhecido).
fn perfil(nome: &str) -> (u64, Vec<String>) {
    let (n, parar): (u64, &[&str]) = match nome {
        "cauteloso" => (
            1,
            &[
                "gate-falha",
                "ambiguidade",
                "ficheiro-fora-de-escopo",
                "custo",
            ],
        ),
        "autonomo" => (2, &["gate-falha"]),
        _ => (2, &["gate-falha", "ficheiro-fora-de-escopo"]),
    };
    (n, parar.iter().map(|s| s.to_string()).collect())
}

/// Texto entre as cercas `---` do frontmatter ("" se não há ou não fecha), com CRLF tratado.
fn bloco(texto: &str) -> String {
    let t = texto.replace("\r\n", "\n");
    if !t.starts_with("---\n") {
        return String::new();
    }
    match t[4..].find("\n---") {
        Some(i) => t[4..4 + i].to_string(),
        None => String::new(),
    }
}

/// Campos de topo do frontmatter (valor só com trim), como `kaizen_engine.campos`.
fn campos(texto: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for linha in bloco(texto).lines() {
        if let Some((chave, valor)) = linha.split_once(':') {
            if !chave.starts_with(' ') {
                out.insert(chave.trim().to_string(), valor.trim().to_string());
            }
        }
    }
    out
}

/// Máximo de tentativas e `parar_se` do SP (perfil, com overrides `max_tentativas`/`parar_se`).
pub fn limites(texto: &str) -> (u64, Vec<String>) {
    let f = campos(texto);
    let (mut tentativas, mut parar) =
        perfil(f.get("perfil").map(String::as_str).unwrap_or("normal"));
    if let Some(m) = f.get("max_tentativas") {
        if !m.is_empty() && m.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = m.parse() {
                tentativas = n;
            }
        }
    }
    if let Some(p) = f.get("parar_se").filter(|p| !p.is_empty()) {
        parar = p
            .trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
            .collect();
    }
    (tentativas, parar)
}

/// `true` = parar (`gate-falha` em `parar_se` e tentativas >= máximo).
pub fn deve_parar(texto: &str, tentativas: i64) -> bool {
    let (maximo, parar) = limites(texto);
    parar.iter().any(|p| p == "gate-falha") && tentativas >= 0 && tentativas as u64 >= maximo
}

/// Relatório fixo `## Paragem DA`.
pub fn relatorio(passo: &str, tentativas: i64, causa: &str, proximo: &str) -> String {
    format!("## Paragem DA\n- Passo: {passo}\n- Tentativas: {tentativas}\n- Causa: {causa}\n- Próximo passo: {proximo}")
}

#[derive(Debug, PartialEq)]
struct Args {
    sp: String,
    passo: String,
    tentativas: i64,
    causa: String,
    proximo: String,
}

/// argparse mínimo: `--opt valor` ou `--opt=valor`, um posicional (`sp`); `Err` = uso inválido (rc 2).
fn parse(argv: &[String]) -> Result<Args, String> {
    let (mut sp, mut passo, mut tent, mut causa) = (None, None, None, None);
    let mut proximo = PROXIMO_DEFEITO.to_string();
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        let (nome, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (a.as_str(), None),
        };
        match nome {
            "--passo" | "--tentativas" | "--causa" | "--proximo" => {
                let valor = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        argv.get(i)
                            .cloned()
                            .ok_or(format!("{nome}: falta o valor"))?
                    }
                };
                match nome {
                    "--passo" => passo = Some(valor),
                    "--tentativas" => {
                        tent = Some(
                            valor
                                .trim()
                                .parse::<i64>()
                                .map_err(|_| format!("{nome}: inteiro inválido"))?,
                        )
                    }
                    "--causa" => causa = Some(valor),
                    _ => proximo = valor,
                }
            }
            n if n.starts_with("--") => return Err(format!("opção desconhecida: {n}")),
            _ => {
                if sp.is_some() {
                    return Err(format!("argumento a mais: {a}"));
                }
                sp = Some(a.clone());
            }
        }
        i += 1;
    }
    Ok(Args {
        sp: sp.ok_or("falta o SP")?,
        passo: passo.ok_or("falta --passo")?,
        tentativas: tent.ok_or("falta --tentativas")?,
        causa: causa.ok_or("falta --causa")?,
        proximo,
    })
}

/// Corre o comando; devolve (stdout, rc). Erros de uso: rc 2; SP ilegível: rc 1 (como o traceback do Python).
pub fn run(argv: &[String]) -> (String, i32) {
    let a = match parse(argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("kf da-stop: {e}");
            return (String::new(), 2);
        }
    };
    let texto = match fs::read_to_string(&a.sp) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("kf da-stop: {}: {e}", a.sp);
            return (String::new(), 1);
        }
    };
    if !deve_parar(&texto, a.tentativas) {
        return (
            format!("tentar de novo (tentativa {})\n", a.tentativas + 1),
            0,
        );
    }
    (
        format!(
            "{}\n",
            relatorio(&a.passo, a.tentativas, &a.causa, &a.proximo)
        ),
        1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(fm: &str) -> String {
        format!("---\nstatus: Doing\n{fm}---\n# SP\n")
    }

    #[test]
    fn perfis_e_defeito() {
        assert_eq!(limites(&sp("perfil: cauteloso\n")).0, 1);
        assert_eq!(limites(&sp("perfil: autonomo\n")).1, vec!["gate-falha"]);
        assert_eq!(limites("sem frontmatter").0, 2);
        assert_eq!(limites(&sp("perfil: maluco\n")).0, 2);
    }

    #[test]
    fn overrides_de_max_e_parar_se() {
        assert_eq!(limites(&sp("max_tentativas: 5\n")).0, 5);
        assert_eq!(limites(&sp("max_tentativas: tres\n")).0, 2);
        assert_eq!(
            limites(&sp("parar_se: [ gate-falha ,  custo ]\n")).1,
            vec!["gate-falha", "custo"]
        );
    }

    #[test]
    fn crlf_e_frontmatter_por_fechar() {
        assert_eq!(limites("---\r\nperfil: cauteloso\r\n---\r\n").0, 1);
        assert_eq!(limites("---\nperfil: cauteloso\n").0, 2);
    }

    #[test]
    fn decide_parar_so_com_gate_falha_e_limite() {
        assert!(!deve_parar(&sp("perfil: normal\n"), 1));
        assert!(deve_parar(&sp("perfil: normal\n"), 2));
        assert!(!deve_parar(&sp("parar_se: [custo]\n"), 99));
    }

    #[test]
    fn relatorio_tem_o_formato_fixo() {
        assert_eq!(
            relatorio("1", 2, "c", "p"),
            "## Paragem DA\n- Passo: 1\n- Tentativas: 2\n- Causa: c\n- Próximo passo: p"
        );
    }

    #[test]
    fn parse_aceita_igual_e_posicional_no_fim() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let a = parse(&v(&[
            "--passo=1",
            "--causa",
            "x",
            "--tentativas=2",
            "sp.md",
        ]))
        .unwrap();
        assert_eq!(
            (a.sp.as_str(), a.tentativas, a.proximo.as_str()),
            ("sp.md", 2, PROXIMO_DEFEITO)
        );
        assert!(parse(&v(&["sp.md", "--passo", "1"])).is_err());
        assert!(parse(&v(&[
            "sp.md",
            "--passo",
            "1",
            "--causa",
            "x",
            "--tentativas",
            "x"
        ]))
        .is_err());
    }
}

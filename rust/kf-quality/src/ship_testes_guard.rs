//! `kf ship-testes-guard`: porte de `core/scripts/kf_ship_testes_guard` (mesmo rc/stdout).
//! Guarda «testes como contrato» do kf-ship: os testes existentes não podem ser apagados nem
//! enfraquecidos. Compara os ficheiros de teste entre o merge-base de `<base>..<head>` e o
//! `<head>` (como um PR): teste apagado ou com menos asserts = violação. Testes novos e asserts
//! novos são livres. Só leitura (git show/ls-tree/diff).
//! rc: 0 ok, 1 violação (uma linha por ficheiro), 3 sem testes no `<head>`, 4 git falhou, 64 uso.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

pub const APOSENTADOS: &str = "core/scripts/testes_aposentados.txt";

const PY: &str = "py";

fn padrao_teste() -> Regex {
    Regex::new(&format!(
        r"(^|/)(tests?|__tests__)/|(^|/)test_[^/]+\.{PY}$|_test\.(py|go)$|\.(test|spec)\.[cm]?[jt]sx?$"
    ))
    .expect("regex")
}

fn padrao_assert() -> Regex {
    Regex::new(r"\bassert\w*\b|\bexpect\s*\(|\bassert\.\w+\s*\(").expect("regex")
}

/// True se `path` é um ficheiro de teste (convenções pytest, jest/vitest, go).
pub fn is_teste(path: &str) -> bool {
    padrao_teste().is_match(path)
}

/// Conta linhas com pelo menos um assert/expect.
pub fn contar_asserts(texto: &str) -> i64 {
    let re = padrao_assert();
    texto.lines().filter(|l| re.is_match(l)).count() as i64
}

/// `caminho` (pode ser apagado) ou `caminho = N` (mínimo de asserts); `#` comenta.
pub fn ler_aposentados(texto: &str) -> BTreeMap<String, Option<i64>> {
    let mut out = BTreeMap::new();
    for linha in texto.lines() {
        let linha = linha.split('#').next().unwrap_or("").trim();
        if linha.is_empty() {
            continue;
        }
        let (caminho, minimo) = match linha.split_once('=') {
            Some((c, m)) => (c.trim(), m.trim()),
            None => (linha, ""),
        };
        let minimo = if !minimo.is_empty() && minimo.chars().all(|c| c.is_ascii_digit()) {
            minimo.parse::<i64>().ok()
        } else {
            None
        };
        out.insert(caminho.to_string(), minimo);
    }
    out
}

/// `antes`/`depois`: {caminho: texto} dos testes; `aposentados`: exceções de `ler_aposentados`.
/// Devolve as violações (vazia = ok).
pub fn verificar(
    antes: &BTreeMap<String, String>,
    depois: &BTreeMap<String, String>,
    aposentados: Option<&BTreeMap<String, Option<i64>>>,
) -> Vec<String> {
    let vazias: BTreeMap<String, Option<i64>> = BTreeMap::new();
    let ap = aposentados.unwrap_or(&vazias);
    let mut out = Vec::new();
    for (path, texto_a) in antes.iter().filter(|(p, _)| is_teste(p)) {
        let Some(texto_d) = depois.get(path) else {
            if !ap.contains_key(path) {
                out.push(format!("{path}: teste apagado"));
            }
            continue;
        };
        let mut a = contar_asserts(texto_a);
        let d = contar_asserts(texto_d);
        if let Some(minimo) = ap.get(path) {
            a = match minimo {
                Some(m) => a.min(*m),
                None => 0,
            };
        }
        if d < a {
            out.push(format!("{path}: asserts {a} → {d}"));
        }
    }
    out
}

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
        return Err(if e.is_empty() { "git falhou".into() } else { e });
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn testes(repo: &Path, r: &str) -> Result<Vec<String>, String> {
    let nomes = git(repo, &["ls-tree", "-r", "--name-only", r])?;
    Ok(nomes
        .lines()
        .filter(|n| is_teste(n))
        .map(String::from)
        .collect())
}

fn conteudos(repo: &Path, r: &str, paths: &[String]) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for p in paths {
        out.insert(p.clone(), git(repo, &["show", &format!("{r}:{p}")])?);
    }
    Ok(out)
}

fn git_err(e: String) -> (String, String, i32) {
    (String::new(), format!("git falhou: {e}\n"), 4)
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut repo = ".".to_string();
    let mut intervalo: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" => {
                i += 1;
                match args.get(i) {
                    Some(v) => repo = v.clone(),
                    None => {
                        return (
                            String::new(),
                            "error: argument --repo: expected one argument\n".into(),
                            2,
                        )
                    }
                }
            }
            a if a.starts_with("--") => {
                return (
                    String::new(),
                    format!("error: unrecognized arguments: {a}\n"),
                    2,
                )
            }
            a => {
                if intervalo.is_some() {
                    return (
                        String::new(),
                        format!("error: unrecognized arguments: {a}\n"),
                        2,
                    );
                }
                intervalo = Some(a.to_string());
            }
        }
        i += 1;
    }
    let Some(intervalo) = intervalo else {
        return (
            String::new(),
            "error: the following arguments are required: intervalo\n".into(),
            2,
        );
    };
    let (base, head) = match intervalo.split_once("..") {
        Some((b, h)) => (b.to_string(), h.to_string()),
        None => (String::new(), String::new()),
    };
    if base.is_empty() || head.is_empty() || base.starts_with('-') || head.starts_with('-') {
        return ("uso: <base>..<head>\n".into(), String::new(), 64);
    }
    let repo_path = Path::new(&repo);
    let base_sha = match git(repo_path, &["merge-base", &base, &head]) {
        Ok(v) => v.trim().to_string(),
        Err(e) => return git_err(e),
    };
    let depois_paths = match testes(repo_path, &head) {
        Ok(v) => v,
        Err(e) => return git_err(e),
    };
    if depois_paths.is_empty() {
        return (
            format!("sem testes em {head}: o contrato precisa de testes\n"),
            String::new(),
            3,
        );
    }
    let diff = match git(
        repo_path,
        &["diff", "--name-only", &format!("{base_sha}..{head}")],
    ) {
        Ok(v) => v,
        Err(e) => return git_err(e),
    };
    let mudados: BTreeSet<String> = diff.lines().map(String::from).collect();
    let antes_paths: Vec<String> = match testes(repo_path, &base_sha) {
        Ok(v) => v.into_iter().filter(|p| mudados.contains(p)).collect(),
        Err(e) => return git_err(e),
    };
    let antes = match conteudos(repo_path, &base_sha, &antes_paths) {
        Ok(v) => v,
        Err(e) => return git_err(e),
    };
    let depois_fs: Vec<String> = antes_paths
        .iter()
        .filter(|p| depois_paths.contains(p))
        .cloned()
        .collect();
    let depois = match conteudos(repo_path, &head, &depois_fs) {
        Ok(v) => v,
        Err(e) => return git_err(e),
    };
    let aposentados = match git(repo_path, &["show", &format!("{head}:{APOSENTADOS}")]) {
        Ok(t) => ler_aposentados(&t),
        Err(_) => BTreeMap::new(),
    };
    let violacoes = verificar(&antes, &depois, Some(&aposentados));
    if !violacoes.is_empty() {
        return (format!("{}\n", violacoes.join("\n")), String::new(), 1);
    }
    (
        format!(
            "testes-contrato ok ({} teste(s) alterado(s), {} no total)\n",
            antes_paths.len(),
            depois_paths.len()
        ),
        String::new(),
        0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapa(pares: &[(&str, &str)]) -> BTreeMap<String, String> {
        pares
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn is_teste_segue_as_convencoes() {
        for p in [
            "tests/a.test.js",
            &format!("core/scripts/test_x.{PY}"),
            &format!("x_test.{PY}"),
            "src/a.spec.ts",
            "tests/helpers/h.js",
        ] {
            assert!(is_teste(p), "{p}");
        }
        for p in [
            &format!("core/scripts/x.{PY}"),
            "README.md",
            "src/latest.js",
        ] {
            assert!(!is_teste(p), "{p}");
        }
    }

    #[test]
    fn contar_asserts_conta_linhas_com_assert() {
        let txt = "assert x\n    assert y == 1\nexpect(a).toBe(1)\nassert.equal(a, b)\nself.assertEqual(a, b)\nprint(1)\n";
        assert_eq!(contar_asserts(txt), 5);
    }

    #[test]
    fn teste_apagado_e_violacao() {
        let antes = mapa(&[("tests/a.test.js", "expect(1)")]);
        let v = verificar(&antes, &mapa(&[]), None);
        assert_eq!(v.len(), 1);
        assert!(v[0].contains("apagado"));
    }

    #[test]
    fn asserts_removidos_sao_violacao() {
        let antes = mapa(&[(&format!("tests/test_a.{PY}"), "assert 1\nassert 2\n")]);
        let depois = mapa(&[(&format!("tests/test_a.{PY}"), "assert 1\n")]);
        let v = verificar(&antes, &depois, None);
        assert_eq!(v.len(), 1);
        assert!(v[0].contains("2 → 1"));
    }

    #[test]
    fn testes_e_asserts_novos_sao_livres() {
        assert!(verificar(
            &mapa(&[]),
            &mapa(&[(&format!("tests/test_n.{PY}"), "assert 1")]),
            None
        )
        .is_empty());
        let antes = mapa(&[(&format!("tests/test_a.{PY}"), "assert 1")]);
        let depois = mapa(&[(&format!("tests/test_a.{PY}"), "assert 1\nassert 2")]);
        assert!(verificar(&antes, &depois, None).is_empty());
        assert!(verificar(&mapa(&[(&format!("src/a.{PY}"), "x=1")]), &mapa(&[]), None).is_empty());
    }

    #[test]
    fn aposentados_exime_apagado_e_minimo() {
        let antes = mapa(&[(&format!("tests/test_a.{PY}"), "assert 1\nassert 2\n")]);
        let ap = ler_aposentados(&format!("tests/test_a.{PY} = 1\n"));
        assert!(verificar(&antes, &mapa(&[]), Some(&ap)).is_empty());
        let ap2 = ler_aposentados(&format!("tests/test_a.{PY}\n"));
        assert!(verificar(&antes, &mapa(&[]), Some(&ap2)).is_empty());
    }
}

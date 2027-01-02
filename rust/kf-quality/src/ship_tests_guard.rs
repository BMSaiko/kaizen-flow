//! `kf ship-testes-guard`: porte de `core/scripts/kf_ship_testes_guard.py` (mesmo rc/stdout).
//! Guarda «testes como contrato» do kf-ship: os testes existentes não podem ser apagados nem
//! enfraquecidos. Compara os ficheiros de teste entre o merge-base de `<base>..<head>` e o
//! `<head>` (como um PR): teste apagado ou com menos asserts = violação. Testes novos e asserts
//! novos são livres. Só leitura (git show/ls-tree/diff).
//! rc: 0 ok, 1 violação (uma linha por ficheiro), 3 sem testes no `<head>`, 4 git falhou, 64 uso.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const APOSENTADOS: &str = "core/scripts/testes_aposentados.txt";

fn padrao_teste() -> &'static Regex {
    kf_core::rx!(
        r"(^|/)(tests?|__tests__)/|(^|/)test_[^/]+\.py$|_test\.(py|go)$|\.(test|spec)\.[cm]?[jt]sx?$"
    )
}

fn padrao_assert() -> &'static Regex {
    kf_core::rx!(r"\bassert\w*\b|\bexpect\s*\(|\bassert\.\w+\s*\(")
}

/// True se `path` é um ficheiro de teste (convenções pytest, jest/vitest, go).
pub(crate) fn is_teste(path: &str) -> bool {
    padrao_teste().is_match(path)
}

/// Conta linhas com pelo menos um assert/expect.
pub(crate) fn contar_asserts(texto: &str) -> i64 {
    let re = padrao_assert();
    texto.lines().filter(|l| re.is_match(l)).count() as i64
}

/// `caminho` (pode ser apagado) ou `caminho = N` (mínimo de asserts); `#` comenta.
pub(crate) fn read_retired(texto: &str) -> BTreeMap<String, Option<i64>> {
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

fn ship_git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let o = kf_git::command_in(repo)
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
    let nomes = ship_git(repo, &["ls-tree", "-r", "--name-only", r])?;
    Ok(nomes
        .lines()
        .filter(|n| is_teste(n))
        .map(String::from)
        .collect())
}

fn conteudos(repo: &Path, r: &str, paths: &[String]) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for p in paths {
        out.insert(p.clone(), ship_git(repo, &["show", &format!("{r}:{p}")])?);
    }
    Ok(out)
}

fn git_err(e: String) -> (String, String, i32) {
    (String::new(), format!("git falhou: {e}\n"), 4)
}

type Outcome = (String, String, i32);

fn argument_error(message: String) -> Outcome {
    (String::new(), format!("error: {message}\n"), 2)
}

fn parse(args: &[String]) -> Result<(String, String), Outcome> {
    let mut repo = ".".to_string();
    let mut range: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--repo" => match it.next() {
                Some(v) => repo = v.clone(),
                None => {
                    return Err(argument_error(
                        "argument --repo: expected one argument".into(),
                    ))
                }
            },
            x if x.starts_with("--") => {
                return Err(argument_error(format!("unrecognized arguments: {x}")))
            }
            x => {
                if range.is_some() {
                    return Err(argument_error(format!("unrecognized arguments: {x}")));
                }
                range = Some(x.to_string());
            }
        }
    }
    match range {
        Some(range) => Ok((repo, range)),
        None => Err(argument_error(
            "the following arguments are required: intervalo".into(),
        )),
    }
}

fn base_and_head(range: &str) -> Option<(&str, &str)> {
    range.split_once("..").filter(|(base, head)| {
        !base.is_empty() && !head.is_empty() && !base.starts_with('-') && !head.starts_with('-')
    })
}

struct Contract {
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
    retired: BTreeMap<String, Option<i64>>,
    total: usize,
}

fn load_contract(repo: &Path, base: &str, head: &str) -> Result<Contract, Outcome> {
    let base_sha = ship_git(repo, &["merge-base", base, head])
        .map_err(git_err)?
        .trim()
        .to_string();
    let head_tests = testes(repo, head).map_err(git_err)?;
    if head_tests.is_empty() {
        return Err((
            format!("sem testes em {head}: o contrato precisa de testes\n"),
            String::new(),
            3,
        ));
    }
    let diff = ship_git(
        repo,
        &["diff", "--name-only", &format!("{base_sha}..{head}")],
    )
    .map_err(git_err)?;
    let changed: BTreeSet<String> = diff.lines().map(String::from).collect();
    let before_paths: Vec<String> = testes(repo, &base_sha)
        .map_err(git_err)?
        .into_iter()
        .filter(|p| changed.contains(p))
        .collect();
    let before = conteudos(repo, &base_sha, &before_paths).map_err(git_err)?;
    let kept: Vec<String> = before_paths
        .iter()
        .filter(|p| head_tests.contains(p))
        .cloned()
        .collect();
    let after = conteudos(repo, head, &kept).map_err(git_err)?;
    let retired = match ship_git(repo, &["show", &format!("{head}:{APOSENTADOS}")]) {
        Ok(t) => read_retired(&t),
        Err(_) => BTreeMap::new(),
    };
    Ok(Contract {
        before,
        after,
        retired,
        total: head_tests.len(),
    })
}

fn guard(args: &[String]) -> Result<Outcome, Outcome> {
    let (repo, range) = parse(args)?;
    let Some((base, head)) = base_and_head(&range) else {
        return Err(("uso: <base>..<head>\n".into(), String::new(), 64));
    };
    let c = load_contract(Path::new(&repo), base, head)?;
    let violations = verificar(&c.before, &c.after, Some(&c.retired));
    if !violations.is_empty() {
        return Err((format!("{}\n", violations.join("\n")), String::new(), 1));
    }
    Ok((
        format!(
            "testes-contrato ok ({} teste(s) alterado(s), {} no total)\n",
            c.before.len(),
            c.total
        ),
        String::new(),
        0,
    ))
}

pub fn run(args: &[String]) -> (String, String, i32) {
    guard(args).unwrap_or_else(|outcome| outcome)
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
            "core/scripts/test_x.py",
            "x_test.py",
            "src/a.spec.ts",
            "tests/helpers/h.js",
        ] {
            assert!(is_teste(p), "{p}");
        }
        for p in ["core/scripts/x.py", "README.md", "src/latest.js"] {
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
        let antes = mapa(&[("tests/test_a.py", "assert 1\nassert 2\n")]);
        let depois = mapa(&[("tests/test_a.py", "assert 1\n")]);
        let v = verificar(&antes, &depois, None);
        assert_eq!(v.len(), 1);
        assert!(v[0].contains("2 → 1"));
    }

    #[test]
    fn testes_e_asserts_novos_sao_livres() {
        assert!(verificar(&mapa(&[]), &mapa(&[("tests/test_n.py", "assert 1")]), None).is_empty());
        let antes = mapa(&[("tests/test_a.py", "assert 1")]);
        let depois = mapa(&[("tests/test_a.py", "assert 1\nassert 2")]);
        assert!(verificar(&antes, &depois, None).is_empty());
        assert!(verificar(&mapa(&[("src/a.py", "x=1")]), &mapa(&[]), None).is_empty());
    }

    #[test]
    fn aposentados_exime_apagado_e_minimo() {
        let antes = mapa(&[("tests/test_a.py", "assert 1\nassert 2\n")]);
        let ap = read_retired("tests/test_a.py = 1\n");
        assert!(verificar(&antes, &mapa(&[]), Some(&ap)).is_empty());
        let ap2 = read_retired("tests/test_a.py\n");
        assert!(verificar(&antes, &mapa(&[]), Some(&ap2)).is_empty());
    }
}

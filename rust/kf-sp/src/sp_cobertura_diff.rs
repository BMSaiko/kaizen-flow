//! `kf sp-cobertura-diff`: porte de `core/scripts/sp-cobertura-diff` (cobertura das linhas do diff).
//!
//! Parsers lcov, JSON do coverage e Cobertura XML (regex, sem crate XML); linhas adicionadas via
//! [`kf_quality::auditar::added_lines`]; limiar de `--limiar` ou `kf-config::cobertura_diff` (defeito 85).

use crate::pyargs::py_float;
use crate::pytext::splitlines;
use kf_quality::auditar::added_lines;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const PY: &str = "py";
const TESTE: &str = r"(^|/)(test_[^/]*|[^/]*(\.(test|spec)\.[a-z]+|_test\.(py|rs|go)))$";
const CODIGO: &str = r"\.(py|js|jsx|ts|tsx|mjs|cjs|vue|svelte)$";
const RELATORIOS: [&str; 3] = [
    "coverage/lcov.info",
    "coverage/coverage.json",
    "coverage/python.xml",
];
const PROG: &str = "kf sp-cobertura-diff";
const USAGE: &str = "usage: kf sp-cobertura-diff [-h] [--repo REPO] [--base BASE] [--cobertura COBERTURA [COBERTURA ...]] [--limiar LIMIAR]";

type Linhas = HashMap<usize, i64>;
type Dados = Vec<(String, Linhas)>;

fn norm(p: &str) -> String {
    p.replace('\\', "/")
}

fn numero_negativo(s: &str) -> bool {
    let Some(r) = s.strip_prefix('-') else {
        return false;
    };
    let (i, f) = r.split_once('.').map_or((r, None), |(a, b)| (a, Some(b)));
    let dig = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    match f {
        None => dig(i),
        Some(f) => (i.is_empty() || dig(i)) && dig(f),
    }
}

fn parece_opcao(s: &str) -> bool {
    s.starts_with('-') && s.len() > 1 && !numero_negativo(s) && !s.contains(' ')
}

struct Opts {
    repo: String,
    base: String,
    cobertura: Vec<String>,
    limiar: Option<f64>,
}

const OPCOES: [&str; 5] = ["repo", "base", "cobertura", "limiar", "help"];

fn resolve_opcao(nome: &str) -> Result<&'static str, String> {
    if let Some(o) = OPCOES.iter().find(|o| **o == nome) {
        return Ok(*o);
    }
    let candidatas: Vec<&&str> = OPCOES.iter().filter(|o| o.starts_with(nome)).collect();
    match candidatas.len() {
        1 => Ok(candidatas[0]),
        0 => Err(format!("unrecognized arguments: --{nome}")),
        _ => Err(format!(
            "ambiguous option: --{nome} ({})",
            candidatas
                .iter()
                .map(|o| format!("--{o}"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        repo: ".".to_string(),
        base: "HEAD".to_string(),
        cobertura: vec![],
        limiar: None,
    };
    let mut i = 0;
    let mut desconhecidos: Vec<String> = vec![];
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if a == "-h" || a == "--help" {
            return Err("\u{0}ajuda".to_string());
        }
        if !parece_opcao(a) {
            desconhecidos.push(a.clone());
            continue;
        }
        let (bruto, inline) = match a.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (a.clone(), None),
        };
        let nome = match resolve_opcao(bruto.trim_start_matches('-')) {
            Ok(n) => n,
            Err(_) => {
                desconhecidos.push(a.clone());
                continue;
            }
        };
        match nome {
            "help" => return Err("\u{0}ajuda".to_string()),
            "repo" | "base" | "limiar" | "cobertura" => {
                let valor = match inline {
                    Some(v) => v,
                    None => {
                        if i >= args.len() || parece_opcao(&args[i]) {
                            let esperado = if nome == "cobertura" {
                                "expected at least one argument"
                            } else {
                                "expected one argument"
                            };
                            return Err(format!("argument --{nome}: {esperado}"));
                        }
                        i += 1;
                        args[i - 1].clone()
                    }
                };
                match nome {
                    "repo" => o.repo = valor,
                    "base" => o.base = valor,
                    "limiar" => match py_float(&valor) {
                        Some(v) => o.limiar = Some(v),
                        None => {
                            return Err(format!(
                                "argument --limiar: invalid float value: '{}'",
                                crate::pytext::strip(&valor)
                            ))
                        }
                    },
                    _ => {
                        if nome == "cobertura" {
                            o.cobertura.push(valor);
                            while i < args.len() && !parece_opcao(&args[i]) {
                                o.cobertura.push(args[i].clone());
                                i += 1;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if !desconhecidos.is_empty() {
        return Err(format!(
            "unrecognized arguments: {}",
            desconhecidos.join(" ")
        ));
    }
    Ok(o)
}

fn hits_de(texto: &str) -> Option<i64> {
    py_float(texto).map(|v| v as i64)
}

fn lcov(texto: &str) -> Dados {
    let mut out: Dados = vec![];
    let mut cur: Option<usize> = None;
    for raw in splitlines(texto) {
        if let Some(r) = raw.strip_prefix("SF:") {
            let nome = norm(r.trim());
            let idx = match out.iter().position(|(f, _)| *f == nome) {
                Some(i) => i,
                None => {
                    out.push((nome, HashMap::new()));
                    out.len() - 1
                }
            };
            cur = Some(idx);
        } else if let Some(r) = raw.strip_prefix("DA:") {
            if let Some(idx) = cur {
                let partes: Vec<&str> = r.split(',').collect();
                if partes.len() >= 2 {
                    if let (Ok(ln), Some(h)) =
                        (partes[0].trim().parse::<usize>(), hits_de(partes[1]))
                    {
                        *out[idx].1.entry(ln).or_insert(0) += h;
                    }
                }
            }
        }
    }
    out
}

fn json_cov(texto: &str) -> Result<Dados, String> {
    let v: Value = serde_json::from_str(texto).map_err(|e| e.to_string())?;
    let Some(files) = v.get("files").and_then(|f| f.as_object()) else {
        return Ok(vec![]);
    };
    let mut out: Dados = vec![];
    for (f, d) in files {
        let mut linhas: Linhas = HashMap::new();
        if let Some(arr) = d.get("executed_lines").and_then(|a| a.as_array()) {
            for ln in arr.iter().filter_map(|v| v.as_u64()) {
                linhas.insert(ln as usize, 1);
            }
        }
        if let Some(arr) = d.get("missing_lines").and_then(|a| a.as_array()) {
            for ln in arr.iter().filter_map(|v| v.as_u64()) {
                linhas.insert(ln as usize, 0);
            }
        }
        out.push((norm(f), linhas));
    }
    Ok(out)
}

fn attr(attrs: &str, nome: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"{nome}\s*=\s*["']([^"']*)["']"#)).ok()?;
    re.captures(attrs).map(|c| decode_entidades(&c[1]))
}

fn decode_entidades(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let Some(j) = rest.find(';') else {
            out.push('&');
            break;
        };
        let ent = &rest[..j];
        let rep = match ent {
            "amp" => Some("&".to_string()),
            "lt" => Some("<".to_string()),
            "gt" => Some(">".to_string()),
            "quot" => Some("\"".to_string()),
            "apos" => Some("'".to_string()),
            _ => {
                if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                } else if let Some(dec) = ent.strip_prefix('#') {
                    dec.parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                } else {
                    None
                }
            }
        };
        match rep {
            Some(r) => {
                out.push_str(&r);
                rest = &rest[j + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

fn xml_cov(texto: &str, repo: &Path) -> Result<Dados, String> {
    if !texto.contains("<coverage") || !texto.contains("</coverage>") {
        return Err("no element found: line 1, column 0".to_string());
    }
    let abertos = Regex::new(r"<class\b").unwrap().find_iter(texto).count();
    let fechados = Regex::new(r"</class\s*>").unwrap().find_iter(texto).count();
    if abertos != fechados {
        return Err("mismatched tag: line 1, column 0".to_string());
    }
    let mut fontes: Vec<String> = vec![];
    if let Ok(re_src) = Regex::new(r"<source>\s*([^<]*?)\s*</source>") {
        for c in re_src.captures_iter(texto) {
            fontes.push(norm(decode_entidades(&c[1]).trim()));
        }
    }
    let repo_res = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    let re_class = Regex::new(r"(?s)<class\b([^>]*)>(.*?)</class>").unwrap();
    let re_line = Regex::new(r#"<line\b((?:[^>"']|"[^"]*"|'[^']*')*)/?>"#).unwrap();
    let mut out: Dados = vec![];
    for cap in re_class.captures_iter(texto) {
        let Some(nome) = attr(&cap[1], "filename") else {
            continue;
        };
        if nome.is_empty() {
            continue;
        }
        let nome = norm(&nome);
        let mut chave = nome.clone();
        for s in &fontes {
            let cand = Path::new(s).join(&nome);
            if !cand.is_absolute() {
                continue;
            }
            let res = std::fs::canonicalize(&cand).unwrap_or(cand);
            if res.ancestors().skip(1).any(|a| a == repo_res) {
                if let Ok(rel) = res.strip_prefix(&repo_res) {
                    chave = norm(&rel.to_string_lossy());
                    break;
                }
            }
        }
        let idx = match out.iter().position(|(f, _)| *f == chave) {
            Some(i) => i,
            None => {
                out.push((chave, HashMap::new()));
                out.len() - 1
            }
        };
        for lc in re_line.captures_iter(&cap[2]) {
            let la = &lc[1];
            let Some(num) = attr(la, "number") else {
                continue;
            };
            let Ok(n) = num.trim().parse::<usize>() else {
                continue;
            };
            let h = match attr(la, "hits") {
                Some(h) => match hits_de(&h) {
                    Some(h) => h,
                    None => continue,
                },
                None => 0,
            };
            *out[idx].1.entry(n).or_insert(0) += h;
        }
    }
    Ok(out)
}

fn ler_relatorio(caminho: &Path, repo: &Path) -> Result<Dados, String> {
    let texto = std::fs::read_to_string(caminho).map_err(|e| e.to_string())?;
    let s = texto.trim_start();
    if s.starts_with('<') {
        return xml_cov(&texto, repo);
    }
    if s.starts_with('{') {
        return json_cov(&texto);
    }
    Ok(lcov(&texto))
}

fn juntar(dados: &mut Dados, novo: Dados) {
    for (f, linhas) in novo {
        let idx = match dados.iter().position(|(g, _)| *g == f) {
            Some(i) => i,
            None => {
                dados.push((f, HashMap::new()));
                dados.len() - 1
            }
        };
        for (ln, h) in linhas {
            *dados[idx].1.entry(ln).or_insert(0) += h;
        }
    }
}

fn procurar<'a>(dados: &'a Dados, ficheiro: &str) -> Option<&'a Linhas> {
    if let Some((_, l)) = dados.iter().find(|(f, _)| f == ficheiro) {
        return Some(l);
    }
    dados
        .iter()
        .find(|(f, _)| f.ends_with(&format!("/{ficheiro}")) || ficheiro.ends_with(&format!("/{f}")))
        .map(|(_, l)| l)
}

fn e_codigo(p: &str) -> bool {
    let p = norm(p);
    let slash = format!("/{p}");
    static RE_CODIGO: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    static RE_TESTE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re_codigo = RE_CODIGO.get_or_init(|| Regex::new(CODIGO).unwrap());
    let re_teste = RE_TESTE.get_or_init(|| Regex::new(TESTE).unwrap());
    re_codigo.is_match(&p)
        && !re_teste.is_match(&p)
        && !slash.contains("/tests/")
        && !slash.contains("/__tests__/")
        && !p.ends_with(&format!("conftest.{PY}"))
}

type CoberturaDiff = (usize, usize, Vec<(String, Vec<usize>)>, Vec<String>);

fn calcular(repo: &str, base: &str, dados: &Dados) -> Result<CoberturaDiff, String> {
    let linhas = added_lines(repo, base)?;
    let mut cobertas = 0;
    let mut total = 0;
    let mut por_cobrir: Vec<(String, Vec<usize>)> = vec![];
    let mut sem_dados: Vec<String> = vec![];
    for (f, ln, _t) in linhas {
        if !e_codigo(&f) {
            continue;
        }
        match procurar(dados, &norm(&f)) {
            None => {
                if !sem_dados.contains(&f) {
                    sem_dados.push(f);
                }
            }
            Some(l) => {
                if let Some(&h) = l.get(&ln) {
                    total += 1;
                    if h > 0 {
                        cobertas += 1;
                    } else {
                        match por_cobrir.iter_mut().find(|(g, _)| *g == f) {
                            Some((_, lns)) => lns.push(ln),
                            None => por_cobrir.push((f, vec![ln])),
                        };
                    }
                }
            }
        }
    }
    Ok((cobertas, total, por_cobrir, sem_dados))
}

/// `%g` do Python: 6 dígitos significativos, exponencial com expoente < -4 ou >= 6.
pub fn fmt_g(v: f64) -> String {
    if v == 0.0 {
        return "0".to_string();
    }
    let exp = v.abs().log10().floor() as i32;
    if !(-4..6).contains(&exp) {
        let s = format!("{:.5e}", v);
        let (m, e) = s.split_once('e').unwrap();
        let m = m.trim_end_matches('0').trim_end_matches('.');
        let e: i32 = e.parse().unwrap();
        return format!("{m}e{e:+03}");
    }
    let dec = (5 - exp).max(0) as usize;
    let mut s = format!("{v:.dec$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    s
}

/// `kf sp-cobertura-diff ...` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let o = match parse_args(args) {
        Ok(o) => o,
        Err(m) if m == "\u{0}ajuda" => {
            return (
                format!("{USAGE}\n\noptions:\n  -h, --help  show this help message and exit\n  --repo REPO\n  --base BASE\n  --cobertura COBERTURA\n  --limiar LIMIAR\n"),
                String::new(),
                0,
            )
        }
        Err(m) => return (String::new(), format!("{USAGE}\n\n{PROG}: error: {m}\n"), 2),
    };
    let repo = PathBuf::from(&o.repo);
    let limiar = match o.limiar {
        Some(v) => v,
        None => kf_config::cobertura_diff(&kf_config::ler(&repo))
            .as_f64()
            .unwrap_or(85.0),
    };
    let ficheiros: Vec<PathBuf> = if !o.cobertura.is_empty() {
        o.cobertura.iter().map(PathBuf::from).collect()
    } else {
        RELATORIOS
            .iter()
            .map(|r| repo.join(r))
            .filter(|p| p.is_file())
            .collect()
    };
    if ficheiros.is_empty() {
        return (
            String::new(),
            "sp-cobertura-diff: sem relatório de cobertura (gerar com KAIZEN_COVERAGE=1 npm test ou --cobertura F)\n".to_string(),
            2,
        );
    }
    let mut dados: Dados = vec![];
    for f in &ficheiros {
        match ler_relatorio(f, &repo) {
            Ok(novo) => juntar(&mut dados, novo),
            Err(e) => {
                return (
                    String::new(),
                    format!("sp-cobertura-diff: {} ilegível: {e}\n", f.display()),
                    2,
                )
            }
        }
    }
    let (cobertas, total, por_cobrir, sem_dados) = match calcular(&o.repo, &o.base, &dados) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("{PROG}: {e}\n"), 1),
    };
    let mut out = String::new();
    for (f, lns) in &por_cobrir {
        out += &format!(
            "sem cobertura: {}:{}\n",
            f,
            lns.iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    for f in &sem_dados {
        out += &format!("sem dados de cobertura (não contado): {f}\n");
    }
    if total == 0 {
        out += "cobertura do diff: sem linhas de código a medir\n";
        return (out, String::new(), 0);
    }
    let pct = 100.0 * cobertas as f64 / total as f64;
    out += &format!(
        "cobertura do diff: {pct:.1}% ({cobertas}/{total}) limiar {}%\n",
        fmt_g(limiar)
    );
    let rc = if pct >= limiar { 0 } else { 1 };
    (out, String::new(), rc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_g_como_o_python() {
        assert_eq!(fmt_g(85.0), "85");
        assert_eq!(fmt_g(50.0), "50");
        assert_eq!(fmt_g(85.5), "85.5");
        assert_eq!(fmt_g(0.0), "0");
        assert_eq!(fmt_g(1e-05), "1e-05");
        assert_eq!(fmt_g(1.5e20), "1.5e+20");
        assert_eq!(fmt_g(-1.0), "-1");
    }

    #[test]
    fn e_codigo_exclui_testes() {
        assert!(e_codigo(&format!("src/mod.{PY}")));
        assert!(!e_codigo(&format!("tests/a.{PY}")));
        assert!(!e_codigo(&format!("src/test_mod.{PY}")));
        assert!(!e_codigo("src/a.test.js"));
        assert!(!e_codigo(&format!("src/conftest.{PY}")));
        assert!(!e_codigo("README.md"));
        assert!(!e_codigo("src/a_test.rs"));
    }

    #[test]
    fn lcov_soma_hits_e_trunca_float() {
        let d = lcov(&format!(
            "SF:src/a.{PY}\nDA:1,2\nDA:1,0.9\nDA:2,x\nend_of_record\n"
        ));
        assert_eq!(d[0].1[&1], 2);
        assert!(!d[0].1.contains_key(&2));
    }

    #[test]
    fn parse_args_repo_base_cobertura_limiar() {
        let a: Vec<String> = ["--repo", "r", "--cobertura", "a", "b", "--limiar", "50"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let o = parse_args(&a).unwrap();
        assert_eq!(o.repo, "r");
        assert_eq!(o.cobertura, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(o.limiar, Some(50.0));
        assert_eq!(o.base, "HEAD");
    }

    #[test]
    fn parse_args_erros() {
        let mk = |v: &[&str]| -> Vec<String> { v.iter().map(|s| s.to_string()).collect() };
        assert!(parse_args(&mk(&["--x"])).is_err());
        assert!(parse_args(&mk(&["posicional"])).is_err());
        assert!(parse_args(&mk(&["--limiar", "abc"])).is_err());
        assert!(parse_args(&mk(&["--repo"])).is_err());
        assert!(parse_args(&mk(&["--cobertura"])).is_err());
    }

    #[test]
    fn decode_entidades_como_o_elementtree() {
        assert_eq!(decode_entidades("a&amp;b"), "a&b");
        assert_eq!(decode_entidades("&lt;x&gt;"), "<x>");
        assert_eq!(decode_entidades("&quot;=&quot;"), "\"=\"");
        assert_eq!(decode_entidades("&apos;x"), "'x");
        assert_eq!(decode_entidades("&#65;&#x42;"), "AB");
        assert_eq!(decode_entidades("sem entidades"), "sem entidades");
        assert_eq!(decode_entidades("&naoexistente;"), "&naoexistente;");
        assert_eq!(
            decode_entidades("&sem punto e v\u{00ed}rgula"),
            "&sem punto e v\u{00ed}rgula"
        );
    }

    #[test]
    fn xml_line_com_atributos_com_barra_e_maior() {
        let dir = std::env::temp_dir().join(format!("kf-cobertura-line-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let texto = format!(
            "<coverage>\n<classes>\n<class filename=\"src/mod.{PY}\">\n<lines>\n\
<line number=\"1\" hits=\"1\" branch=\"true\" condition-coverage=\"0% (0/2)\"/>\n\
<line number=\"2\" hits=\"0\"/>\n\
<line number=\"3\" hits=\"1\"/>\n\
</lines>\n</class>\n</classes>\n</coverage>\n"
        );
        let d = xml_cov(&texto, &dir).unwrap();
        let linhas = &d[0].1;
        assert_eq!(linhas[&1], 1);
        assert_eq!(linhas[&2], 0);
        assert_eq!(linhas[&3], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn xml_filename_com_entidades() {
        let dir = std::env::temp_dir().join(format!("kf-cobertura-ent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let texto = format!(
            "<coverage><class filename=\"src/a&amp;b.{PY}\"><lines>\
<line number=\"1\" hits=\"1\"/></lines></class></coverage>"
        );
        let d = xml_cov(&texto, &dir).unwrap();
        assert_eq!(d[0].0, format!("src/a&b.{PY}"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn xml_malformado_da_erro() {
        let dir = std::env::temp_dir().join(format!("kf-cobertura-mau-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(xml_cov("<coverage", &dir).is_err());
        assert!(xml_cov(
            &format!("<coverage><class filename=\"a.{PY}\"><lines></lines>"),
            &dir
        )
        .is_err());
        assert!(xml_cov("<coverage><classes></classes></coverage>", &dir).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

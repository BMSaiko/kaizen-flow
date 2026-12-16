use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

fn padrao() -> Regex {
    Regex::new(&format!(r"\.{PY}\b")).unwrap()
}

fn root_de(args: &[String]) -> PathBuf {
    if let Some(i) = args.iter().position(|a| a == "--repo") {
        if let Some(dir) = args.get(i + 1) {
            return PathBuf::from(dir);
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn ficheiros_rastreados(root: &Path) -> Vec<String> {
    let saida = match Command::new("git")
        .args(["ls-files"])
        .current_dir(root)
        .output()
    {
        Ok(s) if s.status.success() => s,
        _ => return Vec::new(),
    };
    String::from_utf8_lossy(&saida.stdout)
        .lines()
        .map(String::from)
        .collect()
}

fn classe(caminho: &str) -> &'static str {
    let nome = Path::new(caminho)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if caminho.starts_with("docs/") || nome == "CHANGELOG.md" || caminho.ends_with(".md") {
        "C"
    } else if caminho.contains("fixtures/") {
        "A"
    } else if caminho.contains("tests/") {
        "B"
    } else {
        "D"
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let root = root_de(args);
    let rx = padrao();
    let mut por_classe: std::collections::BTreeMap<&str, (usize, usize)> =
        std::collections::BTreeMap::new();
    let mut funcionais: Vec<String> = Vec::new();
    let mut total = 0usize;
    for caminho in ficheiros_rastreados(&root) {
        let bytes = match std::fs::read(root.join(&caminho)) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let texto = match String::from_utf8(bytes) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let n = rx.find_iter(&texto).count();
        if n == 0 {
            continue;
        }
        let c = classe(&caminho);
        let entrada = por_classe.entry(c).or_insert((0, 0));
        entrada.0 += n;
        entrada.1 += 1;
        total += n;
        if c == "D" {
            funcionais.push(format!("{caminho}:{n}"));
        }
    }
    let mut out = String::new();
    out.push_str(&format!(
        "total: {} refs em {} classes\n",
        total,
        por_classe.len()
    ));
    for (c, (refs, ficheiros)) in &por_classe {
        out.push_str(&format!("  {c}: {refs} refs em {ficheiros} ficheiros\n"));
    }
    if !funcionais.is_empty() {
        out.push_str("funcionais (D):\n");
        for f in &funcionais {
            out.push_str(&format!("  {f}\n"));
        }
    }
    (out, String::new(), 0)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn classes_por_caminho() {
        assert_eq!(classe("docs/rust-migracao.md"), "C");
        assert_eq!(classe("CHANGELOG.md"), "C");
        assert_eq!(classe("README.md"), "C");
        assert_eq!(classe("core/scripts/fixtures/parity-x/caso.json"), "A");
        assert_eq!(
            classe("rust/kf-vault/tests/fixtures/sp_revisor/a.json"),
            "A"
        );
        assert_eq!(classe("tests/core-consistency.test.js"), "B");
        assert_eq!(classe("rust/kf-link/src/lib.rs"), "D");
        assert_eq!(classe("core/scripts/testes_aposentados.txt"), "D");
    }

    #[test]
    fn padrao_nao_casa_pyc_nem_python() {
        let rx = padrao();
        assert!(rx.is_match(&format!("a.{PY} x")));
        assert!(!rx.is_match("a.pyc"));
        assert!(!rx.is_match("python"));
        assert!(!rx.is_match("a.pyz"));
    }
}

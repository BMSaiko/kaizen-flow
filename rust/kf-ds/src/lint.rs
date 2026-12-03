//! Porte de `ds-lint.py`: literais de cor, espaçamento e tipografia fora dos tokens.

use crate::pyfmt::splitlines;
use fancy_regex::Regex as Fancy;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const EXT: [&str; 9] = [
    ".css", ".scss", ".sass", ".less", ".tsx", ".jsx", ".html", ".vue", ".svelte",
];
const IGNORAR: [&str; 10] = [
    "node_modules",
    "dist",
    "build",
    "out",
    "coverage",
    ".git",
    "design",
    ".next",
    ".svelte-kit",
    "target",
];
const PROP_ESPACO: &str =
    r"(?:margin|padding|gap|row-gap|column-gap|top|right|bottom|left|inset|margin-\w+|padding-\w+)";

static COR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?|hwb|oklch|lab)\(").unwrap()
});
static ESPACO: LazyLock<Fancy> = LazyLock::new(|| {
    Fancy::new(
        &r#"(?i)(?<![\w-])PROP['"]?\s*:\s*[^;}\n]*?(?<![\w.#-])(-?\d*\.?\d+)(px|rem|em)\b"#
            .replace("PROP", PROP_ESPACO),
    )
    .unwrap()
});
static TAM_FONTE: LazyLock<Fancy> = LazyLock::new(|| {
    Fancy::new(
        r#"(?i)(?<![\w-])font-size['"]?\s*:\s*[^;}\n]*?(?<![\w.#-])\d*\.?\d+(?:px|rem|em|pt)\b"#,
    )
    .unwrap()
});
static FAMILIA: LazyLock<Fancy> = LazyLock::new(|| {
    Fancy::new(r#"(?i)(?<![\w-])font-family['"]?\s*:\s*(?!\s*var\()(?!\s*inherit\b)(?!\s*['"]?\s*\$)[^;}\n]+"#).unwrap()
});
static CAMEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bfontFamily\s*:\s*['"][^'"]+['"]"#).unwrap());
static VAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"var\([^)]*\)").unwrap());

fn achados_linha(linha: &str) -> Vec<String> {
    let l2: String = VAR.replace_all(linha, "var()").into_owned();
    let mut a = Vec::new();
    if COR.is_match(&l2) {
        a.push("cor literal: usar `var(--color-*)`".to_string());
    }
    if let Ok(Some(c)) = ESPACO.captures(&l2) {
        let n = c.get(1).map_or("", |m| m.as_str());
        if n.parse::<f64>() != Ok(0.0) {
            a.push(format!(
                "espaçamento literal ({n}{}): usar `var(--space-*)`",
                c.get(2).map_or("", |m| m.as_str())
            ));
        }
    }
    if TAM_FONTE.is_match(&l2).unwrap_or(false) {
        a.push("tamanho de fonte literal: usar `var(--font-size-*)`".to_string());
    }
    if FAMILIA.is_match(&l2).unwrap_or(false) || CAMEL.is_match(&l2) {
        a.push("font-family literal: usar `var(--font-*)`".to_string());
    }
    a
}

fn rglob(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    }) else {
        return;
    };
    for e in rd.flatten() {
        let p = dir.join(e.file_name());
        out.push(p.clone());
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            rglob(&p, out);
        }
    }
}

fn sufixo(nome: &str) -> String {
    match nome.rfind('.') {
        Some(i) if i > 0 && i + 1 < nome.len() => nome[i..].to_lowercase(),
        _ => String::new(),
    }
}

/// `(ficheiro relativo, linha, mensagem)` dos literais fora dos tokens.
pub fn lint(raiz: &Path) -> Vec<(String, usize, String)> {
    let mut todos = Vec::new();
    rglob(raiz, &mut todos);
    let mut rels: Vec<(Vec<String>, PathBuf)> = todos
        .into_iter()
        .map(|p| {
            let rel: Vec<String> = p
                .strip_prefix(raiz)
                .map(|r| {
                    r.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            (rel, p)
        })
        .collect();
    rels.sort();
    let mut saida = Vec::new();
    for (rel, p) in rels {
        let Some(nome) = rel.last() else { continue };
        if !p.is_file()
            || !EXT.contains(&sufixo(nome).as_str())
            || rel[..rel.len() - 1]
                .iter()
                .any(|x| IGNORAR.contains(&x.as_str()))
            || nome == "tokens.css"
        {
            continue;
        }
        let Ok(txt) = std::fs::read(&p)
            .map_err(|_| ())
            .and_then(|b| String::from_utf8(b).map_err(|_| ()))
        else {
            continue;
        };
        for (n, linha) in splitlines(&txt).iter().enumerate() {
            if linha.contains("ds-lint-ignore") {
                continue;
            }
            for msg in achados_linha(linha) {
                saida.push((rel.join("/"), n + 1, msg));
            }
        }
    }
    saida
}

use fancy_regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

const CATALOGO: &[&str] = &["commands.md", "agent-commands.md", "CHANGELOG.md"];
const PY: &str = "py";
const SUFIXOS: &[&str] = &["py", "md", "js", "json", "toml", "sh", "ps1", "lua", "txt"];
const RAIZES: &[&str] = &["core", "bin", "adapters", "docs", "usage"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn candidatos(base: &Path) -> Vec<PathBuf> {
    let scripts = base.join("core").join("scripts");
    let mut out = Vec::new();
    let entries = match fs::read_dir(&scripts) {
        Ok(e) => e,
        Err(_) => return out,
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("py"))
        .collect();
    paths.sort();
    for p in paths {
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if name.starts_with("test_") || name.starts_with('_') {
            continue;
        }
        let texto = fs::read_to_string(&p).unwrap_or_default();
        let doc = match texto.split("\"\"\"").collect::<Vec<_>>().get(1) {
            Some(d) if texto.matches("\"\"\"").count() >= 2 => d.to_string(),
            _ => String::new(),
        };
        if !texto.contains("__main__") || doc.contains("OBSOLETO") {
            continue;
        }
        out.push(p);
    }
    out
}

fn ficheiros(base: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for raiz in RAIZES {
        let dir = base.join(raiz);
        if !dir.is_dir() {
            continue;
        }
        let mut stack = vec![dir];
        while let Some(dir) = stack.pop() {
            let entries = match fs::read_dir(&dir) {
                Ok(e) => e,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().and_then(|n| n.to_str()) != Some("__pycache__") {
                        stack.push(path);
                    }
                } else if path.is_file() {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                    if SUFIXOS.contains(&ext) && !CATALOGO.contains(&name.as_str()) {
                        out.push(path);
                    }
                }
            }
        }
    }
    for nome in ["README.md", "package.json"] {
        let p = base.join(nome);
        if p.is_file() {
            out.push(p);
        }
    }
    out
}

fn orfaos(base: &Path) -> Vec<String> {
    let textos: Vec<(PathBuf, String)> = ficheiros(base)
        .into_iter()
        .map(|f| (f.clone(), fs::read_to_string(&f).unwrap_or_default()))
        .collect();
    let mut res = Vec::new();
    for p in candidatos(base) {
        let nome = p
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let pad = Regex::new(&format!(
            r"(?<![\w-]){}(?:\.{PY})?(?![\w-])",
            regex::escape(&nome)
        ))
        .unwrap();
        let test_name = format!("test_{}.{}", nome.replace('-', "_"), PY);
        let encontrado = textos.iter().any(|(f, t)| {
            *f != p
                && f.file_name().and_then(|n| n.to_str()) != Some(test_name.as_str())
                && pad.is_match(t).unwrap_or(false)
        });
        if !encontrado {
            res.push(
                p.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string(),
            );
        }
    }
    res
}

#[test]
fn nenhum_script_orfao() {
    let base = root();
    let scripts = base.join("core").join("scripts");
    if !scripts.is_dir() {
        return;
    }
    let lista = orfaos(&base);
    assert!(
        lista.is_empty(),
        "scripts sem chamador (ligar a um gatilho ou remover): {}",
        lista.join(", ")
    );
}

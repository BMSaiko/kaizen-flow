//! `kf open-doc`: porte de `core/scripts/open-doc.py` (mesmo stdout e rc).
//! Lista documentos markdown para o seletor do terminal: uma linha por documento,
//! `rótulo<TAB>caminho absoluto`. SPs em `sp/Doing`/`sp/TODO` primeiro, depois o
//! resto dos `.md` por data de modificação (mais recente primeiro), cortado por `--limit`.
//! Raiz: `--root` ou `repo_root()` (KF_ROOT → git toplevel → marcador), defeito do `.py`
//! é o pai do diretório do script.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const SKIP_DIRS: [&str; 4] = [".git", "node_modules", ".venv", "__pycache__"];
pub const DEFAULT_LIMIT: usize = 1500;

enum Chave {
    Sp(bool, f64, String, String),
    Rest(f64, String, String),
}

struct Item {
    label: String,
    path: PathBuf,
    chave: Chave,
}

fn mtime_secs(path: &Path) -> f64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn rel(path: &Path, root: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    Some(
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

fn is_md(name: &str) -> bool {
    name.to_lowercase().ends_with(".md")
}

fn sp_label(r: &[String]) -> Option<String> {
    if r.len() < 2 || !r.contains(&"sp".to_string()) {
        return None;
    }
    let pasta = &r[r.len() - 2];
    if pasta == "Doing" || pasta == "TODO" {
        Some(format!("SP {pasta} · {}", r[r.len() - 1]))
    } else {
        None
    }
}

fn coletar(root: &Path) -> (Vec<Item>, Vec<Item>) {
    let mut sps: Vec<Item> = Vec::new();
    let mut rest: Vec<Item> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                let nome = entry.file_name().to_string_lossy().to_string();
                if !SKIP_DIRS.contains(&nome.as_str()) {
                    stack.push(path);
                }
            } else if ft.is_file() {
                let nome = entry.file_name().to_string_lossy().to_string();
                if !is_md(&nome) {
                    continue;
                }
                let Some(r) = rel(&path, root) else {
                    continue;
                };
                let r: Vec<String> = r.split('/').map(String::from).collect();
                let mtime = mtime_secs(&path);
                match sp_label(&r) {
                    Some(label) => sps.push(Item {
                        chave: Chave::Sp(
                            r[r.len() - 2] != "Doing",
                            -mtime,
                            label.clone(),
                            path.to_string_lossy().to_string(),
                        ),
                        label,
                        path,
                    }),
                    None => rest.push(Item {
                        chave: Chave::Rest(-mtime, r.join("/"), path.to_string_lossy().to_string()),
                        label: r.join("/"),
                        path,
                    }),
                }
            }
        }
    }
    (sps, rest)
}

fn ordenar_sps(a: &Item, b: &Item) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (&a.chave, &b.chave) {
        (Chave::Sp(x0, x1, x2, x3), Chave::Sp(y0, y1, y2, y3)) => x0
            .cmp(y0)
            .then_with(|| x1.total_cmp(y1))
            .then_with(|| x2.cmp(y2))
            .then_with(|| x3.cmp(y3)),
        _ => Ordering::Equal,
    }
}

fn ordenar_rest(a: &Item, b: &Item) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (&a.chave, &b.chave) {
        (Chave::Rest(x0, x1, x2), Chave::Rest(y0, y1, y2)) => x0
            .total_cmp(y0)
            .then_with(|| x1.cmp(y1))
            .then_with(|| x2.cmp(y2)),
        _ => Ordering::Equal,
    }
}

pub fn linhas(root: &Path, limit: usize) -> String {
    let (mut sps, mut rest) = coletar(root);
    sps.sort_by(ordenar_sps);
    rest.sort_by(ordenar_rest);
    let mut out = String::new();
    for item in sps.iter().chain(rest.iter().take(limit)) {
        out.push_str(&item.label);
        out.push('\t');
        out.push_str(&item.path.to_string_lossy());
        out.push('\n');
    }
    out
}

pub fn run(args: &[String]) -> (String, i32) {
    let mut root: Option<PathBuf> = None;
    let mut limit = DEFAULT_LIMIT;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" if i + 1 < args.len() => {
                root = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--limit" if i + 1 < args.len() => match args[i + 1].parse::<usize>() {
                Ok(n) => {
                    limit = n;
                    i += 2;
                }
                Err(_) => return (format!("--limit: {} não é inteiro\n", args[i + 1]), 2),
            },
            other => return (format!("argumento desconhecido: {other}\n"), 2),
        }
    }
    let root = root.or_else(kf_wt::root::repo_root);
    let Some(root) = root else {
        return ("sem raiz: use --root ou KF_ROOT\n".to_string(), 2);
    };
    if !root.is_dir() {
        return (format!("raiz não é diretório: {}\n", root.display()), 2);
    }
    (linhas(&root, limit), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(raiz: &Path, rel: &str, mtime: u64) {
        let p = raiz.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"x").unwrap();
        let t = UNIX_EPOCH + std::time::Duration::from_secs(mtime);
        let times = std::fs::FileTimes::new().set_modified(t);
        std::fs::set_times(&p, times).unwrap();
    }

    fn rotulos(out: &str) -> Vec<String> {
        out.lines()
            .map(|l| l.split('\t').next().unwrap().to_string())
            .collect()
    }

    #[test]
    fn ordem_e_filtros() {
        let dir = tempfile::tempdir().unwrap();
        let raiz = dir.path();
        md(raiz, "p/sp/TODO/t.md", 300);
        md(raiz, "p/sp/Doing/d.md", 100);
        md(raiz, "p/sp/Done/feito.md", 50);
        md(raiz, "velho.md", 10);
        md(raiz, "novo.md", 200);
        md(raiz, "node_modules/x.md", 999);
        std::fs::write(raiz.join("nota.txt"), b"x").unwrap();
        let out = linhas(raiz, DEFAULT_LIMIT);
        assert_eq!(
            rotulos(&out),
            [
                "SP Doing · d.md",
                "SP TODO · t.md",
                "novo.md",
                "p/sp/Done/feito.md",
                "velho.md"
            ]
        );
        let primeira = out.lines().next().unwrap();
        assert!(primeira.ends_with(&raiz.join("p/sp/Doing/d.md").to_string_lossy().to_string()));
    }

    #[test]
    fn limit_so_corta_o_resto() {
        let dir = tempfile::tempdir().unwrap();
        let raiz = dir.path();
        md(raiz, "p/sp/TODO/t.md", 1);
        md(raiz, "a.md", 2);
        md(raiz, "b.md", 3);
        let out = linhas(raiz, 1);
        assert_eq!(rotulos(&out), ["SP TODO · t.md", "b.md"]);
    }
}

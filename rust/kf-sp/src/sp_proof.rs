//! `kf sp-prova`: porte de `core/scripts/sp-prova.py` (grava uma prova em `sp/proofs/` copiando bytes).

use crate::pyargs::{parse, Opt, AJUDA};
use std::path::Path;

pub const USO: &str =
    "usage: kf sp-prova [-h] --arquivo ARQUIVO [--project PROJECT] [--root ROOT] [--forcar] nome\n";

/// `str(Path(s))` do Python em POSIX: sem componentes vazios nem `.`.
pub fn normalizar(s: &str) -> String {
    let abs = s.starts_with('/');
    let partes: Vec<&str> = s
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    match (abs, partes.is_empty()) {
        (true, true) => "/".to_string(),
        (false, true) => ".".to_string(),
        (true, false) => format!("/{}", partes.join("/")),
        (false, false) => partes.join("/"),
    }
}

/// `^[A-Za-z0-9][A-Za-z0-9._-]*$` (o `$` do Python aceita um `\n` final).
fn nome_ok(nome: &str) -> bool {
    let n = nome.strip_suffix('\n').unwrap_or(nome);
    let mut it = n.chars();
    matches!(it.next(), Some(c) if c.is_ascii_alphanumeric())
        && it.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// `spRoot` de `kaizen.config.json` na raiz (via `kf-config`).
fn sp_root(root: &str) -> String {
    let cfg = kf_config::ler(Path::new(if root.is_empty() { "." } else { root }));
    let sp = kf_config::sp_root(&cfg);
    if sp.starts_with('/') {
        normalizar(&sp)
    } else {
        normalizar(&format!("{root}/{sp}"))
    }
}

/// Caminho de destino da prova; `Err` com o texto da `ValueError`.
pub fn destino(root: &str, nome: &str, project: &str) -> Result<String, String> {
    let project = project.replace('\\', "/");
    let project = project
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    if !nome_ok(nome) || nome.contains("..") {
        return Err(format!("nome inválido: {}", crate::pytext::repr(nome)));
    }
    let nome = if nome.ends_with(".md") {
        nome.to_string()
    } else {
        format!("{nome}.md")
    };
    Ok(normalizar(&format!(
        "{}/{project}/sp/proofs/{nome}",
        sp_root(root)
    )))
}

pub fn verify_path(sp_path: &Path) -> Option<std::path::PathBuf> {
    let slug = sp_path.file_stem()?.to_string_lossy();
    let project = sp_path.parent()?.parent()?;
    Some(project.join("proofs").join(format!("{slug}-verify.md")))
}

fn central_destination(nome: &str, project: Option<&str>) -> Option<String> {
    if !nome_ok(nome) || nome.contains("..") {
        return None;
    }
    let stem = nome.strip_suffix(".md").unwrap_or(nome);
    let sps = crate::sp_resolve::central_sps();
    let story = sps
        .iter()
        .filter(|s| project.is_none_or(|p| s.project == p))
        .filter(|s| {
            stem.strip_prefix(s.slug.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
        })
        .max_by_key(|s| s.slug.len())?;
    let folder = story.path.parent()?.parent()?.join("proofs");
    Some(
        folder
            .join(format!("{stem}.md"))
            .to_string_lossy()
            .into_owned(),
    )
}

fn copy_to(src: &str, dst: String, forcar: bool) -> Result<String, String> {
    if !Path::new(src).is_file() {
        return Err(format!("origem não existe: {src}"));
    }
    let d = Path::new(&dst);
    if d.exists() && !forcar {
        return Err(format!("já existe: {dst} (usar --forcar)"));
    }
    if let Some(p) = d.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::copy(src, d).map_err(|e| e.to_string())?;
    Ok(dst)
}

/// Copia `origem` para o destino; devolve o caminho gravado ou o texto do erro.
pub fn gravar(
    root: &str,
    nome: &str,
    origem: &str,
    project: &str,
    forcar: bool,
) -> Result<String, String> {
    let src = normalizar(origem);
    if !Path::new(&src).is_file() {
        return Err(format!("origem não existe: {src}"));
    }
    copy_to(&src, destino(root, nome, project)?, forcar)
}

/// `kf sp-prova <nome> --arquivo <origem> ...` → `(stdout, stderr, rc)`.
pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = [
        Opt {
            nome: "arquivo",
            valor: true,
            obrigatoria: true,
        },
        Opt {
            nome: "project",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "root",
            valor: true,
            obrigatoria: false,
        },
        Opt {
            nome: "forcar",
            valor: false,
            obrigatoria: false,
        },
    ];
    let a = match parse(args, &opts, &["nome"], 1, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return (USO.to_string(), String::new(), 0),
        Err(e) => return (String::new(), format!("{USO}kf sp-prova: error: {e}\n"), 2),
    };
    let root = a.get("root").map_or_else(
        || {
            std::env::current_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| ".".into())
        },
        str::to_string,
    );
    let nome = a.posicionais.first().map_or("", String::as_str);
    let origem = a.get("arquivo").unwrap_or("");
    let central = a
        .get("root")
        .is_none()
        .then(|| central_destination(nome, a.get("project")))
        .flatten();
    let written = match central {
        Some(dst) => copy_to(&normalizar(origem), dst, a.flag("forcar")),
        None => gravar(
            &root,
            nome,
            origem,
            a.get("project").unwrap_or("kaizen-flow"),
            a.flag("forcar"),
        ),
    };
    match written {
        Ok(dst) => (format!("{dst}\n"), String::new(), 0),
        Err(e) => (String::new(), format!("ERRO: {e}\n"), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(nome: &str) -> std::path::PathBuf {
        let d = kf_test::scratch(&format!("kf-sp-prova-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn normaliza_como_path() {
        assert_eq!(normalizar("./a//b/./c/"), "a/b/c");
        assert_eq!(normalizar(""), ".");
        assert_eq!(normalizar("/"), "/");
        assert_eq!(normalizar("/a//b"), "/a/b");
    }

    #[test]
    fn repr_python() {
        assert_eq!(crate::pytext::repr("a'b"), "\"a'b\"");
        assert_eq!(crate::pytext::repr("a"), "'a'");
        assert_eq!(crate::pytext::repr("a\nb"), "'a\\nb'");
        assert_eq!(crate::pytext::repr("a'\"b"), "'a\\'\"b'");
    }

    #[test]
    fn nomes_validos_e_invalidos() {
        for ok in ["p", "prova-a", "a.b_c", "x\n"] {
            assert!(nome_ok(ok), "{ok}");
        }
        for mau in ["", ".a", "a b", "a/b", "ação", "-a"] {
            assert!(!nome_ok(mau), "{mau}");
        }
    }

    #[test]
    fn destino_e_project_com_barra() {
        let a = destino("/r", "p", "proj/kaizen-flow").unwrap();
        assert_eq!(a, "/r/knowledge/projects/kaizen/kaizen-flow/sp/proofs/p.md");
        assert_eq!(a, destino("/r", "p.md", "kaizen-flow").unwrap());
        assert_eq!(
            destino("/r", "..", "k"),
            Err("nome inválido: '..'".to_string())
        );
    }

    #[test]
    fn grava_bytes_e_respeita_forcar() {
        let d = tmp("grava");
        let root = d.to_string_lossy().into_owned();
        let src = d.join("x.txt");
        std::fs::write(&src, b"# p\r\ncusto $1 `cmd`\r\n").unwrap();
        let s = src.to_string_lossy().into_owned();
        let dst = gravar(&root, "a", &s, "kaizen-flow", false).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"# p\r\ncusto $1 `cmd`\r\n");
        assert!(gravar(&root, "a", &s, "kaizen-flow", false)
            .unwrap_err()
            .starts_with("já existe: "));
        std::fs::write(&src, b"b").unwrap();
        gravar(&root, "a", &s, "kaizen-flow", true).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"b");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn origem_inexistente_e_sp_root_do_config() {
        let d = tmp("cfg");
        let root = d.to_string_lossy().into_owned();
        assert!(gravar(&root, "a", "nao", "k", false)
            .unwrap_err()
            .starts_with("origem não existe: "));
        std::fs::write(d.join("kaizen.config.json"), r#"{"spRoot": "sp-x"}"#).unwrap();
        assert_eq!(
            destino(&root, "a", "k").unwrap(),
            format!("{root}/sp-x/k/sp/proofs/a.md")
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn argparse_erros_rc2() {
        let (_, e, rc) = run(&["p".to_string()]);
        assert_eq!(rc, 2);
        assert!(e.contains("the following arguments are required: --arquivo"));
    }
}

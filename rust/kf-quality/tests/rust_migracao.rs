//! Porte 1:1 dos 10 casos de `core/scripts/test_rust_migracao` contra o repo real.
//! O doc só existe no kaizen-flow; fora dele os testes saltam (como o skip do original).

use kf_quality::rust_migracao::*;
use std::path::{Path, PathBuf};

const PY: &str = "py";

fn repo() -> Option<(PathBuf, PathBuf)> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent()?.parent()?.to_path_buf();
    let doc = root.join("docs").join("rust-migracao.md");
    let scripts = root.join("core").join("scripts");
    doc.exists().then_some((doc, scripts))
}

macro_rules! exige_repo {
    () => {
        match repo() {
            Some(r) => r,
            None => {
                eprintln!("skip: docs/rust-migracao.md ausente (só no kaizen-flow)");
                return;
            }
        }
    };
}

fn py_count(scripts: &Path) -> usize {
    std::fs::read_dir(scripts)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    Path::new(&e.file_name().to_string_lossy().to_string())
                        .extension()
                        .is_some_and(|x| x == PY)
                })
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn rust_migracao_politica_zero_no_repo_real() {
    let (doc, scripts) = exige_repo!();
    let doc = std::fs::read_to_string(&doc).expect("ler doc");
    let erros = verificar(&ler_tabela(&doc), &scripts);
    if py_count(&scripts) > 0 {
        assert!(
            erros.iter().any(|e| e.contains("política zero-Python")),
            "repo ainda tem scripts Python mas a guarda não falhou: {erros:?}"
        );
    } else {
        assert_eq!(erros, Vec::<String>::new(), "{erros:?}");
    }
}

#[test]
fn rust_migracao_portado_coerente() {
    let (doc, scripts) = exige_repo!();
    let doc = std::fs::read_to_string(&doc).expect("ler doc");
    let Ok(portado) = std::fs::read_to_string(scripts.join("python_portado.txt")) else {
        eprintln!("skip: python_portado.txt ausente (removido na vaga python-zero)");
        return;
    };
    let erros = verificar_portado(&ler_lista_ord(&portado), &ler_tabela(&doc), &scripts);
    assert!(erros.is_empty(), "{erros:?}");
}

#[test]
fn rust_migracao_todos_os_testes_py_estao_no_mapa() {
    let (doc, scripts) = exige_repo!();
    let doc = std::fs::read_to_string(&doc).expect("ler doc");
    let erros = verificar_mapa(&mapa_testes(&doc), &scripts);
    assert!(erros.is_empty(), "{erros:?}");
}

#[test]
fn rust_migracao_rust_congelado_no_repo_passa_sha() {
    let (doc, scripts) = exige_repo!();
    let doc = std::fs::read_to_string(&doc).expect("ler doc");
    let tabela = ler_tabela(&doc);
    let rust: Vec<String> = tabela
        .iter()
        .filter(|(_, (e, _))| e == "rust")
        .map(|(n, _)| n.clone())
        .collect();
    assert!(!rust.is_empty(), "tabela sem entradas `rust`");
    for n in rust {
        let py = scripts.join(&n);
        if py.exists() {
            let (_, sha) = tabela.get(&n).unwrap();
            assert_eq!(
                sha256_ficheiro(&py).as_deref(),
                Some(sha.as_str()),
                "{n}: sha256 congelado difere"
            );
        }
    }
}

#[test]
fn rust_migracao_mapa_cobre_todos_os_estados_conhecidos() {
    let (doc, _) = exige_repo!();
    let doc = std::fs::read_to_string(&doc).expect("ler doc");
    let mapa = mapa_testes(&doc);
    assert!(mapa.len() >= 41, "mapa com {} entradas (< 41)", mapa.len());
    assert!(mapa.contains(&format!("test_rust_migracao.{PY}")));
    assert!(mapa.contains(&format!("test_parity.{PY}")));
}

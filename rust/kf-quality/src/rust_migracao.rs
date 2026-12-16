//! Porte Rust de `core/scripts/test_rust_migracao`: guarda da política Python/Rust.
//! Política **zero-Python** (python-zero, SP `kaizenflow-nativo-python-zero-2026-11-29`): nenhum
//! script Python em `core/scripts`; a tabela `docs/rust-migracao.md` fica como histórico (só `rust` vale).
//! Mensagens de erro idênticas às do script original onde o contrato sobreviveu (mapa «Testes Python → Rust»).

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const ESTADOS: [&str; 3] = ["python", "em-migração", "rust"];

const PY: &str = "py";

fn e_py(nome: &str) -> bool {
    Path::new(nome).extension().is_some_and(|e| e == PY)
}

/// Linhas `| script | estado | sha256 | nota |` -> {script: (estado, sha256)}.
pub fn ler_tabela(texto: &str) -> BTreeMap<String, (String, String)> {
    let mut tabela = BTreeMap::new();
    for linha in texto.lines() {
        if !linha.starts_with('|') {
            continue;
        }
        let sem_bordas = linha.trim().trim_matches('|');
        let celulas: Vec<String> = sem_bordas
            .split('|')
            .map(|c| c.trim().to_string())
            .collect();
        if celulas.len() < 3 {
            continue;
        }
        let bruto = &celulas[0];
        if bruto.len() < 2 || !bruto.starts_with('`') || !bruto.ends_with('`') {
            continue;
        }
        let nome = bruto.trim_matches('`').to_string();
        tabela.insert(nome, (celulas[1].clone(), celulas[2].clone()));
    }
    tabela
}

/// Nomes de scripts Python do directório (glob não-recursivo, como o original).
pub fn scripts_nao_teste(scripts_dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Ok(rd) = std::fs::read_dir(scripts_dir) {
        for entrada in rd.flatten() {
            let nome = entrada.file_name().to_string_lossy().to_string();
            if e_py(&nome) && !nome.starts_with("test_") {
                out.insert(nome);
            }
        }
    }
    out
}

/// Uma entrada por linha não-vazia sem `#` (como `ler_legado`/`ler_portado` do original).
pub fn ler_lista(texto: &str) -> BTreeSet<String> {
    texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Lista ordenada (mantém a ordem do ficheiro) para `python_portado.txt`.
pub fn ler_lista_ord(texto: &str) -> Vec<String> {
    texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

pub fn sha256_ficheiro(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|b| format!("{:x}", Sha256::digest(&b)))
}

/// Lista de erros; vazia se a política zero-Python está respeitada e a tabela é coerente.
/// Qualquer script Python em `scripts_dir` falha; na tabela só `rust` vale como histórico.
pub fn verificar(tabela: &BTreeMap<String, (String, String)>, scripts_dir: &Path) -> Vec<String> {
    let mut erros: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(scripts_dir) {
        let mut nomes: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| e_py(n))
            .collect();
        nomes.sort();
        for n in nomes {
            erros.push(format!(
                "{n}: política zero-Python (python-zero); código novo do kf é Rust (ver docs/rust-migracao.md)"
            ));
        }
    }
    for (nome, (estado, _)) in tabela {
        if !ESTADOS.contains(&estado.as_str()) {
            erros.push(format!("{nome}: estado inválido '{estado}'"));
        } else if estado != "rust" {
            erros.push(format!(
                "{nome}: estado '{estado}' obsoleto; política zero-Python (só `rust` vale como histórico)"
            ));
        }
    }
    erros
}

/// Só sai do link para o vault o que existe em core/scripts e está marcado `rust` na tabela.
pub fn verificar_portado(
    nomes: &[String],
    tabela: &BTreeMap<String, (String, String)>,
    scripts_dir: &Path,
) -> Vec<String> {
    let mut vistos = BTreeSet::new();
    let mut repetidos = BTreeSet::new();
    for n in nomes {
        if !vistos.insert(n) {
            repetidos.insert(n.clone());
        }
    }
    let mut erros: Vec<String> = repetidos
        .into_iter()
        .map(|n| format!("{n}: entrada repetida"))
        .collect();
    for n in nomes {
        if !scripts_dir.join(n).exists() {
            erros.push(format!(
                "{n}: listado como portado mas não existe em core/scripts"
            ));
        } else if !n.starts_with("test_") && tabela.get(n).map(|(e, _)| e.as_str()) != Some("rust")
        {
            erros.push(format!("{n}: fora do link só se estiver `rust` na tabela"));
        }
    }
    erros
}

/// Nomes `test_*` da secção «Testes Python → Rust» do doc (lista `- \`test_x\` ...`).
pub fn mapa_testes(texto: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut na_seccao = false;
    for linha in texto.lines() {
        if linha.starts_with("## ") {
            na_seccao = linha.trim_start_matches('#').trim() == "Testes Python → Rust";
            continue;
        }
        if !na_seccao || !linha.starts_with("- `") {
            continue;
        }
        let nome: String = linha[3..]
            .split('`')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if nome.starts_with("test_") {
            out.insert(nome);
        }
    }
    out
}

/// Todo o `test_*` Python de core/scripts tem de existir no mapa «Testes Python → Rust».
pub fn verificar_mapa(mapa: &BTreeSet<String>, scripts_dir: &Path) -> Vec<String> {
    let mut erros: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(scripts_dir) {
        let mut nomes: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("test_") && e_py(n))
            .collect();
        nomes.sort();
        for n in nomes {
            if !mapa.contains(&n) {
                erros.push(format!("{n}: fora do mapa «Testes Python → Rust»"));
            }
        }
    }
    erros
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::fs;

    fn tmp(nome: &str, conteudo: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(nome), conteudo).expect("write");
        dir
    }

    #[test]
    fn estado_invalido_falha() {
        let dir = tempfile::tempdir().unwrap();
        let tabela = BTreeMap::from([(format!("a.{PY}"), ("talvez".to_string(), String::new()))]);
        assert!(verificar(&tabela, dir.path())
            .iter()
            .any(|e| e.contains("estado inválido")));
    }

    #[test]
    fn py_qualquer_falha_politica_zero() {
        let dir = tmp(&format!("a.{PY}"), "x = 1\n");
        let erros = verificar(&BTreeMap::new(), dir.path());
        assert!(
            erros.iter().any(|e| e.contains("política zero-Python")),
            "{erros:?}"
        );
    }

    #[test]
    fn py_de_teste_tambem_falha() {
        let dir = tmp(&format!("test_a.{PY}"), "x = 1\n");
        assert!(verificar(&BTreeMap::new(), dir.path())
            .iter()
            .any(|e| e.contains("política zero-Python")));
    }

    #[test]
    fn estado_obsoleto_na_tabela_falha() {
        let dir = tempfile::tempdir().unwrap();
        let tabela = BTreeMap::from([(format!("a.{PY}"), ("python".to_string(), String::new()))]);
        assert!(verificar(&tabela, dir.path())
            .iter()
            .any(|e| e.contains("estado 'python' obsoleto")));
    }

    #[test]
    fn rust_sem_py_passa() {
        let dir = tempfile::tempdir().unwrap();
        let tabela = BTreeMap::from([(format!("a.{PY}"), ("rust".to_string(), "0".repeat(64)))]);
        assert_eq!(verificar(&tabela, dir.path()), Vec::<String>::new());
    }

    #[test]
    fn tabela_vazia_sem_py_passa() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            verificar(&BTreeMap::new(), dir.path()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn ler_tabela_ignora_linhas_sem_crase() {
        let doc = "| script | estado | sha256 | nota |\n|---|---|---|---|\n| `a` | rust | abc | ok |\ntexto livre\n";
        let tabela = ler_tabela(doc);
        assert_eq!(
            tabela.get("a").map(|(e, s)| (e.as_str(), s.as_str())),
            Some(("rust", "abc"))
        );
        assert_eq!(tabela.len(), 1);
    }

    #[test]
    fn mapa_testes_le_so_a_seccao() {
        let doc = "## Testes Python → Rust\n- `test_a` (2) — coberto.\n## Fora\n- `test_b` (1)\n";
        assert_eq!(mapa_testes(doc), BTreeSet::from(["test_a".to_string()]));
    }

    #[test]
    fn verificar_mapa_aporta_fora_do_mapa() {
        let dir = tmp(&format!("test_a.{PY}"), "x = 1\n");
        fs::write(dir.path().join(format!("test_b.{PY}")), "x = 1\n").unwrap();
        let mapa = BTreeSet::from([format!("test_a.{PY}")]);
        let erros = verificar_mapa(&mapa, dir.path());
        assert_eq!(
            erros,
            vec![format!("test_b.{PY}: fora do mapa «Testes Python → Rust»")]
        );
    }

    #[test]
    fn portado_repetido_e_fora_do_link_falha() {
        let dir = tmp(&format!("a.{PY}"), "x = 1\n");
        let tabela = BTreeMap::new();
        let nomes = vec![format!("a.{PY}"), format!("a.{PY}")];
        let erros = verificar_portado(&nomes, &tabela, dir.path());
        assert!(erros.iter().any(|e| e.contains("entrada repetida")));
        assert!(erros
            .iter()
            .any(|e| e.contains("fora do link só se estiver `rust` na tabela")));
    }
}

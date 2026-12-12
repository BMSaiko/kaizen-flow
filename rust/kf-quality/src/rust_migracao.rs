//! Porte Rust de `core/scripts/test_rust_migracao.py`: guarda da política Python/Rust.
//! `docs/rust-migracao.md` lista todos os scripts e congela os `rust` (sha256); as listas
//! `python_legado.txt`/`python_portado.txt` controlam herança e link para o vault.
//! Mensagens de erro idênticas às do `.py` (mapeamento 1:1, SP `kaizenflow-nativo-testes-2026-11-29`).

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const ESTADOS: [&str; 3] = ["python", "em-migração", "rust"];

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
            .map(|c| c.trim().trim_matches('`').to_string())
            .collect();
        if celulas.len() < 3 || !celulas[0].ends_with(".py") {
            continue;
        }
        tabela.insert(celulas[0].clone(), (celulas[1].clone(), celulas[2].clone()));
    }
    tabela
}

/// Nomes de `*.py` não-teste do directório (glob não-recursivo, como o `.py`).
pub fn scripts_nao_teste(scripts_dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Ok(rd) = std::fs::read_dir(scripts_dir) {
        for entrada in rd.flatten() {
            let nome = entrada.file_name().to_string_lossy().to_string();
            if nome.ends_with(".py") && !nome.starts_with("test_") {
                out.insert(nome);
            }
        }
    }
    out
}

/// Uma entrada por linha não-vazia sem `#` (como `ler_legado`/`ler_portado` do `.py`).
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

/// Lista de erros; vazia se a tabela está coerente com `scripts_dir`.
/// Com `legado`, só os `.py` dessa lista podem estar em `python`: código novo do kf é Rust.
pub fn verificar(
    tabela: &BTreeMap<String, (String, String)>,
    scripts_dir: &Path,
    legado: Option<&BTreeSet<String>>,
) -> Vec<String> {
    let mut erros: Vec<String> = Vec::new();
    if let Some(legado) = legado {
        for (n, (estado, _)) in tabela {
            if estado == "python" && !legado.contains(n) {
                erros.push(format!(
                    "{n}: .py novo em `python`; código novo do kf é Rust (ver docs/rust-migracao.md)"
                ));
            }
        }
    }
    let existentes = scripts_nao_teste(scripts_dir);
    let chaves: BTreeSet<String> = tabela.keys().cloned().collect();
    for n in existentes.difference(&chaves) {
        erros.push(format!("{n}: script sem entrada na tabela"));
    }
    for (nome, (estado, sha)) in tabela {
        if !ESTADOS.contains(&estado.as_str()) {
            erros.push(format!("{nome}: estado inválido '{estado}'"));
        } else if estado == "rust" {
            let py = scripts_dir.join(nome);
            if py.exists() && sha256_ficheiro(&py).as_deref() != Some(sha.as_str()) {
                erros.push(format!(
                    "{nome}: marcado rust mas o .py foi editado (sha256 difere)"
                ));
            }
        } else if !existentes.contains(nome) {
            erros.push(format!("{nome}: entrada sem script"));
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

/// Nomes `test_*.py` da secção «Testes Python → Rust» do doc (lista `- \`test_x.py\` ...`).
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
        if nome.starts_with("test_") && nome.ends_with(".py") {
            out.insert(nome);
        }
    }
    out
}

/// Todo o `test_*.py` de core/scripts tem de existir no mapa «Testes Python → Rust».
pub fn verificar_mapa(mapa: &BTreeSet<String>, scripts_dir: &Path) -> Vec<String> {
    let mut erros: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(scripts_dir) {
        let mut nomes: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("test_") && n.ends_with(".py"))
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
        let dir = tmp("a.py", "x = 1\n");
        let tabela = BTreeMap::from([("a.py".to_string(), ("talvez".to_string(), String::new()))]);
        assert!(verificar(&tabela, dir.path(), None)
            .iter()
            .any(|e| e.contains("estado inválido")));
    }

    #[test]
    fn script_em_falta_na_tabela_falha() {
        let dir = tmp("a.py", "x = 1\n");
        assert!(verificar(&BTreeMap::new(), dir.path(), None)
            .iter()
            .any(|e| e.contains("sem entrada")));
    }

    #[test]
    fn entrada_sem_script_falha() {
        let dir = tempfile::tempdir().unwrap();
        let tabela = BTreeMap::from([("a.py".to_string(), ("python".to_string(), String::new()))]);
        assert!(verificar(&tabela, dir.path(), None)
            .iter()
            .any(|e| e.contains("sem script")));
    }

    #[test]
    fn rust_inalterado_passa() {
        let dir = tmp("a.py", "x = 1\n");
        let sha = sha256_ficheiro(&dir.path().join("a.py")).unwrap();
        let tabela = BTreeMap::from([("a.py".to_string(), ("rust".to_string(), sha))]);
        assert_eq!(verificar(&tabela, dir.path(), None), Vec::<String>::new());
    }

    #[test]
    fn rust_editado_falha() {
        let dir = tmp("a.py", "x = 1\n");
        let sha = sha256_ficheiro(&dir.path().join("a.py")).unwrap();
        fs::write(dir.path().join("a.py"), "x = 2\n").unwrap();
        let tabela = BTreeMap::from([("a.py".to_string(), ("rust".to_string(), sha))]);
        assert!(verificar(&tabela, dir.path(), None)
            .iter()
            .any(|e| e.contains("editado")));
    }

    #[test]
    fn rust_sem_py_passa() {
        let dir = tempfile::tempdir().unwrap();
        let tabela = BTreeMap::from([("a.py".to_string(), ("rust".to_string(), "0".repeat(64)))]);
        assert_eq!(verificar(&tabela, dir.path(), None), Vec::<String>::new());
    }

    #[test]
    fn py_novo_em_python_falha() {
        let dir = tmp("novo.py", "x = 1\n");
        let tabela =
            BTreeMap::from([("novo.py".to_string(), ("python".to_string(), String::new()))]);
        let legado = BTreeSet::from(["velho.py".to_string()]);
        assert!(verificar(&tabela, dir.path(), Some(&legado))
            .iter()
            .any(|e| e.contains("código novo do kf é Rust")));
    }

    #[test]
    fn py_legado_em_python_passa() {
        let dir = tmp("velho.py", "x = 1\n");
        let tabela = BTreeMap::from([(
            "velho.py".to_string(),
            ("python".to_string(), String::new()),
        )]);
        let legado = BTreeSet::from(["velho.py".to_string()]);
        assert_eq!(
            verificar(&tabela, dir.path(), Some(&legado)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn ler_tabela_ignora_linhas_sem_py() {
        let doc = "| script | estado | sha256 | nota |\n|---|---|---|---|\n| `a.py` | rust | abc | ok |\ntexto livre\n";
        let tabela = ler_tabela(doc);
        assert_eq!(
            tabela.get("a.py").map(|(e, s)| (e.as_str(), s.as_str())),
            Some(("rust", "abc"))
        );
        assert_eq!(tabela.len(), 1);
    }

    #[test]
    fn mapa_testes_le_so_a_seccao() {
        let doc =
            "## Testes Python → Rust\n- `test_a.py` (2) — coberto.\n## Fora\n- `test_b.py` (1)\n";
        assert_eq!(mapa_testes(doc), BTreeSet::from(["test_a.py".to_string()]));
    }

    #[test]
    fn verificar_mapa_aporta_fora_do_mapa() {
        let dir = tmp("test_a.py", "x = 1\n");
        fs::write(dir.path().join("test_b.py"), "x = 1\n").unwrap();
        let mapa = BTreeSet::from(["test_a.py".to_string()]);
        let erros = verificar_mapa(&mapa, dir.path());
        assert_eq!(
            erros,
            vec!["test_b.py: fora do mapa «Testes Python → Rust»".to_string()]
        );
    }

    #[test]
    fn portado_repetido_e_fora_do_link_falha() {
        let dir = tmp("a.py", "x = 1\n");
        let tabela = BTreeMap::new();
        let nomes = vec!["a.py".to_string(), "a.py".to_string()];
        let erros = verificar_portado(&nomes, &tabela, dir.path());
        assert!(erros.iter().any(|e| e.contains("entrada repetida")));
        assert!(erros
            .iter()
            .any(|e| e.contains("fora do link só se estiver `rust` na tabela")));
    }
}

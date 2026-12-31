#![cfg(test)]
//! Porte de `test_kf_engine_golden.py`: a matriz de 118 goldens `golden-kf-engine` vs `kf engine`.

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

const GRUPOS: [&str; 10] = [
    "frontmatter-lines",
    "frontmatter",
    "campos",
    "bloco",
    "seccao",
    "list",
    "permitir",
    "autorizacoes",
    "precisa",
    "relocate",
];

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/golden-kf-engine")
}

fn casos() -> Vec<kf_parity::Caso> {
    load_cases(&[fixtures()]).unwrap()
}

fn grupo(nome: &str) -> &'static str {
    let resto = nome.split_once('-').map(|x| x.1).unwrap_or("");
    let mut melhor = "";
    for g in GRUPOS {
        if (resto == g || resto.starts_with(&format!("{g}-"))) && g.len() > melhor.len() {
            melhor = g;
        }
    }
    melhor
}

fn grupo_congela(grupo_name: &str, contagem: usize) {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let nomes: Vec<String> = casos()
        .into_iter()
        .filter(|c| grupo(&c.name) == grupo_name)
        .map(|c| c.name)
        .collect();
    assert_eq!(nomes.len(), contagem, "{nomes:?}");
    let mut sem_repetidos = nomes.clone();
    sem_repetidos.sort();
    sem_repetidos.dedup();
    assert_eq!(sem_repetidos.len(), nomes.len(), "{nomes:?}");
}

fn golden_grupo(grupo_name: &str) {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    let do_grupo: Vec<_> = casos()
        .into_iter()
        .filter(|c| grupo(&c.name) == grupo_name)
        .collect();
    assert!(!do_grupo.is_empty(), "{grupo_name}");
    for c in do_grupo {
        assert_eq!(
            run_golden(&c, &[kf.clone(), "engine".to_string()]).unwrap(),
            "",
            "{}",
            c.name
        );
        let stdout = c
            .golden
            .as_ref()
            .unwrap()
            .get("stdout")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(!stdout.is_empty(), "{}", c.name);
    }
}

#[test]
fn grupo_congela_a_matriz_frontmatter_lines() {
    grupo_congela("frontmatter-lines", 12);
}

#[test]
fn kf_engine_reproduz_o_golden_frontmatter_lines() {
    golden_grupo("frontmatter-lines");
}

#[test]
fn grupo_congela_a_matriz_frontmatter() {
    grupo_congela("frontmatter", 12);
}

#[test]
fn kf_engine_reproduz_o_golden_frontmatter() {
    golden_grupo("frontmatter");
}

#[test]
fn grupo_congela_a_matriz_campos() {
    grupo_congela("campos", 12);
}

#[test]
fn kf_engine_reproduz_o_golden_campos() {
    golden_grupo("campos");
}

#[test]
fn grupo_congela_a_matriz_bloco() {
    grupo_congela("bloco", 12);
}

#[test]
fn kf_engine_reproduz_o_golden_bloco() {
    golden_grupo("bloco");
}

#[test]
fn grupo_congela_a_matriz_seccao() {
    grupo_congela("seccao", 10);
}

#[test]
fn kf_engine_reproduz_o_golden_seccao() {
    golden_grupo("seccao");
}

#[test]
fn grupo_congela_a_matriz_list() {
    grupo_congela("list", 6);
}

#[test]
fn kf_engine_reproduz_o_golden_list() {
    golden_grupo("list");
}

#[test]
fn grupo_congela_a_matriz_permitir() {
    grupo_congela("permitir", 5);
}

#[test]
fn kf_engine_reproduz_o_golden_permitir() {
    golden_grupo("permitir");
}

#[test]
fn grupo_congela_a_matriz_autorizacoes() {
    grupo_congela("autorizacoes", 24);
}

#[test]
fn kf_engine_reproduz_o_golden_autorizacoes() {
    golden_grupo("autorizacoes");
}

#[test]
fn grupo_congela_a_matriz_precisa() {
    grupo_congela("precisa", 24);
}

#[test]
fn kf_engine_reproduz_o_golden_precisa() {
    golden_grupo("precisa");
}

#[test]
fn grupo_congela_a_matriz_relocate() {
    grupo_congela("relocate", 1);
}

#[test]
fn kf_engine_reproduz_o_golden_relocate() {
    golden_grupo("relocate");
}

#[test]
fn matriz_completa_e_sem_nomes_repetidos() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = casos();
    let nomes: Vec<String> = casos.iter().map(|c| c.name.clone()).collect();
    assert_eq!(nomes.len(), 118);
    let mut unicos = nomes.clone();
    unicos.sort();
    unicos.dedup();
    assert_eq!(unicos.len(), nomes.len());
    let grupos: std::collections::BTreeSet<&str> = nomes.iter().map(|n| grupo(n)).collect();
    let esperados: std::collections::BTreeSet<&str> = GRUPOS.into_iter().collect();
    assert_eq!(grupos, esperados);
}

#[test]
fn golden_tem_o_envelope_completo() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    for entrada in std::fs::read_dir(fixtures()).unwrap() {
        let caminho = entrada.unwrap().path();
        if !caminho.extension().is_some_and(|e| e == "json") {
            continue;
        }
        let bruto: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&caminho).unwrap()).unwrap();
        let nome = bruto.get("name").unwrap().as_str().unwrap();
        for chave in ["name", "args", "files", "golden"] {
            assert!(bruto.get(chave).is_some(), "{nome}: falta '{chave}'");
        }
        let golden = bruto.get("golden").unwrap().as_object().unwrap();
        let chaves: Vec<&str> = golden.keys().map(|k| k.as_str()).collect();
        let mut esperadas = vec!["rc", "stdout", "ficheiros"];
        let mut got = chaves.clone();
        got.sort();
        esperadas.sort();
        assert_eq!(got, esperadas, "{nome}");
        let args = bruto.get("args").unwrap().as_array().unwrap();
        let primeiro = args[0].as_str().unwrap();
        assert!(GRUPOS.contains(&primeiro), "{nome}: args[0]={primeiro}");
    }
}

#[test]
fn relocate_move_o_ficheiro_no_golden() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let caso = casos()
        .into_iter()
        .find(|c| grupo(&c.name) == "relocate")
        .expect("caso relocate");
    let ficheiros = caso
        .golden
        .as_ref()
        .unwrap()
        .get("ficheiros")
        .unwrap()
        .as_object()
        .unwrap();
    let esperado = serde_json::json!({ "x/b.md": "74" });
    let got = serde_json::json!(ficheiros);
    assert_eq!(got, esperado);
    assert!(ficheiros.get("a.md").is_none());
}

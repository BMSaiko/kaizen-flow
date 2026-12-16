//! Porte de `test_kf_segunda_vaga_parity`: goldens dos scripts da segunda vaga
//! (`parity-dr-check`, `parity-sp-escalao`, `parity-plan-validate`) vs `kf <nome>`.
//! Comandos sem Python (todos, neste mapa) correm só contra o golden congelado.

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures")
}

fn pasta(nome: &str) -> PathBuf {
    fixtures().join(format!("parity-{nome}"))
}

#[test]
fn casos_existem_e_estao_ordenados_dr_check() {
    ordenados("dr-check");
}

#[test]
fn casos_existem_e_estao_ordenados_sp_escalao() {
    ordenados("sp-escalao");
}

#[test]
fn casos_existem_e_estao_ordenados_plan_validate() {
    ordenados("plan-validate");
}

fn ordenados(nome: &str) {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let nomes: Vec<String> = load_cases(&[pasta(nome)])
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    let ordenados = {
        let mut o = nomes.clone();
        o.sort();
        o
    };
    assert_eq!(nomes, ordenados);
    assert!(
        nomes.len() >= 8,
        "{nome}: esperava >=8 casos, {}",
        nomes.len()
    );
}

#[test]
fn golden_dr_check() {
    golden("dr-check");
}

#[test]
fn golden_sp_escalao() {
    golden("sp-escalao");
}

#[test]
fn golden_plan_validate() {
    golden("plan-validate");
}

fn golden(nome: &str) {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[pasta(nome)]).unwrap() {
        assert!(
            caso.golden.is_some(),
            "{}: comando sem Python exige golden",
            caso.name
        );
        assert_eq!(
            run_golden(&caso, &[kf.clone(), nome.to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

//! Porte de `test_kf_painel_parity.py`: golden `parity-kf-painel-hook` vs `kf kf-painel-hook`
//! (conteúdo dos ficheiros).

use kf_parity::{load_cases, run_golden_conteudo};
use std::path::PathBuf;

fn casos() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts/fixtures/parity-kf-painel-hook")
}

#[test]
fn casos_cobrem_perfis_stop_notificacao_e_vaga() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let nomes: Vec<String> = load_cases(&[casos()])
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
    assert!(nomes.len() >= 17, "esperava >=17 casos, {}", nomes.len());
    assert!(nomes.iter().any(|n| n.contains("stop")));
    assert!(nomes.iter().any(|n| n.contains("not")));
    assert!(nomes.iter().any(|n| n.contains("vaga")));
}

#[test]
fn kf_painel_hook_kf_vs_golden() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[casos()]).unwrap() {
        assert_eq!(
            run_golden_conteudo(&caso, &[kf.clone(), "kf-painel-hook".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

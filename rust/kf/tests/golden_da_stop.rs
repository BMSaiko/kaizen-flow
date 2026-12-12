//! Porte de `test_kf_da_stop_parity.py`: golden `parity-da-stop` vs `kf da-stop`.

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

fn casos() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/parity-da-stop")
}

#[test]
fn casos_cobrem_perfis_overrides_e_erros() {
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
    assert!(nomes.len() >= 20, "esperava >=20 casos, {}", nomes.len());
    assert!(nomes.iter().any(|n| n.contains("parar")));
    assert!(nomes.iter().any(|n| n.contains("tentar")));
}

#[test]
fn da_stop_kf_vs_golden() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[casos()]).unwrap() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "da-stop".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

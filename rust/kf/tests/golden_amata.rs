//! Porte de `test_kf_amata_golden.py`: goldens `parity-amata-sessao`/`parity-amata-cas-lint` vs `kf`.

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures")
}

#[test]
fn enough_cases_amata_sessao() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[fixtures().join("parity-amata-sessao")]).unwrap();
    assert!(casos.len() >= 13, "esperava >=13 casos, {}", casos.len());
}

#[test]
fn enough_cases_amata_cas_lint() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[fixtures().join("parity-amata-cas-lint")]).unwrap();
    assert!(casos.len() >= 6, "esperava >=6 casos, {}", casos.len());
}

#[test]
fn golden_vs_kf_amata_sessao() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[fixtures().join("parity-amata-sessao")]).unwrap() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "amata-sessao".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

#[test]
fn golden_vs_kf_amata_cas_lint() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[fixtures().join("parity-amata-cas-lint")]).unwrap() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "amata-cas-lint".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

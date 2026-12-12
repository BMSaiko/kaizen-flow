//! Porte de `test_kf_context_guard_parity.py`: golden `parity-context-guard` vs `kf context-guard`.

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

fn casos() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts/fixtures/parity-context-guard")
}

#[test]
fn casos_cobrem_eventos_e_estados() {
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
    assert!(nomes.len() >= 28, "esperava >=28 casos, {}", nomes.len());
    assert!(nomes.iter().any(|n| n.contains("stop")));
    assert!(nomes.iter().any(|n| n.contains("loop")));
    assert!(nomes.iter().any(|n| n.contains("cli")));
}

#[test]
fn context_guard_kf_vs_golden() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[casos()]).unwrap() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "context-guard".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

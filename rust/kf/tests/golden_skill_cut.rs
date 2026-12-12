//! Porte de `test_kf_skill_cut_parity.py`: golden `parity-skill-cut` vs `kf skill-cut`
//! (rc, stdout e conteúdo dos ficheiros).

use kf_parity::{load_cases, run_golden_conteudo};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/parity-skill-cut")
}

#[test]
fn casos_suficientes() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[fixtures()]).unwrap();
    assert!(casos.len() >= 15, "esperava >=15 casos, {}", casos.len());
}

#[test]
fn golden_vs_kf_real() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[fixtures()]).unwrap() {
        assert_eq!(
            run_golden_conteudo(&caso, &[kf.clone(), "skill-cut".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

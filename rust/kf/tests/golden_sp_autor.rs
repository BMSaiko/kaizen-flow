//! Porte de `test_kf_sp_autor_parity.py`: golden `parity-sp-autor` vs `kf sp-autor`.
//! Os casos neutralizam HERDR/WEZTERM/TMUX pane vars para os dois lados escolherem backend None.

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/parity-sp-autor")
}

#[test]
fn casos_suficientes() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[fixtures()]).unwrap();
    assert!(casos.len() >= 8, "esperava >=8 casos, {}", casos.len());
}

#[test]
fn golden_vs_kf() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[fixtures()]).unwrap() {
        if caso.golden.is_none() {
            continue;
        }
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "sp-autor".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

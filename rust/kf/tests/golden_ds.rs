//! Porte de `test_kf_ds_parity.py`: goldens `parity-ds-{validate,lint,export,init}` vs `kf ds-*`
//! (conteúdo dos ficheiros, não só nomes).

use kf_parity::{load_cases, run_golden_conteudo};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures")
}

fn pasta(script: &str) -> PathBuf {
    fixtures().join(format!("parity-ds-{script}"))
}

#[test]
fn casos_suficientes_validate() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[pasta("validate")]).unwrap();
    assert!(casos.len() >= 15, "esperava >=15 casos, {}", casos.len());
}

#[test]
fn casos_suficientes_lint() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[pasta("lint")]).unwrap();
    assert!(casos.len() >= 15, "esperava >=15 casos, {}", casos.len());
}

#[test]
fn casos_suficientes_export() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[pasta("export")]).unwrap();
    assert!(casos.len() >= 15, "esperava >=15 casos, {}", casos.len());
}

#[test]
fn casos_suficientes_init() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[pasta("init")]).unwrap();
    assert!(casos.len() >= 15, "esperava >=15 casos, {}", casos.len());
}

#[test]
fn golden_vs_kf_real_validate() {
    golden_vs_kf_real("validate");
}

#[test]
fn golden_vs_kf_real_lint() {
    golden_vs_kf_real("lint");
}

#[test]
fn golden_vs_kf_real_export() {
    golden_vs_kf_real("export");
}

#[test]
fn golden_vs_kf_real_init() {
    golden_vs_kf_real("init");
}

fn golden_vs_kf_real(script: &str) {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[pasta(script)]).unwrap() {
        assert_eq!(
            run_golden_conteudo(&caso, &[kf.clone(), format!("ds-{script}")]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

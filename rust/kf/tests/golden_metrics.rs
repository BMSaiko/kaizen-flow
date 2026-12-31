#![cfg(test)]
//! Porte de `test_kf_metricas_parity.py`: golden `parity-metricas` vs `kf sp-metricas`.
//! O errlog vai para fora do caso para não sujar o snapshot de ficheiros tocados.

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/parity-metricas")
}

fn errlog() -> String {
    kf_test::scratch("parity-metricas")
        .join("errlog.jsonl")
        .to_string_lossy()
        .to_string()
}

fn casos_com_errlog() -> Vec<kf_parity::Caso> {
    load_cases(&[fixtures()])
        .unwrap()
        .into_iter()
        .map(|mut c| {
            c.env.insert("KF_ERRLOG".to_string(), errlog());
            for key in ["KF_CLAUDE_PROJECTS", "KF_SP_ROOT", "KF_STATE_DIR"] {
                c.env.insert(key.to_string(), "no-such-dir".to_string());
            }
            c
        })
        .collect()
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
    for caso in casos_com_errlog() {
        if caso.golden.is_none() {
            continue;
        }
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "sp-metricas".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

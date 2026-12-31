#![cfg(test)]
//! Porte de `test_kf_sp_list_parity.py`: goldens `parity-sp-list` vs `kf sp-list`
//! (os fixtures; o módulo já tem cobertura em `sp_list_parity.rs`).

use kf_parity::{load_cases, run_golden, run_normalizado};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/parity-sp-list")
}

fn casos_golden() -> Vec<kf_parity::Caso> {
    load_cases(&[fixtures()])
        .unwrap()
        .into_iter()
        .filter(|c| c.golden.is_some())
        .map(central_layout)
        .collect()
}

fn central_layout(mut caso: kf_parity::Caso) -> kf_parity::Caso {
    let has_central = caso.env.contains_key("KF_SP_ROOT");
    caso.files = caso
        .files
        .into_iter()
        .map(|(k, v)| {
            if has_central {
                if let Some(rest) = k.strip_prefix("knowledge/projects/") {
                    return (format!("central/{}", rest.replacen("/sp/", "/", 1)), v);
                }
                (k, v)
            } else {
                (k.replacen("/sp/", "/", 1), v)
            }
        })
        .collect();
    caso.env
        .entry("KF_SP_ROOT".to_string())
        .or_insert_with(|| "{root}".to_string());
    caso
}

#[test]
fn casos_golden_suficientes() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = casos_golden();
    assert!(
        casos.len() >= 2,
        "esperava >=2 casos com golden, {}",
        casos.len()
    );
}

#[test]
fn golden_vs_kf_real() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in casos_golden() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "sp-list".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

#[test]
fn cwd_em_subdiretorio_da_mesma_saida_que_sem_cwd() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    let por_nome: std::collections::HashMap<String, kf_parity::Caso> = casos_golden()
        .into_iter()
        .map(|c| (c.name.clone(), c))
        .collect();
    let sem = {
        let mut c = por_nome.get("017-sem-root-marcador").expect("017").clone();
        c.golden = None;
        c
    };
    let com = {
        let mut c = por_nome.get("018-cwd-subdir").expect("018").clone();
        c.golden = None;
        c
    };
    let cmd = vec![kf, "sp-list".to_string()];
    let a = run_normalizado(&cmd, &sem).unwrap();
    let b = run_normalizado(&cmd, &com).unwrap();
    let va = serde_json::to_value(&a).unwrap();
    let vb = serde_json::to_value(&b).unwrap();
    assert_eq!(va, vb, "017 vs 018 divergem");
}

use kf_parity::{load_cases, run_golden};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts/fixtures/parity-context-budget")
}

#[test]
fn casos_cobrem_dentro_total_ficheiro_e_skills_especiais() {
    let casos = load_cases(&[fixtures()]).unwrap();
    let nomes: Vec<&str> = casos.iter().map(|c| c.name.as_str()).collect();
    let mut ordenados = nomes.clone();
    ordenados.sort();
    assert_eq!(nomes, ordenados);
    assert!(nomes.len() >= 7, "esperava >=7 casos, {}", nomes.len());
    assert!(
        casos.iter().all(|c| c
            .env
            .get("KF_BUDGET_ROOT")
            .map(|v| v == "{root}")
            .unwrap_or(false)),
        "todos os casos devem fixar KF_BUDGET_ROOT={{root}}"
    );
}

#[test]
fn context_budget_kf_vs_golden() {
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[fixtures()]).unwrap() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "context-budget".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

//! Porte de `test_kf_quality_ratchet_parity.py`: golden `parity-quality-ratchet` vs
//! `kf quality-ratchet` (ruff por subprocess; mypy/eslint/tsc fora dos casos).

use kf_parity::{load_cases, run_golden_conteudo};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts/fixtures/parity-quality-ratchet")
}

fn python() -> String {
    std::env::var("KF_TEST_PYTHON").unwrap_or_else(|_| "python3".to_string())
}

fn tem_modulo_python(modulo: &str) -> bool {
    std::process::Command::new(python())
        .args([
            "-c",
            &format!(
                "import importlib.util,sys; sys.exit(0 if importlib.util.find_spec('{modulo}') else 1)"
            ),
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Os casos foram congelados com ruff presente e mypy ausente; outro ambiente muda a saída.
fn ambiente_do_golden() -> bool {
    tem_modulo_python("ruff") && !tem_modulo_python("mypy")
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
    if !ambiente_do_golden() {
        eprintln!("skip: golden congelado com ruff e sem mypy; ambiente diferente");
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for mut caso in load_cases(&[fixtures()]).unwrap() {
        caso
            .env
            .insert("KF_PYTHON".to_string(), python());
        assert_eq!(
            run_golden_conteudo(&caso, &[kf.clone(), "quality-ratchet".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}
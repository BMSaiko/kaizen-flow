#![cfg(test)]
//! Porte de `test_kf_doc_parity.py`: goldens `parity-doc-list`/`parity-doc-move` vs `kf doc-list|doc-move`.

use kf_parity::{load_cases, run_golden};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures")
}

#[test]
fn casos_suficientes_doc_list() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[fixtures().join("parity-doc-list")]).unwrap();
    assert!(casos.len() >= 15, "esperava >=15 casos, {}", casos.len());
}

#[test]
fn casos_suficientes_doc_move() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let casos = load_cases(&[fixtures().join("parity-doc-move")]).unwrap();
    assert!(casos.len() >= 15, "esperava >=15 casos, {}", casos.len());
}

#[test]
fn golden_vs_kf_real_doc_list() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[fixtures().join("parity-doc-list")]).unwrap() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "doc-list".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

#[test]
fn golden_vs_kf_real_doc_move() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for caso in load_cases(&[fixtures().join("parity-doc-move")]).unwrap() {
        assert_eq!(
            run_golden(&caso, &[kf.clone(), "doc-move".to_string()]).unwrap(),
            "",
            "{}",
            caso.name
        );
    }
}

#[test]
fn fora_de_repo_isola_quando_tmpdir_aponta_para_dentro_de_um_repo() {
    if kf_test::layout_kaizen_flow().is_none() {
        return;
    }
    let repo = tempfile::tempdir().unwrap();
    let repo = repo.path().join("repo");
    fs_create_dir_all(&repo);
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(status.success());

    let kf = env!("CARGO_BIN_EXE_kf").to_string();
    for (pasta, nome, script) in [
        ("parity-doc-list", "12-sem-root-fora-de-repo", "doc-list"),
        ("parity-doc-list", "16-sem-root-rc2", "doc-list"),
        ("parity-doc-move", "18-sem-root-rc2", "doc-move"),
    ] {
        let ficheiro = fixtures().join(pasta).join(format!("{nome}.json"));
        let mut caso = load_cases(&[ficheiro]).unwrap().remove(0);
        caso.env
            .insert("TMPDIR".to_string(), repo.to_string_lossy().to_string());
        assert_eq!(
            run_golden(&caso, &[kf.clone(), script.to_string()]).unwrap(),
            "",
            "{nome}"
        );
    }
}

fn fs_create_dir_all(p: &Path) {
    std::fs::create_dir_all(p).unwrap();
}

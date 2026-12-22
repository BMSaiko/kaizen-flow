use kf_sp::cli::sp_validate;
use std::path::{Path, PathBuf};

const SP_BASE: &str = r#"---
status: TODO
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
phase: SP
slug: abc
date: 2026-10-18
project: atlas
priority: P2
modo: manual
michi_modelo: default
{EXTRA}---
# Super Prompt - abc (2026-10-18)

## 1. Role

escrever

## 2. Context

contexto

## 3. Objective (single sentence)

objetivo

## 4. Success criteria (verifiable)

critério

## 5. Constraints / invariants

invariante

## 6. Seams (public interfaces to test / change)

{SEAMS}

## 7. Steps (numbered, ordered)

1. passo

## 8. Done-when

feito
"#;

fn setup(
    name: &str,
    config: Option<&str>,
    repo_com_docs: bool,
) -> (
    kf_test::env_guard::CentralRoot,
    kf_test::env_guard::EnvGuard,
) {
    let d = kf_test::env_guard::CentralRoot::new(name);
    std::fs::create_dir_all(d.join("atlas/TODO")).unwrap();
    let code = d.join("code");
    std::fs::create_dir_all(code.join("atlas")).unwrap();
    if repo_com_docs {
        std::fs::write(code.join("atlas/AGENTS.md"), "# Repo\n").unwrap();
    }
    if let Some(c) = config {
        std::fs::write(code.join("atlas/kaizen.config.json"), c).unwrap();
    }
    let guard = kf_test::env_guard::EnvGuard::set("SB_CODE_ROOT", &code);
    (d, guard)
}

fn sp(d: &Path, extra: &str, seams: &str) -> PathBuf {
    let text = SP_BASE.replace("{EXTRA}", extra).replace("{SEAMS}", seams);
    let p = d.join("atlas/TODO/abc.md");
    std::fs::write(&p, text).unwrap();
    p
}

#[test]
fn padrao_project_without_docs_gets_warning() {
    let (d, _code) = setup("val_docs_warn", None, true);
    let p = sp(&d, "", "rust/src/lib.rs");
    let (_, err, rc) = sp_validate(&[p.to_str().unwrap().to_string()]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("aviso:") && err.contains("docs"), "{err}");
}

#[test]
fn repo_without_docs_never_warns() {
    let (d, _code) = setup("val_docs_norepo", None, false);
    let p = sp(&d, "", "rust/src/lib.rs");
    let (_, err, rc) = sp_validate(&[p.to_str().unwrap().to_string()]);
    assert_eq!(rc, 0, "{err}");
    assert!(!err.contains("docs"), "{err}");
}

#[test]
fn sp_with_docs_key_has_no_warning() {
    let (d, _code) = setup("val_docs_ok", None, true);
    let p = sp(&d, "docs: [AGENTS.md]\n", "rust/src/lib.rs");
    let (_, err, rc) = sp_validate(&[p.to_str().unwrap().to_string()]);
    assert_eq!(rc, 0, "{err}");
    assert!(!err.contains("docs"), "{err}");
}

#[test]
fn feature_map_line_in_seams_satisfies_warning() {
    let (d, _code) = setup("val_docs_fm", None, true);
    let p = sp(&d, "", "feature map: FM-1 (rust/src/lib.rs)");
    let (_, err, rc) = sp_validate(&[p.to_str().unwrap().to_string()]);
    assert_eq!(rc, 0, "{err}");
    assert!(!err.contains("docs"), "{err}");
}

#[test]
fn minimo_project_never_warns() {
    let (d, _code) = setup("val_docs_min", Some(r#"{"docs":{"nivel":"minimo"}}"#), true);
    let p = sp(&d, "", "rust/src/lib.rs");
    let (_, err, rc) = sp_validate(&[p.to_str().unwrap().to_string()]);
    assert_eq!(rc, 0, "{err}");
    assert!(!err.contains("docs"), "{err}");
}

#[test]
fn declared_repo_wins_over_project_for_docs_warning() {
    let (d, _code) = setup("val_docs_declared", None, true);
    std::fs::create_dir_all(d.join("code/other")).unwrap();
    let p = sp(&d, "repo: other\n", "rust/src/lib.rs");
    let (_, err, rc) = sp_validate(&[p.to_str().unwrap().to_string()]);
    assert_eq!(rc, 0, "{err}");
    assert!(!err.contains("docs"), "{err}");
}

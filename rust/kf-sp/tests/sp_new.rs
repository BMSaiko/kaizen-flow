use chrono::NaiveDate;
use kf_sp::sp_new::{create, Auth, NewSp, Perfil};
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-sp-new-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("atlas/sp/TODO")).unwrap();
    d
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 18).unwrap()
}

fn golden(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn minimal_sp_matches_python_bytes() {
    let root = tmp("min");
    let path = create(&NewSp::new(&root, "atlas", "abc", "P2", today())).unwrap();
    assert_eq!(path, root.join("atlas/sp/TODO/abc.md"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), golden("sp_new_minimal.md"));
}

#[test]
fn full_frontmatter_matches_python_bytes() {
    let root = tmp("full");
    let mut n = NewSp::new(&root, "atlas", "full", "P1", today());
    n.depends_on = vec!["a".into(), "b".into()];
    n.modo = "auto".into();
    n.auth = Auth {
        commit: Some("auto".into()),
        push: Some("auto".into()),
        pr: Some("nunca".into()),
        merge: None,
        restricoes: Some("x y".into()),
    };
    n.gates = vec!["echo a".into()];
    n.prova = Some("echo ok".into());
    n.perfil = Perfil {
        perfil: Some("normal".into()),
        max_tentativas: Some(3),
        parar_se: vec!["custo".into()],
        ..Perfil::default()
    };
    n.escopo = vec!["a/*.py".into()];
    n.fora_de_escopo = vec!["b/*".into()];
    n.permitir = vec!["ls".into(), "pwd".into()];
    n.decisoes = vec!["d1".into()];
    n.michi = "complexo".into();
    n.ui = true;
    n.origem = Some("auditar:x".into());
    let path = create(&n).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), golden("sp_new_full.md"));
}

#[test]
fn invalid_slug_priority_and_duplicate_are_refused() {
    let root = tmp("bad");
    let e = create(&NewSp::new(&root, "atlas", "ABC", "P2", today())).unwrap_err();
    assert_eq!(e, "slug inválido 'ABC' (minúsculas, dígitos e hífens)");
    let e = create(&NewSp::new(&root, "atlas", "abc", "P4", today())).unwrap_err();
    assert_eq!(e, "prioridade inválida 'P4' (P1|P2|P3)");
    create(&NewSp::new(&root, "atlas", "abc", "P2", today())).unwrap();
    let e = create(&NewSp::new(&root, "atlas", "abc", "P2", today())).unwrap_err();
    assert_eq!(e, "SP 'abc' já existe no projeto 'atlas'");
    let e = create(&NewSp::new(&root, "nope", "abc", "P2", today())).unwrap_err();
    assert!(e.starts_with("projeto 'nope' não existe em "));
}

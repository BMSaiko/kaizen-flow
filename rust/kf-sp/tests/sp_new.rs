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

#[test]
fn permissoes_map_and_errors() {
    use kf_sp::sp_new::permissoes_para_auth;
    let a = permissoes_para_auth("all").unwrap();
    assert_eq!((a.commit.as_deref(), a.merge.as_deref()), (Some("auto"), Some("auto")));
    let n = permissoes_para_auth("nenhuma").unwrap();
    assert_eq!((n.commit.as_deref(), n.pr.as_deref()), (Some("nunca"), Some("nunca")));
    assert_eq!(
        permissoes_para_auth("merge").unwrap_err(),
        "--permissoes: merge exige pr (merge ⇒ pr ⇒ push ⇒ commit)"
    );
    assert_eq!(
        permissoes_para_auth("x").unwrap_err(),
        "--permissoes inválido: x (all|nenhuma|commit,push,pr,merge)"
    );
    assert_eq!(
        permissoes_para_auth(" , ").unwrap_err(),
        "--permissoes vazio (all|nenhuma|commit,push,pr,merge)"
    );
}

#[test]
fn explicit_flags_win_and_downgrade_derived() {
    use kf_sp::sp_new::resolver_auth;
    let root = tmp("auth");
    let explicit = Auth { commit: Some("nunca".into()), ..Auth::default() };
    let out = resolver_auth(&root, "atlas", &explicit);
    assert_eq!(out.commit.as_deref(), Some("nunca"));
    assert_eq!(out.push.as_deref(), Some("nunca"));
    assert_eq!(out.pr.as_deref(), Some("nunca"));
    assert_eq!(out.merge.as_deref(), Some("nunca"));
}

fn todo_empty(root: &Path) -> bool {
    std::fs::read_dir(root.join("atlas/sp/TODO")).unwrap().next().is_none()
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn gates_and_prova_go_to_frontmatter() {
    let root = tmp("gates");
    let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
    n.gates = strs(&["python -I scripts/test_sp_list.py", "npm test"]);
    n.prova = Some("python -I scripts/x.py".into());
    let text = std::fs::read_to_string(create(&n).unwrap()).unwrap();
    assert!(text.contains("gates:\n  - cmd: python -I scripts/test_sp_list.py\n  - cmd: npm test\nprova: python -I scripts/x.py\n---"));
}

#[test]
fn invalid_gates_and_prova_are_refused_without_creating() {
    let cases: Vec<(Vec<&str>, Option<&str>)> = vec![
        (vec!["npm test", "npm test"], None),
        (vec![""], None),
        (vec!["git add -A"], None),
        (vec!["a\nb"], None),
        (vec![], Some("a\nb")),
        (vec![], Some("cat .env")),
    ];
    for (i, (g, p)) in cases.into_iter().enumerate() {
        let root = tmp(&format!("badgate{i}"));
        let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
        n.gates = strs(&g);
        n.prova = p.map(String::from);
        assert!(create(&n).is_err(), "case {i}");
        assert!(todo_empty(&root), "case {i}");
    }
}

#[test]
fn perfil_goes_to_frontmatter() {
    let root = tmp("perfil");
    let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
    n.perfil = Perfil {
        perfil: Some("autonomo".into()),
        max_tentativas: Some(2),
        parar_se: strs(&["gate-falha", "custo"]),
        ..Perfil::default()
    };
    n.gates = strs(&["npm test"]);
    let text = std::fs::read_to_string(create(&n).unwrap()).unwrap();
    assert!(text.contains("perfil: autonomo\nmax_tentativas: 2\nparar_se: [gate-falha, custo]\n"));
    let plain = tmp("noperfil");
    let text = std::fs::read_to_string(create(&NewSp::new(&plain, "atlas", "abc", "P2", today())).unwrap()).unwrap();
    assert!(!text.contains("perfil") && !text.contains("parar_se"));
}

#[test]
fn invalid_perfil_is_refused_without_creating() {
    let cases = vec![
        Perfil { perfil: Some("ousado".into()), ..Perfil::default() },
        Perfil { max_tentativas: Some(0), ..Perfil::default() },
        Perfil { max_requests: Some(-1), ..Perfil::default() },
        Perfil { parar_se: strs(&["sempre"]), ..Perfil::default() },
        Perfil { perfil: Some("autonomo".into()), ..Perfil::default() },
    ];
    for (i, p) in cases.into_iter().enumerate() {
        let root = tmp(&format!("badperfil{i}"));
        let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
        n.perfil = p;
        assert!(create(&n).is_err(), "case {i}");
        assert!(todo_empty(&root), "case {i}");
    }
}

#[test]
fn escopo_goes_to_frontmatter_and_invalid_is_refused() {
    let root = tmp("escopo");
    let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
    n.escopo = strs(&["code/**", "scripts/x.py"]);
    n.fora_de_escopo = strs(&["code/old/**"]);
    let text = std::fs::read_to_string(create(&n).unwrap()).unwrap();
    assert!(text.contains("escopo: [code/**, scripts/x.py]\nfora_de_escopo: [code/old/**]\n"));
    let cases: Vec<(Vec<&str>, Vec<&str>)> = vec![
        (vec!["../x"], vec![]),
        (vec![""], vec![]),
        (vec!["a,b"], vec![]),
        (vec![], vec!["x/**"]),
    ];
    for (i, (e, f)) in cases.into_iter().enumerate() {
        let root = tmp(&format!("badescopo{i}"));
        let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
        n.escopo = strs(&e);
        n.fora_de_escopo = strs(&f);
        assert!(create(&n).is_err(), "case {i}");
    }
}

#[test]
fn permitir_and_decisoes_are_written_and_forbidden_is_refused() {
    let root = tmp("permitir");
    let mut n = NewSp::new(&root, "atlas", "p", "P2", today());
    n.permitir = strs(&["npm test", "python -I scripts/x.py"]);
    n.decisoes = strs(&["usar A", "sem B"]);
    let text = std::fs::read_to_string(create(&n).unwrap()).unwrap();
    assert!(text.contains("\npermitir: npm test; python -I scripts/x.py\n"));
    assert!(text.contains("## Decisões\n\n- usar A\n- sem B"));
    for (i, bad) in ["git push --force", "a\nb"].into_iter().enumerate() {
        let root = tmp(&format!("badpermitir{i}"));
        let mut n = NewSp::new(&root, "atlas", "p", "P2", today());
        n.permitir = strs(&[bad]);
        let e = create(&n).unwrap_err();
        assert!(e.contains("permitir"), "{e}");
        assert!(todo_empty(&root));
    }
}

#[test]
fn ui_origem_michi_and_modo_are_validated() {
    let root = tmp("ui");
    let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
    n.ui = true;
    n.origem = Some("sp-x".into());
    n.michi = "complexo".into();
    n.modo = "auto".into();
    let text = std::fs::read_to_string(create(&n).unwrap()).unwrap();
    assert!(text.contains("modo: auto\nmichi_modelo: complexo\nui: sim\norigem: sp-x\n"));
    assert!(text.contains("## Esboço"));
    for (i, (michi, modo)) in [("raro", "manual"), ("default", "talvez")].into_iter().enumerate() {
        let root = tmp(&format!("badmm{i}"));
        let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
        n.michi = michi.into();
        n.modo = modo.into();
        assert!(create(&n).is_err());
        assert!(todo_empty(&root));
    }
}

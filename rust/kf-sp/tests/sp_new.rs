#![cfg(test)]
use jiff::civil::Date;
use kf_sp::sp_new::{create, Auth, NewSp, Perfil};
use std::path::Path;

fn tmp(name: &str) -> kf_test::env_guard::CentralRoot {
    let d = kf_test::env_guard::CentralRoot::new(name);
    std::fs::create_dir_all(d.join("atlas/TODO")).unwrap();
    d
}

fn today() -> Date {
    jiff::civil::date(2026, 10, 18)
}

fn golden(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn minimal_sp_matches_python_bytes() {
    let root = tmp("min");
    let path = create(&NewSp::new(&root, "atlas", "abc", "P2", today())).unwrap();
    assert_eq!(path, root.join("atlas/TODO/abc.md"));
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        golden("sp_new_minimal.md")
    );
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
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        golden("sp_new_full.md")
    );
}

#[test]
fn invalid_slug_priority_and_duplicate_are_refused() {
    let root = tmp("bad");
    let e = create(&NewSp::new(&root, "atlas", "ABC", "P2", today())).unwrap_err();
    assert_eq!(e, "slug inválido 'ABC' (minúsculas, dígitos e hífens)");
    let e = create(&NewSp::new(&root, "atlas", "abc", "P5", today())).unwrap_err();
    assert_eq!(e, "prioridade inválida 'P5' (P1|P2|P3|P4)");
    create(&NewSp::new(&root, "atlas", "p4", "P4", today())).unwrap();
    create(&NewSp::new(&root, "atlas", "abc", "P2", today())).unwrap();
    let e = create(&NewSp::new(&root, "atlas", "abc", "P2", today())).unwrap_err();
    assert_eq!(e, "SP 'abc' já existe no projeto 'atlas'");
    let e = create(&NewSp::new(&root, "nope", "abc", "P2", today())).unwrap_err();
    assert!(e.starts_with("projeto 'nope' não existe em "));
}

#[test]
fn permissoes_map_and_errors() {
    use kf_sp::sp_new::permissions_for_auth;
    let a = permissions_for_auth("all").unwrap();
    assert_eq!(
        (a.commit.as_deref(), a.merge.as_deref()),
        (Some("auto"), Some("auto"))
    );
    let n = permissions_for_auth("nenhuma").unwrap();
    assert_eq!(
        (n.commit.as_deref(), n.pr.as_deref()),
        (Some("nunca"), Some("nunca"))
    );
    assert_eq!(
        permissions_for_auth("merge").unwrap_err(),
        "--permissoes: merge exige pr (merge ⇒ pr ⇒ push ⇒ commit)"
    );
    assert_eq!(
        permissions_for_auth("x").unwrap_err(),
        "--permissoes inválido: x (all|nenhuma|commit,push,pr,merge)"
    );
    assert_eq!(
        permissions_for_auth(" , ").unwrap_err(),
        "--permissoes vazio (all|nenhuma|commit,push,pr,merge)"
    );
}

#[test]
fn explicit_flags_win_and_downgrade_derived() {
    use kf_sp::sp_new::resolver_auth;
    let root = tmp("auth");
    let explicit = Auth {
        commit: Some("nunca".into()),
        ..Auth::default()
    };
    let out = resolver_auth(&root, "atlas", &explicit).unwrap();
    assert_eq!(out.commit.as_deref(), Some("nunca"));
    assert_eq!(out.push.as_deref(), Some("nunca"));
    assert_eq!(out.pr.as_deref(), Some("nunca"));
    assert_eq!(out.merge.as_deref(), Some("nunca"));
}

#[test]
fn merge_is_auto_by_default_and_a_configured_destination_restricts_it() {
    use kf_sp::sp_new::resolver_auth;
    let root = tmp("merge-dest");
    let auto = Auth {
        commit: Some("auto".into()),
        push: Some("auto".into()),
        pr: Some("auto".into()),
        ..Auth::default()
    };
    assert_eq!(
        resolver_auth(&root, "kaizen-flow", &auto)
            .unwrap()
            .merge
            .as_deref(),
        Some("auto")
    );
    assert_eq!(
        resolver_auth(&root, "atlas", &auto)
            .unwrap()
            .merge
            .as_deref(),
        Some("auto")
    );
    let explicit = Auth {
        merge: Some("auto".into()),
        ..auto.clone()
    };
    let no_pr = Auth {
        commit: Some("auto".into()),
        push: Some("auto".into()),
        pr: Some("nunca".into()),
        ..Auth::default()
    };
    assert_eq!(
        resolver_auth(&root, "kaizen-flow", &no_pr)
            .unwrap()
            .merge
            .as_deref(),
        Some("nunca")
    );
    std::fs::write(
        root.join("kaizen.config.json"),
        r#"{"destinos": {"atlas": "repo"}}"#,
    )
    .unwrap();
    assert_eq!(
        resolver_auth(&root, "atlas", &auto)
            .unwrap()
            .merge
            .as_deref(),
        Some("nunca")
    );
    assert_eq!(
        resolver_auth(&root, "atlas", &explicit)
            .unwrap()
            .merge
            .as_deref(),
        Some("auto")
    );
    assert_eq!(
        resolver_auth(&root, "foodlister", &auto)
            .unwrap()
            .merge
            .as_deref(),
        Some("auto")
    );
}

#[test]
fn invalid_config_fails_and_absent_config_stays_auto() {
    use kf_sp::sp_new::resolver_auth;
    let root = tmp("invalid-config");
    let auto = Auth {
        commit: Some("auto".into()),
        push: Some("auto".into()),
        pr: Some("auto".into()),
        ..Auth::default()
    };
    assert_eq!(
        resolver_auth(&root, "atlas", &auto)
            .unwrap()
            .merge
            .as_deref(),
        Some("auto")
    );
    std::fs::write(
        root.join("kaizen.config.json"),
        r#"{"destinos": {"atlas": "repo"},"#,
    )
    .unwrap();
    assert!(resolver_auth(&root, "atlas", &auto).is_err());
    std::fs::remove_file(root.join("kaizen.config.json")).unwrap();
    std::fs::create_dir(root.join("kaizen.config.json")).unwrap();
    assert!(resolver_auth(&root, "atlas", &auto).is_err());
}

#[test]
fn the_project_method_restricts_the_full_auto_default() {
    use kf_sp::sp_new::resolver_auth;
    let root = tmp("method-restricts");
    std::fs::write(
        root.join("kaizen.config.json"),
        r#"{"desenvolvimento": {"metodo": "worktree-merge"}}"#,
    )
    .unwrap();
    let out = resolver_auth(&root, "atlas", &Auth::default()).unwrap();
    assert_eq!(out.commit.as_deref(), Some("auto"));
    assert_eq!(out.push.as_deref(), Some("nunca"));
    assert_eq!(out.pr.as_deref(), Some("nunca"));
    assert_eq!(out.merge.as_deref(), Some("nunca"));
}

fn todo_empty(root: &Path) -> bool {
    std::fs::read_dir(root.join("atlas/TODO"))
        .unwrap()
        .next()
        .is_none()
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
    let text =
        std::fs::read_to_string(create(&NewSp::new(&root, "atlas", "abd", "P2", today())).unwrap())
            .unwrap();
    assert!(!text.contains("perfil") && !text.contains("parar_se"));
}

#[test]
fn invalid_perfil_is_refused_without_creating() {
    let cases = vec![
        Perfil {
            perfil: Some("ousado".into()),
            ..Perfil::default()
        },
        Perfil {
            max_tentativas: Some(0),
            ..Perfil::default()
        },
        Perfil {
            max_requests: Some(-1),
            ..Perfil::default()
        },
        Perfil {
            parar_se: strs(&["sempre"]),
            ..Perfil::default()
        },
        Perfil {
            perfil: Some("autonomo".into()),
            ..Perfil::default()
        },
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
    drop(root);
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
    drop(root);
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
    drop(root);
    for (i, (michi, modo)) in [("raro", "manual"), ("default", "talvez")]
        .into_iter()
        .enumerate()
    {
        let root = tmp(&format!("badmm{i}"));
        let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
        n.michi = michi.into();
        n.modo = modo.into();
        assert!(create(&n).is_err());
        assert!(todo_empty(&root));
    }
}

use kf_sp::sp_new::{check_links, create_program, link_parent, parse_children, parse_niveis};

const PROG: &str = "atlas-prog-2026-10-18";
const A: &str = "atlas-a-2026-10-18";
const B: &str = "atlas-b-2026-10-18";

fn kids(v: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    v.iter().map(|(n, d)| (n.to_string(), strs(d))).collect()
}

fn program(name: &str) -> kf_test::env_guard::CentralRoot {
    let root = tmp(name);
    let base = NewSp::new(&root, "atlas", PROG, "P2", today());
    create_program(&base, &kids(&[(A, &[])]), &Default::default()).unwrap();
    root
}

fn mother_children(root: &Path) -> String {
    let text = std::fs::read_to_string(root.join(format!("atlas/TODO/{PROG}.md"))).unwrap();
    text.split("---\n")
        .nth(1)
        .unwrap()
        .split("children:\n")
        .nth(1)
        .unwrap()
        .to_string()
}

#[test]
fn parse_children_and_niveis() {
    assert_eq!(
        parse_children("a,b:a,c:a+b"),
        kids(&[("a", &[]), ("b", &["a"]), ("c", &["a", "b"])])
    );
    assert_eq!(
        parse_children("a,b@complexo:a,c@simples:a+b"),
        kids(&[("a", &[]), ("b", &["a"]), ("c", &["a", "b"])])
    );
    let n = parse_niveis("a,b@complexo:a,c@simples:a+b").unwrap();
    assert_eq!(n.get("b").map(String::as_str), Some("complexo"));
    assert_eq!(n.get("c").map(String::as_str), Some("simples"));
    assert!(parse_niveis("a@xl").is_err());
}

#[test]
fn program_creates_mother_and_children() {
    let root = tmp("prog");
    let base = NewSp::new(&root, "atlas", "prog", "P2", today());
    let paths = create_program(
        &base,
        &kids(&[("a", &[]), ("b", &["a"])]),
        &Default::default(),
    )
    .unwrap();
    let names: Vec<_> = paths
        .iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["prog.md", "a.md", "b.md"]);
    let mae = std::fs::read_to_string(&paths[0]).unwrap();
    assert!(mae.split("---\n").nth(1).unwrap().ends_with(
        "priority: P2\nmodo: manual\nmichi_modelo: default\nexecucao:\nkind: program\nchildren:\n  - slug: a\n    depends_on: []\n    state: TODO\n  - slug: b\n    depends_on: [a]\n    state: TODO\n"
    ));
    let b = std::fs::read_to_string(&paths[2]).unwrap();
    let head_b = b.split("---\n").nth(1).unwrap();
    assert!(head_b.contains("parent: prog\n") && head_b.contains("depends_on: [a]\n"));
    let a = std::fs::read_to_string(&paths[1]).unwrap();
    assert!(a.contains("parent:") && !a.contains("depends_on"));
}

#[test]
fn program_refuses_bad_children_without_creating() {
    type Child<'a> = (&'a str, Vec<&'a str>);
    let cases: Vec<(Vec<Child>, &str)> = vec![
        (vec![("a", vec!["x"])], "depende de 'x'"),
        (vec![("a", vec![]), ("a", vec![])], "repetido"),
        (vec![], "filhos"),
        (vec![("a", vec!["b"]), ("b", vec!["a"])], "cíclicas"),
    ];
    for (i, (c, msg)) in cases.into_iter().enumerate() {
        let root = tmp(&format!("badprog{i}"));
        let base = NewSp::new(&root, "atlas", "prog", "P2", today());
        let children: Vec<(String, Vec<String>)> =
            c.iter().map(|(n, d)| (n.to_string(), strs(d))).collect();
        let e = create_program(&base, &children, &Default::default()).unwrap_err();
        assert!(e.contains(msg), "{e}");
        assert!(todo_empty(&root), "case {i}");
    }
    let root = tmp("existing");
    create(&NewSp::new(&root, "atlas", "b", "P2", today())).unwrap();
    let base = NewSp::new(&root, "atlas", "prog", "P2", today());
    let e =
        create_program(&base, &kids(&[("a", &[]), ("b", &[])]), &Default::default()).unwrap_err();
    assert!(e.contains("já existe"), "{e}");
    assert_eq!(
        std::fs::read_dir(root.join("atlas/TODO")).unwrap().count(),
        1
    );
}

#[test]
fn program_children_inherit_gates_niveis_and_auth_mother_does_not() {
    let root = tmp("inherit");
    let mut base = NewSp::new(&root, "atlas", "prog", "P2", today());
    base.gates = strs(&["python -m pytest -q"]);
    base.auth.push = Some("nunca".into());
    let niveis = parse_niveis("a,b@complexo:a").unwrap();
    let paths = create_program(&base, &parse_children("a,b@complexo:a"), &niveis).unwrap();
    let t: Vec<String> = paths
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    assert!(!t[0].contains("gates:") && t[1].contains("gates:") && t[2].contains("gates:"));
    assert!(t.iter().all(|x| x.contains("push: nunca")));
    assert!(t[1].contains("michi_modelo: default") && t[2].contains("michi_modelo: complexo"));
    assert!(t[0].contains("\nexecucao:\n") && !format!("{}{}", t[1], t[2]).contains("execucao"));
}

#[test]
fn link_parent_appends_once_and_keeps_crlf() {
    let root = program("link");
    link_parent(&root, "atlas", PROG, B, &strs(&[A])).unwrap();
    link_parent(&root, "atlas", PROG, B, &strs(&[A])).unwrap();
    let c = mother_children(&root);
    assert_eq!(c.matches(&format!("slug: {B}")).count(), 1);
    assert_eq!(c, format!("  - slug: {A}\n    depends_on: []\n    state: TODO\n  - slug: {B}\n    depends_on: [{A}]\n    state: TODO\n"));

    drop(root);
    let root = program("crlf");
    let mother = root.join(format!("atlas/TODO/{PROG}.md"));
    let crlf = std::fs::read_to_string(&mother)
        .unwrap()
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");
    std::fs::write(&mother, crlf).unwrap();
    link_parent(&root, "atlas", PROG, B, &[]).unwrap();
    let data = std::fs::read(&mother).unwrap();
    let text = String::from_utf8(data).unwrap();
    assert!(!text.replace("\r\n", "").contains('\n'));
    assert!(text.contains(&format!(
        "  - slug: {B}\r\n    depends_on: []\r\n    state: TODO\r\n"
    )));
}

#[test]
fn links_to_missing_or_non_program_parent_are_refused() {
    let root = program("badlink");
    create(&NewSp::new(
        &root,
        "atlas",
        "atlas-plain-2026-10-18",
        "P2",
        today(),
    ))
    .unwrap();
    assert!(check_links(&root, "atlas", Some("nada"), &[])
        .unwrap_err()
        .contains("não existe"));
    assert!(
        check_links(&root, "atlas", Some("atlas-plain-2026-10-18"), &[])
            .unwrap_err()
            .contains("kind: program")
    );
    assert!(link_parent(&root, "atlas", "atlas-plain-2026-10-18", "x", &[]).is_err());
    assert!(check_links(&root, "atlas", Some(PROG), &strs(&[A])).is_ok());
    assert!(check_links(&root, "atlas", None, &strs(&["Bad Slug"]))
        .unwrap_err()
        .contains("slug inválido"));
}

fn fail_on(k: usize) -> impl Fn(&Path, &str) -> Result<(), String> {
    let n = std::cell::Cell::new(0usize);
    move |p, t| {
        n.set(n.get() + 1);
        if n.get() == k {
            return Err("injected".into());
        }
        kf_sp::sp_new::write_atomic(p, t)
    }
}

#[test]
fn program_failure_on_any_write_leaves_nothing() {
    for k in 1..=4 {
        let root = tmp(&format!("atomic-{k}"));
        let base = NewSp::new(&root, "atlas", "prog", "P2", today());
        let w = fail_on(k);
        let e = kf_sp::sp_new::create_program_with(
            &base,
            &kids(&[("a", &[]), ("b", &["a"]), ("c", &["b"])]),
            &Default::default(),
            &w,
        )
        .unwrap_err();
        assert_eq!(e, "injected", "k {k}");
        assert!(todo_empty(&root), "k {k}");
    }
}

#[test]
fn program_success_leaves_no_temp_files() {
    let root = tmp("atomic-ok");
    let base = NewSp::new(&root, "atlas", "prog", "P2", today());
    create_program(
        &base,
        &kids(&[("a", &[]), ("b", &["a"])]),
        &Default::default(),
    )
    .unwrap();
    let mut names: Vec<_> = std::fs::read_dir(root.join("atlas/TODO"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["a.md", "b.md", "prog.md"]);
}

#[test]
fn single_create_failure_leaves_nothing() {
    let root = tmp("atomic-single");
    let n = NewSp::new(&root, "atlas", "abc", "P2", today());
    let w = fail_on(1);
    assert!(kf_sp::sp_new::create_with(&n, &w).is_err());
    assert!(todo_empty(&root));
}

#[test]
fn step_labels_appear_from_the_cutoff_and_are_refused_while_empty() {
    let root = tmp("steps");
    let dated = |slug: &str, date: Date| {
        let path = create(&NewSp::new(&root, "atlas", slug, "P2", date)).unwrap();
        std::fs::read_to_string(path).unwrap()
    };
    let before = dated("before", jiff::civil::date(2026, 12, 30));
    assert!(before.ends_with("## Cortes\n"), "{before}");
    assert!(!before.contains("- requisitos:"));
    let after = dated("after", jiff::civil::date(2026, 12, 31));
    assert_eq!(after, golden("sp_new_steps.md"));
    let gap = kf_sp::plan_cuts::cuts_gap(&after, &[], "after").unwrap();
    assert!(gap.blocking);

    let mut exempt = NewSp::new(
        &root,
        "atlas",
        "exempt",
        "P2",
        jiff::civil::date(2027, 1, 2),
    );
    exempt.origem = Some("auditar:x".into());
    let text = std::fs::read_to_string(create(&exempt).unwrap()).unwrap();
    assert!(!text.contains("- requisitos:"), "{text}");
}

#[test]
fn missing_root_creates_nothing_and_outside_root_is_announced() {
    let root = tmp("rootflag");
    std::fs::create_dir_all(root.join("vault/atlas")).unwrap();
    let call = |dir: std::path::PathBuf, slug: &str| {
        let args = [
            "--project",
            "atlas",
            "--slug",
            slug,
            "--priority",
            "P2",
            "--date",
            "2026-10-18",
            "--root",
            &dir.display().to_string(),
        ]
        .map(String::from);
        kf_sp::sp_new::run(&args)
    };
    let (out, err, rc) = call(root.join("nowhere"), "abc");
    assert_eq!((out.as_str(), rc), ("", 1), "{err}");
    assert!(err.contains("não existe"), "{err}");
    let (_, err, rc) = call(root.join("vault"), "def");
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("KF_SP_ROOT"), "{err}");
}

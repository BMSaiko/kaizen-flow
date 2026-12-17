use chrono::NaiveDate;
use kf_sp::sp_new::NewSp;
use std::path::{Path, PathBuf};

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
}

fn fixture(name: &str, with_docs: bool) -> (kf_test::env_guard::CentralRoot, PathBuf) {
    let d = kf_test::env_guard::CentralRoot::new(name);
    std::fs::create_dir_all(d.join("atlas/TODO")).unwrap();
    let repo = d.join("repo");
    std::fs::create_dir_all(repo.join("docs")).unwrap();
    if with_docs {
        std::fs::write(
            repo.join("AGENTS.md"),
            "# Repo\n\n## Hard rules\n\n- Never commit secrets.\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("docs/scope.md"),
            "# Scope\n\n## Out of scope\n\n- Mobile app.\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("kaizen.config.json"),
            r#"{"test":{"cmd":"cargo test"}}"#,
        )
        .unwrap();
    }
    (d, repo)
}

fn sp_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn docs_fill_frontmatter_defaults() {
    let (_d, repo) = fixture("docs_fill", true);
    let root = PathBuf::from("/nonexistent-central");
    let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
    n.central = Some(_d.join("atlas/TODO"));
    n.docs = true;
    n.docs_repo = Some(repo);
    n.escopo = vec!["rust/*".into()];
    let avisos = n.apply_docs();
    assert!(
        avisos.iter().all(|a| !a.contains("docs-for falhou")),
        "{avisos:?}"
    );
    let path = kf_sp::sp_new::create(&n).unwrap();
    let text = sp_text(&path);
    assert!(text.contains("docs: ["), "{text}");
    assert!(text.contains("AGENTS.md"), "{text}");
    assert!(text.contains("cargo test"), "{text}");
    assert!(text.contains("restricoes:"), "{text}");
    assert!(text.contains("Never commit secrets"), "{text}");
    assert!(text.contains("perfil: cauteloso"), "{text}");
    assert!(text.contains("fora_de_escopo: [Mobile app"), "{text}");
}

#[test]
fn repo_without_docs_yields_sp_without_docs_and_no_panic() {
    let (_d, repo) = fixture("docs_empty", false);
    let root = PathBuf::from("/nonexistent-central");
    let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
    n.central = Some(_d.join("atlas/TODO"));
    n.docs = true;
    n.docs_repo = Some(repo);
    let avisos = n.apply_docs();
    assert!(
        avisos.iter().any(|a| a.contains("docs-init")),
        "{avisos:?}"
    );
    let path = kf_sp::sp_new::create(&n).unwrap();
    let text = sp_text(&path);
    assert!(!text.contains("docs:"), "{text}");
}

#[test]
fn explicit_flags_win_over_docs_defaults() {
    let (_d, repo) = fixture("docs_explicit", true);
    let root = PathBuf::from("/nonexistent-central");
    let mut n = NewSp::new(&root, "atlas", "abc", "P2", today());
    n.central = Some(_d.join("atlas/TODO"));
    n.docs = true;
    n.docs_repo = Some(repo);
    n.gates = vec!["echo custom".into()];
    n.auth.restricoes = Some("mine".into());
    n.perfil.perfil = Some("normal".into());
    n.apply_docs();
    let path = kf_sp::sp_new::create(&n).unwrap();
    let text = sp_text(&path);
    assert!(text.contains("echo custom"), "{text}");
    assert!(!text.contains("cargo test"), "{text}");
    assert!(text.contains("restricoes:"), "{text}");
    assert!(text.contains("mine"), "{text}");
    assert!(!text.contains("Never commit secrets"), "{text}");
    assert!(text.contains("perfil: normal"), "{text}");
}

#[test]
fn gate_com_viragula_sobrevive_ida_e_volta() {
    let (d, _repo) = fixture("docs_comma", false);
    std::fs::create_dir_all(d.join("central/atlas/TODO")).unwrap();
    let (out, err, rc) = kf_sp::sp_new::run(&[
        "--project".into(),
        "atlas".into(),
        "--slug".into(),
        "abc".into(),
        "--priority".into(),
        "P2".into(),
        "--date".into(),
        "2026-12-17".into(),
        "--root".into(),
        d.join("central").display().to_string(),
        "--gate".into(),
        "cargo x -- a, b".into(),
    ]);
    assert_eq!(rc, 0, "stdout={out} stderr={err}");
    let text = sp_text(Path::new(out.trim()));
    let gates: Vec<String> = kf_sp::gates::parse_gates(&text)
        .into_iter()
        .map(|g| g.cmd)
        .collect();
    assert_eq!(gates, vec!["cargo x -- a, b".to_string()], "{text}");
}

#[test]
fn docs_repo_inexistente_da_rc_2() {
    let (d, _repo) = fixture("docs_badrepo", false);
    std::fs::create_dir_all(d.join("central/atlas/TODO")).unwrap();
    let (_, err, rc) = kf_sp::sp_new::run(&[
        "--project".into(),
        "atlas".into(),
        "--slug".into(),
        "abc".into(),
        "--priority".into(),
        "P2".into(),
        "--date".into(),
        "2026-12-17".into(),
        "--root".into(),
        d.join("central").display().to_string(),
        "--docs".into(),
        "/nao/existe".into(),
    ]);
    assert_eq!(rc, 2, "{err}");
    assert!(err.contains("--docs"), "{err}");
}

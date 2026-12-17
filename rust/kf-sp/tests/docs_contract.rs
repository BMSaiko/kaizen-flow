use kf_sp::sp_new::run;
use std::path::PathBuf;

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

fn contrato(name: &str, with_docs: bool) {
    let (d, repo) = fixture(name, with_docs);
    let mut args: Vec<String> = vec![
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
    ];
    std::fs::create_dir_all(d.join("central/atlas/TODO")).unwrap();
    args.push("--docs".into());
    args.push(repo.display().to_string());
    let (out, err, rc) = run(&args);
    assert_eq!(rc, 0, "stdout={out} stderr={err}");
    let path = PathBuf::from(out.trim());
    assert!(path.is_file(), "{path:?}");
    let text = std::fs::read_to_string(&path).unwrap();
    if with_docs {
        assert!(text.contains("docs: ["), "{text}");
        assert!(text.contains("cargo test"), "{text}");
        assert!(text.contains("perfil: cauteloso"), "{text}");
        let docs_line = text
            .lines()
            .find(|l| l.starts_with("docs:"))
            .unwrap()
            .trim_start_matches("docs: [")
            .trim_end_matches(']');
        for p in docs_line.split(", ") {
            assert!(repo.join(p.trim()).is_file(), "doc {p} não existe no repo");
        }
    } else {
        assert!(!text.contains("docs:"), "{text}");
        assert!(err.contains("docs-init"), "{err}");
    }
}

#[test]
fn contract_with_docs_cites_docs_and_profile_gates() {
    contrato("contract_with", true);
}

#[test]
fn contract_without_docs_yields_plain_sp() {
    contrato("contract_without", false);
}
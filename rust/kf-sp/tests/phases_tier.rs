use kf_sp::phases::{missing, CANONICAL};
use kf_sp::sp_journal::{begin, finish, skip};

#[test]
fn canonical_has_three_phases() {
    assert_eq!(CANONICAL, ["preparar", "fazer", "fechar"]);
}

#[test]
fn old_journal_names_satisfy_the_new_phases() {
    let d = tempfile::tempdir().unwrap();
    for old in [
        "dr", "grill", "dp", "da", "gates", "auditar", "docs", "pr", "report", "reflect", "commit",
    ] {
        skip(d.path(), "s", old, "p", "old journal").unwrap();
    }
    assert!(missing(d.path(), "s").is_empty());
}

#[test]
fn a_raw_old_journal_line_is_still_read() {
    let d = tempfile::tempdir().unwrap();
    let path = kf_sp::sp_journal::paths(d.path(), "s").1;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let line = |fase: &str| {
        format!("{{\"ts\": \"2026-12-17T08:00:00.000+00:00\", \"pid\": 1, \"fase\": \"{fase}\", \"passo\": \"{fase}\", \"evento\": \"fim\", \"idempotente\": true}}\n")
    };
    std::fs::write(
        &path,
        format!("{}{}{}", line("da"), line("gates"), line("review")),
    )
    .unwrap();
    assert_eq!(missing(d.path(), "s"), ["fechar"]);
}

#[test]
fn gates_close_verify() {
    let d = tempfile::tempdir().unwrap();
    for old in ["da", "gates", "pr"] {
        skip(d.path(), "s", old, "p", "recorded").unwrap();
    }
    assert!(missing(d.path(), "s").is_empty());
}

#[test]
fn an_open_old_step_keeps_the_new_phase_open() {
    let d = tempfile::tempdir().unwrap();
    for p in ["dr", "grill", "dp", "da"] {
        skip(d.path(), "s", p, "p", "x").unwrap();
    }
    begin(d.path(), "s", "gates", "gates", true).unwrap();
    finish(d.path(), "s", "gates", "gates").unwrap();
    begin(d.path(), "s", "auditar", "auditar", true).unwrap();
    assert!(missing(d.path(), "s").contains(&"fechar".to_string()));
}

#[test]
fn skipping_the_new_phase_closes_an_open_old_step() {
    let d = tempfile::tempdir().unwrap();
    begin(d.path(), "s", "dr", "p1", true).unwrap();
    skip(d.path(), "s", "preparar", "preparar", "x").unwrap();
    assert!(!missing(d.path(), "s").contains(&"preparar".to_string()));
}

#[test]
fn docs_and_report_alone_are_not_a_ship() {
    let d = tempfile::tempdir().unwrap();
    for (phase, step) in [
        ("da", "da"),
        ("gates", "gates"),
        ("docs", "docs"),
        ("ship", "docs"),
        ("report", "report"),
    ] {
        finish(d.path(), "s", phase, step).unwrap();
    }
    assert_eq!(missing(d.path(), "s"), ["fechar"]);
    finish(d.path(), "s", "ship", "pr").unwrap();
    assert!(missing(d.path(), "s").is_empty());
}

#[test]
fn a_real_old_journal_reports_the_phases_it_left_open() {
    let d = tempfile::tempdir().unwrap();
    let path = kf_sp::sp_journal::paths(d.path(), "s").1;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let real = include_str!("fixtures/old_phase_names.journal.jsonl");
    std::fs::write(&path, real).unwrap();
    assert_eq!(missing(d.path(), "s"), ["fechar"]);
    assert_eq!(missing(d.path(), "s"), ["fechar"]);
}

#[test]
fn the_open_closing_step_does_not_block_the_close() {
    for (phase, step) in [("commit", "fechar"), ("ship", "fechar")] {
        let d = tempfile::tempdir().unwrap();
        for old in [
            "dr", "grill", "dp", "da", "gates", "auditar", "docs", "pr", "report", "reflect",
        ] {
            finish(d.path(), "s", old, old).unwrap();
        }
        begin(d.path(), "s", phase, step, true).unwrap();
        assert!(missing(d.path(), "s").is_empty(), "{phase}");
        begin(d.path(), "s", "ship", "report", true).unwrap();
        assert_eq!(missing(d.path(), "s"), ["fechar"], "{phase}");
    }
}

#[test]
fn gates_are_required_by_name() {
    let d = tempfile::tempdir().unwrap();
    skip(d.path(), "s", "fazer", "fazer", "x").unwrap();
    begin(d.path(), "s", "verificar", "gates", true).unwrap();
    skip(d.path(), "s", "verificar", "auditar", "x").unwrap();
    assert!(missing(d.path(), "s").contains(&"fechar".to_string()));
    finish(d.path(), "s", "verificar", "review").unwrap();
    assert!(missing(d.path(), "s").contains(&"fechar".to_string()));
    finish(d.path(), "s", "verificar", "gates").unwrap();
    assert_eq!(missing(d.path(), "s"), ["fechar"]);
}

#[test]
fn evidence_can_name_the_gates_step() {
    let d = tempfile::tempdir().unwrap();
    let evidence = |step| {
        kf_sp::sp_journal::evidence_step(d.path(), "s", ("verificar", step), "cmd", 0, "pr#1")
            .unwrap()
    };
    evidence(Some("gates"));
    assert_eq!(missing(d.path(), "s"), ["fazer", "fechar"]);
    finish(d.path(), "s", "fechar", "pr").unwrap();
    assert_eq!(missing(d.path(), "s"), ["fazer"]);
}

#[test]
fn skipping_an_optional_phase_from_the_cli_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let journal = kf_sp::sp_journal::paths(d.path(), "s").1;
    let root = d.path().to_string_lossy().into_owned();
    let call = |fase: &str| {
        let args: Vec<String> = [
            "skip", "--slug", "s", "--raiz", &root, "--fase", fase, "--motivo", "m",
        ]
        .iter()
        .map(|a| a.to_string())
        .collect();
        kf_sp::sp_journal::run(&args)
    };
    for optional in ["preparar", "entender", "plano", "dr", "grill", "dp"] {
        let (_, err, rc) = call(optional);
        assert_eq!(rc, 0, "{err}");
        assert!(err.contains("optional"), "{err}");
    }
    assert!(!journal.exists());
    let (_, err, rc) = call("fazer");
    assert_eq!(rc, 0, "{err}");
    assert!(journal.exists());
}

#[test]
fn an_old_journal_with_the_retired_research_step_still_satisfies_preparar() {
    let d = tempfile::tempdir().unwrap();
    begin(d.path(), "s", "dr", "dr", true).unwrap();
    finish(d.path(), "s", "dr", "dr").unwrap();
    assert!(!missing(d.path(), "s").contains(&"preparar".to_string()));
}

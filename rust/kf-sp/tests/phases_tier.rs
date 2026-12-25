use kf_sp::phases::{missing, CANONICAL};
use kf_sp::sp_journal::{begin, finish, reverted, skip};

#[test]
fn canonical_has_five_phases() {
    assert_eq!(
        CANONICAL,
        ["entender", "plano", "fazer", "verificar", "ship"]
    );
}

#[test]
fn old_journal_names_satisfy_the_new_phases() {
    let d = tempfile::tempdir().unwrap();
    for old in [
        "dr", "grill", "dp", "da", "gates", "auditar", "review", "docs", "pr", "report", "reflect",
        "commit",
    ] {
        skip(d.path(), "s", old, "p", "old journal").unwrap();
    }
    assert!(missing(d.path(), "s", true).is_empty());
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
    assert_eq!(missing(d.path(), "s", true), ["ship"]);
}

#[test]
fn without_review_gates_close_verify() {
    let d = tempfile::tempdir().unwrap();
    for old in ["da", "gates", "pr"] {
        skip(d.path(), "s", old, "p", "recorded").unwrap();
    }
    assert!(missing(d.path(), "s", false).is_empty());
    assert_eq!(missing(d.path(), "s", true), ["verificar"]);
}

#[test]
fn an_open_old_step_keeps_the_new_phase_open() {
    let d = tempfile::tempdir().unwrap();
    for p in ["dr", "grill", "dp", "da"] {
        skip(d.path(), "s", p, "p", "x").unwrap();
    }
    begin(d.path(), "s", "gates", "gates", true).unwrap();
    finish(d.path(), "s", "gates", "gates").unwrap();
    begin(d.path(), "s", "review", "review", true).unwrap();
    assert!(missing(d.path(), "s", true).contains(&"verificar".to_string()));
}

#[test]
fn verify_needs_a_review_unless_it_is_off() {
    let d = tempfile::tempdir().unwrap();
    skip(d.path(), "s", "fazer", "fazer", "x").unwrap();
    begin(d.path(), "s", "verificar", "gates", true).unwrap();
    finish(d.path(), "s", "verificar", "gates").unwrap();
    assert_eq!(missing(d.path(), "s", false), ["ship"]);
    assert_eq!(missing(d.path(), "s", true), ["verificar", "ship"]);
    begin(d.path(), "s", "verificar", "review", true).unwrap();
    finish(d.path(), "s", "verificar", "review").unwrap();
    assert_eq!(missing(d.path(), "s", true), ["ship"]);
}

#[test]
fn skipping_the_new_phase_closes_an_open_old_step() {
    let d = tempfile::tempdir().unwrap();
    begin(d.path(), "s", "dr", "p1", true).unwrap();
    skip(d.path(), "s", "entender", "entender", "x").unwrap();
    assert!(!missing(d.path(), "s", true).contains(&"entender".to_string()));
}

#[test]
fn a_reverted_review_is_missing_again() {
    for (phase, step) in [("verificar", "review"), ("review", "review")] {
        let d = tempfile::tempdir().unwrap();
        finish(d.path(), "s", "verificar", "gates").unwrap();
        finish(d.path(), "s", phase, step).unwrap();
        for tier in [true] {
            assert!(!missing(d.path(), "s", tier).contains(&"verificar".to_string()));
        }
        reverted(d.path(), "s", phase, step).unwrap();
        for tier in [true] {
            assert!(missing(d.path(), "s", tier).contains(&"verificar".to_string()));
        }
    }
}

#[test]
fn closing_the_verify_step_is_not_a_review() {
    let d = tempfile::tempdir().unwrap();
    finish(d.path(), "s", "verificar", "verificar").unwrap();
    for step in ["gates", "auditar"] {
        skip(d.path(), "s", "verificar", step, "x").unwrap();
    }
    for tier in [true] {
        assert!(missing(d.path(), "s", tier).contains(&"verificar".to_string()));
    }
    skip(d.path(), "s", "verificar", "verificar", "user decision").unwrap();
    assert!(!missing(d.path(), "s", true).contains(&"verificar".to_string()));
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
    assert_eq!(missing(d.path(), "s", false), ["ship"]);
    finish(d.path(), "s", "ship", "pr").unwrap();
    assert!(missing(d.path(), "s", false).is_empty());
}

#[test]
fn a_real_old_journal_reports_the_phases_it_left_open() {
    let d = tempfile::tempdir().unwrap();
    let path = kf_sp::sp_journal::paths(d.path(), "s").1;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let real = include_str!("fixtures/old_phase_names.journal.jsonl");
    std::fs::write(&path, real).unwrap();
    assert_eq!(missing(d.path(), "s", true), ["verificar", "ship"]);
    assert_eq!(missing(d.path(), "s", false), ["verificar", "ship"]);
}

#[test]
fn the_open_closing_step_does_not_block_the_close() {
    for (phase, step) in [("commit", "fechar"), ("ship", "fechar")] {
        let d = tempfile::tempdir().unwrap();
        for old in [
            "dr", "grill", "dp", "da", "gates", "auditar", "review", "docs", "pr", "report",
            "reflect",
        ] {
            finish(d.path(), "s", old, old).unwrap();
        }
        begin(d.path(), "s", phase, step, true).unwrap();
        assert!(missing(d.path(), "s", true).is_empty(), "{phase}");
        begin(d.path(), "s", "ship", "report", true).unwrap();
        assert_eq!(missing(d.path(), "s", true), ["ship"], "{phase}");
    }
}

#[test]
fn gates_are_required_by_name_with_or_without_review() {
    let d = tempfile::tempdir().unwrap();
    skip(d.path(), "s", "fazer", "fazer", "x").unwrap();
    begin(d.path(), "s", "verificar", "gates", true).unwrap();
    skip(d.path(), "s", "verificar", "auditar", "x").unwrap();
    for review in [false, true] {
        assert!(missing(d.path(), "s", review).contains(&"verificar".to_string()));
    }
    finish(d.path(), "s", "verificar", "review").unwrap();
    assert!(missing(d.path(), "s", true).contains(&"verificar".to_string()));
    finish(d.path(), "s", "verificar", "gates").unwrap();
    assert_eq!(missing(d.path(), "s", true), ["ship"]);
}

#[test]
fn evidence_can_name_the_review_step() {
    let d = tempfile::tempdir().unwrap();
    let evidence = |step| {
        kf_sp::sp_journal::evidence_step(d.path(), "s", ("verificar", step), "cmd", 0, "pr#1")
            .unwrap()
    };
    evidence(None);
    assert!(missing(d.path(), "s", true).contains(&"verificar".to_string()));
    evidence(Some("review"));
    assert!(!missing(d.path(), "s", true).contains(&"verificar".to_string()));
}

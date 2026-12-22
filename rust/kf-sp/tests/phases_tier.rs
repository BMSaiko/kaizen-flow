use kf_sp::phases::{escalao_de_texto, missing, required_for, CANONICAL};
use kf_sp::sp_journal::{begin, finish, reverted, skip};

#[test]
fn canonical_has_five_phases() {
    assert_eq!(
        CANONICAL,
        ["entender", "plano", "fazer", "verificar", "ship"]
    );
}

#[test]
fn each_tier_requires_its_own_phases() {
    assert_eq!(required_for("pequena"), ["fazer", "verificar", "ship"]);
    assert_eq!(
        required_for("media"),
        ["entender", "fazer", "verificar", "ship"]
    );
    assert_eq!(required_for("grande"), CANONICAL);
}

#[test]
fn tier_comes_from_frontmatter_with_michi_model_as_fallback() {
    let fm = |body: &str| escalao_de_texto(&format!("---\n{body}\n---\n"));
    assert_eq!(fm("escalao: media"), "media");
    assert_eq!(fm("michi_modelo: simples"), "pequena");
    assert_eq!(fm("michi_modelo: simples\nescalao: grande"), "grande");
    assert_eq!(fm("michi_modelo: default"), "grande");
    assert_eq!(fm("escalao: enorme"), "grande");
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
    assert!(missing(d.path(), "s", "grande").is_empty());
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
    assert_eq!(
        missing(d.path(), "s", "grande"),
        ["entender", "plano", "ship"]
    );
}

#[test]
fn small_tier_closes_with_only_gates_and_pr() {
    let d = tempfile::tempdir().unwrap();
    for old in ["gates", "pr"] {
        skip(d.path(), "s", old, "p", "recorded").unwrap();
    }
    assert!(missing(d.path(), "s", "pequena").is_empty());
    assert_eq!(
        missing(d.path(), "s", "media"),
        ["entender", "fazer", "verificar"]
    );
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
    assert!(missing(d.path(), "s", "grande").contains(&"verificar".to_string()));
}

#[test]
fn verify_needs_a_review_above_the_small_tier() {
    let d = tempfile::tempdir().unwrap();
    for p in ["entender", "plano", "fazer"] {
        skip(d.path(), "s", p, p, "x").unwrap();
    }
    begin(d.path(), "s", "verificar", "gates", true).unwrap();
    finish(d.path(), "s", "verificar", "gates").unwrap();
    assert_eq!(missing(d.path(), "s", "pequena"), ["ship"]);
    assert_eq!(missing(d.path(), "s", "media"), ["verificar", "ship"]);
    begin(d.path(), "s", "verificar", "review", true).unwrap();
    finish(d.path(), "s", "verificar", "review").unwrap();
    assert_eq!(missing(d.path(), "s", "grande"), ["ship"]);
}

#[test]
fn raising_the_tier_adds_phases_and_it_never_goes_down() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sp.md");
    std::fs::write(&p, "---\nslug: s\n---\n# t\nescalao: body\n").unwrap();
    let tier = |t: &str| kf_sp::sp_tier::record_tier(&p, t).unwrap();
    assert_eq!(tier("pequena"), "pequena");
    assert_eq!(tier("grande"), "grande");
    assert_eq!(tier("media"), "grande");
    let text = std::fs::read_to_string(&p).unwrap();
    assert_eq!(
        text,
        "---\nslug: s\nescalao: grande\n---\n# t\nescalao: body\n"
    );
}

#[test]
fn skipping_the_new_phase_closes_an_open_old_step() {
    let d = tempfile::tempdir().unwrap();
    begin(d.path(), "s", "dr", "p1", true).unwrap();
    skip(d.path(), "s", "entender", "entender", "x").unwrap();
    assert!(!missing(d.path(), "s", "grande").contains(&"entender".to_string()));
}

#[test]
fn small_tier_can_start_verifying_without_journaling_the_work() {
    let d = tempfile::tempdir().unwrap();
    let sp = d.path().join("sp.md");
    std::fs::write(&sp, "---\nslug: s\nescalao: pequena\n---\n").unwrap();
    let run = |args: &[&str]| {
        let mut v: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        v.extend(["--slug", "s", "--raiz"].map(String::from));
        v.push(d.path().display().to_string());
        v.extend(["--sp".to_string(), sp.display().to_string()]);
        kf_sp::sp_journal::run(&v).2
    };
    assert_eq!(
        run(&["inicio", "--fase", "verificar", "--passo", "gates"]),
        0
    );
    assert_eq!(run(&["fim", "--fase", "verificar", "--passo", "gates"]), 0);
    assert_eq!(missing(d.path(), "s", "pequena"), ["ship"]);
}

#[test]
fn a_reverted_review_is_missing_again() {
    for (phase, step) in [("verificar", "review"), ("review", "review")] {
        let d = tempfile::tempdir().unwrap();
        finish(d.path(), "s", "verificar", "gates").unwrap();
        finish(d.path(), "s", phase, step).unwrap();
        for tier in ["media", "grande"] {
            assert!(!missing(d.path(), "s", tier).contains(&"verificar".to_string()));
        }
        reverted(d.path(), "s", phase, step).unwrap();
        for tier in ["media", "grande"] {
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
    for tier in ["media", "grande"] {
        assert!(missing(d.path(), "s", tier).contains(&"verificar".to_string()));
    }
    skip(d.path(), "s", "verificar", "verificar", "user decision").unwrap();
    assert!(!missing(d.path(), "s", "media").contains(&"verificar".to_string()));
}

#[test]
fn docs_and_report_alone_are_not_a_ship() {
    let d = tempfile::tempdir().unwrap();
    for (phase, step) in [
        ("gates", "gates"),
        ("docs", "docs"),
        ("ship", "docs"),
        ("report", "report"),
    ] {
        finish(d.path(), "s", phase, step).unwrap();
    }
    assert_eq!(missing(d.path(), "s", "pequena"), ["ship"]);
    finish(d.path(), "s", "ship", "pr").unwrap();
    assert!(missing(d.path(), "s", "pequena").is_empty());
}

#[test]
fn a_real_old_journal_reports_the_phases_it_left_open() {
    let d = tempfile::tempdir().unwrap();
    let path = kf_sp::sp_journal::paths(d.path(), "s").1;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let real = include_str!("fixtures/old_phase_names.journal.jsonl");
    std::fs::write(&path, real).unwrap();
    assert_eq!(
        missing(d.path(), "s", "grande"),
        ["entender", "verificar", "ship"]
    );
    assert_eq!(missing(d.path(), "s", "pequena"), ["verificar", "ship"]);
}

#[test]
fn a_started_sp_never_drops_below_its_implicit_tier() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("sp.md");
    let tier = |head: &str, t: &str| {
        std::fs::write(&p, format!("---\n{head}\n---\n")).unwrap();
        kf_sp::sp_tier::record_tier(&p, t).unwrap()
    };
    assert_eq!(
        tier("status: Doing\nmichi_modelo: critico", "pequena"),
        "grande"
    );
    assert_eq!(
        tier("status: Doing\nmichi_modelo: simples", "media"),
        "media"
    );
    assert_eq!(
        tier("status: TODO\nmichi_modelo: critico", "pequena"),
        "pequena"
    );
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
        assert!(missing(d.path(), "s", "grande").is_empty(), "{phase}");
        begin(d.path(), "s", "ship", "report", true).unwrap();
        assert_eq!(missing(d.path(), "s", "grande"), ["ship"], "{phase}");
    }
}

#[test]
fn gates_are_required_by_name_in_every_tier() {
    let d = tempfile::tempdir().unwrap();
    for p in ["entender", "plano", "fazer"] {
        skip(d.path(), "s", p, p, "x").unwrap();
    }
    begin(d.path(), "s", "verificar", "gates", true).unwrap();
    skip(d.path(), "s", "verificar", "auditar", "x").unwrap();
    for tier in ["pequena", "media", "grande"] {
        assert!(missing(d.path(), "s", tier).contains(&"verificar".to_string()));
    }
    finish(d.path(), "s", "verificar", "review").unwrap();
    assert!(missing(d.path(), "s", "grande").contains(&"verificar".to_string()));
    finish(d.path(), "s", "verificar", "gates").unwrap();
    assert_eq!(missing(d.path(), "s", "grande"), ["ship"]);
}

#[test]
fn evidence_can_name_the_review_step() {
    let d = tempfile::tempdir().unwrap();
    let evidence = |step| {
        kf_sp::sp_journal::evidence_step(d.path(), "s", ("verificar", step), "cmd", 0, "pr#1")
            .unwrap()
    };
    evidence(None);
    assert!(missing(d.path(), "s", "media").contains(&"verificar".to_string()));
    evidence(Some("review"));
    assert!(!missing(d.path(), "s", "media").contains(&"verificar".to_string()));
}

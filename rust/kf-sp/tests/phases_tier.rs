use kf_sp::phases::{escalao_de_texto, missing, required_for, CANONICAL};
use kf_sp::sp_journal::{begin, finish, skip};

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
    std::fs::write(&path, format!("{}{}", line("da"), line("review"))).unwrap();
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

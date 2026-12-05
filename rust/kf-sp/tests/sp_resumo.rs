use kf_sp::sp_resumo::run;
use std::path::{Path, PathBuf};

const GOAL: &str = "Fazer do nascimento do SP o único portão humano.";

fn body(goal: &str) -> String {
    format!(
        "# Super Prompt - x\n\n## 1. Role\nDono do processo de criação.\n\n## 2. Context\n- contexto\n\n## 3. Objective (single sentence)\n{goal}\n\n## 4. Success criteria (verifiable)\n1. algo verificável\n\n## 5. Constraints / invariants\n- Trabalhar numa worktree.\n- Stdlib apenas.\n\n## 6. Seams (public interfaces to test / change)\n- scripts/x.py\n\n## 7. Steps (numbered, ordered)\n1. Testes vermelhos.\n2. Implementar.\n\n## 8. Done-when\nCritérios verificados.\n\n## Decisões\n- Sem grill não há SP.\n- Fora de âmbito: mudar as 8 secções.\n"
    )
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-sp-resumo-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(root: &Path, slug: &str, extra: &str, text: &str, folder: &str, parent: &str, kind: &str) {
    let dir = root.join("proj").join("sp").join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let mut fm = vec![
        "---".to_string(),
        format!("status: {folder}"),
        "created: 2026-11-13T00:00:00Z".into(),
        "updated: 2026-11-13T00:00:00Z".into(),
        "phase: SP".into(),
        format!("slug: {slug}"),
        "date: 2026-11-13".into(),
        "project: proj".into(),
        "priority: P1".into(),
        "modo: auto".into(),
        "commit: auto".into(),
        "push: auto".into(),
        "pr: auto".into(),
        "gates:".into(),
        "  - cmd: python -m pytest -q".into(),
    ];
    if !parent.is_empty() {
        fm.push(format!("parent: {parent}"));
    }
    if !kind.is_empty() {
        fm.push(format!("kind: {kind}"));
    }
    let extra = if extra.is_empty() {
        String::new()
    } else {
        format!("\n{extra}")
    };
    std::fs::write(
        dir.join(format!("{slug}.md")),
        format!("{}{extra}\n---\n{text}", fm.join("\n")),
    )
    .unwrap();
}

fn summarize(root: &Path, slug: &str) -> (i32, String) {
    let args = vec![
        slug.to_string(),
        "--root".into(),
        root.display().to_string(),
    ];
    let (out, _, rc) = run(&args);
    (rc, out)
}

#[test]
fn simple_summary_has_fixed_sections() {
    let r = tmp("simple");
    write(&r, "x", "", &body(GOAL), "TODO", "", "");
    let (rc, text) = summarize(&r, "x");
    assert_eq!(rc, 0);
    for title in [
        "Quê",
        "Porquê",
        "Forma",
        "Limites",
        "Prova",
        "Destino e autorizações",
    ] {
        assert!(text.contains(title), "{title}");
    }
    assert!(text.contains("único portão humano"));
    assert!(text.contains("Fora de âmbito: mudar as 8 secções"));
    assert!(text.contains("python -m pytest -q"));
    assert!(text.contains("commit auto"));
    assert!(text.lines().count() <= 40);
    assert!(text.lines().all(|l| l.chars().count() <= 100));
}

#[test]
fn missing_matter_is_rc1() {
    let r = tmp("matter");
    write(&r, "x", "", &body(""), "TODO", "", "");
    let (rc, text) = summarize(&r, "x");
    assert_eq!(rc, 1);
    assert!(text.contains("Quê"));
}

#[test]
fn program_summary_lists_children() {
    let r = tmp("program");
    write(&r, "mae", "", &body(GOAL), "TODO", "", "program");
    write(&r, "a", "", &body(GOAL), "Done", "mae", "");
    write(&r, "b", "depends_on: [a]", &body(GOAL), "TODO", "mae", "");
    let (rc, text) = summarize(&r, "mae");
    assert_eq!(rc, 0);
    assert!(text.contains("Filhos"));
    assert!(text.contains('b') && text.contains("depende de a"));
    assert!(text.lines().count() <= 40);
}

#[test]
fn ui_summary_shows_sketch() {
    let r = tmp("ui");
    let text = format!("{}\n## Esboço\n+------+\n| ecrã |\n+------+\n", body(GOAL));
    write(&r, "x", "ui: sim", &text, "TODO", "", "");
    let (rc, out) = summarize(&r, "x");
    assert_eq!(rc, 0);
    assert!(out.contains("Esboço") && out.contains("| ecrã |"));
}

#[test]
fn ui_without_sketch_is_rc1() {
    let r = tmp("ui-none");
    write(&r, "x", "ui: sim", &body(GOAL), "TODO", "", "");
    let (rc, out) = summarize(&r, "x");
    assert_eq!(rc, 1);
    assert!(out.contains("Esboço"));
}

#[test]
fn long_sketch_is_capped_at_40_lines() {
    let r = tmp("cap");
    let sketch: Vec<String> = (0..60).map(|i| format!("linha {i}")).collect();
    let text = format!("{}\n## Esboço\n{}\n", body(GOAL), sketch.join("\n"));
    write(&r, "x", "ui: sim", &text, "TODO", "", "");
    let (rc, out) = summarize(&r, "x");
    assert_eq!(rc, 0);
    assert!(out.lines().count() <= 40);
}

#[test]
fn unknown_slug_is_rc1() {
    let r = tmp("unknown");
    write(&r, "x", "", &body(GOAL), "TODO", "", "");
    let (rc, out) = summarize(&r, "nope");
    assert_eq!(rc, 1);
    assert!(out.contains("não encontrado"));
}

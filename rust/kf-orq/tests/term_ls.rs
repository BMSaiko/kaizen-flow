use kf_orq::term_ls::{json, rows, text};
use kf_sp::painel_estado::{create_queue, register, transition};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-term-ls-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let order: Vec<String> = ["s1", "s2", "s3"].iter().map(|s| s.to_string()).collect();
    let q = create_queue(Some("prog"), "paralelo", None, &order, Some(&d), None).unwrap();
    register(
        &q,
        "s1",
        Some(&d),
        None,
        &vec![("pane".into(), Some("12".into()))],
    )
    .unwrap();
    transition("s1", "a-correr", None, None, Some(&d), None, false, &vec![]).unwrap();
    register(
        &q,
        "s2",
        Some(&d),
        None,
        &vec![("pane".into(), Some("13".into()))],
    )
    .unwrap();
    transition("s2", "a-correr", None, None, Some(&d), None, false, &vec![]).unwrap();
    d
}

#[test]
fn without_backend_the_alive_column_is_empty() {
    let d = fixture("none");
    let out = text(&rows(Some(&d), None, None));
    assert!(out.starts_with(
        "PAINEL  NOME  SP  FASE  ESTADO    FILA\n12      -     s1  -     a-correr  prog\n"
    ));
    assert!(!out.contains("morto"));
}

#[test]
fn active_sp_without_live_pane_is_dead() {
    let d = fixture("dead");
    let alive = vec!["12".to_string()];
    let rs = rows(Some(&d), None, Some(&alive));
    let out = text(&rs);
    assert!(out.contains("a-correr (morto)"));
    assert_eq!(out.matches("(morto)").count(), 1);
    let j = json(&rs);
    assert!(j.contains("\"vivo\": \"vivo\""));
    assert!(j.contains("\"vivo\": \"morto\""));
    assert!(j.contains("\"vivo\": null"));
}

#[test]
fn queue_filter_and_empty_output() {
    let d = fixture("filter");
    assert_eq!(rows(Some(&d), Some("prog"), None).len(), 3);
    let none = rows(Some(&d), Some("other"), None);
    assert_eq!(text(&none), "sem SPs registados");
    assert_eq!(json(&none), "[]");
}

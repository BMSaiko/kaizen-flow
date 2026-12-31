#![cfg(test)]
use serde_json::Value;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap()
}

fn run(args: &[&str]) -> (String, String, i32) {
    let mut full: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    full.push("--root".into());
    full.push(repo_root().to_string_lossy().into_owned());
    kf_catalog::run(&full)
}

fn repo_catalog() -> Value {
    let text = std::fs::read_to_string(repo_root().join("docs/catalogo.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn repo_catalog_is_valid_and_generated_markdown_is_current() {
    let cat = repo_catalog();
    assert!(kf_catalog::problems(&cat, &repo_root()).is_empty());
    let (out, err, rc) = run(&["--check"]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(out.contains("catalog --check: ok ("), "{out}");
}

#[test]
fn repo_catalog_shape_is_stable() {
    let cat = repo_catalog();
    let edge_cases = cat["edge_cases"].as_array().unwrap();
    assert!(edge_cases.len() >= 30);
    let categories: std::collections::BTreeSet<&str> = cat["categorias"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    let used: std::collections::BTreeSet<&str> = edge_cases
        .iter()
        .map(|e| e["categoria"].as_str().unwrap())
        .collect();
    assert_eq!(categories, used);
    assert_eq!(categories.len(), 7);
}

#[test]
fn repo_catalog_no_run_text_reports_full_coverage() {
    let (out, _, rc) = run(&["--no-run"]);
    assert_eq!(rc, 0);
    assert!(out.starts_with("report --no-run: "), "{out}");
    assert!(
        out.contains("EC: 58/58 cobertos (1.00) · limiar 0.90 · ok\n"),
        "{out}"
    );
    assert!(
        out.contains("UC: 6/6 cobertos (1.00) · limiar 1.00 · ok\n"),
        "{out}"
    );
}

#[test]
fn repo_catalog_no_run_json_reports_full_coverage() {
    let (out, _, rc) = run(&["report", "--no-run", "--json"]);
    assert_eq!(rc, 0);
    let data: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(data["ec"]["total"], data["ec"]["cobertos"]);
    assert_eq!(data["uc"]["total"], data["uc"]["cobertos"]);
    assert_eq!(data["ok"], Value::Bool(true));
}

#[test]
fn repo_catalog_render_leaves_generated_markdown_untouched() {
    let root = repo_root();
    let dir = tempfile::tempdir().unwrap();
    let docs = dir.path().join("docs");
    std::fs::create_dir(&docs).unwrap();
    std::fs::copy(root.join("docs/catalogo.json"), docs.join("catalogo.json")).unwrap();
    let args: Vec<String> = vec![
        "render".into(),
        "--file".into(),
        docs.join("catalogo.json").to_string_lossy().into_owned(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
    ];
    let (out, err, rc) = kf_catalog::run(&args);
    assert_eq!(rc, 0, "{out}{err}");
    for name in ["edge-cases.md", "use-cases.md"] {
        assert_eq!(
            std::fs::read(docs.join(name)).unwrap(),
            std::fs::read(root.join("docs").join(name)).unwrap()
        );
    }
}

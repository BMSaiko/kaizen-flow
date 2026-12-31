#![cfg(test)]
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use tempfile::TempDir;

fn base() -> Value {
    json!({
        "versao": 1,
        "limiar": {"ec": 0.9, "uc": 1.0},
        "categorias": [
            {"id": "interruption", "titulo": "Interruption"},
            {"id": "crash", "titulo": "Crash"}
        ],
        "filhos": ["catalogo-ec-uc", "checkpoint-journal"],
        "edge_cases": [
            {"id": "EC-001", "categoria": "interruption", "gatilho": "Ctrl+C | mid step", "esperado": "state kept",
             "filho": "checkpoint-journal", "teste": "tests/test_a.py::test_um"},
            {"id": "EC-002", "categoria": "crash", "gatilho": "gate rc 1", "esperado": "stop",
             "filho": "catalogo-ec-uc", "teste": "por cobrir"}
        ],
        "use_cases": [
            {"id": "UC-001", "objetivo": "Start", "comando": "`kaizen init`", "resultado": "files",
             "filho": "catalogo-ec-uc", "teste": "tests/b.test.js::init funciona"}
        ]
    })
}

fn repo() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("tests")).unwrap();
    std::fs::create_dir(dir.path().join("docs")).unwrap();
    std::fs::write(
        dir.path().join("tests/test_a.py"),
        "def test_um():\n    pass\n\nclass K:\n    def test_m(self):\n        pass\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("tests/b.test.js"),
        "test(\"init funciona\", () => {});\n",
    )
    .unwrap();
    dir
}

fn write_catalog(root: &Path, cat: &Value) -> String {
    let path = root.join("docs/catalogo.json");
    std::fs::write(&path, serde_json::to_string_pretty(cat).unwrap() + "\n").unwrap();
    path.to_string_lossy().into_owned()
}

fn problems(cat: &Value, root: &Path) -> Vec<String> {
    kf_catalog::problems(cat, root)
}

fn any_has(list: &[String], parts: &[&str]) -> bool {
    list.iter().any(|p| parts.iter().all(|s| p.contains(s)))
}

fn cli(root: &Path, file: &str, args: &[&str]) -> (String, String, i32) {
    let mut full: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    full.extend([
        "--file".into(),
        file.to_string(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
    ]);
    kf_catalog::run(&full)
}

fn all_true(cat: &Value) -> HashMap<String, bool> {
    kf_catalog::refs(cat)
        .into_iter()
        .map(|r| (r, true))
        .collect()
}

#[test]
fn valid_catalog_has_no_problems() {
    let dir = repo();
    assert!(problems(&base(), dir.path()).is_empty());
}

#[test]
fn duplicate_id_is_reported() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][1]["id"] = json!("EC-001");
    assert!(any_has(
        &problems(&cat, dir.path()),
        &["EC-001", "duplicado"]
    ));
}

#[test]
fn numbering_gap_is_reported() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][1]["id"] = json!("EC-003");
    assert!(any_has(&problems(&cat, dir.path()), &["EC-003", "EC-002"]));
}

#[test]
fn malformed_id_is_reported() {
    let dir = repo();
    let mut cat = base();
    cat["use_cases"][0]["id"] = json!("UC-1");
    assert!(any_has(&problems(&cat, dir.path()), &["UC-1"]));
}

#[test]
fn test_file_that_does_not_exist_is_reported() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][0]["teste"] = json!("tests/test_nao_existe.py::test_um");
    assert!(any_has(
        &problems(&cat, dir.path()),
        &["test_nao_existe.py"]
    ));
}

#[test]
fn test_name_that_does_not_exist_in_file_is_reported() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][0]["teste"] = json!("tests/test_a.py::test_dois");
    assert!(any_has(&problems(&cat, dir.path()), &["test_dois"]));
    cat["use_cases"][0]["teste"] = json!("tests/b.test.js::outro nome");
    assert!(any_has(&problems(&cat, dir.path()), &["outro nome"]));
}

#[test]
fn class_method_reference_is_accepted() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][0]["teste"] = json!("tests/test_a.py::K::test_m");
    assert!(problems(&cat, dir.path()).is_empty());
}

#[test]
fn method_without_class_or_function_with_class_is_rejected() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][0]["teste"] = json!("tests/test_a.py::test_m");
    assert!(any_has(&problems(&cat, dir.path()), &["test_m"]));
    cat["edge_cases"][0]["teste"] = json!("tests/test_a.py::K::test_um");
    assert!(any_has(&problems(&cat, dir.path()), &["test_um"]));
}

#[test]
fn invalid_test_references_are_rejected() {
    let dir = repo();
    for reference in [
        "/abs/test_a.py::test_um",
        "../fora.py::test_um",
        "tests/test_a.py",
        "tests/test_a.txt::x",
    ] {
        let mut cat = base();
        cat["edge_cases"][0]["teste"] = json!(reference);
        assert!(!problems(&cat, dir.path()).is_empty(), "{reference}");
    }
}

#[test]
fn references_starting_with_an_option_are_rejected() {
    let dir = repo();
    for reference in [
        "--rootdir=x.py::test_um",
        "-p.js::x",
        "tests/-x.py::test_um",
    ] {
        let mut cat = base();
        cat["edge_cases"][0]["teste"] = json!(reference);
        assert!(!problems(&cat, dir.path()).is_empty(), "{reference}");
        let results = all_true(&cat);
        let measured = kf_catalog::measure(&cat, &results);
        assert!(
            measured["ec"]["cobertos"].as_u64().unwrap() < 2,
            "{reference}"
        );
    }
}

#[test]
fn empty_category_is_reported() {
    let dir = repo();
    let mut cat = base();
    cat["categorias"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "windows", "titulo": "Windows"}));
    assert!(any_has(&problems(&cat, dir.path()), &["windows", "vazia"]));
}

#[test]
fn unknown_category_and_child_are_reported() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][0]["categoria"] = json!("nada");
    cat["use_cases"][0]["filho"] = json!("ninguem");
    let probs = problems(&cat, dir.path());
    assert!(any_has(&probs, &["nada"]));
    assert!(any_has(&probs, &["ninguem"]));
}

#[test]
fn missing_or_blank_field_is_reported() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][0]
        .as_object_mut()
        .unwrap()
        .remove("gatilho");
    cat["use_cases"][0]["resultado"] = json!("  ");
    let probs = problems(&cat, dir.path());
    assert!(any_has(&probs, &["gatilho"]));
    assert!(any_has(&probs, &["resultado"]));
}

#[test]
fn invalid_top_level_is_reported() {
    let dir = repo();
    assert!(!problems(&json!([]), dir.path()).is_empty());
    let mut cat = base();
    cat["limiar"] = json!({"ec": 2});
    assert!(any_has(&problems(&cat, dir.path()), &["limiar"]));
}

#[test]
fn fraction_of_empty_sections_is_zero() {
    let cat = json!({"limiar": {"ec": 0.0, "uc": 0.0}, "edge_cases": [], "use_cases": []});
    let measured = kf_catalog::measure(&cat, &HashMap::new());
    assert_eq!(measured["ec"]["fracao"], json!(0.0));
    assert_eq!(measured["uc"]["fracao"], json!(0.0));
}

#[test]
fn measure_counts_only_passing_tests() {
    let cat = base();
    let results = HashMap::from([
        ("tests/test_a.py::test_um".to_string(), true),
        ("tests/b.test.js::init funciona".to_string(), false),
    ]);
    let m = kf_catalog::measure(&cat, &results);
    assert_eq!(
        (m["ec"]["cobertos"].as_u64(), m["ec"]["total"].as_u64()),
        (Some(1), Some(2))
    );
    assert_eq!(
        (m["uc"]["cobertos"].as_u64(), m["uc"]["total"].as_u64()),
        (Some(0), Some(1))
    );
    assert_eq!(m["ok"], json!(false));
    assert!(m["uc"]["em_falta"]
        .as_array()
        .unwrap()
        .contains(&json!({"id": "UC-001", "motivo": "falhou"})));
    assert!(m["ec"]["em_falta"]
        .as_array()
        .unwrap()
        .contains(&json!({"id": "EC-002", "motivo": "por cobrir"})));
}

#[test]
fn exit_status_follows_the_threshold() {
    let mut cat = base();
    cat["edge_cases"][1]["teste"] = json!("tests/test_a.py::test_um");
    let all = all_true(&cat);
    assert_eq!(kf_catalog::measure(&cat, &all)["ok"], json!(true));
    cat["edge_cases"][1]["teste"] = json!("por cobrir");
    assert_eq!(kf_catalog::measure(&cat, &all)["ok"], json!(false));
}

#[test]
fn render_builds_tables_per_category_and_escapes_pipes() {
    let md = kf_catalog::render_edge_cases(&base());
    assert!(md.contains("## Interruption") && md.contains("## Crash"));
    assert!(md.contains("| EC-001 |") && md.contains("Ctrl+C \\| mid step"));
    assert!(md.contains("`por cobrir`"));
    let uc = kf_catalog::render_use_cases(&base());
    assert_eq!(uc.lines().next(), Some("# Use cases"));
    assert!(uc
        .contains("| UC-001 | Start | `kaizen init` | files | `tests/b.test.js::init funciona` |"));
}

#[test]
fn check_detects_stale_markdown_and_render_fixes_it() {
    let dir = repo();
    let file = write_catalog(dir.path(), &base());
    let (out, _, rc) = cli(dir.path(), &file, &["--check"]);
    assert_eq!(rc, 1);
    assert!(out.contains("render"));
    assert_eq!(cli(dir.path(), &file, &["render"]).2, 0);
    assert_eq!(cli(dir.path(), &file, &["--check"]).2, 0);
    std::fs::write(dir.path().join("docs/use-cases.md"), "# Use cases\n").unwrap();
    assert_eq!(cli(dir.path(), &file, &["--check"]).2, 1);
}

#[test]
fn check_with_invalid_catalog_exits_1() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][1]["id"] = json!("EC-001");
    let file = write_catalog(dir.path(), &cat);
    let (out, _, rc) = cli(dir.path(), &file, &["--check"]);
    assert_eq!(rc, 1);
    assert!(out.contains("duplicado"));
}

#[test]
fn unreadable_or_missing_json_exits_1() {
    let dir = repo();
    let file = dir.path().join("docs/catalogo.json");
    std::fs::write(&file, "{ nao e json").unwrap();
    assert_eq!(cli(dir.path(), &file.to_string_lossy(), &["--check"]).2, 1);
    let missing = dir.path().join("nada.json");
    let (_, err, rc) = cli(dir.path(), &missing.to_string_lossy(), &["report"]);
    assert_eq!(rc, 1);
    assert!(err.contains("erro"));
}

#[test]
fn report_no_run_counts_linked_tests_without_running() {
    let dir = repo();
    let file = write_catalog(dir.path(), &base());
    let (out, _, rc) = cli(dir.path(), &file, &["report", "--no-run"]);
    assert_eq!(rc, 1);
    assert!(out.contains("sem correr"));
    assert!(out.contains("EC: 1/2") && out.contains("UC: 1/1") && out.contains("EC-002"));
    let (json_out, _, json_rc) = cli(dir.path(), &file, &["report", "--no-run", "--json"]);
    assert_eq!(json_rc, 1);
    let data: Value = serde_json::from_str(&json_out).unwrap();
    assert_eq!(data["ec"]["fracao"], json!(0.5));
    assert_eq!(data["uc"]["fracao"], json!(1.0));
}

#[test]
fn test_naming_another_ec_is_rejected() {
    let dir = repo();
    std::fs::write(
        dir.path().join("tests/test_a.py"),
        "def test_um():\n    pass\n\ndef test_ec_002_x():\n    pass\n\ndef test_ec_001_y():\n    pass\n",
    )
    .unwrap();
    let mut cat = base();
    cat["edge_cases"][0]["teste"] = json!("tests/test_a.py::test_ec_002_x");
    assert!(any_has(&problems(&cat, dir.path()), &["EC-001", "EC-002"]));
    cat["edge_cases"][0]["teste"] = json!("tests/test_a.py::test_ec_001_y");
    assert!(problems(&cat, dir.path()).is_empty());
    cat["edge_cases"][0]["teste"] = json!("tests/test_a.py::test_um");
    assert!(problems(&cat, dir.path()).is_empty());
}

#[test]
fn measure_does_not_mutate_the_catalog() {
    let cat = base();
    let before = cat.clone();
    kf_catalog::measure(&cat, &HashMap::new());
    assert_eq!(cat, before);
}

#[test]
fn run_tests_runs_python_for_real() {
    let has_pytest = std::process::Command::new("python3")
        .args(["-m", "pytest", "--version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_pytest {
        eprintln!("pytest unavailable: real python run not exercised");
        return;
    }
    let dir = repo();
    std::fs::write(
        dir.path().join("tests/test_c.py"),
        "def test_ok():\n    pass\n\ndef test_ko():\n    assert False\n",
    )
    .unwrap();
    let list = vec![
        "tests/test_c.py::test_ok".to_string(),
        "tests/test_c.py::test_ko".to_string(),
    ];
    let got = kf_catalog::run_tests(&list, dir.path());
    assert!(got["tests/test_c.py::test_ok"]);
    assert!(!got["tests/test_c.py::test_ko"]);
}

#[test]
fn run_tests_runs_node_for_real() {
    let dir = repo();
    std::fs::write(
        dir.path().join("tests/c.test.js"),
        "const test = require(\"node:test\");\nconst assert = require(\"node:assert\");\ntest(\"passa (sim)\", () => {});\ntest(\"falha\", () => { assert.ok(false); });\n",
    )
    .unwrap();
    let list = vec![
        "tests/c.test.js::passa (sim)".to_string(),
        "tests/c.test.js::falha".to_string(),
        "tests/c.test.js::nao ha".to_string(),
    ];
    let got = kf_catalog::run_tests(&list, dir.path());
    assert!(got["tests/c.test.js::passa (sim)"]);
    assert!(!got["tests/c.test.js::falha"]);
    assert!(!got["tests/c.test.js::nao ha"]);
}

#[test]
fn retired_ids_are_skipped_but_other_gaps_are_not() {
    let dir = repo();
    let mut cat = base();
    cat["edge_cases"][1]["id"] = json!("EC-003");
    assert!(any_has(
        &problems(&cat, dir.path()),
        &["EC-003", "esperado EC-002"]
    ));
    cat["retirados"] = json!(["EC-002"]);
    assert!(!any_has(&problems(&cat, dir.path()), &["EC-003"]));
}

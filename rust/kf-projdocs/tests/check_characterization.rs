#![cfg(test)]
use kf_projdocs::check::{check, Options};

fn options(only: Option<&str>, force: Option<&str>) -> Options {
    Options {
        nivel: None,
        changed: None,
        only: only.map(str::to_string),
        force_doc: force.map(str::to_string),
    }
}

#[test]
fn forced_doc_outside_the_level_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let plain = check(dir.path(), &options(Some("design"), None)).unwrap();
    assert!(plain.findings.is_empty(), "{}", plain.findings.len());
    let forced = check(dir.path(), &options(Some("design"), Some("design"))).unwrap();
    assert!(!forced.findings.is_empty());
}

#[test]
fn feature_map_without_a_table_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("docs/feature-map.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "# Features\n\nno table\n").unwrap();
    let report = check(dir.path(), &options(Some("feature-map"), None)).unwrap();
    let json = serde_json::to_string(&report.findings).unwrap();
    assert!(json.contains("no feature table found"), "{json}");
}

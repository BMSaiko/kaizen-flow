use std::collections::HashMap;

const PY: &str = "py";

#[test]
fn junit_green_red_and_missing_cases_map_to_refs() {
    let xml = r#"<testsuites><testsuite>
<testcase classname="core.scripts.test_a" name="test_ok" time="0.01"/>
<testcase classname="core.scripts.test_a" name="test_bad" time="0.01"><failure message="x">boom</failure></testcase>
<testcase classname="core.scripts.test_a" name="test_skip"><skipped message="s"/></testcase>
<testcase classname="core.scripts.test_a.TestK" name="test_m[a-1]"/>
<testcase classname="core.scripts.test_a.TestK" name="test_m[b-2]"><error message="e"/></testcase>
</testsuite></testsuites>"#;
    let list: Vec<String> = [
        format!("core/scripts/test_a.{PY}::test_ok"),
        format!("core/scripts/test_a.{PY}::test_bad"),
        format!("core/scripts/test_a.{PY}::test_skip"),
        format!("core/scripts/test_a.{PY}::TestK::test_m"),
        format!("core/scripts/test_a.{PY}::test_gone"),
    ]
    .to_vec();
    let got = kf_catalog::evaluate_junit(xml, &list);
    let want: HashMap<String, bool> = list
        .iter()
        .cloned()
        .zip([true, false, false, false, false])
        .collect();
    assert_eq!(got, want);
}

#[cfg(unix)]
mod fakes {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    pub fn script(dir: &Path, name: &str, body: &str) -> String {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().into_owned()
    }
}

#[cfg(unix)]
#[test]
fn run_tests_dispatches_each_language_and_rejects_unsupported_rust_refs() {
    let dir = tempfile::tempdir().unwrap();
    let py = fakes::script(
        dir.path(),
        "py",
        r#"for a in "$@"; do case "$a" in --junitxml=*) out="${a#--junitxml=}";; esac; done
printf '<testsuite><testcase classname="t.test_x" name="test_a"/></testsuite>' > "$out""#,
    );
    let node = fakes::script(dir.path(), "node", "printf '# pass 1\\n# fail 0\\n'");
    let cargo = fakes::script(
        dir.path(),
        "cargo",
        "printf 'test result: ok. 1 passed; 0 failed\\n'",
    );
    std::env::set_var("KF_CATALOG_PYTHON", &py);
    std::env::set_var("KF_CATALOG_NODE", &node);
    std::env::set_var("KF_CATALOG_CARGO", &cargo);
    let list: Vec<String> = [
        format!("t/test_x.{PY}::test_a"),
        format!("t/test_x.{PY}::test_b"),
        "t/x.js::name".to_string(),
        "rust/kf-sp/tests/sp_gates.rs::some_test".to_string(),
        "rust/kf-sp/src/lib.rs::some_test".to_string(),
        "rust/kf-sp/benches/x.rs::some_test".to_string(),
    ]
    .to_vec();
    let got = kf_catalog::run_tests(&list, dir.path());
    assert!(got[format!("t/test_x.{PY}::test_a").as_str()]);
    assert!(!got[format!("t/test_x.{PY}::test_b").as_str()]);
    assert!(got["t/x.js::name"]);
    assert!(got["rust/kf-sp/tests/sp_gates.rs::some_test"]);
    assert!(got["rust/kf-sp/src/lib.rs::some_test"]);
    assert!(!got["rust/kf-sp/benches/x.rs::some_test"]);
}

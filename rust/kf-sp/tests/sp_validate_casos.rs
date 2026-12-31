#![cfg(test)]
use kf_sp::cli::{sp_validate, sp_validate_hook};
use serde_json::Value;
use std::path::PathBuf;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core/scripts/fixtures/parity-sp-validate")
}

fn decode_hex(s: &str) -> Vec<u8> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn contract_cases_match_recorded_expectations() {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(fixtures_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    assert!(paths.len() >= 133, "fixtures missing: {}", paths.len());
    let central = tempfile::tempdir().unwrap();
    std::env::set_var("KF_SP_ROOT", central.path());
    let original = std::env::current_dir().unwrap();
    let mut failures = Vec::new();
    for path in &paths {
        let case: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let name = case["name"].as_str().unwrap().to_string();
        let tmp = tempfile::tempdir().unwrap();
        if let Some(files) = case.get("files").and_then(Value::as_object) {
            for (rel, text) in files {
                let f = tmp.path().join(rel);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, text.as_str().unwrap().as_bytes()).unwrap();
            }
        }
        if let Some(files) = case.get("files_bytes").and_then(Value::as_object) {
            for (rel, hex) in files {
                let f = tmp.path().join(rel);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, decode_hex(hex.as_str().unwrap())).unwrap();
            }
        }
        std::env::set_current_dir(tmp.path()).unwrap();
        let kind = case
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("validate");
        let (out, err, rc) = if kind == "hook" {
            let stdin = case.get("stdin").and_then(Value::as_str).unwrap_or("");
            let stdin = stdin.replace("{root}", &tmp.path().display().to_string());
            sp_validate_hook(stdin.as_bytes())
        } else {
            let args: Vec<String> = case
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|v| v.as_str().unwrap().to_string()).collect())
                .unwrap_or_default();
            sp_validate(&args)
        };
        std::env::set_current_dir(&original).unwrap();
        let expect = &case["expect"];
        let want = (
            expect["stdout"].as_str().unwrap().to_string(),
            expect["stderr"].as_str().unwrap().to_string(),
            expect["rc"].as_i64().unwrap() as i32,
        );
        if (out.clone(), err.clone(), rc) != want {
            failures.push(format!("{name}: got {:?} want {:?}", (out, err, rc), want));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

use kf_quality::auditar;
use kf_quality::pyjson::{self, J};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

fn dir() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/auditar"
    ))
}

fn write_all(root: &Path, files: &Value) {
    for (rel, text) in files.as_object().unwrap() {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text.as_str().unwrap()).unwrap();
    }
}

fn git(root: &Path, args: &[&str]) {
    let st = Command::new("git")
        .current_dir(root)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(st.status.success());
}

fn run_case(name: &str) {
    let spec: Value = serde_json::from_str(
        &std::fs::read_to_string(dir().join(format!("{name}.json")))
            .unwrap()
            .replace("@py", &format!(".{PY}")),
    )
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("r");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    write_all(&repo, &spec["commit"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    write_all(&repo, &spec["modified"]);
    write_all(&repo, &spec["untracked"]);
    let repo_s = repo.to_string_lossy().to_string();
    for (n, run) in spec["runs"].as_array().unwrap().iter().enumerate() {
        write_all(&repo, &run["write"]);
        let args: Vec<String> = run["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().replace("{repo}", &repo_s))
            .collect();
        let (out, err, rc) = auditar::run(&args);
        let out = out.replace(&repo_s, "{repo}");
        let ctx = format!("{name} run {n}");
        assert_eq!(rc as i64, run["rc"].as_i64().unwrap(), "{ctx} rc");
        assert_eq!(out, run["stdout"].as_str().unwrap(), "{ctx} stdout");
        assert_eq!(
            !err.trim().is_empty(),
            run["stderr_has_error"].as_bool().unwrap(),
            "{ctx} stderr"
        );
        for (rel, expected) in run["read"].as_object().unwrap() {
            assert_eq!(
                std::fs::read_to_string(repo.join(rel)).unwrap(),
                expected.as_str().unwrap(),
                "{ctx} file {rel}"
            );
        }
    }
}

#[test]
fn golden_cases() {
    let mut names: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
        .filter(|n| n.ends_with(".json") && !n.contains("corpus"))
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    names.sort();
    assert!(names.len() >= 23);
    for n in names {
        run_case(&n);
    }
}

#[test]
fn json_corpus_matches_python() {
    let corpus: Value =
        serde_json::from_str(&std::fs::read_to_string(dir().join("json_corpus.json.txt")).unwrap())
            .unwrap();
    let mut seen: HashMap<bool, usize> = HashMap::new();
    for item in corpus.as_array().unwrap() {
        let text = item["text"].as_str().unwrap();
        let got = pyjson::parse(text);
        if item["ok"].as_bool().unwrap() {
            assert!(got.is_ok(), "{text:?}");
        } else {
            let e = got.expect_err(text);
            assert_eq!(e.msg, item["msg"].as_str().unwrap(), "{text:?}");
            assert_eq!(
                e.lineno as i64,
                item["lineno"].as_i64().unwrap(),
                "{text:?}"
            );
        }
        *seen.entry(item["ok"].as_bool().unwrap()).or_default() += 1;
    }
    assert!(seen[&true] > 5 && seen[&false] > 30);
    assert_eq!(
        pyjson::dump(&J::Obj(vec![("a".into(), J::Arr(vec![]))])),
        "{\n \"a\": []\n}"
    );
}

use kf_search::{fold, rank, rank_bm25, run, stems, Doc};
use std::fs;
use tempfile::tempdir;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn doc(path: &str, text: &str) -> Doc {
    Doc::new(path, text)
}

#[test]
fn fold_removes_accents_and_case() {
    assert_eq!(fold("Ação Órfã ÇÃO"), "acao orfa cao");
}

#[test]
fn stems_drop_stopwords_short_words_and_duplicates() {
    let out = stems("Como é que o heap heap funciona na análise?");
    assert_eq!(out, vec!["heap", "funcio", "analis"]);
}

#[test]
fn stems_empty_query_gives_nothing() {
    assert!(stems("que como o a").is_empty());
}

#[test]
fn rank_orders_by_distinct_terms_then_occurrences_then_path() {
    let docs = vec![
        doc("b.md", "heap heap heap"),
        doc("a.md", "heap graph"),
        doc("c.md", "heap graph"),
        doc("d.md", "nothing"),
    ];
    let hits = rank(&stems("heap graph"), &docs, 10);
    let paths: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
    assert_eq!(paths, vec!["a.md", "c.md", "b.md"]);
}

#[test]
fn rank_truncates_to_k_and_handles_empty_terms() {
    let docs = vec![doc("a.md", "heap"), doc("b.md", "heap")];
    assert_eq!(rank(&stems("heap"), &docs, 1).len(), 1);
    assert!(rank(&[], &docs, 5).is_empty());
}

fn fixture() -> (tempfile::TempDir, String) {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("notes")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join("notes/heap.md"), "heap minimo maximo exame").unwrap();
    fs::write(root.join("notes/graph.md"), "grafos pontes rotas criticas").unwrap();
    fs::write(root.join(".git/hidden.md"), "heap minimo maximo exame").unwrap();
    let questions = root.join("questions.json");
    fs::write(
        &questions,
        r#"[
          {"id": 1, "question": "heap minimo ou maximo?", "expected": ["notes/heap.md"]},
          {"id": 2, "question": "rotas criticas nos grafos", "expected": ["notes/graph.md"]},
          {"id": 3, "question": "algo totalmente diferente xyzzy", "expected": ["notes/graph.md"]}
        ]"#,
    )
    .unwrap();
    let q = questions.to_string_lossy().to_string();
    (dir, q)
}

#[test]
fn bench_reports_failure_rate_and_go_decision() {
    let (dir, q) = fixture();
    let root = dir.path().to_string_lossy().to_string();
    let (out, err, rc) = run(&args(&["bench", "--root", &root, "--questions", &q]));
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("docs 2"), "{out}");
    assert!(out.contains("grep_failure_rate 33.3%"), "{out}");
    assert!(out.contains("bm25_failure_rate 33.3%"), "{out}");
    assert!(out.contains("decision go"), "{out}");
}

#[test]
fn bench_threshold_flips_decision() {
    let (dir, q) = fixture();
    let root = dir.path().to_string_lossy().to_string();
    let (out, _, rc) = run(&args(&[
        "bench",
        "--root",
        &root,
        "--questions",
        &q,
        "--threshold",
        "50",
    ]));
    assert_eq!(rc, 0);
    assert!(out.contains("decision no-go"), "{out}");
}

#[test]
fn bench_rejects_bad_input_with_rc_2() {
    let (dir, q) = fixture();
    let root = dir.path().to_string_lossy().to_string();
    for bad in [
        args(&[]),
        args(&["other"]),
        args(&["bench", "--root", &root]),
        args(&["bench", "--root", &root, "--questions", &q, "--k", "0"]),
        args(&[
            "bench",
            "--root",
            &root,
            "--questions",
            &q,
            "--threshold",
            "101",
        ]),
        args(&["bench", "--root", &root, "--questions", &q, "--nope", "x"]),
        args(&["bench", "--root", &root, "--questions", "/nonexistent.json"]),
        args(&["bench", "--root", "/nonexistent-dir", "--questions", &q]),
    ] {
        let (out, err, rc) = run(&bad);
        assert_eq!(rc, 2, "{bad:?}");
        assert!(out.is_empty());
        assert!(!err.is_empty());
    }
}

#[test]
fn bench_rejects_missing_expected_note_and_malformed_json() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.md"), "heap").unwrap();
    let root_s = root.to_string_lossy().to_string();
    let cases = [
        (
            r#"[{"id":1,"question":"heap","expected":["missing.md"]}]"#,
            "not found",
        ),
        (
            r#"[{"id":1,"question":"heap","expected":[]}]"#,
            "no expected",
        ),
        (r#"[{"id":1,"expected":["a.md"]}]"#, "missing text"),
        (r#"[]"#, "empty"),
        (r#"{"a":1}"#, "array"),
        (r#"not json"#, "invalid"),
    ];
    for (body, needle) in cases {
        let qf = root.join("q.json");
        fs::write(&qf, body).unwrap();
        let (_, err, rc) = run(&args(&[
            "bench",
            "--root",
            &root_s,
            "--questions",
            &qf.to_string_lossy(),
        ]));
        assert_eq!(rc, 2, "{body}");
        assert!(err.contains(needle), "{body}: {err}");
    }
}

#[test]
fn bench_excludes_the_questions_file_itself() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.md"), "unrelated").unwrap();
    let qf = root.join("questions.md");
    fs::write(
        &qf,
        r#"[{"id":1,"question":"unrelated","expected":["a.md"]}]"#,
    )
    .unwrap();
    let (out, _, rc) = run(&args(&[
        "bench",
        "--root",
        &root.to_string_lossy(),
        "--questions",
        &qf.to_string_lossy(),
    ]));
    assert_eq!(rc, 0);
    assert!(out.contains("docs 1"), "{out}");
}

#[test]
fn bm25_prefers_rare_terms_over_common_ones() {
    let docs = vec![
        doc("common.md", "exame exame exame exame exame exame"),
        doc("rare.md", "exame bigoh"),
        doc("filler1.md", "exame"),
        doc("filler2.md", "exame"),
    ];
    let terms = stems("exame bigoh");
    assert_eq!(rank(&terms, &docs, 1)[0].path, "rare.md");
    let hits = rank_bm25(&terms, &docs, 4);
    assert_eq!(hits[0].path, "rare.md");
    assert!(rank_bm25(&[], &docs, 3).is_empty());
    assert!(rank_bm25(&terms, &[], 3).is_empty());
}

#[test]
fn bm25_normalises_by_document_length() {
    let long = format!("{} heap", "filler words ".repeat(400));
    let docs = vec![
        doc("long.md", &long),
        doc("short.md", "heap"),
        doc("other.md", "graph"),
        doc("other2.md", "graph"),
    ];
    let hits = rank_bm25(&stems("heap"), &docs, 2);
    assert_eq!(hits[0].path, "short.md");
    assert_eq!(hits[1].path, "long.md");
}

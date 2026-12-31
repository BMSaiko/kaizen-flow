#![cfg(test)]

fn journal(root: &str, args: &[&str]) -> (String, String, i32) {
    let mut full: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    full.extend(["--raiz".to_string(), root.to_string()]);
    kf_sp::sp_journal::run(&full)
}

#[test]
fn journal_exits_keep_messages_and_codes() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("KF_ERRLOG", dir.path().join("errors.jsonl"));
    let root = dir.path().to_str().unwrap();
    let help = "use: kf sp-journal --help\n";

    let (out, err, rc) = journal(root, &["estado", "--nope"]);
    assert_eq!((out.as_str(), rc), ("", 2));
    assert!(
        err.contains("unrecognized arguments: --nope") && err.ends_with(help),
        "{err}"
    );

    let (_, err, rc) = journal(root, &["done", "--slug", "s", "--fase", "da"]);
    assert_eq!(rc, 2);
    assert!(err.contains("done exige --fase e --evidencia"), "{err}");

    let (_, err, rc) = journal(root, &["revertido", "--slug", "s"]);
    assert_eq!(rc, 2);
    assert!(err.contains("--fase e --passo são obrigatórios"), "{err}");

    let (out, err, rc) = journal(
        root,
        &["revertido", "--slug", "s", "--fase", "da", "--passo", "p1"],
    );
    assert_eq!((out.as_str(), err.as_str(), rc), ("", "", 0));

    std::fs::create_dir_all(kf_sp::sp_journal::paths(dir.path(), "broken").0).unwrap();
    let (out, err, rc) = journal(root, &["estado", "--legacy", "--slug", "broken"]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("\"corrompido\": true"), "{out}");
    assert!(
        err.contains("aviso: estado corrompido em quarentena: "),
        "{err}"
    );
}

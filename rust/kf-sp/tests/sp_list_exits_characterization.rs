#![cfg(test)]

fn list(args: &[&str]) -> (String, String, i32) {
    let full: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    kf_sp::sp_list::run(&full)
}

#[test]
fn list_exits_keep_messages_and_codes() {
    let dir = tempfile::tempdir().unwrap();
    let todo = dir.path().join("one").join("TODO");
    std::fs::create_dir_all(&todo).unwrap();
    std::fs::write(
        todo.join("a.md"),
        "---\nstatus: TODO\nslug: a\nproject: one\n---\n# a\n",
    )
    .unwrap();
    std::env::set_var("HOME", dir.path());
    std::env::set_var("KF_SP_ROOT", dir.path());
    std::env::set_var("KF_ERRLOG", dir.path().join("errors.jsonl"));
    let root = dir.path().to_str().unwrap();

    assert_eq!(
        list(&["--help"]),
        ("usage: kf sp-list [-h] ...\n".to_string(), String::new(), 0)
    );
    for bad in [["--sort", "x"], ["--status", "x"], ["--tipo", "x"]] {
        let (out, err, rc) = list(&bad);
        assert_eq!((out.as_str(), rc), ("", 2), "{err}");
        assert!(err.contains("invalid choice: 'x'"), "{err}");
    }
    assert_eq!(list(&["--nope"]).2, 2);
    assert_eq!(
        list(&["--tipo", "dr"]),
        (
            String::new(),
            "kf sp-list: só --tipo sp (dr|dp ficam no Python)\n".to_string(),
            2
        )
    );

    let (out, _, rc) = list(&[
        "--root",
        root,
        "--json",
        "--project",
        "one",
        "--status",
        "todo",
    ]);
    assert_eq!(rc, 0);
    assert!(out.contains("\"slug\":\"a\""), "{out}");
    let (out, _, _) = list(&["--root", root, "--json", "--project", "other"]);
    assert_eq!(out, "[]\n");
    let (out, _, _) = list(&["--root", root, "--json", "--status", "doing"]);
    assert_eq!(out, "[]\n");

    let (out, _, rc) = list(&[
        "--root",
        root,
        "--flat",
        "--project",
        "one",
        "--status",
        "todo",
    ]);
    assert_eq!(rc, 0);
    assert!(
        out.contains("1 TODO, 0 Doing, 0 avisos\nTODO/limite: one 1/40\n"),
        "{out}"
    );

    let (out, _, rc) = list(&["--root", root]);
    assert_eq!(rc, 0);
    assert!(out.contains('a'), "{out}");
}

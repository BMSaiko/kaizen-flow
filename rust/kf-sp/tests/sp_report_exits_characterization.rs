#![cfg(test)]

fn report(args: &[&str]) -> (String, String, i32) {
    let full: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    kf_sp::sp_report::run(&full)
}

fn write_sp(root: &std::path::Path, project: &str, name: &str) {
    let dir = root.join(project).join("TODO");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{name}.md")),
        format!("---\nstatus: TODO\nslug: {name}\n---\n# x\n"),
    )
    .unwrap();
}

#[test]
fn report_exits_keep_messages_and_codes() {
    let dir = tempfile::tempdir().unwrap();
    let sps = dir.path().join("sps");
    std::env::set_var("HOME", dir.path());
    std::env::set_var("KF_SP_ROOT", &sps);
    std::env::set_var("KF_ERRLOG", dir.path().join("errors.jsonl"));
    write_sp(&sps, "one", "twin");
    write_sp(&sps, "two", "twin");
    write_sp(&sps, "one", "solo-task");
    let root = dir.path().to_str().unwrap();

    let (out, err, rc) = report(&["--help"]);
    assert!(out.starts_with("usage:"), "{out}");
    assert_eq!((err.as_str(), rc), ("", 0));

    let (out, err, rc) = report(&[]);
    assert_eq!((out.as_str(), rc), ("", 2));
    assert!(err.contains("kf sp-report: error: "), "{err}");

    let (out, _, rc) = report(&["/nonexistent/x.md", "--root", root]);
    assert_eq!(
        (out.as_str(), rc),
        ("SP não encontrado: /nonexistent/x.md\n", 1)
    );

    let (out, _, rc) = report(&["twin", "--root", root]);
    assert_eq!(rc, 1);
    assert!(out.starts_with("SP ambíguo: twin ("), "{out}");

    let (out, _, rc) = report(&["absent", "--root", root]);
    assert_eq!(rc, 1);
    assert!(out.starts_with("SP não encontrado: absent"), "{out}");

    let (out, err, rc) = report(&["solo-task", "--root", root]);
    assert_eq!((err.as_str(), rc), ("", 3), "{out}");
    assert!(out.contains("solo-task"), "{out}");

    let bare = dir.path().join("bare.md");
    std::fs::write(&bare, "# no front matter\n").unwrap();
    let (out, _, rc) = report(&[bare.to_str().unwrap(), "--root", root, "--base", "dev"]);
    assert_eq!(rc, 3);
    assert!(out.contains("bare"), "{out}");

    let binary = dir.path().join("binary.md");
    std::fs::write(&binary, [0xff, 0xfe]).unwrap();
    let (out, err, rc) = report(&[binary.to_str().unwrap(), "--root", root]);
    assert_eq!((out.as_str(), rc), ("", 1));
    assert!(err.starts_with("kf sp-report: "), "{err}");
}

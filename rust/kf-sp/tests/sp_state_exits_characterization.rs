#![cfg(test)]

fn sp_state(args: &[&str]) -> (String, String, i32) {
    let full: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    kf_sp::sp_state::run(&full)
}

fn write_sp(root: &std::path::Path, project: &str, name: &str) {
    let dir = root.join(project).join("TODO");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{name}.md")),
        format!("---\nstatus: TODO\nslug: {name}\nproject: {project}\ndepends_on: [missing-dep]\nspike: incerto\n---\n# x\n"),
    )
    .unwrap();
}

#[test]
fn state_exits_keep_messages_and_codes() {
    let dir = tempfile::tempdir().unwrap();
    let sps = dir.path().join("sps");
    let queue = dir.path().join("queue");
    let queue = queue.to_str().unwrap();
    std::env::set_var("HOME", dir.path());
    std::env::set_var("KF_SP_ROOT", &sps);
    std::env::set_var("KF_ERRLOG", dir.path().join("errors.jsonl"));
    write_sp(&sps, "one", "twin");
    write_sp(&sps, "two", "twin");

    let (_, err, rc) = sp_state(&[]);
    assert_eq!(rc, 2);
    assert!(
        err.contains("falta o slug (ou --listar / --migrar)"),
        "{err}"
    );

    let (out, _, rc) = sp_state(&["twin"]);
    assert_eq!(rc, 0);
    assert!(out.starts_with("SP ambíguo: twin ("), "{out}");

    let (out, _, rc) = sp_state(&["absent"]);
    assert_eq!(rc, 1);
    assert!(out.starts_with("SP não encontrado: absent"), "{out}");

    let path = sps.join("one").join("TODO").join("twin.md");
    let (out, _, rc) = sp_state(&[path.to_str().unwrap()]);
    assert_eq!(rc, 0);
    assert!(
        out.contains("parent: - · dependências: por cumprir missing-dep"),
        "{out}"
    );
    assert!(
        out.contains("spike: incerto · max_requests 15 · antes do plano"),
        "{out}"
    );

    let (out, err, rc) = sp_state(&["--migrar", "--antigo", "/nonexistent-kf", "--root", queue]);
    assert_eq!(
        (out.as_str(), err.as_str(), rc),
        ("sem estado antigo: nada a migrar\n", "", 0)
    );

    let (out, err, rc) = sp_state(&["--listar", "--json", "--root", queue]);
    assert_eq!((err.as_str(), rc), ("", 0), "{out}");
    assert!(out.ends_with('\n'));

    let (out, err, rc) = sp_state(&["twin", "bogus-state", "--root", queue]);
    assert_eq!((out.as_str(), rc), ("", 1), "{err}");
    assert!(!err.is_empty());
}

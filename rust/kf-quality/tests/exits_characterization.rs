#![cfg(test)]
use kf_test::git;
use std::path::{Path, PathBuf};

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kf-quality-exits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(
        dir,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            message,
        ],
    );
}

#[test]
fn ship_tests_guard_exits() {
    use kf_quality::ship_tests_guard::run;
    for (args, message) in [
        (vec!["--repo"], "argument --repo: expected one argument"),
        (vec!["--nope"], "unrecognized arguments: --nope"),
        (vec!["a..b", "c"], "unrecognized arguments: c"),
        (vec![], "the following arguments are required: intervalo"),
    ] {
        let got = run(&strings(&args));
        assert_eq!(
            got,
            (String::new(), format!("error: {message}\n"), 2),
            "{args:?}"
        );
    }
    for range in ["abc", "..b", "a..", "-a..b", "a..-b"] {
        let got = run(&strings(&[range]));
        assert_eq!(
            got,
            ("uso: <base>..<head>\n".to_string(), String::new(), 64),
            "{range}"
        );
    }

    let repo = tmp("guard");
    let at = repo.to_str().unwrap().to_string();
    let guard = |range: &str| run(&strings(&["--repo", &at, range]));
    git(&repo, &["init", "-q", "-b", "main"]);
    commit(&repo, "empty");
    let (_, err, rc) = guard("nope..main");
    assert!(err.starts_with("git falhou: "), "{err}");
    assert_eq!(rc, 4);
    let (out, _, rc) = guard("main..main");
    assert_eq!(out, "sem testes em main: o contrato precisa de testes\n");
    assert_eq!(rc, 3);

    std::fs::create_dir_all(repo.join("tests")).unwrap();
    std::fs::write(repo.join("tests/a.test.js"), "expect(1)\nexpect(2)\n").unwrap();
    std::fs::write(repo.join("tests/b.test.js"), "expect(1)\n").unwrap();
    commit(&repo, "tests");
    git(&repo, &["checkout", "-q", "-b", "weaker"]);
    std::fs::write(repo.join("tests/a.test.js"), "expect(1)\n").unwrap();
    commit(&repo, "weaker");
    let (out, _, rc) = guard("main..weaker");
    assert_eq!(out, "tests/a.test.js: asserts 2 → 1\n");
    assert_eq!(rc, 1);

    std::fs::create_dir_all(repo.join("core/scripts")).unwrap();
    std::fs::write(
        repo.join("core/scripts/testes_aposentados.txt"),
        "tests/a.test.js = 1\n",
    )
    .unwrap();
    commit(&repo, "retired");
    let got = guard("main..weaker");
    assert_eq!(
        got,
        (
            "testes-contrato ok (1 teste(s) alterado(s), 2 no total)\n".to_string(),
            String::new(),
            0
        )
    );
}

#[test]
fn audit_cycle_exits() {
    use kf_quality::auditar::run;
    let dir = tmp("cycle");
    let state = dir.join("state.json");
    let findings = dir.join("findings.json");
    let (state, findings) = (state.to_str().unwrap(), findings.to_str().unwrap());
    let cycle = |args: &[&str]| {
        let mut all = vec!["ciclo"];
        all.extend_from_slice(args);
        run(&strings(&all))
    };
    for (args, message) in [
        (vec![], "the following arguments are required: estado"),
        (vec!["a", "b"], "unrecognized arguments: b"),
        (vec!["a"], "the following arguments are required: --achados"),
        (
            vec!["a", "--achados", "f", "--max", "x"],
            "argument --max: invalid int value: 'x'",
        ),
        (
            vec!["a", "--achados", "f", "--criar-sps"],
            "--criar-sps exige --project",
        ),
    ] {
        let (out, err, rc) = cycle(&args);
        assert!(err.contains(message), "{args:?}: {err}");
        assert_eq!((out.as_str(), rc), ("", 2));
    }
    std::fs::write(findings, "[]").unwrap();
    std::fs::write(state, [0xffu8]).unwrap();
    let (_, err, rc) = cycle(&[state, "--achados", findings]);
    assert_eq!(err, format!("auditar: {state}: ilegível\n"));
    assert_eq!(rc, 1);
    std::fs::write(state, "{").unwrap();
    let (_, err, rc) = cycle(&[state, "--achados", findings]);
    assert!(
        err.starts_with(&format!("auditar: {state}: JSON inválido: ")),
        "{err}"
    );
    assert_eq!(rc, 1);
    std::fs::write(state, "{\"veredicto\": \"ESCALAR\"}").unwrap();
    let (out, _, rc) = cycle(&[state, "--achados", findings]);
    assert_eq!(
        out,
        "ESCALAR (ciclo já terminado; apagar state.json para recomeçar)\n"
    );
    assert_eq!(rc, 2);
    std::fs::remove_file(state).unwrap();
    let (_, err, rc) = cycle(&[state, "--achados", "missing.json"]);
    assert!(!err.is_empty());
    assert_eq!(rc, 1);
    let source = dir.join("source.rs");
    std::fs::write(&source, "x").unwrap();
    let root = dir.to_str().unwrap();
    let (out, _, rc) = cycle(&[
        state,
        "--achados",
        findings,
        "--raiz",
        root,
        "--ficheiros",
        "source.rs",
    ]);
    assert_eq!(
        out,
        "APROVADO (iteração 1/3, 0 bloqueantes)\nRever só: source.rs\n"
    );
    assert_eq!(rc, 0);
}

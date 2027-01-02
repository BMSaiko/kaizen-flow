#![cfg(test)]
use kf_usage::cli::run;

fn call(args: &[&str]) -> (String, String, i32) {
    run(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

#[test]
fn bad_command_lines_are_rc2() {
    let empty = tempfile::tempdir().unwrap();
    let root = empty.path().to_str().unwrap();
    for (args, needle) in [
        (&[][..], "the following arguments are required: cmd\n"),
        (&["nope"], "invalid choice: 'nope'"),
        (&["usage", "--since", "soon"], "invalid --since 'soon'"),
        (
            &["usage", "--days", "0"],
            "--days must be a positive number\n",
        ),
    ] {
        let mut full = args.to_vec();
        if full.first() == Some(&"usage") {
            full.extend(["--repo", root]);
        }
        let (out, err, rc) = call(&full);
        assert_eq!((out.as_str(), rc), ("", 2), "{args:?} {err}");
        assert!(err.contains(needle), "{args:?} {err}");
    }
    let (_, err, rc) = call(&["report", "--week", "x", "--repo", root]);
    assert_eq!(rc, 2, "{err}");
}

#[test]
fn usage_and_report_with_no_records() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path().to_str().unwrap();
    let base = ["--repo", root, "--claude-root", root];
    for extra in [&[][..], &["--days", "3"], &["--since", "2026-01-01"]] {
        let mut args = vec!["usage"];
        args.extend(base);
        args.extend(extra);
        let (out, _, rc) = call(&args);
        assert_eq!((out.as_str(), rc), ("No data.\n", 0), "{extra:?}");
    }
    let mut args = vec!["report", "--week", "2026-W01", "--print"];
    args.extend(base);
    let (out, err, rc) = call(&args);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("2026-W01"), "{out}");

    let mut args = vec!["report", "--week", "2026-W01", "--out", "reports"];
    args.extend(base);
    let (out, err, rc) = call(&args);
    assert_eq!(rc, 0, "{err}");
    let file = repo.path().join("reports/2026-W01.md");
    assert_eq!(out, format!("{}\n", file.display()));
    assert!(file.exists());

    std::fs::write(repo.path().join("blocked"), "").unwrap();
    let mut args = vec!["report", "--week", "2026-W01", "--out", "blocked"];
    args.extend(base);
    let (out, err, rc) = call(&args);
    assert_eq!((out.as_str(), rc), ("", 1), "{err}");
    assert!(err.starts_with("cannot write "), "{err}");
}

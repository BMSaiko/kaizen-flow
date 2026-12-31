#![cfg(test)]
#![cfg(unix)]
use std::path::{Path, PathBuf};

fn commit(repo: &Path, message: &str) {
    kf_test::git(repo, &["-c", "core.hooksPath=/dev/null", "add", "-A"]);
    kf_test::git(
        repo,
        &["-c", "core.hooksPath=/dev/null", "commit", "-qm", message],
    );
}

fn repo(root: &Path, name: &str, config: &str) -> PathBuf {
    let repo = root.join(name);
    std::fs::create_dir_all(&repo).unwrap();
    kf_test::git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("kaizen.config.json"), config).unwrap();
    commit(&repo, "seed");
    repo
}

fn gate(args: &[&str]) -> String {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let cache = std::env::temp_dir().join(format!("kf-gate-exits-{}", std::process::id()));
    let (out, err, rc) = kf_guard::gate::run_with_cache(&args, &cache);
    format!("rc={rc} out={out:?} err={err:?}\n")
}

fn full(repo: &Path) -> String {
    let dir = repo.to_str().unwrap();
    let head = kf_test::git(repo, &["rev-parse", "HEAD"]);
    gate(&["--full", "--repo", dir]).replace(head.trim(), "HEAD_SHA")
}

#[test]
fn gate_keeps_its_recorded_exits() {
    let root = kf_test::scratch("kf-guard-gate-exits");
    let ok = "{\"gate\":{\"full\":[\"true\"]}}";
    let mut actual = gate(&[]);
    actual += &gate(&["--full", "--repo", "/nonexistent-kf"]);

    actual += &full(&repo(&root, "sealed", ok));
    actual += &full(&repo(&root, "empty", "{}"));

    let dirty = repo(&root, "dirty", ok);
    std::fs::write(dirty.join("kaizen.config.json"), format!("{ok}\n")).unwrap();
    actual += &full(&dirty);

    let unfetchable = repo(&root, "unfetchable", ok);
    kf_test::git(
        &unfetchable,
        &["remote", "add", "origin", "/nonexistent-kf"],
    );
    actual += &full(&unfetchable);

    let origin = repo(&root, "origin", ok);
    let behind = root.join("behind");
    kf_test::git(&root, &["clone", "-q", origin.to_str().unwrap(), "behind"]);
    std::fs::write(origin.join("later.txt"), "x").unwrap();
    commit(&origin, "later");
    actual += &full(&behind);

    let actual = actual.replace(root.to_str().unwrap(), "ROOT");
    if std::env::var_os("KF_BLESS").is_some() {
        std::fs::write("tests/golden/gate.txt", &actual).unwrap();
    }
    let recorded = std::fs::read_to_string("tests/golden/gate.txt").unwrap();
    assert_eq!(actual, recorded);
}

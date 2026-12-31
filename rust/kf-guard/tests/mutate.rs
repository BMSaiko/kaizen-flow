#![cfg(test)]
use kf_guard::mutate::{apply, enumerate, mutate, parse_escopo, resolve_files, Verdict};
use kf_sp::sp_gates::RunGate;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn fixture() -> tempfile_dir::Dir {
    let d = tempfile_dir::Dir::new();
    std::fs::write(
        d.path().join("calc.sh"),
        "#!/bin/sh\nadd() { echo $(( $1 + $2 )); }\nadd \"$@\"\n",
    )
    .unwrap();
    git(d.path(), &["init", "-q"]);
    git(d.path(), &["add", "."]);
    d
}

mod tempfile_dir {
    use std::path::{Path, PathBuf};
    pub(crate) struct Dir(PathBuf);
    impl Dir {
        pub(crate) fn new() -> Dir {
            let p = std::env::temp_dir().join(format!(
                "kf-mutate-fixture-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn gate(cmd: &str) -> RunGate {
    RunGate::new(cmd, ".", 30)
}

#[test]
fn weak_gate_survives_and_good_gate_kills() {
    let d = fixture();
    let files = resolve_files(d.path(), &["calc.sh".to_string()]).unwrap();
    let weak = mutate(
        d.path(),
        &[gate("true")],
        &files,
        Duration::from_secs(60),
        10,
    )
    .unwrap();
    assert!(weak.weak());
    assert!(!weak.survivors().is_empty());
    let good = mutate(
        d.path(),
        &[gate("test \"$(sh calc.sh 2 3)\" = 5")],
        &files,
        Duration::from_secs(60),
        10,
    )
    .unwrap();
    assert!(!good.weak());
    assert!(good.kills_of(0) >= 1);
    assert!(good
        .results
        .iter()
        .all(|(_, v)| matches!(v, Verdict::Killed(0))));
}

#[test]
fn red_baseline_is_an_error_not_a_good_gate() {
    let d = fixture();
    let files = vec!["calc.sh".to_string()];
    let err = mutate(
        d.path(),
        &[gate("false")],
        &files,
        Duration::from_secs(60),
        10,
    )
    .unwrap_err();
    assert!(err.contains("baseline"));
}

#[test]
fn checkout_is_never_mutated() {
    let d = fixture();
    let before = std::fs::read_to_string(d.path().join("calc.sh")).unwrap();
    let files = vec!["calc.sh".to_string()];
    let _ = mutate(
        d.path(),
        &[gate("true")],
        &files,
        Duration::from_secs(60),
        10,
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(d.path().join("calc.sh")).unwrap(),
        before
    );
}

#[test]
fn zero_budget_gives_error_when_nothing_ran() {
    let d = fixture();
    let files = vec!["calc.sh".to_string()];
    assert!(mutate(
        d.path(),
        &[gate("true")],
        &files,
        Duration::from_secs(0),
        10
    )
    .is_err());
}

#[test]
fn escopo_parsing_and_missing_scope() {
    assert_eq!(
        parse_escopo("---\nescopo: a.rs, b.rs\n---\n"),
        vec!["a.rs", "b.rs"]
    );
    assert_eq!(
        parse_escopo("---\nescopo:\n  - a.rs\n  - src/\nslug: x\n---\n"),
        vec!["a.rs", "src/"]
    );
    assert!(parse_escopo("---\nslug: x\n---\n").is_empty());
}

#[test]
fn enumerate_and_apply_round_trip() {
    let src = "a = b + c\n// x == y\nif t == u {}\n";
    let ms = enumerate("f", src);
    assert_eq!(ms.len(), 2);
    let out = apply(src, &ms[0]).unwrap();
    assert!(out.contains("b - c"));
    assert!(out.ends_with('\n'));
}

#[test]
fn concurrent_mutations_do_not_share_a_temp_copy() {
    let handles: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn(|| {
                let d = fixture();
                let files = vec!["calc.sh".to_string()];
                let gates = vec![gate("sh calc.sh 2 3 | grep -qx 5")];
                let report = mutate(d.path(), &gates, &files, Duration::from_secs(60), 10).unwrap();
                (report.survivors().len(), report.kills_of(0))
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert!(results.iter().all(|r| *r == results[0]), "{results:?}");
    assert!(results[0].1 > 0, "{results:?}");
}

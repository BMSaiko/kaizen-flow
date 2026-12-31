#![cfg(test)]
use kf_parity::run_cli;
use std::path::Path;

fn check(text: &str) -> (String, String, i32) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("matrix.md");
    std::fs::write(&file, text).unwrap();
    run_cli(&["--matrix".into(), file.to_string_lossy().into_owned()])
}

const HEAD: &str = "| Fluxo | claude | pi | Causa |\n|---|---|---|---|\n";

#[test]
fn a_missing_flow_blamed_on_hooks_fails() {
    let (out, _, rc) = check(&format!(
        "{HEAD}| `resume` | ok | falta | `Stop` hook não corre |\n"
    ));
    assert_eq!(rc, 1);
    assert!(out.contains("resume"), "{out}");
}

#[test]
fn partial_flows_and_other_causes_pass() {
    let rows = "| `a` | ok | parcial | sem hooks |\n| `b` | ok | falta | sem script |\n";
    assert_eq!(check(&format!("{HEAD}{rows}")).2, 0);
}

#[test]
fn a_file_without_a_matrix_is_an_error() {
    assert_eq!(check("# nothing\n").2, 2);
}

#[test]
fn the_repo_matrix_has_no_flow_missing_because_of_hooks() {
    let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/pi-paridade.md");
    let (out, err, rc) = run_cli(&["--matrix".into(), doc.to_string_lossy().into_owned()]);
    assert_eq!(rc, 0, "{out}{err}");
}

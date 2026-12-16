//! Porte de `test_entrypoint_script` de `test_parity`: o entrypoint (`kf parity`) corre o caso e sai 0.

use std::fs;
use std::process::Command;

const PY: &str = "py";

#[test]
fn parity_entrypoint_script() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("c.json");
    fs::write(&f, r#"{"name": "m", "args": []}"#).unwrap();
    let x = tmp.path().join(format!("x.{PY}"));
    fs::write(&x, "print(1)").unwrap();
    let py = format!("python3 {}", x.display());
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args([
            "parity",
            "--py",
            &py,
            "--rs",
            &py,
            f.to_string_lossy().as_ref(),
        ])
        .output()
        .expect("executar kf parity");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("OK"),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

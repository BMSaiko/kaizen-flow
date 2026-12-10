use kf_vault::cmd::avisos_hook::{depositar, recolher_em};
use std::path::{Path, PathBuf};
use std::process::Command;

fn scripts_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../core/scripts")
        .canonicalize()
        .unwrap()
}

fn run_python(code: &str) {
    let status = Command::new("python3")
        .env("PYTHONPATH", scripts_dir())
        .args(["-c", code])
        .output()
        .expect("python3 disponível");
    assert!(
        status.status.success(),
        "python falhou: {}",
        String::from_utf8_lossy(&status.stderr)
    );
}

fn dir_tempo(sufixo: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kf-avisos-cruzado-{}-{sufixo}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn python_escreve_rust_le() {
    let dir = dir_tempo("py");
    let root = dir.join("caixa");
    run_python(
        &format!(
            "from pathlib import Path\n\
             import avisos_caixa as ac\n\
             root = Path({root:?})\n\
             ac.depositar(\"wB:p1\", \"um\\naviso\", root=root)\n\
             ac.depositar(\"wB:p1\", \"dois\", root=root)\n"
        ),
    );
    assert_eq!(
        recolher_em(Some("wB:p1"), Some(&root)),
        vec!["um aviso".to_string(), "dois".to_string()]
    );
    assert!(recolher_em(Some("wB:p1"), Some(&root)).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn rust_escreve_python_le() {
    let dir = dir_tempo("rs");
    let root = dir.join("caixa");
    depositar("wB:p1", "um\naviso", Some(&root));
    depositar("wB:p1", "dois", Some(&root));
    run_python(
        &format!(
            "from pathlib import Path\n\
             import avisos_caixa as ac\n\
             root = Path({root:?})\n\
             assert ac.recolher(\"wB:p1\", root=root) == [\"um aviso\", \"dois\"]\n\
             assert ac.recolher(\"wB:p1\", root=root) == []\n"
        ),
    );
    std::fs::remove_dir_all(&dir).ok();
}

use std::path::{Path, PathBuf};
use std::process::Command;

const PY: &str = "py";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn no_py_refs() {
    let root = root();
    let ls = Command::new("git")
        .args(["ls-files"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(ls.status.success(), "git ls-files falhou");
    let rx = regex::Regex::new(&format!(r"\.{PY}\b")).unwrap();
    let mut offenders: Vec<String> = Vec::new();
    for caminho in String::from_utf8_lossy(&ls.stdout).lines() {
        let bytes = match std::fs::read(root.join(caminho)) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let texto = match String::from_utf8(bytes) {
            Ok(t) => t,
            Err(_) => continue,
        };
        if rx.is_match(&texto) {
            offenders.push(caminho.to_string());
        }
    }
    assert!(
        offenders.is_empty(),
        "{} ficheiros ainda tem refs .{PY}:\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}

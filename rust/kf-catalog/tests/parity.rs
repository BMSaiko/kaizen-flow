use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap()
}

fn python() -> String {
    for name in ["python3", "python"] {
        if Command::new(name)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return name.to_string();
        }
    }
    panic!("python not found");
}

fn py(args: &[&str]) -> (String, i32) {
    let root = repo_root();
    let out = Command::new(python())
        .arg(root.join("catalog/kf_catalogo.py"))
        .args(args)
        .arg("--root")
        .arg(&root)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code().unwrap(),
    )
}

fn rs(args: &[&str]) -> (String, i32) {
    let root = repo_root();
    let mut full: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    full.push("--root".into());
    full.push(root.to_string_lossy().into_owned());
    let (out, _, rc) = kf_catalog::run(&full);
    (out, rc)
}

#[test]
fn catalog_no_run_json_matches_python() {
    assert_eq!(
        rs(&["report", "--no-run", "--json"]),
        py(&["report", "--no-run", "--json"])
    );
}

#[test]
fn catalog_no_run_text_matches_python() {
    assert_eq!(rs(&["--no-run"]), py(&["report", "--no-run"]));
}

#[test]
fn catalog_check_matches_python_and_is_green() {
    let rust = rs(&["--check"]);
    assert_eq!(rust, py(&["--check"]));
    assert_eq!(rust.1, 0);
}

#[test]
fn catalog_render_leaves_generated_markdown_untouched() {
    let root = repo_root();
    let dir = tempfile::tempdir().unwrap();
    let docs = dir.path().join("docs");
    std::fs::create_dir(&docs).unwrap();
    std::fs::copy(root.join("docs/catalogo.json"), docs.join("catalogo.json")).unwrap();
    let args: Vec<String> = vec![
        "render".into(),
        "--file".into(),
        docs.join("catalogo.json").to_string_lossy().into_owned(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
    ];
    let (out, err, rc) = kf_catalog::run(&args);
    assert_eq!(rc, 0, "{out}{err}");
    for name in ["edge-cases.md", "use-cases.md"] {
        assert_eq!(
            std::fs::read(docs.join(name)).unwrap(),
            std::fs::read(root.join("docs").join(name)).unwrap()
        );
    }
}

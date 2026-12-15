use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn base(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-splist-parity-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn write_sp(
    root: &Path,
    folder: &str,
    slug: &str,
    parent: &str,
    depends: &str,
    kind: &str,
    status: &str,
) {
    let dir = root.join("proj").join(folder);
    fs::create_dir_all(&dir).unwrap();
    let mut fm = vec![
        format!(
            "status: {}",
            if status.is_empty() { folder } else { status }
        ),
        format!("slug: {slug}"),
        "project: proj".to_string(),
        "priority: P2".to_string(),
        "created: 2026-10-20".to_string(),
    ];
    if !parent.is_empty() {
        fm.push(format!("parent: {parent}"));
    }
    if !depends.is_empty() {
        fm.push(format!("depends_on: [{depends}]"));
    }
    if !kind.is_empty() {
        fm.push(format!("kind: {kind}"));
    }
    fs::write(
        dir.join(format!("{slug}-2026-10-20.md")),
        format!("---\n{}\n---\n# x\n", fm.join("\n")),
    )
    .unwrap();
}

fn tree(root: &Path, neto: &str, filho: &str, mae: &str) {
    write_sp(root, mae, "mae", "", "", "program", "");
    write_sp(root, filho, "filho", "mae", "", "", "");
    write_sp(root, neto, "neto", "filho", "filho", "", "");
}

fn closed(root: &Path, repo: &Path, slug: &str) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env("KF_SP_ROOT", root)
        .args(["sp-list", "--root"])
        .arg(root)
        .arg("--repo")
        .arg(repo)
        .args(["--tree-closed", slug])
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn setup(name: &str) -> (PathBuf, PathBuf) {
    let b = base(name);
    let repo = b.join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join("COMMIT_x.md"), "## Mensagem\n").unwrap();
    (b.join("vault"), repo)
}

#[test]
fn tree_closed_from_any_node() {
    let (root, repo) = setup("any");
    tree(&root, "Done", "Done", "Done");
    for slug in ["mae", "filho", "neto"] {
        let (rc, out) = closed(&root, &repo, slug);
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("ÁRVORE FECHADA"), "{out}");
    }
}

#[test]
fn tree_closed_open_child_blocks() {
    let (root, repo) = setup("child");
    tree(&root, "Done", "Doing", "Done");
    let (rc, out) = closed(&root, &repo, "neto");
    assert_eq!(rc, 1);
    assert!(out.contains("filho"), "{out}");
}

#[test]
fn tree_closed_open_grandchild_blocks() {
    let (root, repo) = setup("grand");
    tree(&root, "TODO", "Done", "Done");
    let (rc, out) = closed(&root, &repo, "mae");
    assert_eq!(rc, 1);
    assert!(out.contains("neto"), "{out}");
}

#[test]
fn tree_closed_status_folder_mismatch_blocks() {
    let (root, repo) = setup("mismatch");
    write_sp(&root, "Done", "mae", "", "", "program", "Doing");
    let (rc, out) = closed(&root, &repo, "mae");
    assert_eq!(rc, 1);
    assert!(out.contains("status≠pasta"), "{out}");
}

#[test]
fn tree_closed_missing_commit_md_blocks() {
    let (root, repo) = setup("commit");
    tree(&root, "Done", "Done", "Done");
    fs::remove_file(repo.join("COMMIT_x.md")).unwrap();
    let (rc, out) = closed(&root, &repo, "mae");
    assert_eq!(rc, 1);
    assert!(out.contains("COMMIT_"), "{out}");
}

#[test]
fn tree_closed_unknown_slug() {
    let (root, repo) = setup("unknown");
    tree(&root, "Done", "Done", "Done");
    let (rc, _) = closed(&root, &repo, "nada");
    assert_eq!(rc, 2);
}

fn run_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env_remove("KF_ROOT")
        .env_remove("KF_WT_REDIRECT")
        .env("KF_SP_ROOT", dir.join("central"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn default_root_is_the_central_folder() {
    let b = base("config");
    let ok = Command::new("git")
        .arg("-C")
        .arg(&b)
        .arg("init")
        .arg("-q")
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let central = b.join("central/p/TODO");
    fs::create_dir_all(&central).unwrap();
    fs::write(
        central.join("meu-sp-2026-10-20.md"),
        "---\nstatus: TODO\nslug: meu-sp\nproject: p\npriority: P2\ncreated: 2026-10-20\n---\n# x\n",
    )
    .unwrap();
    let local = b.join("knowledge/projects/kaizen/p/sp/TODO");
    fs::create_dir_all(&local).unwrap();
    fs::write(
        local.join("so-local-2026-10-20.md"),
        "---\nstatus: TODO\nslug: so-local\nproject: p\npriority: P2\ncreated: 2026-10-20\n---\n# x\n",
    )
    .unwrap();
    let alt = b.join("a/b/p/sp/TODO");
    fs::create_dir_all(&alt).unwrap();
    fs::write(
        alt.join("outro-2026-10-20.md"),
        "---\nstatus: TODO\nslug: outro\nproject: p\npriority: P2\ncreated: 2026-10-20\n---\n# x\n",
    )
    .unwrap();
    fs::write(b.join("kaizen.config.json"), r#"{"spRoot":"a/b"}"#).unwrap();
    let out = run_in(&b, &["sp-list", "--sem-envelhecer"]);
    assert!(out.contains("meu-sp") && !out.contains("so-local"), "{out}");
    assert!(!out.contains("outro"), "{out}");
}

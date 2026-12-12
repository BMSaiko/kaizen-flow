use kf_sp::encadeamento::run;
use std::path::{Path, PathBuf};

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kf-chain-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for s in ["TODO", "Doing", "Done"] {
        std::fs::create_dir_all(d.join("proj").join("sp").join(s)).unwrap();
    }
    d
}

fn put(root: &Path, status: &str, slug: &str, parent: &str, deps: &str) {
    let parent_line = if parent.is_empty() {
        String::new()
    } else {
        format!("parent: {parent}\n")
    };
    let kind_line = if slug == "prog" {
        "kind: program\n"
    } else {
        ""
    };
    let text = format!(
        "---\nstatus: {status}\npriority: P3\nupdated: 2026-12-10\nproject: proj\nslug: {slug}\n{kind_line}{parent_line}depends_on: [{deps}]\n---\n# {slug}\n"
    );
    std::fs::write(
        root.join("proj")
            .join("sp")
            .join(status)
            .join(format!("{slug}.md")),
        text,
    )
    .unwrap();
}

fn close(root: &Path, slug: &str) -> (String, String, i32) {
    run(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--slug".into(),
        slug.into(),
    ])
}

fn at(root: &Path, status: &str, slug: &str) -> bool {
    root.join("proj")
        .join("sp")
        .join(status)
        .join(format!("{slug}.md"))
        .exists()
}

fn move_to_done(root: &Path, slug: &str) {
    let from = root.join("proj/sp/Doing").join(format!("{slug}.md"));
    let text = std::fs::read_to_string(&from)
        .unwrap()
        .replace("status: Doing", "status: Done");
    std::fs::write(root.join("proj/sp/Done").join(format!("{slug}.md")), text).unwrap();
    std::fs::remove_file(from).unwrap();
}

#[test]
fn uc_037_chain_launches_next_child_then_closes_parent() {
    let r = root("chain");
    put(&r, "Doing", "prog", "", "");
    put(&r, "Done", "a", "prog", "");
    put(&r, "TODO", "b", "prog", "a");
    put(&r, "TODO", "c", "prog", "b");

    let (out, _, rc) = close(&r, "a");
    assert_eq!(rc, 0);
    assert!(out.contains("PRÓXIMO: b → Doing"), "{out}");
    assert!(at(&r, "Doing", "b") && !at(&r, "TODO", "b") && at(&r, "TODO", "c"));
    assert!(std::fs::read_to_string(r.join("proj/sp/Doing/b.md"))
        .unwrap()
        .contains("status: Doing"));

    let (dup, _, _) = close(&r, "a");
    assert!(!dup.contains("PRÓXIMO: b → Doing"), "{dup}");
    assert!(at(&r, "Doing", "b"));

    move_to_done(&r, "b");
    let (out, _, rc) = close(&r, "b");
    assert_eq!(rc, 0);
    assert!(out.contains("PRÓXIMO: c → Doing"), "{out}");
    assert!(at(&r, "Doing", "c"));

    move_to_done(&r, "c");
    let (out, _, rc) = close(&r, "c");
    assert_eq!(rc, 0);
    assert!(out.contains("FECHAR MÃE: prog"), "{out}");
    let _ = std::fs::remove_dir_all(r);
}

#[test]
fn uc_037_reports_cycles_unknown_dependencies_and_missing_slug() {
    let r = root("cycle");
    put(&r, "Doing", "prog", "", "");
    put(&r, "Done", "a", "prog", "");
    put(&r, "TODO", "x", "prog", "y");
    put(&r, "TODO", "y", "prog", "x");
    put(&r, "TODO", "z", "prog", "ghost");
    let (out, _, rc) = close(&r, "a");
    assert_eq!(rc, 0);
    assert!(out.contains("aviso:") && out.contains("ghost"), "{out}");
    assert!(
        out.to_lowercase().contains("ciclo") || out.contains("cycle"),
        "{out}"
    );
    assert!(at(&r, "TODO", "x") && at(&r, "TODO", "z"));
    let (_, err, rc) = close(&r, "nope");
    assert_eq!(rc, 1);
    assert!(err.contains("não encontrado"));
    let _ = std::fs::remove_dir_all(r);
}

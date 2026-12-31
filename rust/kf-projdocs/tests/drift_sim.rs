#![cfg(test)]
use kf_projdocs::check::{check, Options, Severity};
use kf_projdocs::spec::Nivel;
use std::path::Path;

const MAP_HEAD: &str = "# Feature map\n\n| Feature | Status | Code | Tests | API | Data | Events | SP |\n|---|---|---|---|---|---|---|---|\n";

fn write(root: &Path, rel: &str, body: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn opts(nivel: Nivel, doc: &str) -> Options {
    Options {
        nivel: Some(nivel),
        changed: Some("HEAD".into()),
        only: Some(doc.into()),
        ..Options::default()
    }
}

#[test]
fn simulated_pr_module_drift_fails_completo_and_warns_padrao() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    write(r, "Cargo.toml", "[package]\nname = \"x\"\n");
    write(r, "src/login.rs", "fn a() {}\n");
    write(
        r,
        "docs/feature-map.md",
        &format!("{MAP_HEAD}| Login | done | `src/login.rs` | - | - | - | - | a |\n"),
    );
    git(r, &["init", "-q"]);
    git(r, &["add", "-A"]);
    git(r, &["commit", "-q", "-m", "base"]);
    write(r, "src/newmod.rs", "fn b() {}\n");

    let rep = check(r, &opts(Nivel::Completo, "feature-map")).unwrap();
    let drift: Vec<&str> = rep
        .findings
        .iter()
        .filter(|f| f.kind.name() == "drift")
        .map(|f| f.evidence.as_str())
        .collect();
    assert!(
        drift
            .iter()
            .any(|e| e.contains("src/newmod.rs") && e.contains("no feature-map row")),
        "{drift:?}"
    );
    assert!(
        rep.findings
            .iter()
            .filter(|f| f.kind.name() == "drift")
            .all(|f| f.severity == Severity::Error),
        "deriva no completo tem de ser erro"
    );
    assert_eq!(rep.errors(), 1, "{:?}", rep.findings);

    let rep2 = check(r, &opts(Nivel::Padrao, "feature-map")).unwrap();
    assert!(
        rep2.findings.iter().any(|f| f.kind.name() == "drift"
            && f.severity == Severity::Warn
            && f.evidence.contains("src/newmod.rs")),
        "{:?}",
        rep2.findings
    );
    assert_eq!(rep2.errors(), 0, "{:?}", rep2.findings);
}

#[test]
fn new_dependency_without_adr_warns_only_at_completo() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    write(
        r,
        "Cargo.toml",
        "[package]\nname = \"x\"\n\n[dependencies]\nbase_dep = \"1.0\"\n",
    );
    write(
        r,
        "docs/adr/README.md",
        "# ADR\n\n## Template\nmodel\n\n## 0001 Stack\nx\n\n## Status\naccepted\n\n## Review trigger\ny\n",
    );
    git(r, &["init", "-q"]);
    git(r, &["add", "-A"]);
    git(r, &["commit", "-q", "-m", "base"]);
    write(
        r,
        "Cargo.toml",
        "[package]\nname = \"x\"\n\n[dependencies]\nbase_dep = \"1.0\"\nnewdep = \"2.0\"\n",
    );

    let rep = check(r, &opts(Nivel::Completo, "adr")).unwrap();
    let dep: Vec<&str> = rep
        .findings
        .iter()
        .filter(|f| f.kind.name() == "dep-no-adr")
        .map(|f| f.evidence.as_str())
        .collect();
    assert_eq!(dep.len(), 1, "{dep:?}");
    assert!(dep[0].contains("newdep"), "{dep:?}");
    assert!(rep
        .findings
        .iter()
        .all(|f| f.kind.name() != "dep-no-adr" || f.severity == Severity::Warn));

    let rep2 = check(r, &opts(Nivel::Padrao, "adr")).unwrap();
    assert!(
        !rep2.findings.iter().any(|f| f.kind.name() == "dep-no-adr"),
        "padrao não corre o check de deps: {:?}",
        rep2.findings
    );

    write(
        r,
        "docs/adr/0002-newdep.md",
        "# 0002 newdep\n\nAdoptamos newdep para X.\n",
    );
    let rep3 = check(r, &opts(Nivel::Completo, "adr")).unwrap();
    assert!(
        !rep3.findings.iter().any(|f| f.kind.name() == "dep-no-adr"),
        "ADR que cita a dependência tem de silenciar o aviso: {:?}",
        rep3.findings
    );
}

#[test]
fn new_node_and_python_dependencies_are_detected() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    write(
        r,
        "package.json",
        "{\"name\":\"x\",\"dependencies\":{\"left-pad\":\"1.0.0\"}}",
    );
    write(
        r,
        "pyproject.toml",
        "[project]\nname = \"x\"\ndependencies = [\"requests>=2.0\"]\n",
    );
    write(
        r,
        "docs/adr/README.md",
        "# ADR\n\n## Template\nmodel\n\n## 0001 Stack\nx\n\n## Status\naccepted\n\n## Review trigger\ny\n",
    );
    git(r, &["init", "-q"]);
    git(r, &["add", "-A"]);
    git(r, &["commit", "-q", "-m", "base"]);
    write(
        r,
        "package.json",
        "{\"name\":\"x\",\"dependencies\":{\"left-pad\":\"1.0.0\",\"right-pad\":\"2.0.0\"}}",
    );
    write(
        r,
        "pyproject.toml",
        "[project]\nname = \"x\"\ndependencies = [\"requests>=2.0\", \"flask\"]\n\n[project.optional-dependencies]\ndev = [\"pytest\"]\n",
    );

    let rep = check(r, &opts(Nivel::Completo, "adr")).unwrap();
    let dep: Vec<String> = rep
        .findings
        .iter()
        .filter(|f| f.kind.name() == "dep-no-adr")
        .map(|f| f.evidence.clone())
        .collect();
    assert!(dep.iter().any(|e| e.contains("right-pad")), "{dep:?}");
    assert!(dep.iter().any(|e| e.contains("flask")), "{dep:?}");
    assert!(dep.iter().any(|e| e.contains("pytest")), "{dep:?}");
    assert!(!dep.iter().any(|e| e.contains("left-pad")), "{dep:?}");
    assert!(!dep.iter().any(|e| e.contains("requests")), "{dep:?}");
}

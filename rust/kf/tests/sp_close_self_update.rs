#![cfg(test)]
use std::fs;
use std::path::Path;
use std::process::Command;

fn kf(base: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .args(args)
        .current_dir(base)
        .env("KAIZEN_FLOW_REPO", base.join("clone"))
        .env("SB_CODE_ROOT", base.join("code"))
        .env("KF_SP_ROOT", base.join("sps"))
        .env("XDG_CACHE_HOME", base.join("cache"))
        .env("HOME", base)
        .env_remove("KAIZEN_SLUG")
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn close(base: &Path, project: &str, extra: &[&str]) -> String {
    let doing = base.join("sps").join(project).join("Doing");
    fs::create_dir_all(&doing).unwrap();
    let slug = format!("{project}-story");
    fs::write(
        doing.join(format!("{slug}.md")),
        format!("---\nstatus: Doing\nupdated: 2026-01-01T00:00:00Z\nslug: {slug}\nproject: {project}\ngates:\n  - cmd: true\n    cwd: .\n---\n# x\n\n## Cortes\n- nenhum: test\n\n## Docs\nDocs: skip — test\n\n## Prova de done\nok\n\n## Reflect\nReflect fazer: sem patch.\n"),
    )
    .unwrap();
    for args in [
        &["done", "--fase", "fazer", "--evidencia", "test"][..],
        &[
            "evidencia",
            "--fase",
            "verificar",
            "--cmd",
            "true",
            "--rc",
            "0",
            "--ref",
            "test",
        ][..],
        &["passo", "ship/commit"][..],
        &["fim"][..],
    ] {
        let mut full = vec!["sp-journal"];
        full.extend(args);
        full.extend(["--slug", slug.as_str()]);
        kf(base, &full);
    }
    let mut args = vec!["sp-fechar", slug.as_str(), "--sem-budget", "--sem-commit"];
    args.extend(extra);
    kf(base, &args)
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("clone");
    fs::create_dir_all(&clone).unwrap();
    let commit = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "x",
    ];
    for args in [&["init", "-q", "-b", "side"][..], &commit[..]] {
        let done = Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(args)
            .status();
        assert!(done.unwrap().success());
    }
    tmp
}

#[test]
fn closing_a_kaizen_flow_story_updates_the_installed_kf() {
    let tmp = fixture();
    let out = close(tmp.path(), "kaizen-flow", &[]);
    assert!(out.contains("Done"), "{out}");
    assert!(out.contains("not main; install skipped"), "{out}");
}

#[test]
fn closing_another_project_or_checking_does_not_update() {
    let tmp = fixture();
    let other = close(tmp.path(), "demo", &[]);
    assert!(other.contains("Done"), "{other}");
    assert!(!other.contains("self-update"), "{other}");
    let check = close(tmp.path(), "kaizen-flow", &["--check"]);
    assert!(!check.contains("self-update"), "{check}");
}

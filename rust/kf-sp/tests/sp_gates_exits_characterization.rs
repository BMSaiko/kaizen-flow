#![cfg(test)]
use kf_sp::sp_gates::*;
use std::path::PathBuf;

fn call(args: &[&str], dir: &std::path::Path) -> (String, String, i32) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    run_in(&args, &[dir.to_path_buf()], &dir.join("cache.json"))
}

fn tmp(name: &str) -> PathBuf {
    let d = kf_test::scratch(&format!("kf-sp-gates-exits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn argument_errors_and_help_exit_before_any_gate() {
    let d = tmp("args");
    let (out, err, rc) = call(&["--help"], &d);
    assert_eq!((out.as_str(), err.as_str(), rc), (USAGE, "", 0));
    let (out, err, rc) = call(&["--nope"], &d);
    assert_eq!((out.as_str(), rc), ("", 2));
    assert!(err.starts_with(USAGE) && err.contains("kf sp-gates: error: "));
    let (_, err, rc) = call(&["--timeout", "abc", "x.md"], &d);
    assert_eq!(rc, 2);
    assert_eq!(
        err,
        format!("{USAGE}kf sp-gates: error: argument --timeout: invalid int value: 'abc'\n")
    );
}

#[test]
fn profile_and_suggestion_modes_do_not_need_a_sp() {
    let d = tmp("modes");
    let repo = d.to_string_lossy().to_string();
    let (out, err, rc) = call(&["--perfil", &repo], &d);
    assert_eq!((err.as_str(), rc), ("", 0));
    assert!(out.ends_with('\n'));
    let (out, err, rc) = call(&["--sugerir", &repo], &d);
    assert_eq!((out.as_str(), rc), ("", 1));
    assert_eq!(err, "tipo de repo desconhecido: declarar os gates à mão\n");
    std::fs::write(d.join("Cargo.toml"), "").unwrap();
    let (out, err, rc) = call(&["--sugerir", &repo], &d);
    assert_eq!(
        (out, err, rc),
        (format!("{}\n", suggestion(&d)), String::new(), 0)
    );
}

#[test]
fn unreadable_and_gateless_sp_report_why() {
    let d = tmp("read");
    let missing = d.join("absent.md").to_string_lossy().to_string();
    let (_, err, rc) = call(&[&missing], &d);
    assert_eq!(
        (err, rc),
        (
            format!("{missing}: erro de leitura (FileNotFoundError)\n"),
            2
        )
    );
    let dir = d.join("folder.md");
    std::fs::create_dir(&dir).unwrap();
    let dir = dir.to_string_lossy().to_string();
    let (_, err, rc) = call(&[&dir], &d);
    assert_eq!(rc, 2);
    assert!(err.starts_with(&format!("{dir}: erro de leitura (")));
    let empty = d.join("empty.md");
    std::fs::write(&empty, "---\nslug: x\n---\n").unwrap();
    let (out, err, rc) = call(&[&empty.to_string_lossy()], &d);
    assert_eq!(
        (out.as_str(), err.as_str(), rc),
        ("sem gates declarados no SP\n", "", 0)
    );
}

#[test]
fn relative_cwd_without_a_repo_warns_and_full_reruns() {
    let d = tmp("cwd");
    let sp = d.join("sp.md");
    std::fs::write(&sp, "---\ngates:\n  - cmd: true\n    timeout: 30\n---\n").unwrap();
    let (_, err, rc) = call(&["--full", &sp.to_string_lossy()], &d);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("warning: no repo found for this SP, running gates in "));
}

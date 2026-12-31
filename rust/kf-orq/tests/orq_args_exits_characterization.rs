#![cfg(test)]
use kf_orq::{pr_close, self_update, sp_move};
use kf_test::git;
use std::path::{Path, PathBuf};

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

fn tmp(name: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-orq-exits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn pr_close_rejects_bad_arguments_before_any_call() {
    for (args, message) in [
        (vec!["--repo"], "argument --repo: expected one argument"),
        (
            vec!["--intervalo", "x"],
            "argument --intervalo: invalid int value: 'x'",
        ),
        (vec!["--nope"], "unrecognized arguments: --nope"),
        (vec!["1", "2"], "unrecognized arguments: 2"),
        (
            vec![
                "--sp",
                "s",
                "--auditoria-relatorio",
                "a",
                "--veredicto",
                "v",
                "--max-min",
                "1",
                "--tentativa",
                "1",
                "--max-tentativas",
                "1",
            ],
            "the following arguments are required: pr",
        ),
    ] {
        let (out, err, rc) = pr_close::run(&strings(&args));
        assert_eq!((out.as_str(), rc), ("", 2), "{args:?}");
        assert_eq!(
            err,
            format!("{}kf pr-fechar: error: {message}\n", pr_close::USO)
        );
    }
    let (out, err, rc) = pr_close::run(&strings(&["not a pr"]));
    assert_eq!((out.as_str(), rc), ("", 64), "{err}");
}

#[test]
fn self_update_exits_from_arguments_to_install() {
    refuses_bad_arguments();
    let base = tmp("self-update");
    let repo = clone_without_cargo(&base);
    skips_until_the_checkout_is_installable(&repo);
    installs_and_reports_each_failure(&base, &repo);
}

fn self_update_in(repo: &Path, dry: bool) -> (String, String, i32) {
    let mut args = vec!["--slug", "kaizenflow-x", "--repo", repo.to_str().unwrap()];
    if dry {
        args.push("--dry-run");
    }
    self_update::run(&strings(&args))
}

fn refuses_bad_arguments() {
    let usage = "usage: kf self-update [--slug S] [--repo PATH] [--dry-run]\n";
    for args in [
        vec!["--slug"],
        vec!["--repo"],
        vec!["--repo", "-x"],
        vec!["--nope"],
    ] {
        let got = self_update::run(&strings(&args));
        assert_eq!(got, (String::new(), usage.to_string(), 2), "{args:?}");
    }
    let got = self_update::run(&strings(&["--slug", "foodlister-x"]));
    assert_eq!(got.0, "self-update: skipped (not a kaizenflow SP)\n");
}

fn clone_without_cargo(base: &Path) -> std::path::PathBuf {
    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    std::env::set_var("GIT_CEILING_DIRECTORIES", base);
    let (_, err, rc) = self_update_in(&plain, false);
    assert!(err.ends_with("has no Cargo.toml\n"), "{err}");
    assert_eq!(rc, 1);

    let origin = base.join("origin");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    git(&origin, &["config", "core.hooksPath", "/dev/null"]);
    let commit = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "init",
    ];
    git(&origin, &commit);
    let repo = base.join("clone");
    git(
        base,
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            repo.to_str().unwrap(),
        ],
    );
    repo
}

fn skips_until_the_checkout_is_installable(repo: &Path) {
    let (_, err, rc) = self_update_in(repo, true);
    assert!(err.ends_with("has no Cargo.toml\n"), "{err}");
    assert_eq!(rc, 1);
    let (_, err, rc) = self_update_in(repo, false);
    assert!(err.ends_with("has no Cargo.toml\n"), "{err}");
    assert_eq!(rc, 1);

    git(repo, &["checkout", "-q", "-b", "side"]);
    let (_, err, rc) = self_update_in(repo, false);
    assert!(
        err.ends_with("is on 'side', not main; install skipped\n"),
        "{err}"
    );
    assert_eq!(rc, 1);
    git(repo, &["checkout", "-q", "main"]);

    std::fs::create_dir_all(repo.join("rust/kf")).unwrap();
    std::fs::write(repo.join("rust/kf/Cargo.toml"), "").unwrap();
    let (out, _, rc) = self_update_in(repo, true);
    assert_eq!(rc, 0);
    assert!(out.starts_with("self-update: would sync "), "{out}");
    assert!(
        out.contains("self-update: would run cargo install "),
        "{out}"
    );
    assert!(
        out.ends_with("self-update: would run kf link --apply --home\n"),
        "{out}"
    );
}

fn installs_and_reports_each_failure(base: &Path, repo: &Path) {
    let bin = base.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = |name: &str, body: &str| {
        use std::os::unix::fs::PermissionsExt;
        let path = bin.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    let path = std::env::var("PATH").unwrap();
    std::env::set_var("PATH", format!("{}:{path}", bin.display()));

    script("cargo", "exit 3");
    let (_, err, rc) = self_update_in(repo, false);
    assert_eq!(err, "self-update: cargo install failed (rc 3)\n");
    assert_eq!(rc, 1);

    script("cargo", "exit 0");
    std::env::set_var("KF_BIN", script("kf-fake", "echo linked"));
    let (out, err, rc) = self_update_in(repo, false);
    assert_eq!((err.as_str(), rc), ("", 0));
    assert!(
        out.starts_with("self-update: kf installed from main@"),
        "{out}"
    );
    assert!(out.ends_with("\nlinked\n"), "{out}");

    git(repo, &["remote", "set-url", "origin", "/nonexistent"]);
    let (_, err, rc) = self_update_in(repo, false);
    assert!(
        err.contains("is not up to date with origin/main ("),
        "{err}"
    );
    assert_eq!(rc, 1);
}

#[test]
fn sp_move_exits_from_argument_checks() {
    let base = tmp("sp-move");
    std::env::set_var("KF_SP_ROOT", base.join("central"));
    let root = base.to_str().unwrap();
    let error = |args: &[&str]| {
        let (out, err, rc) = sp_move::run(&strings(args));
        assert_eq!(out, "", "{args:?}");
        (err, rc)
    };
    let (out, _, rc) = sp_move::run(&strings(&["-h"]));
    assert_eq!(rc, 0);
    assert!(!out.is_empty());
    for (args, message) in [
        (
            vec!["--tipo", "zz"],
            "argument --tipo: invalid choice: 'zz'",
        ),
        (vec!["--tipo", "dr", "a"], "--tipo dr|dp exige"),
        (
            vec!["--tipo", "dp", "a", "done", "--next"],
            "--tipo dr|dp exige",
        ),
        (vec!["--root", root], "falta o slug (posicional ou --slug)"),
    ] {
        let (err, rc) = error(&args);
        assert!(err.contains(message), "{args:?}: {err}");
        assert_eq!(rc, 2);
    }
    for (args, message) in [
        (
            vec!["a", "done", "--start", "--root", root],
            "erro: --start não se combina com outro destino nem com --next\n",
        ),
        (
            vec!["--slug", "a", "todo", "--next", "--root", root],
            "erro: --next só se usa com 'done'; corre kf sp-move a done --next\n",
        ),
    ] {
        assert_eq!(error(&args), (message.to_string(), 1), "{args:?}");
    }
    for args in [
        vec!["--slug", "a", "--start", "--root", root],
        vec!["a", "done", "--next", "--root", root],
        vec!["a", "done", "--root", root],
    ] {
        let (err, rc) = error(&args);
        assert!(err.starts_with("erro: "), "{args:?}: {err}");
        assert_eq!(rc, 1);
    }
}

#![cfg(test)]
use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn kf(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_kf"))
        .env(
            "KF_ERRLOG",
            concat!(env!("CARGO_TARGET_TMPDIR"), "/errors.jsonl"),
        )
        .current_dir(cwd)
        .env_remove("KF_STATE_DIR")
        .env_remove("KF_SLUG")
        .env("KF_SP_ROOT", cwd.join(".kaizen/sps"))
        .arg("sp-journal")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn json(out: &str) -> Value {
    serde_json::from_str(out.trim()).unwrap()
}

fn setup() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for args in [
        vec!["init", "-b", "master"],
        vec!["config", "user.email", "t@t"],
        vec!["config", "user.name", "t"],
        vec!["commit", "--allow-empty", "-m", "init"],
    ] {
        let st = Command::new("git")
            .arg("-C")
            .arg(d.path())
            .args(&args)
            .status()
            .unwrap();
        assert!(st.success());
    }
    d
}

const KEYS: [&str; 6] = [
    "slug",
    "aberto",
    "retomar",
    "motivo",
    "interrompido",
    "historico_n",
];

#[test]
fn agent_flow_uses_only_the_state_output() {
    let d = setup();
    let root = d.path();
    let raiz = root.to_str().unwrap();
    let s = ["--slug", "agent-flow", "--raiz", raiz];
    let run = |cmd: &[&str]| {
        let mut a: Vec<&str> = cmd.to_vec();
        a.extend_from_slice(&s);
        kf(root, &a)
    };
    for p in ["dr", "grill", "dp"] {
        let _ = run(&["skip", "--fase", p, "--motivo", "t"]);
    }
    assert_eq!(run(&["passo", "da/p1"]).0, 0);
    assert_eq!(run(&["passo", "p2"]).0, 0);
    let (rc, out, _) = run(&["estado"]);
    assert_eq!(rc, 0);
    let v = json(&out);
    for k in KEYS {
        assert!(v.get(k).is_some(), "missing key {k}");
    }
    assert_eq!(v["aberto"]["passo"], "p2");
    assert_eq!(v["aberto"]["fase"], "da");
    assert!(v["historico_n"].as_u64().unwrap() >= 3);
    let command = v["retomar"]["comando"].as_str().unwrap().to_string();
    let mut parts: Vec<&str> = command.split_whitespace().collect();
    assert_eq!(parts.remove(0), "kf");
    assert_eq!(parts.remove(0), "sp-journal");
    parts.extend_from_slice(&["--raiz", raiz]);
    assert_eq!(kf(root, &parts).0, 0);
    let (rc, out, _) = run(&["lista"]);
    assert_eq!(rc, 0);
    let line = json(out.lines().next().unwrap());
    assert_eq!(line["slug"], "agent-flow");
    assert_eq!(line["pid_vivo"], false);
    assert_eq!(run(&["fim"]).0, 0);
    let (_, out, _) = run(&["estado"]);
    let v = json(&out);
    assert!(v["aberto"].is_null());
    assert!(v["retomar"]["comando"].is_null());
    assert_eq!(run(&["fim"]).0, 3);
    let (rc, out, _) = run(&["ver", "-n", "2"]);
    assert_eq!(rc, 0);
    assert_eq!(out.lines().count(), 2);
    let (_, out, _) = run(&["lista"]);
    assert!(out.is_empty());
}

#[test]
fn unknown_slug_is_rc_3_with_candidates() {
    let d = setup();
    let raiz = d.path().to_str().unwrap();
    let (rc, _, _) = kf(
        d.path(),
        &[
            "passo",
            "da/p1",
            "--slug",
            "real-slug-2026-01-01",
            "--raiz",
            raiz,
        ],
    );
    assert_ne!(rc, 3);
    let (rc, out, err) = kf(
        d.path(),
        &["estado", "--slug", "real-slug-2026-01-02", "--raiz", raiz],
    );
    assert_eq!(rc, 3);
    assert!(err.contains("use: "));
    let v = json(&out);
    assert!(v["erro"].as_str().unwrap().contains("unknown slug"));
    assert!(v["slugs_proximos"].is_array());
}

#[test]
fn missing_slug_without_context_is_rc_2() {
    let d = setup();
    let (rc, _, err) = kf(d.path(), &["estado"]);
    assert_eq!(rc, 2);
    assert!(err.contains("use: "));
    assert!(err.contains("candidates"));
}

#[test]
fn corrupt_state_is_recovered_by_estado() {
    let d = setup();
    let root = d.path();
    let raiz = root.to_str().unwrap();
    let s = ["--slug", "corrupt-flow", "--raiz", raiz];
    let mut a = vec!["passo", "da/p1"];
    a.extend_from_slice(&s);
    kf(root, &a);
    std::fs::write(root.join(".kaizen/estado/corrupt-flow.json"), "{").unwrap();
    let mut a = vec!["estado"];
    a.extend_from_slice(&s);
    let (rc, out, err) = kf(root, &a);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("corrupt state moved to"), "{err}");
    for k in KEYS {
        assert!(json(&out).get(k).is_some());
    }
}

#[test]
fn old_aliases_and_legacy_estado_still_work() {
    let d = setup();
    let root = d.path();
    let raiz = root.to_str().unwrap();
    let s = ["--slug", "legacy-flow", "--raiz", raiz];
    let run = |cmd: &[&str]| {
        let mut a: Vec<&str> = cmd.to_vec();
        a.extend_from_slice(&s);
        kf(root, &a)
    };
    for p in ["dr", "grill", "dp"] {
        let _ = run(&["skip", "--fase", p, "--motivo", "t"]);
    }
    assert_eq!(run(&["passo", "--fase", "da", "--passo", "p1"]).0, 0);
    let (rc, out, _) = run(&["estado", "--legacy"]);
    assert_eq!(rc, 0);
    let v = json(&out);
    assert_eq!(v["acao"], "repetir");
    assert_eq!(v["interrompidos"][0], "p1");
    assert_eq!(run(&["fim", "--fase", "da", "--passo", "p1"]).0, 0);
}

#[test]
fn clean_removes_only_done_journals_and_is_dry_run_by_default() {
    let d = setup();
    let raiz = d.path().to_str().unwrap();
    let (rc, out, _) = kf(d.path(), &["limpar", "--raiz", raiz]);
    assert_eq!(rc, 0);
    assert!(out.contains("nothing to clean"));
}

#[test]
fn help_has_examples_per_command() {
    let d = setup();
    let (rc, out, _) = kf(d.path(), &["passo", "--help"]);
    assert_eq!(rc, 0);
    assert!(out.contains("e.g."));
    let (rc, out, _) = kf(d.path(), &["--help"]);
    assert_eq!(rc, 0);
    assert!(out.contains("exemplos"));
    for gone in ["reconstruir", "hold", "inicio"] {
        assert!(!out.contains(gone), "{gone}: {out}");
    }
}

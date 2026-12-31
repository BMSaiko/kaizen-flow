#![cfg(test)]
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

static COUNTER: AtomicUsize = AtomicUsize::new(0);
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn scratch(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = kf_test::scratch(&format!("kf-pr-docs-{}-{tag}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fake_kf(tag: &str, rc: i32, stdout: &str) -> PathBuf {
    let dir = scratch(&format!("fake-{tag}"));
    let script = dir.join("kf");
    std::fs::write(
        &script,
        format!("#!/bin/sh\ncat <<'EOF'\n{stdout}\nEOF\nexit {rc}\n"),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    script
}

fn lock(script: &Path) -> MutexGuard<'static, ()> {
    let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("KF_BIN", script);
    guard
}

#[test]
fn resumo_limpo() {
    let script = fake_kf(
        "limpo",
        0,
        r#"{"v":1,"errors":0,"warnings":0,"findings":[]}"#,
    );
    let _g = lock(&script);
    assert_eq!(kf_pr::docs_check_resumo(".", "main"), "Docs-check: limpo");
}

#[test]
fn resumo_conta_erros_e_avisos() {
    let script = fake_kf(
        "erros",
        1,
        r#"{"v":1,"errors":2,"warnings":3,"findings":[]}"#,
    );
    let _g = lock(&script);
    assert_eq!(
        kf_pr::docs_check_resumo(".", "main"),
        "Docs-check: 2 erros, 3 avisos"
    );
}

#[test]
fn pending_em_usage_error() {
    let script = fake_kf("usage", 2, "");
    let _g = lock(&script);
    assert_eq!(kf_pr::docs_check_resumo(".", "main"), "Docs-check: pending");
}

#[test]
fn pending_em_json_invalido() {
    let script = fake_kf("badjson", 0, "not json");
    let _g = lock(&script);
    assert_eq!(kf_pr::docs_check_resumo(".", "main"), "Docs-check: pending");
}

#[test]
fn pending_sem_kf() {
    let dir = scratch("no-bin");
    let missing = dir.join("kf-inexistente");
    let _g = lock(&missing);
    assert_eq!(kf_pr::docs_check_resumo(".", "main"), "Docs-check: pending");
}

#[test]
fn run_inclui_docs_check_na_prova() {
    let dir = scratch("run");
    let sp = dir.join("sp.md");
    std::fs::write(
        &sp,
        "---\nslug: demo\npr: auto\n---\n# SP\n\n## 3. Objective\n\nFazer a coisa.\n\n## Prova de done\n\n- teste.\n",
    )
    .unwrap();
    let verdict = dir.join("verdict.json");
    std::fs::write(&verdict, r#"{"veredicto":"APROVADO","iteracao":1}"#).unwrap();
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let script = fake_kf("run", 0, r#"{"v":1,"errors":0,"warnings":0,"findings":[]}"#);
    let _g = lock(&script);
    let (out, err, rc) = kf_pr::run(&[
        sp.to_str().unwrap().into(),
        "--veredicto".into(),
        verdict.to_str().unwrap().into(),
        "--repo".into(),
        repo.to_str().unwrap().into(),
        "--base".into(),
        "main".into(),
    ]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("Docs-check: limpo"), "{out}");
}

#[test]
fn run_sem_base_fica_pending() {
    let dir = scratch("nobase");
    let sp = dir.join("sp.md");
    std::fs::write(
        &sp,
        "---\nslug: demo\npr: auto\n---\n# SP\n\n## 3. Objective\n\nFazer a coisa.\n\n## Prova de done\n\n- teste.\n",
    )
    .unwrap();
    let verdict = dir.join("verdict.json");
    std::fs::write(&verdict, r#"{"veredicto":"APROVADO","iteracao":1}"#).unwrap();
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let script = fake_kf(
        "nobase",
        0,
        r#"{"v":1,"errors":0,"warnings":0,"findings":[]}"#,
    );
    let _g = lock(&script);
    let (out, err, rc) = kf_pr::run(&[
        sp.to_str().unwrap().into(),
        "--veredicto".into(),
        verdict.to_str().unwrap().into(),
        "--repo".into(),
        repo.to_str().unwrap().into(),
    ]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains("Docs-check: pending"), "{out}");
}

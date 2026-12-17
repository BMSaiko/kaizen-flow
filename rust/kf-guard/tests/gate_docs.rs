use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

static COUNTER: AtomicUsize = AtomicUsize::new(0);
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn scratch(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("kf-gate-docs-{}-{tag}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn setup(tag: &str, config: &str) -> PathBuf {
    let root = scratch(tag);
    let origin = root.join("origin.git");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    let work = root.join("work");
    git(&root, &["clone", "-q", origin.to_str().unwrap(), "work"]);
    git(&work, &["checkout", "-q", "-B", "main"]);
    std::fs::write(work.join("kaizen.config.json"), config).unwrap();
    git(&work, &["add", "."]);
    git(&work, &["commit", "-q", "-m", "init"]);
    git(&work, &["push", "-q", "-u", "origin", "main"]);
    work
}

struct FakeKf {
    script: PathBuf,
    log: PathBuf,
}

fn fake_kf(tag: &str, rc: i32) -> FakeKf {
    let dir = scratch(&format!("fake-{tag}"));
    let log = dir.join("kf.log");
    std::fs::write(dir.join("kf.rc"), format!("{rc}\n")).unwrap();
    let script = dir.join("kf");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\nexit $(cat '{}' 2>/dev/null || echo 0)\n",
            log.display(),
            dir.join("kf.rc").display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    FakeKf { script, log }
}

fn lock_fake_kf(script: &Path) -> MutexGuard<'static, ()> {
    let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("KF_BIN", script);
    guard
}

fn run_gate(work: &Path) -> (String, String, i32) {
    kf_guard::gate::run(&[
        "--full".into(),
        "--repo".into(),
        work.to_str().unwrap().into(),
    ])
}

fn kf_log(fake: &FakeKf) -> String {
    std::fs::read_to_string(&fake.log).unwrap_or_default()
}

#[test]
fn gate_without_gate_docs_does_not_run_docs_check() {
    let work = setup("absent", r#"{"gate":{"full":["true"]}}"#);
    let fake = fake_kf("absent", 1);
    let _g = lock_fake_kf(&fake.script);
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{err}");
    assert!(!fake.log.exists(), "docs-check correu sem gate.docs: {out}");
}

#[test]
fn gate_docs_true_runs_docs_check_at_default_level() {
    let work = setup("on", r#"{"gate":{"full":["true"],"docs":true}}"#);
    let fake = fake_kf("on", 0);
    let _g = lock_fake_kf(&fake.script);
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{err}");
    let log = kf_log(&fake);
    assert!(
        log.contains("docs-check"),
        "docs-check não correu: {out} {log}"
    );
}

#[test]
fn gate_docs_true_runs_docs_check_at_padrao_level() {
    let work = setup(
        "padrao",
        r#"{"docs":{"nivel":"padrao"},"gate":{"full":["true"],"docs":true}}"#,
    );
    let fake = fake_kf("padrao", 0);
    let _g = lock_fake_kf(&fake.script);
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{err}");
    assert!(kf_log(&fake).contains("docs-check"), "{out}");
}

#[test]
fn gate_docs_true_runs_docs_check_at_completo_level() {
    let work = setup(
        "completo",
        r#"{"docs":{"nivel":"completo"},"gate":{"full":["true"],"docs":true}}"#,
    );
    let fake = fake_kf("completo", 0);
    let _g = lock_fake_kf(&fake.script);
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{err}");
    assert!(kf_log(&fake).contains("docs-check"), "{out}");
}

#[test]
fn gate_docs_propagates_docs_check_rc() {
    let work = setup("rc", r#"{"gate":{"full":["true"],"docs":true}}"#);
    let fake = fake_kf("rc", 1);
    let _g = lock_fake_kf(&fake.script);
    let (_, err, rc) = run_gate(&work);
    assert_eq!(rc, 1, "rc do docs-check não propagado");
    assert!(err.contains("docs-check"), "{err}");
}

#[test]
fn gate_docs_minimo_skips_docs_check() {
    let work = setup(
        "minimo",
        r#"{"docs":{"nivel":"minimo"},"gate":{"full":["true"],"docs":true}}"#,
    );
    let fake = fake_kf("minimo", 1);
    let _g = lock_fake_kf(&fake.script);
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{err}");
    assert!(!fake.log.exists(), "docs-check correu no minimo: {out}");
}

#[test]
fn gate_docs_false_skips_docs_check() {
    let work = setup("off", r#"{"gate":{"full":["true"],"docs":false}}"#);
    let fake = fake_kf("off", 1);
    let _g = lock_fake_kf(&fake.script);
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{err}");
    assert!(
        !fake.log.exists(),
        "docs-check correu com gate.docs=false: {out}"
    );
}

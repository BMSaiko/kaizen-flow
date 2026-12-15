use kf_sp::sp_estado::estado;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/sp_estado"
    ))
}

fn expected(name: &str) -> String {
    std::fs::read_to_string(dir().join(format!("{name}.txt"))).unwrap()
}

fn central() -> (
    std::sync::MutexGuard<'static, ()>,
    kf_test::env_guard::SpRootGuard,
) {
    let lock = kf_test::env_guard::lock();
    let guard = kf_test::env_guard::SpRootGuard::at(&dir().join("vault"));
    (lock, guard)
}

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn view_with_children_and_overflow() {
    let _c = central();
    let mut git = vec!["agent/x".to_string()];
    git.extend((0..10).map(|i| format!(" M f{i}.md")));
    assert_eq!(
        estado(&dir().join("vault"), "mother-2026-12-01", None, &git, 2),
        expected("mother")
    );
}

#[test]
fn view_minimal_child() {
    let _c = central();
    assert_eq!(
        estado(
            &dir().join("vault"),
            "child-2026-12-02",
            None,
            &lines(&["master"]),
            0
        ),
        expected("child")
    );
}

#[test]
fn view_missing() {
    let _c = central();
    assert_eq!(
        estado(&dir().join("vault"), "nope", None, &lines(&["master"]), 0),
        expected("missing")
    );
}

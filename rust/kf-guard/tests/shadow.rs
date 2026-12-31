#![cfg(test)]
use std::path::PathBuf;

fn payload(command: &str) -> Vec<u8> {
    serde_json::json!({"tool_name": "Bash", "tool_input": {"command": command}})
        .to_string()
        .into_bytes()
}

fn log_path(name: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-guard-shadow-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn shadow_mode_logs_without_blocking_and_off_and_enforce_behave() {
    let log = log_path("guard.log");
    let _ = std::fs::remove_file(&log);
    std::env::set_var("KF_GUARD_LOG", &log);

    std::env::set_var("KF_GUARD", "shadow");
    let (_, err, rc) = kf_guard::run(&[], &payload("cat ~/.ssh/id_ed25519"));
    assert_eq!(rc, 0);
    assert!(err.is_empty());
    let content = std::fs::read_to_string(&log).unwrap();
    assert!(content.contains("shadow"));
    assert!(content.contains(" ssh "));
    assert!(content.contains("Bash"));
    assert!(!content.contains("id_ed25519"));

    let (_, _, rc) = kf_guard::run(&[], &payload("cat .env"));
    assert_eq!(rc, 0);
    let content = std::fs::read_to_string(&log).unwrap();
    assert_eq!(content.lines().count(), 2);

    let before = content.lines().count();
    let (_, _, rc) = kf_guard::run(&[], &payload("ls"));
    assert_eq!(rc, 0);
    assert_eq!(
        std::fs::read_to_string(&log).unwrap().lines().count(),
        before
    );

    std::env::set_var("KF_GUARD", "off");
    let (_, _, rc) = kf_guard::run(&[], &payload("cat .env"));
    assert_eq!(rc, 0);
    assert_eq!(
        std::fs::read_to_string(&log).unwrap().lines().count(),
        before
    );

    std::env::remove_var("KF_GUARD");
    let (_, err, rc) = kf_guard::run(&[], &payload("cat .env"));
    assert_eq!(rc, 2);
    assert!(err.contains("bloqueado"));

    std::env::set_var("KF_GUARD", "shadow");
    let _ = kf_guard::run(&[], &payload("cd /tmp && git push --force-with-lease"));
    let content = std::fs::read_to_string(&log).unwrap();
    let rules: Vec<&str> = content
        .lines()
        .filter_map(|l| l.split(' ').nth(3))
        .collect();
    assert_eq!(
        rules,
        [
            "ssh",
            "existing-block:read-secret",
            "existing-block:read-secret",
            "existing-block:force-push"
        ]
    );
}

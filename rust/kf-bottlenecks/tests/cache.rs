#![cfg(test)]
use kf_bottlenecks::{analyze_cached, analyze_dir, to_json};
use std::fs;
use std::path::Path;

fn session(path: &Path, commands: usize) {
    let line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"a","name":"Bash","input":{"command":"ls"}}]}}"#;
    fs::write(path, format!("{line}\n").repeat(commands)).unwrap();
}

#[test]
fn cached_reports_follow_added_changed_and_removed_sessions() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    let cache = root.path().join("cache/report.json");
    let check = |step: &str| {
        let cached = to_json(&analyze_cached(&dir, None, Some(&cache)));
        assert_eq!(cached, to_json(&analyze_dir(&dir, None)), "{step}");
    };
    session(&dir.join("one.jsonl"), 1);
    check("cold");
    assert!(cache.exists());
    check("warm");
    session(&dir.join("two.jsonl"), 2);
    check("added");
    session(&dir.join("one.jsonl"), 3);
    check("changed");
    fs::remove_file(dir.join("two.jsonl")).unwrap();
    check("removed");
    fs::write(&cache, "not json").unwrap();
    check("corrupted");
}

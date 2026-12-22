use kf_usage::sources::scan_claude;
use std::collections::HashSet;
use std::fs;

#[test]
fn single_word_slugs_are_not_mentions() {
    let root = std::env::temp_dir().join(format!("kf-slug-mentions-{}", std::process::id()));
    let project = root.join("demo");
    fs::create_dir_all(&project).unwrap();
    let line = |minute: u8, text: &str| {
        format!(
            "{{\"type\":\"user\",\"timestamp\":\"2026-01-01T00:{minute:02}:00Z\",\"message\":{{\"content\":\"{text}\"}}}}\n"
        )
    };
    fs::write(
        project.join("session.jsonl"),
        line(1, "improve the design") + &line(2, "resume demo-story"),
    )
    .unwrap();
    let known: HashSet<String> = ["design", "demo-story"].map(String::from).into();
    let (_, mentions) = scan_claude(&root, Some(&known));
    let slugs: Vec<&str> = mentions.iter().map(|m| m.slug.as_str()).collect();
    assert_eq!(slugs, ["demo-story"]);
    fs::remove_dir_all(root).unwrap();
}

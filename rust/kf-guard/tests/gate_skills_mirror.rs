#![cfg(test)]
use std::path::{Path, PathBuf};

fn setup(tag: &str, core: &str, mirror: Option<&str>) -> PathBuf {
    let root = kf_test::scratch(&format!("gate-mirror-{tag}"));
    let origin = root.join("origin.git");
    std::fs::create_dir_all(&origin).unwrap();
    kf_test::git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    let work = root.join("work");
    kf_test::git(&root, &["clone", "-q", origin.to_str().unwrap(), "work"]);
    kf_test::git(&work, &["checkout", "-q", "-B", "main"]);
    std::fs::write(
        work.join("kaizen.config.json"),
        r#"{"userName":"Ana","gate":{"full":["true"]}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(work.join("core/skills/x")).unwrap();
    std::fs::write(work.join("core/skills/x/SKILL.md"), core).unwrap();
    if let Some(m) = mirror {
        std::fs::create_dir_all(work.join(".claude/skills/x")).unwrap();
        std::fs::write(work.join(".claude/skills/x/SKILL.md"), m).unwrap();
    }
    kf_test::git(&work, &["add", "."]);
    kf_test::git(&work, &["commit", "-q", "-m", "init"]);
    kf_test::git(&work, &["push", "-q", "-u", "origin", "main"]);
    work
}

fn run_gate(work: &Path) -> (String, String, i32) {
    kf_guard::gate::run(&[
        "--full".into(),
        "--repo".into(),
        work.to_str().unwrap().into(),
    ])
}

#[test]
fn gate_fails_when_skills_mirror_diverges() {
    let work = setup("diverge", "hello {{userName}}\n", Some("hello stale\n"));
    let (_, err, rc) = run_gate(&work);
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains(".claude/skills/x/SKILL.md"), "{err}");
}

#[test]
fn gate_fails_when_skills_mirror_file_is_missing() {
    let work = setup("missing", "hello\n", None);
    let (_, err, rc) = run_gate(&work);
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains("core/skills/x/SKILL.md"), "{err}");
}

#[test]
fn gate_passes_when_skills_mirror_matches_rendered_core() {
    let work = setup("match", "hello {{userName}}\n", Some("hello Ana\n"));
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{out} {err}");
}

#[test]
fn gate_without_core_skills_skips_the_mirror_check() {
    let root = kf_test::scratch("gate-mirror-none");
    let origin = root.join("origin.git");
    std::fs::create_dir_all(&origin).unwrap();
    kf_test::git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    let work = root.join("work");
    kf_test::git(&root, &["clone", "-q", origin.to_str().unwrap(), "work"]);
    kf_test::git(&work, &["checkout", "-q", "-B", "main"]);
    std::fs::write(
        work.join("kaizen.config.json"),
        r#"{"gate":{"full":["true"]}}"#,
    )
    .unwrap();
    kf_test::git(&work, &["add", "."]);
    kf_test::git(&work, &["commit", "-q", "-m", "init"]);
    kf_test::git(&work, &["push", "-q", "-u", "origin", "main"]);
    let (out, err, rc) = run_gate(&work);
    assert_eq!(rc, 0, "{out} {err}");
}

#[test]
fn mirror_command_writes_the_rendered_copy() {
    let work = setup("write", "hi {{userName}}\n", Some("stale\n"));
    let args: Vec<String> = ["mirror", "--repo", work.to_str().unwrap()]
        .map(String::from)
        .to_vec();
    let (out, err, rc) = kf_guard::run(&args, &[]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.contains(".claude/skills/x/SKILL.md"), "{out}");
    let mirror = std::fs::read_to_string(work.join(".claude/skills/x/SKILL.md")).unwrap();
    assert_eq!(mirror, "hi Ana\n");
    let (out, _, rc) = kf_guard::run(&args, &[]);
    assert_eq!((out.as_str(), rc), ("", 0));
}

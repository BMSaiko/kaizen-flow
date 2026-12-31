#![cfg(test)]
use kf_eval::activation::{activated_skill, evaluate, load_cases, prepare_trial, render, Runner};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

struct Fake {
    seen: Mutex<Vec<String>>,
}

impl Runner for Fake {
    fn run(&self, _dir: &Path, prompt: &str) -> Result<Option<String>, String> {
        self.seen.lock().unwrap().push(prompt.to_string());
        Ok(prompt.strip_prefix("use ").map(str::to_string))
    }
}

struct Broken;

impl Runner for Broken {
    fn run(&self, _dir: &Path, _prompt: &str) -> Result<Option<String>, String> {
        Err("quota".into())
    }
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join("core/skills/swot");
    fs::create_dir_all(skill.join("references")).unwrap();
    fs::write(skill.join("SKILL.md"), "---\nname: swot\n---\n").unwrap();
    fs::write(skill.join("references/a.md"), "a").unwrap();
    dir
}

const CASES: &str = r#"
threshold = 1.0
repeat = 3

[[skill]]
name = "swot"
yes = ["use swot", "use cook"]
no = ["use swot", "hello"]
"#;

#[test]
fn scores_yes_and_no_phrases_over_repeats() {
    let repo = repo();
    let cases = load_cases(CASES).unwrap();
    let fake = Fake {
        seen: Mutex::new(Vec::new()),
    };
    let report = evaluate(&cases, None, repo.path(), &fake, 2).unwrap();
    assert_eq!(fake.seen.lock().unwrap().len(), 12);
    let hits: Vec<usize> = report.rows.iter().map(|r| r.hits).collect();
    assert_eq!(hits, [3, 0, 0, 3]);
    assert!(!report.passed());
    let text = render(&report);
    assert!(text.contains("use cook | swot | cook | 0/3"));
    assert!(text.contains("hello | !swot | - | 3/3"));
    assert!(text.contains("swot: 6/12"));
}

#[test]
fn unknown_skill_and_runner_errors_are_reported() {
    let repo = repo();
    let cases = load_cases(CASES).unwrap();
    assert!(evaluate(&cases, Some("nope"), repo.path(), &Broken, 1).is_err());
    assert_eq!(
        evaluate(&cases, None, repo.path(), &Broken, 1).unwrap_err(),
        "quota"
    );
}

#[test]
fn trial_dir_holds_the_skills_and_hides_its_purpose() {
    let repo = repo();
    let trial = prepare_trial(repo.path()).unwrap();
    assert!(trial
        .path()
        .join(".claude/skills/swot/references/a.md")
        .is_file());
    let name = trial
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_lowercase();
    for word in ["eval", "test", "avalia", "swot"] {
        assert!(!name.contains(word), "{name}");
    }
}

#[test]
fn reads_the_skill_call_from_a_stream_line() {
    let line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Skill","input":{"skill":"swot"}}]}}"#;
    assert_eq!(activated_skill(line).as_deref(), Some("swot"));
    assert_eq!(
        activated_skill(r#"{"type":"assistant","message":{"content":[]}}"#),
        None
    );
}

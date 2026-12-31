#![cfg(test)]
use kf_eval::flow::{accept, grade, load_tasks, run, summarize, violations, Arm, Plan};
use kf_eval::model::{command_for, parse_answer, Answer, Model};
use kf_eval::quality;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

struct Fake {
    prompts: Mutex<Vec<String>>,
}

impl Model for Fake {
    fn ask(&self, dir: &Path, model: &str, prompt: &str, edits: bool) -> Result<Answer, String> {
        self.prompts.lock().unwrap().push(prompt.to_string());
        if edits {
            let good = fs::read_to_string(dir.join(".claude/skills/swot/SKILL.md")).unwrap();
            fs::write(dir.join("done.txt"), good.trim()).unwrap();
        }
        let text = match (model, prompt.starts_with("Grade")) {
            ("judge", true) => "ok {\"score\": 7, \"reason\": \"fine\"}",
            ("judge", false) => "rubric",
            _ => "answer",
        };
        Ok(Answer {
            text: text.into(),
            cost: 1.0,
            seconds: 1.0,
            denials: 0,
        })
    }
}

fn git_isolated(dir: &Path, args: &[&str]) {
    let ok = kf_test::git_command()
        .args([
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@b",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn skill(repo: &Path, body: &str) {
    fs::create_dir_all(repo.join("core/skills/swot")).unwrap();
    fs::write(repo.join("core/skills/swot/SKILL.md"), body).unwrap();
}

#[test]
fn quality_writes_the_rubric_once_and_judges_blind() {
    let repo = tempfile::tempdir().unwrap();
    skill(repo.path(), "body");
    fs::create_dir_all(repo.path().join("casos/swot")).unwrap();
    fs::write(repo.path().join("casos/swot/one.md"), "question").unwrap();
    let fake = Fake {
        prompts: Mutex::new(Vec::new()),
    };
    let models = ["secret-model".to_string()];
    let first = quality::evaluate(repo.path(), "swot", &models, "judge", &fake).unwrap();
    quality::evaluate(repo.path(), "swot", &models, "judge", &fake).unwrap();
    let prompts = fake.prompts.lock().unwrap();
    assert_eq!(prompts.len(), 5);
    assert!(prompts
        .iter()
        .filter(|p| p.starts_with("Grade"))
        .all(|p| !p.contains("secret-model")));
    assert!(quality::render(&first, false).contains("one | secret-model | 7 | 10"));
    assert!(quality::render(&first, true).contains("\"total\":7"));
    assert!(quality::parse_score("{\"score\": 11}").is_err());
    assert_eq!(quality::parse_score("{\"score\": 7.5}").unwrap(), 7.5);
}

#[test]
fn local_models_go_through_pi() {
    assert_eq!(command_for("kz-small", "p", false)[0], "pi");
    assert_eq!(command_for("pi:x/y", "p", true)[0], "pi");
    assert_eq!(command_for("sonnet", "p", false)[0], "claude");
    assert!(parse_answer("sonnet", "", 1.0).is_err());
}

#[test]
fn flow_runs_both_refs_and_grades_with_hidden_tests() {
    let root = tempfile::tempdir().unwrap();
    let flow = root.path().join("flow");
    fs::create_dir_all(&flow).unwrap();
    git_isolated(&flow, &["init", "-q"]);
    skill(&flow, "bad");
    git_isolated(&flow, &["add", "-A"]);
    git_isolated(&flow, &["commit", "-qm", "bad"]);
    git_isolated(&flow, &["tag", "old"]);
    skill(&flow, "good");
    git_isolated(&flow, &["commit", "-qam", "good"]);
    let case = flow.join("casos/fluxo/t1");
    fs::create_dir_all(case.join("hidden")).unwrap();
    fs::write(case.join("hidden/check.sh"), "grep -q good done.txt").unwrap();
    fs::write(
        case.join("task.toml"),
        "repo = \"flow\"\ncommit = \"old\"\nprompt = \"go\"\ngate = \"sh check.sh\"\n",
    )
    .unwrap();
    let tasks = load_tasks(&flow).unwrap();
    let plan = Plan {
        flow: &flow,
        code_root: root.path(),
        refs: ["old".into(), "HEAD".into()],
        repeat: 2,
        budget: 10.0,
        model: "sonnet".into(),
    };
    let fake = Fake {
        prompts: Mutex::new(Vec::new()),
    };
    let (trials, complete) = run(&plan, &tasks, &fake).unwrap();
    assert!(complete);
    assert_eq!(summarize(&trials, 0).passed, 0);
    assert_eq!(summarize(&trials, 1).passed, 2);
    let short = Plan {
        budget: 1.0,
        ..plan
    };
    assert!(!run(&short, &tasks, &fake).unwrap().1);
    let empty = tempfile::tempdir().unwrap();
    assert!(!grade(&tasks[0], empty.path()).unwrap().0);
    assert!(!trials[0].note.is_empty());
}

#[test]
fn acceptance_needs_a_gain_beyond_noise_without_losing_success() {
    let arm = |passed, cost, seconds| Arm {
        runs: 3,
        passed,
        cost,
        seconds,
        denials: 0,
    };
    let base = arm(2, 10.0, 100.0);
    assert!(accept(&base, &arm(2, 7.0, 100.0), 0.2));
    assert!(!accept(&base, &arm(2, 9.0, 95.0), 0.2));
    assert!(!accept(&base, &arm(1, 1.0, 10.0), 0.2));
    assert!(!accept(&base, &arm(3, 5.0, 200.0), 0.2));
    assert_eq!(
        violations("core/skills/a\ncasos/x\nrust/kf-eval/src/a.rs\n").len(),
        2
    );
}

#[test]
fn tasks_loaded_from_a_relative_repo_keep_their_hidden_tests() {
    let here = std::env::current_dir().unwrap();
    let repo = tempfile::tempdir_in(&here).unwrap();
    let relative = Path::new(repo.path().file_name().unwrap());
    let case = relative.join("casos/fluxo/t1");
    fs::create_dir_all(case.join("hidden")).unwrap();
    fs::write(case.join("hidden/check.sh"), "true").unwrap();
    fs::write(
        case.join("task.toml"),
        "repo = \"r\"\ncommit = \"c\"\nprompt = \"p\"\ngate = \"sh check.sh\"\n",
    )
    .unwrap();
    let tasks = load_tasks(relative).unwrap();
    let work = tempfile::tempdir().unwrap();
    assert!(grade(&tasks[0], work.path()).unwrap().0);
}

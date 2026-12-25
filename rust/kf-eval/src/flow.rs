use crate::model::Model;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const PROTECTED: [&str; 3] = ["casos/", "rust/kf-eval/", ".github/workflows/"];

#[derive(Debug, Deserialize)]
pub struct Task {
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub dir: PathBuf,
    pub repo: String,
    pub commit: String,
    pub prompt: String,
    pub gate: String,
}

#[derive(Debug, Clone)]
pub struct Trial {
    pub task: String,
    pub arm: usize,
    pub passed: bool,
    pub cost: f64,
    pub seconds: f64,
    pub denials: usize,
    pub note: String,
}

#[derive(Debug, PartialEq)]
pub struct Arm {
    pub runs: usize,
    pub passed: usize,
    pub cost: f64,
    pub seconds: f64,
    pub denials: usize,
}

pub fn load_tasks(repo: &Path) -> Result<Vec<Task>, String> {
    let root = std::path::absolute(repo.join("casos/fluxo")).map_err(|e| e.to_string())?;
    let entries =
        std::fs::read_dir(&root).map_err(|e| format!("cannot read {}: {e}", root.display()))?;
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("task.toml").is_file())
        .collect();
    dirs.sort();
    if dirs.is_empty() {
        return Err(format!("no tasks in {}", root.display()));
    }
    dirs.into_iter()
        .map(|dir| {
            let text = std::fs::read_to_string(dir.join("task.toml")).map_err(|e| e.to_string())?;
            let mut task: Task = toml::from_str(&text)
                .map_err(|e| format!("invalid task {}: {e}", dir.display()))?;
            task.id = dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            task.dir = dir;
            Ok(task)
        })
        .collect()
}

fn shell(dir: &Path, script: &str) -> Result<bool, String> {
    Command::new("bash")
        .args(["-c", script])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .map_err(|e| e.to_string())
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

pub fn prepare(
    flow: &Path,
    code_root: &Path,
    task: &Task,
    reference: &str,
) -> Result<tempfile::TempDir, String> {
    let dir = tempfile::Builder::new()
        .prefix("w-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let target = quote(&dir.path().to_string_lossy());
    let export = format!(
        "set -o pipefail; git archive {} | tar -x -C {target}",
        quote(&task.commit)
    );
    if !shell(&code_root.join(&task.repo), &export)? {
        return Err(format!("cannot export {} at {}", task.repo, task.commit));
    }
    let skills = format!(
        "set -o pipefail; rm -rf {target}/.claude/skills && mkdir -p {target}/.claude/skills && git archive {} core/skills | tar -x -C {target}/.claude/skills --strip-components=2",
        quote(reference)
    );
    if !shell(flow, &skills)? {
        return Err(format!("cannot export the skills of {reference}"));
    }
    if !shell(dir.path(), "git init -q && git add -A && git -c user.name=base -c user.email=base@localhost commit -qm base")? {
        return Err("cannot initialise the work repo".into());
    }
    Ok(dir)
}

fn tail(text: &str) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    chars[chars.len().saturating_sub(400)..].iter().collect()
}

pub fn grade(task: &Task, work: &Path) -> Result<(bool, String), String> {
    let hidden = task.dir.join("hidden");
    if hidden.is_dir() {
        let copy = format!("cp -r {}/. .", quote(&hidden.to_string_lossy()));
        if !shell(work, &copy)? {
            return Err(format!("cannot copy the hidden tests of {}", task.id));
        }
    }
    let output = Command::new("bash")
        .args(["-c", &task.gate])
        .current_dir(work)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((output.status.success(), tail(&text)))
}

pub struct Plan<'a> {
    pub flow: &'a Path,
    pub code_root: &'a Path,
    pub refs: [String; 2],
    pub repeat: usize,
    pub budget: f64,
    pub model: String,
}

pub fn run(plan: &Plan, tasks: &[Task], model: &dyn Model) -> Result<(Vec<Trial>, bool), String> {
    let mut trials = Vec::new();
    let mut spent = 0.0;
    for _ in 0..plan.repeat {
        for task in tasks {
            if spent >= plan.budget {
                return Ok((trials, false));
            }
            for (arm, reference) in plan.refs.iter().enumerate() {
                let work = prepare(plan.flow, plan.code_root, task, reference)?;
                let answer = model.ask(work.path(), &plan.model, &task.prompt, true)?;
                spent += answer.cost;
                let (passed, gate) = grade(task, work.path())?;
                let note = if passed {
                    String::new()
                } else {
                    format!("gate: {gate} | agent: {}", tail(&answer.text))
                };
                trials.push(Trial {
                    task: task.id.clone(),
                    arm,
                    passed,
                    note,
                    cost: answer.cost,
                    seconds: answer.seconds,
                    denials: answer.denials,
                });
            }
        }
    }
    Ok((trials, true))
}

pub fn summarize(trials: &[Trial], arm: usize) -> Arm {
    let mine: Vec<&Trial> = trials.iter().filter(|t| t.arm == arm).collect();
    Arm {
        runs: mine.len(),
        passed: mine.iter().filter(|t| t.passed).count(),
        cost: mine.iter().map(|t| t.cost).sum(),
        seconds: mine.iter().map(|t| t.seconds).sum(),
        denials: mine.iter().map(|t| t.denials).sum(),
    }
}

pub fn accept(a: &Arm, b: &Arm, noise: f64) -> bool {
    if a.runs == 0 || a.runs != b.runs || b.passed < a.passed {
        return false;
    }
    let gain = |before: f64, after: f64| before > 0.0 && (before - after) / before > noise;
    let loss = |before: f64, after: f64| before > 0.0 && (after - before) / before > noise;
    (gain(a.cost, b.cost) && !loss(a.seconds, b.seconds))
        || (gain(a.seconds, b.seconds) && !loss(a.cost, b.cost))
}

pub fn violations(changed: &str) -> Vec<String> {
    changed
        .lines()
        .filter(|path| PROTECTED.iter().any(|p| path.starts_with(p)))
        .map(str::to_string)
        .collect()
}

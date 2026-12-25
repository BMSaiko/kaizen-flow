use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

#[derive(Deserialize)]
pub struct Cases {
    pub threshold: f64,
    pub repeat: usize,
    pub skill: Vec<SkillCases>,
}

#[derive(Deserialize)]
pub struct SkillCases {
    pub name: String,
    #[serde(default)]
    pub yes: Vec<String>,
    #[serde(default)]
    pub no: Vec<String>,
}

pub trait Runner: Sync {
    fn run(&self, dir: &Path, prompt: &str) -> Result<Option<String>, String>;
}

#[derive(Debug)]
pub struct Row {
    pub phrase: String,
    pub skill: String,
    pub expected: bool,
    pub activated: Vec<Option<String>>,
    pub hits: usize,
}

#[derive(Debug)]
pub struct Report {
    pub rows: Vec<Row>,
    pub threshold: f64,
}

impl Report {
    pub fn totals(&self) -> BTreeMap<&str, (usize, usize)> {
        let mut totals = BTreeMap::new();
        for row in &self.rows {
            let entry = totals.entry(row.skill.as_str()).or_insert((0, 0));
            entry.0 += row.hits;
            entry.1 += row.activated.len();
        }
        totals
    }

    pub fn passed(&self) -> bool {
        self.totals()
            .values()
            .all(|(hits, runs)| *hits as f64 >= self.threshold * *runs as f64)
    }
}

pub fn load_cases(text: &str) -> Result<Cases, String> {
    let cases: Cases = toml::from_str(text).map_err(|e| format!("invalid cases: {e}"))?;
    if cases.repeat == 0 {
        return Err("invalid cases: repeat must be at least 1".into());
    }
    Ok(cases)
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

pub fn prepare_trial(repo: &Path) -> Result<tempfile::TempDir, String> {
    let dir = tempfile::Builder::new()
        .prefix("w-")
        .tempdir()
        .map_err(|e| format!("cannot create the work dir: {e}"))?;
    let skills = repo.join("core/skills");
    copy_tree(&skills, &dir.path().join(".claude/skills"))
        .map_err(|e| format!("cannot copy {}: {e}", skills.display()))?;
    Ok(dir)
}

pub fn activated_skill(line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    value
        .get("message")?
        .get("content")?
        .as_array()?
        .iter()
        .filter(|block| block.get("name").and_then(|n| n.as_str()) == Some("Skill"))
        .find_map(|block| {
            block
                .get("input")?
                .get("skill")?
                .as_str()
                .map(str::to_string)
        })
}

pub struct Claude {
    pub binary: String,
    pub model: String,
    pub timeout: Duration,
}

impl Runner for Claude {
    fn run(&self, dir: &Path, prompt: &str) -> Result<Option<String>, String> {
        let mut child = Command::new(&self.binary)
            .args(["-p", prompt, "--model", &self.model])
            .args(["--setting-sources", "project", "--strict-mcp-config"])
            .args(["--no-session-persistence", "--max-turns", "4"])
            .args(["--allowedTools", "Skill"])
            .args(["--output-format", "stream-json", "--verbose"])
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", self.binary))?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(skill) = activated_skill(&line) {
                    let _ = send.send(Ok(Some(skill)));
                    return;
                }
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) {
                    if value["type"] == "result" {
                        let failed = value["is_error"] == true && value["subtype"] == "success";
                        let _ = send.send(if failed {
                            Err(format!("model call failed: {}", value["result"]))
                        } else {
                            Ok(None)
                        });
                        return;
                    }
                }
            }
            let _ = send.send(Err("the model call ended without a result".to_string()));
        });
        let outcome = receive
            .recv_timeout(self.timeout)
            .unwrap_or_else(|_| Err("the model call timed out".to_string()));
        let _ = child.kill();
        let _ = child.wait();
        outcome
    }
}

pub fn evaluate(
    cases: &Cases,
    only: Option<&str>,
    repo: &Path,
    runner: &dyn Runner,
    jobs: usize,
) -> Result<Report, String> {
    let mut rows = Vec::new();
    for skill in cases
        .skill
        .iter()
        .filter(|s| only.is_none_or(|o| o == s.name))
    {
        let phrases = skill
            .yes
            .iter()
            .map(|p| (p, true))
            .chain(skill.no.iter().map(|p| (p, false)));
        for (phrase, expected) in phrases {
            rows.push(Row {
                phrase: phrase.clone(),
                skill: skill.name.clone(),
                expected,
                activated: Vec::new(),
                hits: 0,
            });
        }
    }
    if rows.is_empty() {
        return Err(format!("no cases for {}", only.unwrap_or("any skill")));
    }
    let total = rows.len() * cases.repeat;
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(total));
    std::thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, total) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                if index >= total {
                    return;
                }
                let row = index / cases.repeat;
                let outcome =
                    prepare_trial(repo).and_then(|dir| runner.run(dir.path(), &rows[row].phrase));
                if outcome.is_err() {
                    next.store(total, Ordering::SeqCst);
                }
                if let Ok(mut all) = results.lock() {
                    all.push((row, outcome));
                }
            });
        }
    });
    for (row, outcome) in results.into_inner().map_err(|e| e.to_string())? {
        let activated = outcome?;
        let target = &mut rows[row];
        let matched = activated.as_deref() == Some(target.skill.as_str());
        target.hits += usize::from(matched == target.expected);
        target.activated.push(activated);
    }
    Ok(Report {
        rows,
        threshold: cases.threshold,
    })
}

fn summary(activated: &[Option<String>]) -> String {
    let mut names: Vec<&str> = activated
        .iter()
        .map(|a| a.as_deref().unwrap_or("-"))
        .collect();
    names.sort_unstable();
    names.dedup();
    names.join(",")
}

pub fn render(report: &Report) -> String {
    let mut out = String::from("phrase | expected | activated | hits\n");
    for row in &report.rows {
        let negation = if row.expected { "" } else { "!" };
        out.push_str(&format!(
            "{} | {negation}{} | {} | {}/{}\n",
            row.phrase,
            row.skill,
            summary(&row.activated),
            row.hits,
            row.activated.len()
        ));
    }
    for (skill, (hits, runs)) in report.totals() {
        out.push_str(&format!("{skill}: {hits}/{runs}\n"));
    }
    out
}

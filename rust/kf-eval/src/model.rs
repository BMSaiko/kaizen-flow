use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Default, Clone)]
pub struct Answer {
    pub text: String,
    pub cost: f64,
    pub seconds: f64,
    pub denials: usize,
}

pub trait Model: Sync {
    fn ask(&self, dir: &Path, model: &str, prompt: &str, edits: bool) -> Result<Answer, String>;
}

pub fn is_local(model: &str) -> bool {
    model.starts_with("pi:") || model.starts_with("kz-")
}

pub fn command_for(model: &str, prompt: &str, edits: bool) -> Vec<String> {
    let mut command: Vec<String> = Vec::new();
    let mut push = |parts: &[&str]| command.extend(parts.iter().map(|p| p.to_string()));
    if is_local(model) {
        let name = model.strip_prefix("pi:").unwrap_or(model);
        let (provider, name) = name.split_once('/').unwrap_or(("kz-basalt", name));
        push(&[
            "pi",
            "-p",
            "--no-session",
            "--provider",
            provider,
            "--model",
            name,
        ]);
        push(&["--", prompt]);
    } else {
        push(&["claude", "-p", prompt, "--model", model]);
        push(&["--setting-sources", "project", "--strict-mcp-config"]);
        push(&["--no-session-persistence", "--output-format", "json"]);
        if edits {
            push(&["--permission-mode", "acceptEdits"]);
            push(&["--allowedTools", "Skill Bash(cargo:*) Bash(kf sp-validate:*) Bash(kf plan-validate:*) Bash(kf dr-check:*) Bash(git status:*) Bash(git diff:*) Bash(ls:*)"]);
        } else {
            push(&["--allowedTools", "Skill"]);
        }
    }
    command
}

pub fn parse_answer(model: &str, stdout: &str, seconds: f64) -> Result<Answer, String> {
    if is_local(model) {
        return Ok(Answer {
            text: stdout.trim().to_string(),
            seconds,
            ..Answer::default()
        });
    }
    let value: serde_json::Value = serde_json::from_str(stdout.trim())
        .map_err(|_| "the model call returned no result".to_string())?;
    let text = value["result"].as_str().unwrap_or_default().to_string();
    if value["is_error"] == true && value["subtype"] == "success" {
        return Err(format!("model call failed: {text}"));
    }
    Ok(Answer {
        text,
        cost: value["total_cost_usd"].as_f64().unwrap_or(0.0),
        seconds,
        denials: value["permission_denials"].as_array().map_or(0, Vec::len),
    })
}

pub struct Cli {
    pub timeout: Duration,
}

impl Model for Cli {
    fn ask(&self, dir: &Path, model: &str, prompt: &str, edits: bool) -> Result<Answer, String> {
        let command = command_for(model, prompt, edits);
        let started = Instant::now();
        let mut child = Command::new(&command[0])
            .args(&command[1..])
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", command[0]))?;
        let mut stdout = child.stdout.take().ok_or("no stdout")?;
        let reader = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stdout.read_to_string(&mut text);
            text
        });
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if started.elapsed() > self.timeout {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the model call timed out".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let text = reader.join().map_err(|_| "cannot read the model output")?;
        parse_answer(model, &text, started.elapsed().as_secs_f64())
    }
}

use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Off,
    Shadow,
    Enforce,
}

pub fn mode() -> Mode {
    match std::env::var("KF_GUARD").unwrap_or_default().trim() {
        "off" => Mode::Off,
        "shadow" => Mode::Shadow,
        _ => Mode::Enforce,
    }
}

const SENSITIVE_MARKERS: [&str; 6] = [
    ".ssh/",
    ".config/secrets",
    "gh/hosts.yml",
    ".credentials.json",
    ".claude.json",
    "wayvnc/key.pem",
];

pub fn risk_rule(tool: &str, input: &Value) -> Option<&'static str> {
    if tool != "Bash" {
        return None;
    }
    let command = input.get("command").and_then(Value::as_str).unwrap_or("");
    SENSITIVE_MARKERS
        .iter()
        .any(|m| command.contains(m))
        .then_some("sensitive-path")
}

fn log_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("KF_GUARD_LOG") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let home = std::env::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".claude").join("kf-guard.log"))
}

fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

pub fn record(mode: Mode, tool: &str, rule: &str, input: &Value) {
    let Some(path) = log_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let program = input
        .get("command")
        .and_then(Value::as_str)
        .and_then(|c| c.split_whitespace().next())
        .unwrap_or("-");
    let label = match mode {
        Mode::Shadow => "shadow",
        Mode::Enforce => "enforce",
        Mode::Off => "off",
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{} {label} {tool} {rule} {program}", timestamp());
    }
}

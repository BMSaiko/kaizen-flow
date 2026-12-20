use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_COMMAND_CHARS: usize = 300;

pub fn state_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("KF_INFLIGHT_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".local/state/kf/inflight")
}

fn safe_name(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn entry_path(dir: &Path, event: &Value) -> Option<PathBuf> {
    let session = event.get("session_id")?.as_str()?;
    let tool = event
        .get("tool_use_id")
        .and_then(Value::as_str)
        .unwrap_or("none");
    Some(dir.join(format!("{}-{}.json", safe_name(session), safe_name(tool))))
}

fn command_of(event: &Value) -> Option<String> {
    event
        .get("tool_input")?
        .get("command")?
        .as_str()
        .map(|c| c.chars().take(MAX_COMMAND_CHARS).collect())
}

pub fn record(dir: &Path, stdin: &str, owner_pid: u32) -> Result<(), String> {
    let event: Value = serde_json::from_str(stdin).map_err(|e| format!("invalid event: {e}"))?;
    let Some(path) = entry_path(dir, &event) else {
        return Ok(());
    };
    let Some(command) = command_of(&event) else {
        return Ok(());
    };
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let body = json!({
        "session_id": event["session_id"],
        "command": command,
        "pid": owner_pid,
    });
    fs::write(path, body.to_string()).map_err(|e| e.to_string())
}

pub fn clear(dir: &Path, stdin: &str) -> Result<(), String> {
    let event: Value = serde_json::from_str(stdin).map_err(|e| format!("invalid event: {e}"))?;
    if let Some(path) = entry_path(dir, &event) {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

pub fn report<F: Fn(u32) -> bool>(dir: &Path, alive: F) -> Vec<String> {
    let mut lines = Vec::new();
    let Ok(read) = fs::read_dir(dir) else {
        return lines;
    };
    let mut paths: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(entry) = serde_json::from_str::<Value>(&text) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        let pid = entry.get("pid").and_then(Value::as_u64).unwrap_or(0) as u32;
        if pid != 0 && alive(pid) {
            continue;
        }
        let command = entry.get("command").and_then(Value::as_str).unwrap_or("");
        let session = entry
            .get("session_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        lines.push(format!("interrompido: {command} (sessao {session})"));
        let _ = fs::remove_file(&path);
    }
    lines
}

pub fn pid_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

pub fn run(args: &[String], stdin: &str) -> (String, String, i32) {
    run_in(
        &state_dir(),
        args,
        stdin,
        std::os::unix::process::parent_id(),
        pid_alive,
    )
}

pub fn run_in<F: Fn(u32) -> bool>(
    dir: &Path,
    args: &[String],
    stdin: &str,
    owner_pid: u32,
    alive: F,
) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("record") => match record(dir, stdin, owner_pid) {
            Ok(()) => (String::new(), String::new(), 0),
            Err(e) => (String::new(), format!("{e}\n"), 1),
        },
        Some("clear") => match clear(dir, stdin) {
            Ok(()) => (String::new(), String::new(), 0),
            Err(e) => (String::new(), format!("{e}\n"), 1),
        },
        Some("report") => {
            let lines = report(dir, alive);
            if lines.is_empty() {
                (String::new(), String::new(), 0)
            } else {
                let mut out = lines.join("\n");
                out.push_str("\nnao re-correr a cegas: verificar o estado antes\n");
                (out, String::new(), 0)
            }
        }
        _ => (
            String::new(),
            "usage: kf inflight <record|clear|report>\n".into(),
            2,
        ),
    }
}

const SHELLS: &[&str] = &["sh", "bash", "dash", "zsh", "fish"];

pub fn climb<F: Fn(u32) -> Option<(String, u32)>>(start: u32, lookup: F) -> u32 {
    let mut pid = start;
    for _ in 0..8 {
        match lookup(pid) {
            Some((comm, parent)) if SHELLS.contains(&comm.as_str()) && parent > 1 => pid = parent,
            _ => return pid,
        }
    }
    pid
}

pub fn proc_lookup(pid: u32) -> Option<(String, u32)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let comm = stat[open + 1..close].to_string();
    let parent = stat[close + 1..].split_whitespace().nth(1)?.parse().ok()?;
    Some((comm, parent))
}

pub fn owner_pid() -> u32 {
    climb(std::os::unix::process::parent_id(), proc_lookup)
}

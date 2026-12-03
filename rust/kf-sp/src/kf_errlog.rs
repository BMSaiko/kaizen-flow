use crate::kf_erros;
use crate::pytext::{splitlines, strip};
use chrono::Utc;
use regex::Regex;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const MAX_BYTES: u64 = 1024 * 1024;
pub const MAX_MSG: usize = 500;
pub const MAX_ARG: usize = 200;
pub const REDACTED: &str = "***";

fn secret_name() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(
            r"(?i)(token|secret|passw|pwd|api[-_]?key|apikey|auth|credential|cookie|private)",
        )
        .unwrap()
    })
}

fn secret_value() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(
            r"(sk-[A-Za-z0-9_-]{8,}|gh[pousr]_[A-Za-z0-9]{16,}|xox[abp]-[A-Za-z0-9-]{8,}|AKIA[0-9A-Z]{12,}|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----)",
        )
        .unwrap()
    })
}

fn secret_assignment() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(
            r"(?i)\b([A-Za-z0-9_]*(?:token|secret|passw\w*|api[-_]?key|auth)[A-Za-z0-9_]*)=\S+",
        )
        .unwrap()
    })
}

fn sensitive_file() -> &'static Regex {
    static C: OnceLock<Regex> = OnceLock::new();
    C.get_or_init(|| {
        Regex::new(
            r"(?i)(^|[\\/])(\.env(\..*)?|.*\.(key|pem|p12|pfx)|id_rsa.*|secrets\..*|\.secrets.*)$",
        )
        .unwrap()
    })
}

pub fn log_path() -> PathBuf {
    if let Ok(env) = std::env::var("KF_ERRLOG") {
        if !env.is_empty() {
            return PathBuf::from(env);
        }
    }
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        if !base.is_empty() {
            return PathBuf::from(base).join("kaizen-flow").join("errors.jsonl");
        }
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join(".kaizen-flow")
        .join("errors.jsonl")
}

pub fn clean_text(text: &str, limit: usize) -> String {
    let text = secret_value().replace_all(text, REDACTED).into_owned();
    let text = secret_assignment()
        .replace_all(&text, format!("${{1}}={REDACTED}").as_str())
        .into_owned();
    if text.chars().count() <= limit {
        text
    } else {
        let cut: String = text.chars().take(limit).collect();
        format!("{cut}…")
    }
}

pub fn filter_args(argv: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut hide_next = false;
    for a in argv {
        if hide_next {
            out.push(REDACTED.to_string());
            hide_next = false;
            continue;
        }
        if sensitive_file().is_match(a) {
            out.push(REDACTED.to_string());
            continue;
        }
        if a.starts_with('-') && a.contains('=') {
            let name = a.split('=').next().unwrap_or("");
            out.push(if secret_name().is_match(name) {
                format!("{name}={REDACTED}")
            } else {
                clean_text(a, MAX_ARG)
            });
            continue;
        }
        if a.starts_with('-') && secret_name().is_match(a) {
            out.push(a.clone());
            hide_next = true;
            continue;
        }
        out.push(clean_text(a, MAX_ARG));
    }
    out
}

fn branch() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| strip(&String::from_utf8_lossy(&o.stdout)).to_string())
        .unwrap_or_default()
}

fn rotate(path: &std::path::Path) {
    if std::fs::metadata(path).is_ok_and(|m| m.len() >= MAX_BYTES) {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".1");
        let _ = std::fs::rename(path, path.with_file_name(name));
    }
}

fn quote(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

pub fn register(script: &str, message: &str, rc: i32, args: &[String]) -> bool {
    let ts = Utc::now().format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
    let args_json = filter_args(args)
        .iter()
        .map(|a| quote(a))
        .collect::<Vec<_>>()
        .join(", ");
    let mut line = format!(
        "{{\"ts\": {}, \"script\": {}, \"args\": [{}], \"tipo\": \"mensagem\", \"mensagem\": {}, \"branch\": {}, \"rc\": {rc}",
        quote(&ts),
        quote(script),
        args_json,
        quote(&clean_text(message, MAX_MSG)),
        quote(&branch())
    );
    if let Some(ec) = kf_erros::ecs_in(message).into_iter().next() {
        line.push_str(&format!(", \"ec\": {}", quote(&ec)));
    }
    line.push_str("}\n");
    let path = log_path();
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    rotate(&path);
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .is_ok()
}

fn last_line(text: &str) -> String {
    splitlines(text)
        .into_iter()
        .map(strip)
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

pub fn wrap(script: &str, args: &[String], result: (String, String, i32)) -> (String, String, i32) {
    let (out, err, rc) = result;
    if rc != 0 {
        let last = last_line(&err);
        register(
            script,
            if last.is_empty() {
                format!("rc={rc}")
            } else {
                last
            }
            .as_str(),
            rc,
            args,
        );
    }
    (out, err, rc)
}

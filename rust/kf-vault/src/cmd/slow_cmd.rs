use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const THRESHOLD_MS: u64 = 90_000;
const MAX_COMMAND_CHARS: usize = 200;
const LOG_ENV: &str = "KF_SLOW_CMD_LOG";

pub fn normalize(command: &str) -> String {
    let mut out = String::new();
    for token in command.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&mask_token(token));
    }
    let mut collapsed = String::new();
    let mut in_digits = false;
    for c in out.chars() {
        if c.is_ascii_digit() {
            if !in_digits {
                collapsed.push('N');
            }
            in_digits = true;
        } else {
            in_digits = false;
            collapsed.push(c);
        }
    }
    collapsed.chars().take(MAX_COMMAND_CHARS).collect()
}

pub fn is_poll(normalized: &str) -> bool {
    let tokens: Vec<&str> = normalized
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')'))
        .filter(|t| !t.is_empty())
        .collect();
    let has = |word: &str| tokens.contains(&word);
    if has("kf") && has("wait") {
        return false;
    }
    if has("sleep") && (has("until") || has("while") || has("for")) {
        return true;
    }
    has("until") && (has("gh") || has("test") || has("[") || has("[["))
        || normalized.contains("gh pr checks")
        || normalized.contains("gh run watch")
}

fn mask_token(token: &str) -> String {
    if let Some(eq) = token.find('=') {
        let name = &token[..eq];
        let valid = !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !name.chars().next().is_some_and(|c| c.is_ascii_digit());
        if valid {
            return format!("{name}=*");
        }
    }
    token.to_string()
}

pub fn log_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(LOG_ENV) {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(s) if !s.is_empty() => PathBuf::from(s),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".local/state"),
    };
    Some(base.join("kf").join("slow-commands.jsonl"))
}

pub(crate) fn iso_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

fn count_previous(log: &Path, normalized: &str) -> usize {
    let Ok(text) = std::fs::read_to_string(log) else {
        return 0;
    };
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v.get("command").and_then(Value::as_str) == Some(normalized))
        .count()
}

fn append(log: &Path, entry: &Value) -> Result<(), String> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|e| format!("open {}: {e}", log.display()))?;
    writeln!(file, "{entry}").map_err(|e| format!("write {}: {e}", log.display()))
}

pub fn evaluate(raw: &str, log: Option<&Path>, now_secs: u64) -> Result<Option<String>, String> {
    let payload: Value = serde_json::from_str(raw).map_err(|e| format!("invalid input: {e}"))?;
    let Some(duration_ms) = payload.get("duration_ms").and_then(Value::as_u64) else {
        return Ok(None);
    };
    if duration_ms <= THRESHOLD_MS {
        return Ok(None);
    }
    let command = payload
        .get("tool_input")
        .and_then(|v| v.get("command"))
        .and_then(Value::as_str)
        .ok_or_else(|| "missing tool_input.command".to_string())?;
    let normalized = normalize(command);
    let cwd = payload.get("cwd").and_then(Value::as_str).unwrap_or("");
    let seconds = duration_ms / 1_000;
    let mut message = format!(
        "slow command: {seconds}s > {}s `{normalized}`; run commands over 90s in background",
        THRESHOLD_MS / 1_000
    );
    let mut log_error = None;
    match log {
        Some(path) => {
            let repeated = count_previous(path, &normalized) > 0;
            if repeated {
                message.push_str("; repeated, propose script");
            }
            if is_poll(&normalized) {
                message.push_str("; polling loop, use `kf wait <file|pid|pr|cmd> ...`");
            }
            let entry = json!({
                "ts": iso_utc(now_secs),
                "duration_s": seconds,
                "command": normalized,
                "cwd": cwd,
            });
            if let Err(e) = append(path, &entry) {
                log_error = Some(e);
            }
        }
        None => log_error = Some("no log path".to_string()),
    }
    if let Some(e) = log_error {
        eprintln!("kf slow-cmd: {e}");
    }
    Ok(Some(message))
}

pub fn run(_args: &[String]) -> u8 {
    let mut raw = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut raw) {
        eprintln!("kf slow-cmd: stdin: {e}");
        return 0;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let slow = match evaluate(&raw, log_path().as_deref(), now) {
        Ok(message) => message,
        Err(e) => {
            eprintln!("kf slow-cmd: {e}");
            None
        }
    };
    let messages: Vec<String> = [slow, crate::cmd::pr_watch_hint::hint(&raw)]
        .into_iter()
        .flatten()
        .collect();
    if !messages.is_empty() {
        let out = json!({
            "hookSpecificOutput": {
                "hookEventName": "PostToolUse",
                "additionalContext": messages.join("\n"),
            }
        });
        println!("{out}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(duration_ms: u64, command: &str) -> String {
        json!({
            "tool_name": "Bash",
            "cwd": "/work",
            "duration_ms": duration_ms,
            "tool_input": {"command": command},
        })
        .to_string()
    }

    fn temp_log(name: &str) -> PathBuf {
        let dir = kf_test::scratch(&format!("kf-slow-cmd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("nested").join("slow-commands.jsonl")
    }

    #[test]
    fn threshold_edge_90s_is_silent() {
        let log = temp_log("edge90");
        let out = evaluate(&payload(90_000, "sleep 90"), Some(&log), 0).unwrap();
        assert!(out.is_none());
        assert!(!log.exists());
    }

    #[test]
    fn threshold_edge_91s_warns_and_logs() {
        let log = temp_log("edge91");
        let out = evaluate(&payload(91_000, "sleep 91"), Some(&log), 0)
            .unwrap()
            .unwrap();
        assert!(out.contains("91s"));
        assert!(out.contains("sleep N"));
        assert!(!out.contains("repeated"));
        let line = std::fs::read_to_string(&log).unwrap();
        let v: Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["duration_s"], 91);
        assert_eq!(v["command"], "sleep N");
        assert_eq!(v["cwd"], "/work");
        assert_eq!(v["ts"], "1970-01-01T00:00:00Z");
    }

    #[test]
    fn second_run_is_repeated() {
        let log = temp_log("repeat");
        evaluate(&payload(100_000, "cargo build 1"), Some(&log), 0).unwrap();
        let out = evaluate(&payload(120_000, "cargo   build 2"), Some(&log), 0)
            .unwrap()
            .unwrap();
        assert!(out.contains("repeated, propose script"));
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 2);
    }

    #[test]
    fn different_command_is_not_repeated() {
        let log = temp_log("different");
        evaluate(&payload(100_000, "cargo build"), Some(&log), 0).unwrap();
        let out = evaluate(&payload(100_000, "cargo test"), Some(&log), 0)
            .unwrap()
            .unwrap();
        assert!(!out.contains("repeated"));
    }

    #[test]
    fn normalization_collapses_space_digits_and_env_values() {
        assert_eq!(normalize("  a   b\n c "), "a b c");
        assert_eq!(normalize("sleep 120 && echo 7"), "sleep N && echo N");
        assert_eq!(normalize("TOKEN=abc123 run --x"), "TOKEN=* run --x");
        assert_eq!(normalize("a=b=c"), "a=*");
        assert_eq!(normalize("--flag=val"), "--flag=val");
    }

    #[test]
    fn normalization_truncates() {
        let long = "x".repeat(1_000);
        assert_eq!(normalize(&long).chars().count(), MAX_COMMAND_CHARS);
    }

    #[test]
    fn poll_detection() {
        assert!(is_poll("until [ -f /tmp/x ]; do sleep N; done"));
        assert!(is_poll("while true; do sleep N; done"));
        assert!(is_poll("for i in 1 2 3; do gh pr checks N; sleep N; done"));
        assert!(is_poll("gh pr checks N --watch"));
        assert!(is_poll("gh run watch N"));
        assert!(!is_poll("sleep N"));
        assert!(!is_poll("cargo test"));
        assert!(!is_poll("kf wait pr N"));
        assert!(!is_poll("until kf wait file /tmp/x; do sleep N; done"));
    }

    #[test]
    fn poll_gets_wait_suggestion() {
        let log = temp_log("poll");
        let out = evaluate(
            &payload(100_000, "until [ -f /tmp/a ]; do sleep 5; done"),
            Some(&log),
            0,
        )
        .unwrap()
        .unwrap();
        assert!(out.contains("kf wait"));
        let plain = evaluate(&payload(100_000, "cargo build"), Some(&log), 0)
            .unwrap()
            .unwrap();
        assert!(!plain.contains("kf wait"));
    }

    #[test]
    fn missing_duration_is_silent() {
        let raw = json!({"tool_input": {"command": "ls"}}).to_string();
        assert!(evaluate(&raw, None, 0).unwrap().is_none());
    }

    #[test]
    fn malformed_input_is_error() {
        assert!(evaluate("not json", None, 0).is_err());
        assert!(evaluate("", None, 0).is_err());
    }

    #[test]
    fn missing_command_on_slow_call_is_error() {
        let raw = json!({"duration_ms": 200_000, "tool_input": {}}).to_string();
        assert!(evaluate(&raw, None, 0).is_err());
    }

    #[test]
    fn unwritable_log_still_warns() {
        let blocker = temp_log("blocked");
        let dir = blocker.parent().unwrap().parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("nested"), "file").unwrap();
        let out = evaluate(&payload(100_000, "make"), Some(&blocker), 0).unwrap();
        assert!(out.unwrap().contains("slow command"));
    }

    #[test]
    fn missing_log_dir_is_created() {
        let log = temp_log("mkdir");
        assert!(!log.parent().unwrap().exists());
        evaluate(&payload(100_000, "make"), Some(&log), 0).unwrap();
        assert!(log.exists());
    }

    #[test]
    fn iso_utc_known_dates() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_781_222_400), "2026-06-12T00:00:00Z");
        assert_eq!(iso_utc(951_825_600), "2000-02-29T12:00:00Z");
    }
}

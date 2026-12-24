use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const RC_MET: i32 = 0;
pub const RC_FAILED: i32 = 1;
pub const RC_USAGE: i32 = 2;
pub const RC_TIMEOUT: i32 = 124;

const DEFAULT_TIMEOUT_S: f64 = 600.0;
const DEFAULT_INTERVAL_S: f64 = 2.0;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum State {
    Pending,
    Met,
    Failed,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Outcome {
    Met,
    Failed,
    Timeout,
}

impl Outcome {
    pub fn rc(self) -> i32 {
        match self {
            Outcome::Met => RC_MET,
            Outcome::Failed => RC_FAILED,
            Outcome::Timeout => RC_TIMEOUT,
        }
    }
}

pub fn poll(timeout: Duration, interval: Duration, mut check: impl FnMut() -> State) -> Outcome {
    let start = Instant::now();
    loop {
        match check() {
            State::Met => return Outcome::Met,
            State::Failed => return Outcome::Failed,
            State::Pending => {}
        }
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            return Outcome::Timeout;
        }
        std::thread::sleep(interval.min(timeout - elapsed));
    }
}

pub fn classify_checks(json: &str) -> State {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return State::Pending;
    };
    if items.is_empty() {
        return State::Pending;
    }
    let mut pending = false;
    for item in &items {
        match item.get("bucket").and_then(Value::as_str).unwrap_or("") {
            "fail" | "cancel" => return State::Failed,
            "pass" | "skipping" => {}
            _ => pending = true,
        }
    }
    if pending {
        State::Pending
    } else {
        State::Met
    }
}

pub fn pending_checks(json: &str) -> usize {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return 0;
    };
    items
        .iter()
        .filter(|i| {
            !matches!(
                i.get("bucket").and_then(Value::as_str).unwrap_or(""),
                "pass" | "skipping" | "fail" | "cancel"
            )
        })
        .count()
}

fn pid_alive(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists() && !pid_zombie(pid)
}

fn pid_zombie(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| {
            s.rsplit(')')
                .next()
                .map(|r| r.trim_start().starts_with('Z'))
        })
        .unwrap_or(false)
}

fn pr_state(repo: Option<&str>, number: &str, pending: &std::cell::Cell<usize>) -> State {
    let mut cmd = Command::new("gh");
    cmd.args(["pr", "checks", number, "--json", "bucket"]);
    if let Some(r) = repo {
        cmd.args(["--repo", r]);
    }
    match cmd.stderr(Stdio::null()).output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            pending.set(pending_checks(&text));
            classify_checks(&text)
        }
        Err(_) => State::Pending,
    }
}

fn run_state(argv: &[String]) -> State {
    let status = Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => State::Met,
        _ => State::Pending,
    }
}

struct Options {
    timeout: Duration,
    interval: Duration,
    repo: Option<String>,
    rest: Vec<String>,
}

fn seconds(text: &str, flag: &str) -> Result<Duration, String> {
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(Duration::from_secs_f64)
        .ok_or_else(|| format!("{flag}: expected non-negative seconds, got {text}"))
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut timeout = seconds(&DEFAULT_TIMEOUT_S.to_string(), "--timeout")?;
    let mut interval = seconds(&DEFAULT_INTERVAL_S.to_string(), "--interval")?;
    let mut repo = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            rest.extend_from_slice(&args[i + 1..]);
            break;
        }
        let take = |i: usize| {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| format!("{a}: missing value"))
        };
        match a {
            "--timeout" => {
                timeout = seconds(&take(i)?, a)?;
                i += 2;
            }
            "--interval" => {
                interval = seconds(&take(i)?, a)?;
                i += 2;
            }
            "--repo" => {
                repo = Some(take(i)?);
                i += 2;
            }
            _ => {
                rest.push(args[i].clone());
                i += 1;
            }
        }
    }
    Ok(Options {
        timeout,
        interval,
        repo,
        rest,
    })
}

pub const USAGE: &str = "usage: kf wait <file|gone|pid|pr|cmd> <target> [--timeout S] [--interval S] [--repo OWNER/REPO]\n  file <path>       until the path exists\n  gone <path>       until the path no longer exists\n  pid <pid>         until the process exits\n  pr <number>       until all PR checks finish (rc 1 if any fails, rc 124 with pending count on timeout)\n  cmd -- <argv...>  until the command exits 0\nrc: 0 met, 1 failed, 2 usage, 124 timeout";

pub fn run(args: &[String]) -> (String, String, i32) {
    let opts = match parse(args) {
        Ok(o) => o,
        Err(e) => return (String::new(), format!("kf wait: {e}\n{USAGE}\n"), RC_USAGE),
    };
    let Some((kind, target)) = opts.rest.split_first() else {
        return (String::new(), format!("{USAGE}\n"), RC_USAGE);
    };
    let usage = |msg: &str| {
        (
            String::new(),
            format!("kf wait: {msg}\n{USAGE}\n"),
            RC_USAGE,
        )
    };
    let pending = std::cell::Cell::new(0usize);
    let mut detail = String::new();
    let outcome = match kind.as_str() {
        "file" | "gone" => {
            let [path] = target else {
                return usage(&format!("{kind} needs exactly one path"));
            };
            let want = kind == "file";
            poll(opts.timeout, opts.interval, || {
                if Path::new(path).exists() == want {
                    State::Met
                } else {
                    State::Pending
                }
            })
        }
        "pid" => {
            let [pid] = target else {
                return usage("pid needs exactly one pid");
            };
            let Ok(pid) = pid.parse::<u32>() else {
                return usage(&format!("invalid pid {pid}"));
            };
            poll(opts.timeout, opts.interval, || {
                if pid_alive(pid) {
                    State::Pending
                } else {
                    State::Met
                }
            })
        }
        "pr" => {
            let [number] = target else {
                return usage("pr needs exactly one number");
            };
            let outcome = poll(opts.timeout, opts.interval, || {
                pr_state(opts.repo.as_deref(), number, &pending)
            });
            if outcome == Outcome::Timeout {
                detail = format!(" (pending: {})", pending.get());
            }
            outcome
        }
        "cmd" => {
            if target.is_empty() {
                return usage("cmd needs a command after --");
            }
            poll(opts.timeout, opts.interval, || run_state(target))
        }
        other => return usage(&format!("unknown condition {other}")),
    };
    let message = match outcome {
        Outcome::Met => format!("kf wait: {kind} met\n"),
        Outcome::Failed => format!("kf wait: {kind} failed\n"),
        Outcome::Timeout => format!("kf wait: {kind} timed out{detail}\n"),
    };
    match outcome {
        Outcome::Met => (message, String::new(), RC_MET),
        _ => (String::new(), message, outcome.rc()),
    }
}

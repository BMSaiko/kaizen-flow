use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default, Debug)]
pub struct Report {
    pub sessions: u64,
    pub model_ms: u64,
    pub tool_ms: u64,
    pub total_ms: u64,
    pub tool_calls: BTreeMap<String, u64>,
    pub polls: u64,
    pub errors: BTreeMap<String, u64>,
    pub hooks: BTreeMap<String, (u64, u64)>,
    pub tool_errors_total: u64,
}

const CAUSES: &[(&str, &[&str])] = &[
    ("push-guard", &["push-guard"]),
    ("tool-missing", &["No such tool available"]),
    (
        "approval",
        &[
            "requires approval",
            "multiple operations",
            "can't be checked",
            "cannot be checked",
        ],
    ),
    ("inodes", &["No space left on device"]),
    (
        "edit-without-read",
        &["File has not been read yet", "must Read"],
    ),
    ("killed", &["exit code 137", "Exit code 137"]),
    (
        "ask-refused",
        &["user doesn't want to proceed", "was rejected"],
    ),
    ("worktree-guard", &["WORKTREE_GUARD", "worktree"]),
];

fn classify(text: &str) -> &'static str {
    for (label, needles) in CAUSES {
        if needles.iter().any(|n| text.contains(n)) {
            return label;
        }
    }
    "other"
}

fn is_poll(cmd: &str) -> bool {
    let c = cmd.trim_start();
    c.contains("sleep ")
        || c.starts_with("until ")
        || c.contains("; until ")
        || c.contains("&& until ")
        || (c.contains("while ") && c.contains("sleep"))
}

fn result_text(c: &Value) -> String {
    match c.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn session_date(lines: &[Value]) -> Option<String> {
    lines
        .iter()
        .filter_map(|v| v.get("timestamp").and_then(|t| t.as_str()))
        .map(|t| t.chars().take(10).collect::<String>())
        .min()
}

fn add_session(r: &mut Report, lines: &[Value]) {
    r.sessions += 1;
    let mut cost: Option<&Value> = None;
    let mut names: HashMap<String, String> = HashMap::new();
    for v in lines {
        match v.get("type").and_then(|t| t.as_str()) {
            Some("cost-state") => cost = Some(v),
            Some("assistant") => {
                for c in v["message"]["content"].as_array().into_iter().flatten() {
                    if c["type"] == "tool_use" {
                        let name = c["name"].as_str().unwrap_or("?").to_string();
                        *r.tool_calls.entry(name.clone()).or_default() += 1;
                        if let Some(id) = c["id"].as_str() {
                            names.insert(id.to_string(), name.clone());
                        }
                        if name == "Bash" && is_poll(c["input"]["command"].as_str().unwrap_or("")) {
                            r.polls += 1;
                        }
                    }
                }
            }
            Some("user") => {
                for c in v["message"]["content"].as_array().into_iter().flatten() {
                    if c["type"] == "tool_result" && c["is_error"] == true {
                        r.tool_errors_total += 1;
                        *r.errors
                            .entry(classify(&result_text(c)).to_string())
                            .or_default() += 1;
                    }
                }
            }
            Some("attachment") => {
                let a = &v["attachment"];
                if a["type"] == "hook_success" {
                    let cmd = a["command"].as_str().unwrap_or("?").to_string();
                    let e = r.hooks.entry(cmd).or_default();
                    e.0 += 1;
                    e.1 += a["durationMs"].as_u64().unwrap_or(0);
                }
            }
            _ => {}
        }
    }
    if let Some(c) = cost {
        r.model_ms += c["totalAPIDuration"].as_u64().unwrap_or(0);
        r.tool_ms += c["totalToolDuration"].as_u64().unwrap_or(0);
        r.total_ms += c["totalDuration"].as_u64().unwrap_or(0);
    }
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|x| x == "jsonl") {
            out.push(p);
        }
    }
}

pub fn analyze_dir(dir: &Path, since: Option<&str>) -> Report {
    let mut files = Vec::new();
    collect(dir, &mut files);
    files.sort();
    let mut r = Report::default();
    for f in files {
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        let lines: Vec<Value> = text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        if let Some(s) = since {
            match session_date(&lines) {
                Some(d) if d.as_str() >= s => {}
                _ => continue,
            }
        }
        add_session(&mut r, &lines);
    }
    r
}

fn hms(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}h{:02}", s / 3600, (s % 3600) / 60)
}

pub fn render_text(r: &Report) -> String {
    let mut o = String::new();
    o.push_str(&format!(
        "sessions {}\nmodel {}\ntools {}\ntotal {}\npolls {}\ntool errors {}\n",
        r.sessions,
        hms(r.model_ms),
        hms(r.tool_ms),
        hms(r.total_ms),
        r.polls,
        r.tool_errors_total
    ));
    let mut errs: Vec<_> = r.errors.iter().collect();
    errs.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    o.push_str("\nerrors by cause\n");
    for (k, v) in errs {
        o.push_str(&format!("{v:>6}  {k}\n"));
    }
    let mut hooks: Vec<_> = r.hooks.iter().collect();
    hooks.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then(a.0.cmp(b.0)));
    o.push_str("\nhooks by time\n");
    for (k, (n, ms)) in hooks.into_iter().take(10) {
        o.push_str(&format!("{n:>6}  {ms:>8} ms  {k}\n"));
    }
    let mut tools: Vec<_> = r.tool_calls.iter().collect();
    tools.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    o.push_str("\ntool calls\n");
    for (k, v) in tools.into_iter().take(10) {
        o.push_str(&format!("{v:>6}  {k}\n"));
    }
    o
}

pub fn to_json(r: &Report) -> Value {
    json!({
        "sessions": r.sessions,
        "model_ms": r.model_ms,
        "tool_ms": r.tool_ms,
        "total_ms": r.total_ms,
        "polls": r.polls,
        "tool_errors": r.tool_errors_total,
        "errors": r.errors,
        "tool_calls": r.tool_calls,
        "hooks": r.hooks.iter().map(|(k, (n, ms))| (k.clone(), json!({"count": n, "ms": ms}))).collect::<serde_json::Map<_, _>>(),
    })
}

fn default_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".claude").join("projects")
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut dir = default_dir();
    let mut since: Option<String> = None;
    let mut json_out = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" if i + 1 < args.len() => {
                dir = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--since" if i + 1 < args.len() => {
                since = Some(args[i + 1].clone());
                i += 1;
            }
            "--json" => json_out = true,
            other => return (String::new(), format!("usage: kf bottlenecks [--since YYYY-MM-DD] [--dir DIR] [--json] (got {other})\n"), 2),
        }
        i += 1;
    }
    let r = analyze_dir(&dir, since.as_deref());
    if json_out {
        (format!("{}\n", to_json(&r)), String::new(), 0)
    } else {
        (render_text(&r), String::new(), 0)
    }
}

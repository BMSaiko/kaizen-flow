use kf_core::parallel::map_balanced;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default, Debug, Serialize, Deserialize)]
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
    pub approval_patterns: BTreeMap<String, u64>,
    pub gates: BTreeMap<String, GateStat>,
}

impl Report {
    fn merge(&mut self, other: Report) {
        self.sessions += other.sessions;
        self.model_ms += other.model_ms;
        self.tool_ms += other.tool_ms;
        self.total_ms += other.total_ms;
        self.polls += other.polls;
        self.tool_errors_total += other.tool_errors_total;
        add_counts(&mut self.tool_calls, other.tool_calls);
        add_counts(&mut self.errors, other.errors);
        add_counts(&mut self.approval_patterns, other.approval_patterns);
        for (key, (runs, ms)) in other.hooks {
            let e = self.hooks.entry(key).or_default();
            e.0 += runs;
            e.1 += ms;
        }
        for (key, stat) in other.gates {
            let e = self.gates.entry(key).or_default();
            e.runs += stat.runs;
            e.ms += stat.ms;
            e.repeats += stat.repeats;
        }
    }
}

fn add_counts(into: &mut BTreeMap<String, u64>, from: BTreeMap<String, u64>) {
    for (key, n) in from {
        *into.entry(key).or_default() += n;
    }
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GateStat {
    pub runs: u64,
    pub ms: u64,
    pub repeats: u64,
}

const GATE_KINDS: &[&str] = &[
    "cargo test",
    "cargo clippy",
    "cargo nextest",
    "kf sp-gates",
    "kf_quality",
    "pytest",
    "npm test",
    "npx vitest",
    "npx eslint",
    "npx tsc",
];

pub fn gate_kind(command: &str) -> Option<&'static str> {
    GATE_KINDS.iter().copied().find(|k| command.contains(k))
}

fn parse_ts(ts: &str) -> Option<u64> {
    let b = ts.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |a: usize, z: usize| ts.get(a..z)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, se) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let ms = ts
        .get(20..23)
        .and_then(|x| x.parse::<i64>().ok())
        .unwrap_or(0);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    u64::try_from(((days * 24 + h) * 60 + mi) * 60_000 + se * 1000 + ms).ok()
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

const SAFE_PATTERNS: &[&str] = &[
    "git status",
    "git log",
    "git diff",
    "git show",
    "git branch",
    "git rev-parse",
    "git worktree",
    "git add",
    "git commit",
    "git fetch",
    "git -C",
    "cargo test",
    "cargo clippy",
    "cargo fmt",
    "cargo build",
    "cargo check",
    "kf sp-estado",
    "kf sp-list",
    "kf sb-worktree",
    "kf bottlenecks",
    "kf wait",
    "kf parity",
    "kf fase-check",
    "kf sp-journal",
    "kf docs-check",
    "kf context-budget",
    "kf ci-watch",
    "kf sp-gates",
    "kf tab-title",
    "gh pr view",
    "gh pr checks",
    "gh pr list",
    "ls",
    "wc",
    "head",
    "tail",
    "pwd",
    "grep",
    "fd",
    "rg",
    "git switch",
    "git ls-tree",
    "git ls-files",
    "kf docs-for",
    "kf docs-profile",
    "kf docs-spec",
];

pub fn pattern_key(command: &str) -> String {
    let mut rest = command.trim();
    while let Some(after) = rest.strip_prefix("cd ") {
        match after.split_once("&&") {
            Some((_, tail)) => rest = tail.trim(),
            None => break,
        }
    }
    let first_segment = rest
        .split(['\n', ';', '|', '&'])
        .next()
        .unwrap_or("")
        .trim();
    let mut tokens = first_segment.split_whitespace();
    let Some(head) = tokens.next() else {
        return String::new();
    };
    match tokens.next() {
        Some(second) if !second.starts_with('-') || second == "-C" => format!("{head} {second}"),
        _ => head.to_string(),
    }
}

pub fn safe_pattern(key: &str) -> bool {
    SAFE_PATTERNS.contains(&key)
}

pub fn allow_rule(key: &str) -> String {
    format!("Bash({key}:*)")
}

pub fn allowlist(r: &Report) -> (Vec<String>, u64, u64) {
    let total: u64 = r.approval_patterns.values().sum();
    let mut covered = 0;
    let mut rules = Vec::new();
    for (key, n) in &r.approval_patterns {
        if safe_pattern(key) {
            covered += n;
            rules.push(allow_rule(key));
        }
    }
    (rules, covered, total)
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
    let mut commands: HashMap<String, String> = HashMap::new();
    let mut gate_start: HashMap<String, (String, u64)> = HashMap::new();
    let mut gate_seen: HashMap<String, u64> = HashMap::new();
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
                        if name == "Bash" {
                            let command = c["input"]["command"].as_str().unwrap_or("");
                            if is_poll(command) {
                                r.polls += 1;
                            }
                            if let Some(id) = c["id"].as_str() {
                                commands.insert(id.to_string(), command.to_string());
                                if let (Some(kind), Some(ts)) = (
                                    gate_kind(command),
                                    v["timestamp"].as_str().and_then(parse_ts),
                                ) {
                                    gate_start.insert(id.to_string(), (kind.to_string(), ts));
                                    let seen = gate_seen.entry(command.to_string()).or_default();
                                    if *seen > 0 {
                                        r.gates.entry(kind.to_string()).or_default().repeats += 1;
                                    }
                                    *seen += 1;
                                }
                            }
                        }
                    }
                }
            }
            Some("user") => {
                for c in v["message"]["content"].as_array().into_iter().flatten() {
                    if c["type"] == "tool_result" {
                        let started = c["tool_use_id"]
                            .as_str()
                            .and_then(|id| gate_start.remove(id));
                        let ended = v["timestamp"].as_str().and_then(parse_ts);
                        if let (Some((kind, t0)), Some(t1)) = (started, ended) {
                            let g = r.gates.entry(kind).or_default();
                            g.runs += 1;
                            g.ms += t1.saturating_sub(t0);
                        }
                    }
                    if c["type"] == "tool_result" && c["is_error"] == true {
                        r.tool_errors_total += 1;
                        let cause = classify(&result_text(c));
                        *r.errors.entry(cause.to_string()).or_default() += 1;
                        if cause == "approval" {
                            let key = c["tool_use_id"]
                                .as_str()
                                .and_then(|id| commands.get(id))
                                .map(|cmd| pattern_key(cmd))
                                .filter(|k| !k.is_empty());
                            if let Some(key) = key {
                                *r.approval_patterns.entry(key).or_default() += 1;
                            }
                        }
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

#[derive(Serialize, Deserialize)]
struct Cached {
    stamp: (u64, u128),
    part: Option<Report>,
}

fn stamp(path: &Path) -> (u64, u128) {
    let Ok(meta) = fs::metadata(path) else {
        return (0, 0);
    };
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    (meta.len(), modified)
}

fn cache_path(dir: &Path, since: Option<&str>) -> Option<PathBuf> {
    let home = std::env::var("HOME").ok().filter(|h| !h.is_empty())?;
    let binary = stamp(&std::env::current_exe().ok()?);
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&(dir, since, binary), &mut hasher);
    Some(PathBuf::from(home).join(".cache").join("kf").join(format!(
        "bottlenecks-{:016x}.json",
        std::hash::Hasher::finish(&hasher)
    )))
}

fn store(path: &Path, entries: &HashMap<PathBuf, Cached>) {
    let Some(parent) = path.parent() else { return };
    let Ok(text) = serde_json::to_string(entries) else {
        return;
    };
    let partial = path.with_extension(format!("{}.tmp", std::process::id()));
    if fs::create_dir_all(parent).is_ok() && fs::write(&partial, text).is_ok() {
        let _ = fs::rename(&partial, path);
    }
}

pub fn analyze_dir(dir: &Path, since: Option<&str>) -> Report {
    analyze_cached(dir, since, None)
}

pub fn analyze_cached(dir: &Path, since: Option<&str>, cache: Option<&Path>) -> Report {
    let mut files = Vec::new();
    collect(dir, &mut files);
    files.sort();
    let mut entries: HashMap<PathBuf, Cached> = cache
        .and_then(|c| fs::read_to_string(c).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let stale: Vec<(PathBuf, (u64, u128))> = files
        .iter()
        .map(|f| (f.clone(), stamp(f)))
        .filter(|(f, s)| entries.get(f).is_none_or(|c| c.stamp != *s))
        .collect();
    let paths: Vec<PathBuf> = stale.iter().map(|(f, _)| f.clone()).collect();
    let parsed = map_balanced(&paths, |f| scan_session(f, since));
    let dirty = !stale.is_empty() || entries.len() != files.len();
    for ((file, stamp), part) in stale.into_iter().zip(parsed) {
        entries.insert(file, Cached { stamp, part });
    }
    entries.retain(|f, _| files.binary_search(f).is_ok());
    if let Some(cache) = cache.filter(|_| dirty) {
        store(cache, &entries);
    }
    let mut r = Report::default();
    for file in &files {
        if let Some(part) = entries.remove(file).and_then(|c| c.part) {
            r.merge(part);
        }
    }
    r
}

fn scan_session(path: &Path, since: Option<&str>) -> Option<Report> {
    let lines = load_session(path, since)?;
    let mut part = Report::default();
    add_session(&mut part, &lines);
    Some(part)
}

fn load_session(path: &Path, since: Option<&str>) -> Option<Vec<Value>> {
    let text = fs::read_to_string(path).ok()?;
    let lines: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    if let Some(s) = since {
        session_date(&lines).filter(|d| d.as_str() >= s)?;
    }
    Some(lines)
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
    let mut approvals: Vec<_> = r.approval_patterns.iter().collect();
    approvals.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    o.push_str("\napproval requests by command\n");
    for (k, v) in approvals.into_iter().take(15) {
        let mark = if safe_pattern(k) { "allow" } else { "review" };
        o.push_str(&format!("{v:>6}  {mark:<6} {k}\n"));
    }
    let (_, covered, total) = allowlist(r);
    if let Some(percent) = (covered * 100).checked_div(total) {
        o.push_str(&format!(
            "allowlist covers {covered}/{total} ({percent}%)\n"
        ));
    }
    let mut hooks: Vec<_> = r.hooks.iter().collect();
    hooks.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then(a.0.cmp(b.0)));
    o.push_str("\nhooks by time\n");
    for (k, (n, ms)) in hooks.into_iter().take(10) {
        o.push_str(&format!("{n:>6}  {ms:>8} ms  {k}\n"));
    }
    let mut gates: Vec<_> = r.gates.iter().collect();
    gates.sort_by(|a, b| b.1.ms.cmp(&a.1.ms).then(a.0.cmp(b.0)));
    o.push_str("\ngates by time\n");
    for (k, g) in gates {
        o.push_str(&format!(
            "{:>6}  {:>8}  {:>6} repeated  {k}\n",
            g.runs,
            hms(g.ms),
            g.repeats
        ));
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
        "approval_patterns": r.approval_patterns,
        "tool_calls": r.tool_calls,
        "gates": r.gates.iter().map(|(k, g)| (k.clone(), json!({"runs": g.runs, "ms": g.ms, "repeats": g.repeats}))).collect::<serde_json::Map<_, _>>(),
        "hooks": r.hooks.iter().map(|(k, (n, ms))| (k.clone(), json!({"count": n, "ms": ms}))).collect::<serde_json::Map<_, _>>(),
    })
}

fn default_sps_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("kaizen-flow")
        .join("sps")
}

fn open_sp_slugs(root: &Path) -> Vec<String> {
    let mut slugs = Vec::new();
    let Ok(projects) = fs::read_dir(root) else {
        return slugs;
    };
    for project in projects.flatten() {
        for state in ["TODO", "Doing"] {
            let Ok(files) = fs::read_dir(project.path().join(state)) else {
                continue;
            };
            for f in files.flatten() {
                let path = f.path();
                if path.extension().and_then(|e| e.to_str()) == Some("md") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        slugs.push(stem.to_string());
                    }
                }
            }
        }
    }
    slugs
}

pub fn candidates(r: &Report, threshold: u64, sps_root: &Path, date: &str) -> Value {
    let mut found: Vec<(String, u64)> = r
        .errors
        .iter()
        .filter(|(k, v)| k.as_str() != "other" && **v >= threshold)
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    if r.polls >= threshold {
        found.push(("polling".to_string(), r.polls));
    }
    found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let open = open_sp_slugs(sps_root);
    let list: Vec<Value> = found
        .into_iter()
        .map(|(cause, count)| {
            let prefix = format!("gargalo-{cause}");
            let existing = open.iter().find(|s| s.contains(&prefix)).cloned();
            json!({
                "cause": cause,
                "count": count,
                "slug": format!("{prefix}-{date}"),
                "existing": existing,
            })
        })
        .collect();
    json!({"threshold": threshold, "candidates": list})
}

pub fn default_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".claude").join("projects")
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let mut dir = default_dir();
    let mut since: Option<String> = None;
    let mut json_out = false;
    let mut allow_out = false;
    let mut candidates_out = false;
    let mut threshold: u64 = 50;
    let mut sps_dir = default_sps_dir();
    let mut date = String::new();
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
            "--allowlist" => allow_out = true,
            "--candidates" => candidates_out = true,
            "--threshold" if i + 1 < args.len() => {
                match args[i + 1].parse() {
                    Ok(n) => threshold = n,
                    Err(_) => {
                        return (
                            String::new(),
                            format!("kf bottlenecks: invalid --threshold {}\n", args[i + 1]),
                            2,
                        )
                    }
                }
                i += 1;
            }
            "--sps" if i + 1 < args.len() => {
                sps_dir = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--date" if i + 1 < args.len() => {
                date = args[i + 1].clone();
                i += 1;
            }
            other => return (String::new(), format!("usage: kf bottlenecks [--since YYYY-MM-DD] [--dir DIR] [--json] [--allowlist] [--candidates [--threshold N] [--sps DIR] [--date YYYY-MM-DD]] (got {other})\n"), 2),
        }
        i += 1;
    }
    let cache = cache_path(&dir, since.as_deref());
    let r = analyze_cached(&dir, since.as_deref(), cache.as_deref());
    if candidates_out {
        let day = if date.is_empty() {
            since.unwrap_or_else(|| "undated".to_string())
        } else {
            date
        };
        let body = candidates(&r, threshold, &sps_dir, &day);
        return (format!("{body}\n"), String::new(), 0);
    }
    if allow_out {
        let (rules, covered, total) = allowlist(&r);
        let body = json!({
            "permissions": {"allow": rules},
            "covered": covered,
            "total": total,
        });
        return (format!("{body}\n"), String::new(), 0);
    }
    if json_out {
        (format!("{}\n", to_json(&r)), String::new(), 0)
    } else {
        (render_text(&r), String::new(), 0)
    }
}

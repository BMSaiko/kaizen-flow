use crate::pr_watch::{classify, has_no_checks, pr_ref, NO_CHECKS_GRACE_SECS};
use crate::proc;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAILED: [&str; 6] = [
    "FAILURE",
    "ERROR",
    "TIMED_OUT",
    "CANCELLED",
    "ACTION_REQUIRED",
    "STARTUP_FAILURE",
];
const MAX_FLAKE_RETRIES: u32 = 2;
const MAX_GH_FAILURES: u32 = 5;
const EVIDENCE_LINES: usize = 10;
const EVIDENCE_LINE_CHARS: usize = 300;
const DEFAULT_MAX_ITER: u32 = 6;
const MAX_LOG_WAITS: u32 = 5;
const VIEW_FIELDS: &str = "state,mergeable,mergeStateStatus,reviewDecision,statusCheckRollup";

pub trait Gh {
    fn view(&mut self, pr: &str) -> Result<Value, String>;
    fn history(&mut self) -> Result<Value, String>;
    fn cancel(&mut self, run: &str) -> Result<(), String>;
    fn rerun(&mut self, run: &str, failed_only: bool) -> Result<(), String>;
    fn log_failed(&mut self, run: &str) -> Result<String, String>;
    fn worktrees(&mut self) -> Result<String, String>;
    fn merge(&mut self, pr: &str) -> Result<(), String>;
}

pub(crate) struct RealGh {
    pub repo: Option<String>,
}

impl RealGh {
    fn exec(&self, argv: &[&str]) -> Result<String, String> {
        let mut full: Vec<&str> = argv.to_vec();
        if let Some(r) = self.repo.as_deref() {
            full.insert(3.min(full.len()), "-R");
            full.insert(4.min(full.len()), r);
        }
        let s = proc::run(&full, None, Duration::from_secs(120))?;
        if s.rc != 0 {
            let m = s.stderr.trim();
            return Err(if m.is_empty() {
                format!("{} failed (rc {})", argv.join(" "), s.rc)
            } else {
                m.to_string()
            });
        }
        Ok(s.stdout)
    }
}

impl Gh for RealGh {
    fn view(&mut self, pr: &str) -> Result<Value, String> {
        let out = self.exec(&["gh", "pr", "view", pr, "--json", VIEW_FIELDS])?;
        serde_json::from_str(&out).map_err(|e| format!("invalid JSON: {e}"))
    }

    fn history(&mut self) -> Result<Value, String> {
        let out = self.exec(&[
            "gh",
            "run",
            "list",
            "--status",
            "success",
            "--limit",
            "100",
            "--json",
            "workflowName,startedAt,updatedAt",
        ])?;
        serde_json::from_str(&out).map_err(|e| format!("invalid JSON: {e}"))
    }

    fn cancel(&mut self, run: &str) -> Result<(), String> {
        self.exec(&["gh", "run", "cancel", run]).map(|_| ())
    }

    fn rerun(&mut self, run: &str, failed_only: bool) -> Result<(), String> {
        let mut argv = vec!["gh", "run", "rerun", run];
        if failed_only {
            argv.push("--failed");
        }
        self.exec(&argv).map(|_| ())
    }

    fn log_failed(&mut self, run: &str) -> Result<String, String> {
        self.exec(&["gh", "run", "view", run, "--log-failed"])
    }

    fn worktrees(&mut self) -> Result<String, String> {
        self.exec(&["git", "worktree", "list"])
    }

    fn merge(&mut self, pr: &str) -> Result<(), String> {
        self.exec(&["gh", "pr", "merge", pr, "--squash", "--delete-branch"])
            .map(|_| ())
    }
}

pub fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let from = lines.len().saturating_sub(n);
    lines[from..].join("\n")
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn parse_epoch(s: &str) -> Option<i64> {
    let re = kf_core::rx!(r"^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d+)?Z$");
    let c = re.captures(s.trim())?;
    let n = |i: usize| c[i].parse::<i64>().ok();
    let days = days_from_civil(n(1)?, n(2)?, n(3)?);
    Some(days * 86400 + n(4)? * 3600 + n(5)? * 60 + n(6)?)
}

pub fn median(values: &mut [i64]) -> Option<i64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let mid = values.len() / 2;
    Some(if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2
    })
}

pub(crate) fn workflow_medians(history: &Value) -> HashMap<String, i64> {
    let mut groups: HashMap<String, Vec<i64>> = HashMap::new();
    for run in history.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let name = run.get("workflowName").and_then(Value::as_str);
        let start = run
            .get("startedAt")
            .and_then(Value::as_str)
            .and_then(parse_epoch);
        let end = run
            .get("updatedAt")
            .and_then(Value::as_str)
            .and_then(parse_epoch);
        if let (Some(n), Some(s), Some(e)) = (name, start, end) {
            if e >= s {
                groups.entry(n.to_string()).or_default().push(e - s);
            }
        }
    }
    groups
        .into_iter()
        .filter_map(|(k, mut v)| median(&mut v).map(|m| (k, m)))
        .collect()
}

pub fn run_id(url: &str) -> Option<String> {
    let re = kf_core::rx!(r"/actions/runs/(\d+)");
    re.captures(url).map(|c| c[1].to_string())
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn check_name(c: &Value) -> String {
    let n = text(c, "name");
    if n.is_empty() {
        let n = text(c, "context");
        if n.is_empty() {
            "?".into()
        } else {
            n.into()
        }
    } else {
        n.into()
    }
}

fn check_run(c: &Value) -> Option<String> {
    let url = if text(c, "detailsUrl").is_empty() {
        text(c, "targetUrl")
    } else {
        text(c, "detailsUrl")
    };
    run_id(url)
}

fn checks(view: &Value) -> Vec<&Value> {
    view.get("statusCheckRollup")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Failing {
    pub job: String,
    pub run: Option<String>,
    pub cancelled: bool,
}

pub(crate) fn failing_checks(view: &Value) -> Vec<Failing> {
    checks(view)
        .into_iter()
        .filter(|c| {
            let status_context = text(c, "__typename") == "StatusContext"
                || (c.get("state").is_some() && c.get("status").is_none());
            if status_context {
                return FAILED.contains(&text(c, "state").to_uppercase().as_str());
            }
            text(c, "status").eq_ignore_ascii_case("COMPLETED")
                && FAILED.contains(&text(c, "conclusion").to_uppercase().as_str())
        })
        .map(|c| Failing {
            job: check_name(c),
            run: check_run(c),
            cancelled: text(c, "conclusion").eq_ignore_ascii_case("CANCELLED")
                || text(c, "state").eq_ignore_ascii_case("CANCELLED"),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stuck {
    pub job: String,
    pub run: String,
    pub elapsed: i64,
    pub limit: i64,
}

pub(crate) fn stuck_checks(
    view: &Value,
    medians: &HashMap<String, i64>,
    now: i64,
    threshold_secs: i64,
) -> Vec<Stuck> {
    let mut out = Vec::new();
    for c in checks(view) {
        if !text(c, "status").eq_ignore_ascii_case("IN_PROGRESS") {
            continue;
        }
        let (Some(started), Some(run)) = (parse_epoch(text(c, "startedAt")), check_run(c)) else {
            continue;
        };
        let base = medians.get(text(c, "workflowName")).copied().unwrap_or(0);
        let limit = base + threshold_secs;
        let elapsed = now - started;
        if elapsed > limit {
            out.push(Stuck {
                job: check_name(c),
                run,
                elapsed,
                limit,
            });
        }
    }
    out
}

pub fn parse_flakes(content: &str) -> Vec<String> {
    let re = kf_core::rx!(r#"^\s*pattern\s*=\s*"((?:[^"\\]|\\.)*)"\s*$"#);
    content
        .lines()
        .filter_map(|l| re.captures(l).map(|c| c[1].replace("\\\"", "\"")))
        .filter(|p| !p.is_empty())
        .collect()
}

pub(crate) fn is_flake(log: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|p| log.contains(p.as_str()))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Class {
    Real,
    Flaky,
}

impl Class {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Class::Real => "REAL",
            Class::Flaky => "FLAKY",
        }
    }
}

fn log_payload(line: &str) -> String {
    let text = line.rsplit('\t').next().unwrap_or(line).trim();
    let re = kf_core::rx!(r"^\d{4}-\d{2}-\d{2}T[\d:.]+Z\s*");
    let text = re.replace(text, "");
    text.chars().take(EVIDENCE_LINE_CHARS).collect()
}

pub fn summarize_failure(log: &str) -> String {
    let markers = [
        "##[error]",
        "error:",
        "error[",
        "FAILED",
        "panicked",
        "assertion",
    ];
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut out: Vec<String> = Vec::new();
    if let Some(step) = lines.first().and_then(|l| {
        let mut parts = l.split('\t');
        parts.next();
        parts.next().map(|s| s.trim().to_string())
    }) {
        if !step.is_empty() {
            out.push(format!("step: {step}"));
        }
    }
    let room = EVIDENCE_LINES - out.len();
    let hits: Vec<String> = lines
        .iter()
        .filter(|l| markers.iter().any(|m| l.contains(m)))
        .map(|l| log_payload(l))
        .collect();
    if hits.is_empty() {
        let start = lines.len().saturating_sub(room);
        out.extend(lines[start..].iter().map(|l| log_payload(l)));
    } else {
        out.extend(hits.into_iter().take(room));
    }
    out.join("\n")
}

pub(crate) fn classify_failure(log: &str, flakes: &[String]) -> (Class, String) {
    let class = if is_flake(log, flakes) {
        Class::Flaky
    } else {
        Class::Real
    };
    (class, summarize_failure(log))
}

pub struct Options {
    pub max_iter: u32,
    pub interval: Duration,
    pub max_seconds: i64,
    pub threshold_secs: i64,
    pub once: bool,
    pub merge: bool,
    pub flakes: Vec<String>,
}

fn event(state: &str, failing_job: Option<&str>, action: &str, log: Option<&str>) -> String {
    event_value(state, failing_job, action, log).to_string()
}

fn event_value(state: &str, failing_job: Option<&str>, action: &str, log: Option<&str>) -> Value {
    let mut v = json!({"state": state, "failing_job": failing_job, "action": action});
    if let Some(l) = log {
        v["log"] = json!(l);
    }
    v
}

fn event_ex(
    state: &str,
    failing_job: Option<&str>,
    action: &str,
    class: Option<(Class, &str)>,
    reason: Option<&str>,
) -> String {
    let mut v = event_value(state, failing_job, action, None);
    if let Some((c, evidence)) = class {
        v["class"] = json!(c.label());
        v["evidence"] = json!(evidence);
        v["log"] = json!(evidence);
    }
    if let Some(r) = reason {
        v["reason"] = json!(r);
    }
    v.to_string()
}

pub struct Env<'a> {
    pub sleep: &'a mut dyn FnMut(Duration),
    pub now: &'a mut dyn FnMut() -> i64,
    pub out: &'a mut dyn FnMut(String),
}

pub fn watch(pr: &str, gh: &mut dyn Gh, o: &Options, env: &mut Env) -> i32 {
    let start = (env.now)();
    let mut restarted: HashSet<String> = HashSet::new();
    let mut skip_next: HashSet<String> = HashSet::new();
    let mut flake_retries: HashMap<String, u32> = HashMap::new();
    let mut medians: Option<HashMap<String, i64>> = None;
    let mut gh_failures = 0;
    let mut iterations: u32 = 0;
    let mut log_waits = 0;
    let mut last: Option<String> = None;
    let mut emit = |env: &mut Env, line: String| {
        if last.as_deref() != Some(line.as_str()) {
            (env.out)(line.clone());
            last = Some(line);
        }
    };
    loop {
        let view = match gh.view(pr) {
            Ok(v) => {
                gh_failures = 0;
                v
            }
            Err(e) => {
                gh_failures += 1;
                if gh_failures >= MAX_GH_FAILURES {
                    emit(
                        env,
                        event("gh-failed", None, &format!("gave up: {e}"), None),
                    );
                    return 4;
                }
                (env.sleep)(o.interval);
                continue;
            }
        };
        let (state, _) = classify(&view);
        let mut state = state;
        let mut failing = failing_checks(&view);
        let skip = std::mem::take(&mut skip_next);
        if state == "erro" {
            let live: Vec<Failing> = failing
                .iter()
                .filter(|f| match f.run.as_ref() {
                    Some(r) => !skip.contains(r) && !(f.cancelled && restarted.contains(r)),
                    None => true,
                })
                .cloned()
                .collect();
            if live.is_empty() {
                state = "pendente";
            }
            failing = live;
        }
        if state == "pronto"
            && has_no_checks(&view)
            && (env.now)() - start < NO_CHECKS_GRACE_SECS as i64
        {
            state = "sem-checks";
        }
        match state {
            "sem-checks" => {
                emit(env, event("pending", None, "awaiting-checks", None));
            }
            "merged" => {
                emit(env, event("merged", None, "none", None));
                return 0;
            }
            "closed" => {
                emit(env, event("closed", None, "none", None));
                return 2;
            }
            "conflito" => {
                emit(env, event("conflict", None, "none", None));
                return 6;
            }
            "erro" => {
                let mut retried = false;
                let mut waiting = false;
                for f in &failing {
                    let log = f
                        .run
                        .as_deref()
                        .and_then(|r| gh.log_failed(r).ok())
                        .unwrap_or_default();
                    if log.trim().is_empty() && log_waits < MAX_LOG_WAITS {
                        log_waits += 1;
                        waiting = true;
                        emit(env, event("pending", Some(&f.job), "awaiting-log", None));
                        break;
                    }
                    let key = f.run.clone().unwrap_or_else(|| f.job.clone());
                    let tries = flake_retries.get(&key).copied().unwrap_or(0);
                    let (class, evidence) = classify_failure(&log, &o.flakes);
                    if class == Class::Flaky && tries < MAX_FLAKE_RETRIES {
                        if iterations >= o.max_iter {
                            emit(
                                env,
                                event_ex(
                                    "stopped",
                                    Some(&f.job),
                                    "none",
                                    Some((class, &evidence)),
                                    Some("max-iterations"),
                                ),
                            );
                            return 9;
                        }
                        if let Some(r) = f.run.as_deref() {
                            if gh.rerun(r, true).is_ok() {
                                iterations += 1;
                                flake_retries.insert(key, tries + 1);
                                skip_next.insert(r.to_string());
                                emit(
                                    env,
                                    event_ex(
                                        "pending",
                                        Some(&f.job),
                                        "rerun-flake",
                                        Some((class, &evidence)),
                                        None,
                                    ),
                                );
                                retried = true;
                                continue;
                            }
                        }
                    }
                    let reason = match class {
                        Class::Real => "real-failure",
                        Class::Flaky => "flake-retries-exhausted",
                    };
                    emit(
                        env,
                        event_ex(
                            "failed",
                            Some(&f.job),
                            "none",
                            Some((class, &evidence)),
                            Some(reason),
                        ),
                    );
                    return 5;
                }
                if !retried && !waiting {
                    emit(env, event("failed", None, "none", None));
                    return 5;
                }
            }
            "pronto" => {
                if !o.merge {
                    emit(env, event("ready", None, "none", None));
                    return 0;
                }
                if let Ok(list) = gh.worktrees() {
                    (env.out)(event("ready", None, "worktrees-listed", Some(list.trim())));
                }
                return match gh.merge(pr) {
                    Ok(()) => {
                        emit(env, event("merged", None, "squash-merge", None));
                        0
                    }
                    Err(e) => {
                        emit(env, event("merge-failed", None, "none", Some(&e)));
                        5
                    }
                };
            }
            "pendente" => {
                let known = medians.get_or_insert_with(|| {
                    gh.history()
                        .map(|h| workflow_medians(&h))
                        .unwrap_or_default()
                });
                let now = (env.now)();
                let stuck = stuck_checks(&view, known, now, o.threshold_secs);
                if let Some(s) = stuck.first() {
                    if restarted.contains(&s.run) {
                        emit(env, event("infra-stuck", Some(&s.job), "none", None));
                        return 7;
                    }
                    if iterations >= o.max_iter {
                        emit(
                            env,
                            event_ex(
                                "stopped",
                                Some(&s.job),
                                "none",
                                None,
                                Some("max-iterations"),
                            ),
                        );
                        return 9;
                    }
                    let _ = gh.cancel(&s.run);
                    match gh.rerun(&s.run, false) {
                        Ok(()) => {
                            iterations += 1;
                            restarted.insert(s.run.clone());
                            skip_next.insert(s.run.clone());
                            let why = format!("no progress for {} min", s.elapsed / 60);
                            emit(
                                env,
                                event_ex("pending", Some(&s.job), "cancel-rerun", None, Some(&why)),
                            );
                        }
                        Err(e) => {
                            emit(env, event("gh-failed", Some(&s.job), &e, None));
                            return 4;
                        }
                    }
                } else {
                    emit(env, event("pending", None, "none", None));
                }
            }
            _ => {
                emit(env, event("pending", None, "awaiting-review", None));
            }
        }
        if o.once {
            return 0;
        }
        if (env.now)() - start >= o.max_seconds {
            emit(env, event("timeout", None, "none", None));
            return 3;
        }
        (env.sleep)(o.interval);
    }
}

pub struct Lock {
    path: PathBuf,
}

impl Lock {
    pub fn acquire(dir: &std::path::Path, pr: &str) -> Result<Lock, String> {
        let safe: String = pr
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = dir.join(format!("kf-ci-watch-{safe}.lock"));
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(pid) = content.trim().parse::<u32>() {
                if pid != std::process::id()
                    && std::path::Path::new(&format!("/proc/{pid}")).exists()
                {
                    return Err(format!("ci-watch already running for PR {pr} (pid {pid})"));
                }
            }
        }
        std::fs::write(&path, std::process::id().to_string())
            .map_err(|e| format!("cannot write lock {}: {e}", path.display()))?;
        Ok(Lock { path })
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub const USAGE: &str = "usage: kf ci-watch <pr> [--once] [--merge] [--threshold-min N] [--interval S] [--max-min M] [--max-iter N] [--repo OWNER/REPO] [--flakes FILE]\n\nclasses: REAL (stop at once, reason real-failure) | FLAKY (matches flakes.toml, rerun up to 2 times per job)\nstop reasons: real-failure, flake-retries-exhausted, max-iterations (default 6 cancel/rerun actions)\n";

fn repo_name(url: &str) -> String {
    let path = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let mut parts = path.rsplit(['/', ':']);
    let name = parts.next().unwrap_or_default();
    let owner = parts.next().unwrap_or_default();
    format!("{owner}/{name}").to_lowercase()
}

fn record_ci(pr: &str, repo: Option<&str>, state: &str) -> String {
    let command = "kf ci-watch";
    let named = pr
        .split_once("/pull/")
        .map(|(url, _)| url)
        .or(repo)
        .map(repo_name);
    if let Some(name) = named.as_ref() {
        let origin = kf_sp::sp_report::git_out(Path::new("."), &["remote", "get-url", "origin"])
            .map(|u| repo_name(&u));
        if origin.as_ref() != Some(name) {
            return kf_sp::phase_proof::not_recorded(
                command,
                &format!("{name} is not the origin of this checkout"),
            );
        }
    }
    if state == "merged" {
        let slug =
            crate::pr_watch::sp_of_pr(pr, Path::new(".")).unwrap_or_else(|_| "<slug>".into());
        return kf_sp::phase_proof::not_recorded(
            command,
            &format!(
                "PR {pr} was already merged, its checks were not verified; verify them and close with `kf sp-fechar {slug} --auto-evidencia`"
            ),
        );
    }
    if state != "ready" {
        return kf_sp::phase_proof::not_recorded(
            command,
            &format!("PR {pr} was already {state}, its checks were not verified"),
        );
    }
    let root = Path::new(".");
    let place = named.map(|n| format!(" in {n}")).unwrap_or_default();
    match crate::pr_watch::sp_of_pr(pr, root) {
        Ok(slug) => kf_sp::phase_proof::record(
            root,
            Some(&slug),
            kf_sp::phase_proof::Origin::Repository,
            ("fechar", "ci"),
            command,
            &format!("PR {pr} checks green{place}"),
        ),
        Err(e) => kf_sp::phase_proof::not_recorded(command, &e),
    }
}

pub fn run(args: &[String]) -> (String, String, i32) {
    let fail = |m: String| (String::new(), format!("{USAGE}ci-watch: {m}\n"), 2);
    let (mut pr, mut repo, mut flakes_path) = (None, None, None);
    let (mut once, mut merge) = (false, false);
    let (mut threshold, mut interval, mut max_min) = (15i64, 60i64, 120i64);
    let mut max_iter = DEFAULT_MAX_ITER as i64;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--once" => once = true,
            "--merge" => merge = true,
            "--repo" | "--flakes" | "--threshold-min" | "--interval" | "--max-min"
            | "--max-iter" => {
                let Some(v) = it.next() else {
                    return fail(format!("{a} needs a value"));
                };
                match a.as_str() {
                    "--repo" => repo = Some(v.clone()),
                    "--flakes" => flakes_path = Some(v.clone()),
                    _ => {
                        let Ok(n) = v.parse::<i64>() else {
                            return fail(format!("{a}: invalid integer '{v}'"));
                        };
                        match a.as_str() {
                            "--threshold-min" => threshold = n,
                            "--interval" => interval = n,
                            "--max-iter" => max_iter = n,
                            _ => max_min = n,
                        }
                    }
                }
            }
            s if s.starts_with("--") => return fail(format!("unrecognized argument {s}")),
            s => {
                if pr.is_some() {
                    return fail(format!("unrecognized argument {s}"));
                }
                pr = Some(s.to_string());
            }
        }
    }
    let Some(pr) = pr else {
        return fail("the PR argument is required".into());
    };
    let pr = match pr_ref(&pr) {
        Ok(r) => r,
        Err(e) => return (String::new(), format!("{e}\n"), 64),
    };
    let flakes_file = flakes_path.map_or_else(|| PathBuf::from("flakes.toml"), PathBuf::from);
    let flakes = std::fs::read_to_string(flakes_file)
        .ok()
        .map(|c| parse_flakes(&c))
        .unwrap_or_default();
    let _lock = match Lock::acquire(&std::env::temp_dir(), &pr) {
        Ok(l) => l,
        Err(e) => return (String::new(), format!("{e}\n"), 8),
    };
    let o = Options {
        max_iter: max_iter.clamp(0, 1000) as u32,
        interval: Duration::from_secs(interval.max(10) as u64),
        max_seconds: (max_min * 60).max(0),
        threshold_secs: threshold.max(0) * 60,
        once,
        merge,
        flakes,
    };
    let mut gh = RealGh { repo: repo.clone() };
    let t0 = Instant::now();
    let base = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut sleep = |d: Duration| std::thread::sleep(d);
    let mut now = || base + t0.elapsed().as_secs() as i64;
    let mut proven: Option<String> = None;
    let mut out = |l: String| {
        if let Ok(v) = serde_json::from_str::<Value>(&l) {
            match v["state"].as_str() {
                Some("merged") if proven.is_some() || v["action"] == "squash-merge" => {
                    proven = Some("ready".to_string());
                }
                Some(state @ ("ready" | "merged")) => proven = Some(state.to_string()),
                _ => {}
            }
        }
        println!("{l}")
    };
    let mut env = Env {
        sleep: &mut sleep,
        now: &mut now,
        out: &mut out,
    };
    let rc = watch(&pr, &mut gh, &o, &mut env);
    let warning = match proven.filter(|_| rc == 0) {
        Some(state) => record_ci(&pr, repo.as_deref(), &state),
        None => String::new(),
    };
    (String::new(), warning, rc)
}

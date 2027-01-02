use crate::frontmatter::{gate_timeout, linhas};
use crate::gates::{command_unquoted, forbidden, problems, Gate};
use crate::pyargs::{parse, py_int, Args, Opt, AJUDA};
use crate::pydump::dumps;
use crate::pytext::{is_space, splitlines, strip, universal_newlines};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const DEFAULT_TIMEOUT: u64 = 300;
pub const NO_COMMAND_RC: i32 = 3;
pub const LIMIT_RC: i32 = 4;
const TESTS_HEADING: &str = "## Testes";
pub const USAGE: &str = "usage: kf sp-gates [-h] [--sugerir REPO] [--repo REPO] [--perfil REPO]\n                   [--full] [--testes REPO] [--sp SP] [--timeout TIMEOUT]\n                   [path]\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Blocking,
    Advisory,
}

#[derive(Clone, Debug)]
pub struct RunGate {
    pub cmd: String,
    pub cwd: String,
    pub timeout: u64,
    pub inputs: Vec<String>,
    pub cache: bool,
    pub timeout_declared: bool,
    pub mode: Mode,
}

impl RunGate {
    pub fn new(cmd: &str, cwd: &str, timeout: u64) -> RunGate {
        RunGate {
            cmd: cmd.to_string(),
            cwd: cwd.to_string(),
            timeout,
            inputs: Vec::new(),
            cache: true,
            timeout_declared: false,
            mode: Mode::Blocking,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub cmd: String,
    pub rc: i32,
    pub timeout: bool,
    pub secs: f64,
    pub tail: String,
    pub cached: bool,
    pub mode: Mode,
}

fn expand_user(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if home.is_empty() {
        return path.to_string();
    }
    if path == "~" {
        return home;
    }
    match path.strip_prefix("~/") {
        Some(rest) => format!("{}/{rest}", home.trim_end_matches('/')),
        None => path.to_string(),
    }
}

fn attribute(line: &str) -> Option<(&'static str, &str)> {
    if !line.chars().next().is_some_and(is_space) {
        return None;
    }
    let rest = line.trim_start_matches(is_space);
    ["cwd", "timeout", "inputs", "cache"]
        .into_iter()
        .find_map(|key| {
            rest.strip_prefix(key)
                .and_then(|r| r.strip_prefix(':'))
                .map(|r| (key, strip(r)))
        })
}

fn is_gates_header(line: &str) -> bool {
    line.strip_prefix("gates:")
        .is_some_and(|r| strip(r).is_empty())
}

pub fn parse_run_gates(text: &str) -> Vec<RunGate> {
    let mut gates: Vec<RunGate> = Vec::new();
    let mut in_gates = false;
    let fallback = gate_timeout(text, DEFAULT_TIMEOUT);
    for line in linhas(text) {
        if is_gates_header(line) {
            in_gates = true;
            continue;
        }
        if !in_gates {
            continue;
        }
        if line.chars().next().is_some_and(|c| !is_space(c)) {
            break;
        }
        if let Some(cmd) = command_unquoted(line) {
            gates.push(RunGate::new(&cmd, ".", fallback));
            continue;
        }
        let (Some((key, value)), Some(current)) = (attribute(line), gates.last_mut()) else {
            continue;
        };
        match key {
            "timeout" => {
                if let Some(n) = py_int(value) {
                    current.timeout = n.max(0) as u64;
                    current.timeout_declared = true;
                }
            }
            "inputs" => {
                current.inputs = value
                    .split(',')
                    .filter(|x| !strip(x).is_empty())
                    .map(|x| strip(x).trim_matches(['\'', '"']).to_string())
                    .collect();
            }
            "cache" => {
                current.cache = !matches!(
                    strip(value).to_ascii_lowercase().as_str(),
                    "false" | "off" | "no" | "0"
                );
            }
            _ => current.cwd = expand_user(value.trim_matches(['\'', '"'])),
        }
    }
    gates
}

pub fn gate_problems(gates: &[RunGate]) -> Vec<String> {
    let plain: Vec<Gate> = gates.iter().map(|g| Gate { cmd: g.cmd.clone() }).collect();
    problems(&plain)
}

pub fn warnings(gates: &[RunGate]) -> Vec<String> {
    let full_suite = kf_core::rx!(r"\bpytest\s+scripts\b");
    gates
        .iter()
        .enumerate()
        .filter(|(_, g)| {
            !g.timeout_declared
                && full_suite
                    .find_iter(&g.cmd)
                    .any(|m| !g.cmd[m.end()..].starts_with('/'))
        })
        .map(|(i, g)| {
            format!(
                "aviso: gate {} parece suite completa sem `timeout:` (defeito {DEFAULT_TIMEOUT} s): declarar `timeout:` no SP ({})",
                i + 1,
                strip(&g.cmd)
            )
        })
        .collect()
}

fn normalized(path: &str) -> String {
    crate::sp_proof::normalizar(path)
}

fn resolved(path: &str) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        let p = PathBuf::from(normalized(path));
        if p.is_absolute() {
            p
        } else {
            std::env::current_dir().unwrap_or_default().join(p)
        }
    })
}

fn matched_files(gate: &RunGate) -> BTreeSet<PathBuf> {
    let base = normalized(&gate.cwd);
    let options = glob::MatchOptions {
        case_sensitive: true,
        require_literal_separator: true,
        require_literal_leading_dot: false,
    };
    let mut files = BTreeSet::new();
    for pattern in &gate.inputs {
        let full = if base == "." {
            pattern.clone()
        } else {
            format!("{}/{pattern}", glob::Pattern::escape(&base))
        };
        let Ok(paths) = glob::glob_with(&full, options) else {
            continue;
        };
        for path in paths.flatten().filter(|p| p.is_file()) {
            let relative = if base == "." {
                path
            } else {
                path.strip_prefix(&base)
                    .map(Path::to_path_buf)
                    .unwrap_or(path)
            };
            files.insert(relative);
        }
    }
    files
}

const IMPURE_PREFIXES: [&str; 5] = ["kf ci-watch", "gh ", "kf pr-", "git fetch", "git ls-remote"];

fn is_impure(cmd: &str) -> bool {
    let c = cmd.trim_start();
    IMPURE_PREFIXES.iter().any(|p| c.starts_with(p))
}

fn git_out(cwd: &str, args: &[&str]) -> Option<Vec<u8>> {
    let out = kf_git::command_in(resolved(cwd)).args(args).output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn tree_state(gate: &RunGate, hasher: &mut Sha256) -> Option<()> {
    let top = git_out(&gate.cwd, &["rev-parse", "--show-toplevel"])?;
    let top = PathBuf::from(String::from_utf8_lossy(&top).trim().to_string());
    hasher.update(git_out(&gate.cwd, &["rev-parse", "HEAD"]).unwrap_or_default());
    let diff = git_out(
        &gate.cwd,
        &[
            "diff",
            "HEAD",
            "--binary",
            "--ignore-submodules=none",
            "--submodule=short",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
        ],
    )?;
    if String::from_utf8_lossy(&diff)
        .lines()
        .any(|l| l.starts_with("+Subproject commit ") && l.ends_with("-dirty"))
    {
        return None;
    }
    hasher.update(diff);
    let root = top.to_string_lossy();
    let untracked = git_out(&root, &["ls-files", "-o", "--exclude-standard", "-z"])?;
    for name in untracked.split(|b| *b == 0).filter(|n| !n.is_empty()) {
        if name.ends_with(b"/") {
            return None;
        }
        hasher.update(name);
        let rel = String::from_utf8_lossy(name).to_string();
        let path = top.join(rel);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        hasher.update(meta.permissions().mode().to_le_bytes());
        if meta.is_symlink() {
            hasher.update(
                std::fs::read_link(&path)
                    .ok()?
                    .as_os_str()
                    .as_encoded_bytes(),
            );
        } else {
            hasher.update(std::fs::read(&path).ok()?);
        }
    }
    Some(())
}

pub fn input_hash(gate: &RunGate) -> Option<String> {
    if !gate.cache || is_impure(&gate.cmd) {
        return None;
    }
    let base = normalized(&gate.cwd);
    let mut hasher = Sha256::new();
    hasher.update(gate.cmd.as_bytes());
    if gate.inputs.is_empty() {
        tree_state(gate, &mut hasher)?;
    } else {
        for relative in matched_files(gate) {
            hasher.update(relative.to_string_lossy().as_bytes());
            let full = if base == "." {
                relative.clone()
            } else {
                Path::new(&base).join(&relative)
            };
            hasher.update(std::fs::read(full).unwrap_or_default());
        }
    }
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

fn load_cache(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

fn dump_cache(cache: &Map<String, Value>) -> String {
    if cache.is_empty() {
        return "{}".to_string();
    }
    let rows: Vec<String> = cache
        .iter()
        .map(|(k, v)| {
            format!(
                " {}: {}",
                dumps(&Value::String(k.clone()), true),
                dumps(v, true)
            )
        })
        .collect();
    format!("{{\n{}\n}}", rows.join(",\n"))
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round_ties_even() / 10.0
}

fn tail_of(out: &str) -> String {
    let lines = splitlines(strip(out));
    lines[lines.len().saturating_sub(10)..].join("\n")
}

fn drain<R: Read + Send + 'static>(
    mut reader: R,
    sink: Arc<Mutex<Vec<u8>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if let Ok(mut buf) = sink.lock() {
                buf.extend_from_slice(&chunk[..n]);
            }
        }
    })
}

fn snapshot(sink: &Arc<Mutex<Vec<u8>>>) -> String {
    let bytes = sink.lock().map(|b| b.clone()).unwrap_or_default();
    universal_newlines(&String::from_utf8_lossy(&bytes))
}

fn execute(gate: &RunGate) -> (i32, bool, String) {
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(&gate.cmd)
        .current_dir(&gate.cwd)
        .env_remove("KF_ROOT")
        .env_remove(kf_wt::redirect::REDIRECTED)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => return (127, false, e.to_string()),
    };
    let out_sink = Arc::new(Mutex::new(Vec::new()));
    let err_sink = Arc::new(Mutex::new(Vec::new()));
    let readers: Vec<_> = [
        child.stdout.take().map(|r| drain(r, out_sink.clone())),
        child.stderr.take().map(|r| drain(r, err_sink.clone())),
    ]
    .into_iter()
    .flatten()
    .collect();
    let deadline = Instant::now() + Duration::from_secs(gate.timeout);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                for r in readers {
                    let _ = r.join();
                }
                let rc = status
                    .code()
                    .unwrap_or_else(|| -status.signal().unwrap_or(0));
                return (rc, false, snapshot(&out_sink) + &snapshot(&err_sink));
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = Command::new("kill")
                    .args(["-KILL", &format!("-{}", child.id())])
                    .stderr(Stdio::null())
                    .status();
                let _ = child.kill();
                let _ = child.wait();
                std::thread::sleep(Duration::from_millis(50));
                return (124, true, snapshot(&out_sink));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => return (127, false, e.to_string()),
        }
    }
}

pub fn run_gates(gates: &[RunGate], cache_path: Option<&Path>) -> Vec<Outcome> {
    execute_gates(gates, cache_path, true)
}

pub fn rerun_gates(gates: &[RunGate], cache_path: Option<&Path>) -> Vec<Outcome> {
    execute_gates(gates, cache_path, false)
}

pub fn remember(cache_path: &Path, gate: &RunGate, digest: Option<String>, green: bool) {
    let Some(digest) = digest else {
        return;
    };
    let green = green && input_hash(gate).as_ref() == Some(&digest);
    let _lock = lock_cache(cache_path);
    let mut cache = load_cache(cache_path);
    record(&mut cache, cache_key(gate), digest, green);
    save_cache(cache_path, &cache);
}

pub fn default_cache_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("kf").join("sp-gates.json")
}

fn cache_key(gate: &RunGate) -> String {
    format!("{}::{}", resolved(&gate.cwd).display(), gate.cmd)
}

fn record(cache: &mut Map<String, Value>, key: String, digest: String, green: bool) {
    if green {
        cache.insert(key, Value::String(digest));
    } else {
        cache.shift_remove(&key);
    }
}

fn lock_cache(path: &Path) -> Option<std::fs::File> {
    std::fs::create_dir_all(path.parent()?).ok()?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))
        .ok()?;
    file.lock().ok()?;
    Some(file)
}

fn save_cache(path: &Path, cache: &Map<String, Value>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let staged = path.with_extension(format!("{}.tmp", std::process::id()));
    if std::fs::write(&staged, dump_cache(cache)).is_ok() {
        let _ = std::fs::rename(&staged, path);
    }
}

fn execute_gates(gates: &[RunGate], cache_path: Option<&Path>, reuse: bool) -> Vec<Outcome> {
    let mut results: Vec<Outcome> = Vec::new();
    for g in gates {
        let digest = cache_path.and_then(|_| input_hash(g));
        let green = digest.is_some()
            && cache_path
                .map(load_cache)
                .is_some_and(|c| c.get(&cache_key(g)).and_then(Value::as_str) == digest.as_deref());
        if reuse && green {
            results.push(Outcome {
                cmd: g.cmd.clone(),
                rc: 0,
                timeout: false,
                secs: 0.0,
                tail: String::new(),
                cached: true,
                mode: g.mode,
            });
            continue;
        }
        let start = Instant::now();
        let (rc, timed_out, out) = execute(g);
        results.push(Outcome {
            cmd: g.cmd.clone(),
            rc,
            timeout: timed_out,
            secs: round1(start.elapsed().as_secs_f64()),
            tail: tail_of(&out),
            cached: false,
            mode: g.mode,
        });
        if let Some(path) = cache_path {
            remember(path, g, digest, rc == 0);
        }
        if rc != 0 && g.mode == Mode::Blocking {
            break;
        }
    }
    results
}

pub fn summary(results: &[Outcome]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for r in results {
        let flag = if r.timeout { " TIMEOUT" } else { "" };
        let when = if r.cached {
            "cache".to_string()
        } else {
            format!("{:.1} s", r.secs)
        };
        let mode = if r.mode == Mode::Advisory {
            " [consultivo]"
        } else {
            ""
        };
        lines.push(format!("- `{}`{mode} rc={}{flag} ({when})", r.cmd, r.rc));
        if !r.tail.is_empty() {
            lines.extend(splitlines(&r.tail).iter().map(|t| format!("    {t}")));
        }
    }
    lines.join("\n")
}

pub fn table(results: &[Outcome], total: usize) -> String {
    let mut rows = vec![
        "| # | comando | RC | estado |".to_string(),
        "|---|---|---|---|".to_string(),
    ];
    for (i, r) in results.iter().enumerate() {
        let mut state = if r.timeout {
            "TIMEOUT"
        } else if r.cached {
            "cache"
        } else if r.rc == 0 {
            "verde"
        } else {
            "VERMELHO"
        }
        .to_string();
        if r.mode == Mode::Advisory {
            let ok = state == "verde" || state == "cache";
            state = format!("consultivo {}", if ok { "verde" } else { "aviso" });
        }
        rows.push(format!("| {} | `{}` | {} | {state} |", i + 1, r.cmd, r.rc));
    }
    for i in results.len() + 1..=total {
        rows.push(format!("| {i} | — | — | não correu |"));
    }
    rows.join("\n")
}

pub fn succeeded(results: &[Outcome], gates: &[RunGate]) -> bool {
    results.len() == gates.len()
        && results
            .iter()
            .all(|r| r.rc == 0 || r.mode == Mode::Advisory)
}

pub fn detect_gates(repo: &Path) -> Vec<String> {
    if repo.join("scripts").join("test-fast.py").exists() {
        return vec![
            "kf context-budget".to_string(),
            "python -I scripts/test-fast.py".to_string(),
        ];
    }
    if repo
        .join("rust")
        .join("sb")
        .join("src")
        .join("test_fast.rs")
        .exists()
    {
        return vec!["kf context-budget".to_string(), "sb test-fast".to_string()];
    }
    let mut cmds: Vec<String> = Vec::new();
    if repo.join("src-tauri").join("Cargo.toml").exists() {
        cmds.push("cargo check --manifest-path src-tauri/Cargo.toml".to_string());
    }
    for manifest in ["rust/Cargo.toml", "Cargo.toml"] {
        if repo.join(manifest).exists() {
            cmds.push(format!("cargo test --manifest-path {manifest}"));
            cmds.push(format!(
                "cargo clippy --manifest-path {manifest} --all-targets -- -D warnings"
            ));
            break;
        }
    }
    if repo.join("package.json").exists() {
        let scripts = std::fs::read_to_string(repo.join("package.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("scripts").and_then(Value::as_object).cloned())
            .unwrap_or_default();
        for n in ["lint", "typecheck", "build"] {
            if scripts.contains_key(n) {
                cmds.push(format!("npm run {n}"));
            }
        }
        if repo.join("tsconfig.json").exists() && !scripts.contains_key("typecheck") {
            cmds.push("npx tsc --noEmit --strict".to_string());
        }
        if scripts.contains_key("test") {
            cmds.push("npm test".to_string());
        }
    }
    let python = ["pyproject.toml", "pytest.ini", "setup.cfg"]
        .iter()
        .any(|f| repo.join(f).exists());
    if python {
        if repo.join("ruff.toml").exists() || repo.join(".ruff.toml").exists() {
            cmds.push("python -m ruff check .".to_string());
        }
        if repo.join("mypy.ini").exists() {
            cmds.push("python -m mypy .".to_string());
        }
        cmds.push("python -m pytest -q".to_string());
    }
    cmds
}

pub fn suggestion(repo: &Path) -> String {
    let cmds = detect_gates(repo);
    if cmds.is_empty() {
        return String::new();
    }
    let rows: Vec<String> = cmds
        .iter()
        .map(|c| format!("  - cmd: {c}\n    timeout: 300"))
        .collect();
    format!("gates:\n{}", rows.join("\n"))
}

pub(crate) fn suggested_profile(repo: &Path) -> String {
    let mut blocking = detect_gates(repo);
    if repo.join("quality-baseline.json").exists() && repo.join("rust").join("kf-quality").exists()
    {
        blocking.push("kf quality-ratchet --repo .".to_string());
    }
    let value = json!({"qualidade": {"bloqueantes": blocking, "consultivos": []}});
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

fn string_list(profile: &Value, key: &str) -> Vec<String> {
    profile
        .get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn merge_profile(gates: &[RunGate], profile: Option<&Value>, repo: &str) -> Vec<RunGate> {
    let mut out: Vec<RunGate> = gates
        .iter()
        .map(|g| RunGate {
            mode: Mode::Blocking,
            ..g.clone()
        })
        .collect();
    if profile.is_none() {
        return out;
    }
    let mut seen: BTreeSet<String> = gates.iter().map(|g| strip(&g.cmd).to_string()).collect();
    let mut extra: Vec<(String, Mode)> = Vec::new();
    if let Some(p) = profile {
        extra.extend(
            string_list(p, "bloqueantes")
                .into_iter()
                .map(|c| (c, Mode::Blocking)),
        );
    }
    if let Some(p) = profile {
        extra.extend(
            string_list(p, "consultivos")
                .into_iter()
                .map(|c| (c, Mode::Advisory)),
        );
    }
    extra.sort_by_key(|(_, m)| *m != Mode::Blocking);
    for (cmd, mode) in extra {
        if seen.insert(cmd.clone()) {
            let mut gate = RunGate::new(&cmd, repo, DEFAULT_TIMEOUT);
            gate.mode = mode;
            out.push(gate);
        }
    }
    out
}

pub fn test_cmd(repo: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(repo.join("kaizen.config.json")).ok()?;
    let cfg: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let cmd = cfg.get("test")?.get("cmd")?.as_str()?;
    (!strip(cmd).is_empty()).then(|| strip(cmd).to_string())
}

pub fn tests_phase(repo: &Path, timeout: u64) -> (i32, Vec<Outcome>) {
    let Some(cmd) = test_cmd(repo) else {
        return (NO_COMMAND_RC, Vec::new());
    };
    if forbidden(&cmd).is_some() {
        return (2, Vec::new());
    }
    let gate = RunGate::new(&cmd, &repo.to_string_lossy(), timeout);
    let results = run_gates(&[gate], None);
    (if results[0].rc == 0 { 0 } else { 1 }, results)
}

pub fn attempts(text: &str) -> u32 {
    let re = kf_core::rx!(r"(?m)^- tentativa \d+: .*? rc=(\d+)");
    re.captures_iter(text)
        .fold(0, |n, c| if &c[1] == "0" { 0 } else { n + 1 })
}

pub fn register(
    sp_path: &Path,
    results: &[Outcome],
    warning: Option<&str>,
    stamp: &str,
) -> std::io::Result<usize> {
    let raw = String::from_utf8(std::fs::read(sp_path)?)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let crlf = raw.contains("\r\n");
    let normal = raw.replace("\r\n", "\n");
    let mut lines: Vec<String> = normal
        .trim_end_matches('\n')
        .split('\n')
        .map(str::to_string)
        .collect();
    let mut total = lines
        .iter()
        .filter(|l| l.starts_with("- tentativa "))
        .count();
    let new = match results.first() {
        Some(r) => {
            let state = if r.timeout {
                "TIMEOUT"
            } else if r.rc == 0 {
                "verde"
            } else {
                "VERMELHO"
            };
            total += 1;
            format!(
                "- tentativa {total}: `{}` rc={} {state} ({:.1} s) — {stamp}",
                r.cmd, r.rc, r.secs
            )
        }
        None => format!(
            "- aviso: {} — {stamp}",
            warning.unwrap_or("testes não correram")
        ),
    };
    match lines.iter().position(|l| l == TESTS_HEADING) {
        Some(idx) => {
            let mut i = idx + 1;
            while i < lines.len() && !lines[i].starts_with("## ") {
                i += 1;
            }
            while strip(&lines[i - 1]).is_empty() {
                i -= 1;
            }
            lines.insert(i, new);
        }
        None => {
            lines.push(String::new());
            lines.push(TESTS_HEADING.to_string());
            lines.push(new);
        }
    }
    let eol = if crlf { "\r\n" } else { "\n" };
    std::fs::write(sp_path, lines.join(eol) + eol)?;
    Ok(total)
}

pub fn record_gate_run(sp_path: &Path, green: bool) -> std::io::Result<()> {
    let raw = std::fs::read_to_string(sp_path)?;
    let eol = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = raw.lines().map(str::to_string).collect();
    if lines.first().map(String::as_str) != Some("---") {
        return Ok(());
    }
    let Some(close) = lines.iter().skip(1).position(|l| l == "---").map(|i| i + 1) else {
        return Ok(());
    };
    let front = &lines[1..close];
    if front.iter().any(|l| l == "gates_verde: sim") {
        return Ok(());
    }
    let found = front
        .iter()
        .position(|l| l.starts_with("gates_tentativas:"));
    let previous: u32 = found
        .and_then(|i| front[i].rsplit(':').next()?.trim().parse().ok())
        .unwrap_or(0);
    let entry = format!("gates_tentativas: {}", previous + 1);
    match found {
        Some(i) => lines[i + 1] = entry,
        None => lines.insert(close, entry),
    }
    if green {
        let at = lines
            .iter()
            .skip(1)
            .position(|l| l == "---")
            .map_or(close, |i| i + 1);
        lines.insert(at, "gates_verde: sim".to_string());
    }
    std::fs::write(sp_path, lines.join(eol) + eol)
}

fn now_stamp() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%d %H:%M").to_string()
}

pub(crate) fn should_stop(text: &str) -> bool {
    kf_core::da_stop::should_stop(text, i64::from(attempts(text)))
}

fn repo_root() -> PathBuf {
    kf_wt::root::vault_root()
}

pub(crate) fn resolve_sp(arg: &str, _roots: &[PathBuf]) -> Option<PathBuf> {
    let p = Path::new(arg);
    if arg.ends_with(".md") || p.exists() {
        return p.exists().then(|| p.to_path_buf());
    }
    if let Some(sp) = crate::sp_resolve::central_sps()
        .into_iter()
        .find(|s| s.slug == arg)
    {
        return Some(sp.path);
    }
    let loc = crate::sp_find::locate_central(arg);
    loc.sps
        .iter()
        .find(|s| s.slug == arg)
        .map(|sp| sp.path.clone())
}

fn read_error_name(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::NotFound => "FileNotFoundError",
        std::io::ErrorKind::PermissionDenied => "PermissionError",
        std::io::ErrorKind::InvalidData => "UnicodeDecodeError",
        _ if e.raw_os_error() == Some(21) => "IsADirectoryError",
        _ => "OSError",
    }
}

fn read_sp(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    String::from_utf8(bytes)
        .map(|t| universal_newlines(&t))
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

type Out = (String, String, i32);

pub fn parse_json(args: &[String]) -> Out {
    let [path] = args else {
        return (
            String::new(),
            "usage: kf sp-gates-parse <sp.md>\n".to_string(),
            2,
        );
    };
    let read = if path == "-" {
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf).and_then(|_| {
            String::from_utf8(buf)
                .map(|t| universal_newlines(&t))
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        })
    } else {
        read_sp(Path::new(path))
    };
    match read {
        Ok(text) => {
            let gates = parse_run_gates(&text);
            let doc = serde_json::json!({
                "cmds": gates.iter().map(|g| g.cmd.clone()).collect::<Vec<_>>(),
                "problems": gate_problems(&gates),
            });
            (format!("{doc}\n"), String::new(), 0)
        }
        Err(e) => (
            String::new(),
            format!("{path}: erro de leitura ({})\n", read_error_name(&e)),
            2,
        ),
    }
}

fn tests_mode(repo: &str, sp_arg: Option<&str>, timeout: u64, roots: &[PathBuf]) -> Out {
    let mut sp_path: Option<PathBuf> = None;
    if let Some(arg) = sp_arg {
        let Some(found) = resolve_sp(arg, roots) else {
            return (
                String::new(),
                format!(
                    "{arg}: SP não encontrado{}\n",
                    crate::sp_resolve::MIGRATE_HINT
                ),
                2,
            );
        };
        let text = read_sp(&found).unwrap_or_default();
        if should_stop(&text) {
            return (
                String::new(),
                "limite de tentativas atingido (max_tentativas + parar_se: gate-falha): parar e escalar ao user, sem correr os testes de novo\n".to_string(),
                LIMIT_RC,
            );
        }
        sp_path = Some(found);
    }
    let repo_path = Path::new(repo);
    let (rc, results) = tests_phase(repo_path, timeout);
    if rc == NO_COMMAND_RC {
        let msg = format!(
            "sem test.cmd em {}: nada correu. Perguntar ao user (AskUserQuestion) qual o comando de testes e gravá-lo na config, ou correr `kaizen init`\n",
            repo_path.join("kaizen.config.json").display()
        );
        if let Some(p) = &sp_path {
            let _ = register(
                p,
                &[],
                Some("sem test.cmd na config, testes não correram"),
                &now_stamp(),
            );
        }
        return (String::new(), msg, rc);
    }
    if rc == 2 {
        let bad = test_cmd(repo_path)
            .and_then(|c| forbidden(&c))
            .unwrap_or("");
        return (
            String::new(),
            format!("test.cmd proibido ({bad}): nada correu\n"),
            rc,
        );
    }
    let out = format!("{}\n{}\n", summary(&results), table(&results, 1));
    if let Some(p) = &sp_path {
        let _ = register(p, &results, None, &now_stamp());
    }
    (out, String::new(), rc)
}

fn options() -> Vec<Opt> {
    let value = |nome| Opt {
        nome,
        valor: true,
        obrigatoria: false,
    };
    vec![
        value("sugerir"),
        value("repo"),
        value("perfil"),
        Opt {
            nome: "full",
            valor: false,
            obrigatoria: false,
        },
        value("testes"),
        value("sp"),
        value("timeout"),
    ]
}

pub fn run(args: &[String]) -> Out {
    run_in(args, &[repo_root()], &default_cache_path())
}

pub fn run_in(args: &[String], roots: &[PathBuf], cache_path: &Path) -> Out {
    let (parsed, timeout) = match parse_run_args(args) {
        Ok(parts) => parts,
        Err(exit) => return exit,
    };
    if let Some(exit) = repo_mode(&parsed, timeout, roots) {
        return exit;
    }
    let loaded = match load_gates(&parsed, roots) {
        Ok(loaded) => loaded,
        Err(exit) => return exit,
    };
    run_loaded_gates(&loaded, parsed.flag("full"), cache_path)
}

fn parse_run_args(args: &[String]) -> Result<(Args, u64), Out> {
    let parsed = match parse(args, &options(), &["path"], 0, 1) {
        Ok(a) => a,
        Err(e) if e == AJUDA => return Err((USAGE.to_string(), String::new(), 0)),
        Err(e) => {
            return Err((
                String::new(),
                format!("{USAGE}kf sp-gates: error: {e}\n"),
                2,
            ))
        }
    };
    let timeout = match parsed.get("timeout") {
        None => DEFAULT_TIMEOUT,
        Some(t) => match py_int(t) {
            Some(n) => n.max(0) as u64,
            None => {
                return Err((
                    String::new(),
                    format!(
                        "{USAGE}kf sp-gates: error: argument --timeout: invalid int value: '{t}'\n"
                    ),
                    2,
                ))
            }
        },
    };
    Ok((parsed, timeout))
}

fn repo_mode(parsed: &Args, timeout: u64, roots: &[PathBuf]) -> Option<Out> {
    if let Some(repo) = parsed.get("testes") {
        return Some(tests_mode(repo, parsed.get("sp"), timeout, roots));
    }
    if let Some(repo) = parsed.get("perfil") {
        return Some((
            format!("{}\n", suggested_profile(Path::new(repo))),
            String::new(),
            0,
        ));
    }
    let repo = parsed.get("sugerir")?;
    let block = suggestion(Path::new(repo));
    Some(if block.is_empty() {
        (
            String::new(),
            "tipo de repo desconhecido: declarar os gates à mão\n".to_string(),
            1,
        )
    } else {
        (format!("{block}\n"), String::new(), 0)
    })
}

struct LoadedGates {
    sp_path: Option<PathBuf>,
    repo: Option<PathBuf>,
    gates: Vec<RunGate>,
}

fn read_sp_text(arg: &str, sp_path: Option<&Path>) -> Result<String, Out> {
    let failure = |name: &str| {
        (
            String::new(),
            format!("{arg}: erro de leitura ({name})\n"),
            2,
        )
    };
    let Some(path) = sp_path else {
        return Err(failure("FileNotFoundError"));
    };
    read_sp(path).map_err(|e| failure(read_error_name(&e)))
}

fn load_gates(parsed: &Args, roots: &[PathBuf]) -> Result<LoadedGates, Out> {
    let Some(arg) = parsed.posicionais.first() else {
        return Err((
            String::new(),
            format!("{USAGE}kf sp-gates: error: falta o caminho do SP (ou --sugerir REPO)\n"),
            2,
        ));
    };
    let sp_path = resolve_sp(arg, roots);
    let text = read_sp_text(arg, sp_path.as_deref())?;
    let repo = sp_path
        .as_deref()
        .and_then(crate::sp_resolve::gates_repo_of);
    let gates = parse_run_gates(&text)
        .into_iter()
        .map(|mut g| {
            if let Some(repo) = &repo {
                g.cwd = kf_wt::gates_repo::gate_cwd(&g.cwd, repo);
            }
            g
        })
        .collect::<Vec<_>>();
    let profile_repo = parsed.get("repo");
    let profile = profile_repo
        .map(|r| kf_config::qualidade(&kf_config::ler(Path::new(r))))
        .filter(|v| !v.is_null());
    if gates.is_empty() && profile.is_none() {
        return Err(("sem gates declarados no SP\n".to_string(), String::new(), 0));
    }
    let gates = merge_profile(&gates, profile.as_ref(), profile_repo.unwrap_or(""));
    let bad = gate_problems(&gates);
    if !bad.is_empty() {
        return Err((String::new(), format!("{}\n", bad.join("\n")), 2));
    }
    Ok(LoadedGates {
        sp_path,
        repo,
        gates,
    })
}

fn gate_warnings(loaded: &LoadedGates) -> String {
    let mut err = String::new();
    for w in warnings(&loaded.gates) {
        err.push_str(&w);
        err.push('\n');
    }
    if let Some(g) = loaded
        .gates
        .iter()
        .find(|g| loaded.repo.is_none() && !Path::new(&g.cwd).is_absolute())
    {
        err.push_str(&format!(
            "warning: no repo found for this SP, running gates in {}; set repo: in its front matter\n",
            resolved(&g.cwd).display()
        ));
    }
    err
}

struct GateJournal {
    slug: Option<String>,
    target: Option<(PathBuf, String)>,
}

impl GateJournal {
    fn for_sp(sp_path: Option<&Path>) -> Self {
        let slug = sp_path.and_then(crate::sp_journal::frontmatter_slug);
        let target = slug.as_deref().and_then(|slug| {
            crate::sp_journal::auto_root(slug).map(|root| (root, slug.to_string()))
        });
        Self { slug, target }
    }

    fn mark(&self, event: &str, err: &mut String) {
        if let Some((root, slug)) = self.target.as_ref() {
            if let Err(e) = crate::sp_journal::append_event(root, slug, "gates", "gates", event) {
                err.push_str(&format!("warning: journal {event} failed: {e}\n"));
            }
        }
    }

    fn revoke(&self, sp_path: Option<&Path>, err: &mut String) {
        let (Some(path), Some(slug)) = (sp_path, self.slug.as_deref()) else {
            return;
        };
        let checkout = kf_wt::gates_repo::gates_repo_for_sp(path);
        for root in self.target.iter().map(|(root, _)| root).chain(&checkout) {
            err.push_str(&crate::phase_proof::revoke_gates(root, slug));
        }
    }
}

fn run_loaded_gates(loaded: &LoadedGates, full: bool, cache_path: &Path) -> Out {
    let gates = &loaded.gates;
    let sp_path = loaded.sp_path.as_deref();
    let mut err = gate_warnings(loaded);
    let runner = if full { rerun_gates } else { run_gates };
    let journal = GateJournal::for_sp(sp_path);
    journal.mark("inicio", &mut err);
    let results = runner(gates, Some(cache_path));
    let out = format!("{}\n{}\n", summary(&results), table(&results, gates.len()));
    let green = succeeded(&results, gates);
    journal.mark(if green { "fim" } else { "revertido" }, &mut err);
    if !green {
        journal.revoke(sp_path, &mut err);
    }
    if let Some(p) = sp_path {
        if let Err(e) = record_gate_run(p, green) {
            err.push_str(&format!("gate run not recorded: {e}\n"));
        }
    }
    let rc = if green { 0 } else { 1 };
    (out, err, rc)
}

#[cfg(test)]
mod native_gate_tests {
    use super::detect_gates;

    #[test]
    fn rust_workspace_under_rust_dir_gets_manifest_path_gates() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("rust")).unwrap();
        std::fs::write(tmp.path().join("rust").join("Cargo.toml"), b"").unwrap();
        assert_eq!(
            detect_gates(tmp.path()),
            vec![
                "cargo test --manifest-path rust/Cargo.toml".to_string(),
                "cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings"
                    .to_string()
            ]
        );
    }

    #[test]
    fn root_rust_crate_gets_root_manifest_gates_and_vault_gates_stay_out() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("Cargo.toml"), b"").unwrap();
        let gates = detect_gates(tmp.path());
        assert_eq!(gates[0], "cargo test --manifest-path Cargo.toml");
        assert!(gates
            .iter()
            .all(|g| !g.contains("pytest") && !g.contains("test-fast")));
    }

    #[test]
    fn native_test_fast_is_detected_without_the_python_script() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("rust").join("sb").join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("test_fast.rs"), b"").unwrap();
        assert_eq!(
            detect_gates(tmp.path()),
            vec!["kf context-budget".to_string(), "sb test-fast".to_string()]
        );
    }

    #[test]
    fn cache_file_is_one_per_user_whatever_the_working_directory() {
        let path = super::default_cache_path();
        assert!(path.ends_with("kf/sp-gates.json"));
    }
}

#[cfg(test)]
mod first_try_tests {
    use super::*;

    fn outcome(rc: i32) -> Outcome {
        Outcome {
            cmd: "c".into(),
            rc,
            timeout: false,
            secs: 1.0,
            tail: String::new(),
            cached: false,
            mode: Mode::Blocking,
        }
    }

    #[test]
    fn gate_runs_are_counted_in_one_line_until_the_first_green() {
        let dir = kf_test::scratch(&format!("kf-gates-tentativas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sp = dir.join("sp.md");
        std::fs::write(&sp, "---\nslug: x\n---\n# SP\n").unwrap();
        record_gate_run(&sp, false).unwrap();
        record_gate_run(&sp, true).unwrap();
        record_gate_run(&sp, false).unwrap();
        register(&sp, &[outcome(1)], None, "t1").unwrap();
        let text = std::fs::read_to_string(&sp).unwrap();
        assert_eq!(text.matches("gates_tentativas:").count(), 1);
        assert!(
            text.contains("---\nslug: x\ngates_tentativas: 2\ngates_verde: sim\n---"),
            "{text}"
        );
    }
}
